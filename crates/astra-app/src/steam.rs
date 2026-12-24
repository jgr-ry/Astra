//! Steam on the island: a game downloading or updating (its cover, progress
//! and speed), a game ready to play (a page with Jugar), and how long one was
//! played once it closes — from Steam's own files and registry keys
//! (`astra_core::steam`, `astra_platform::steam`). Nothing goes on the
//! network and nothing is written to Steam.
//!
//! Looked at every 2 s while Steam is installed and the feature is on (every
//! minute while it is not installed); a manifest is read again only when it
//! changed. Play sessions are kept (`state/steam-played.json`, eight weeks)
//! for the weekly play time in Settings.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::steam::{self, Manifest, SteamDownload, SteamNews, Tracker};
use base64::Engine;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::{surface, AppCore};

const EVERY: Duration = Duration::from_secs(2);
const NO_STEAM_EVERY: Duration = Duration::from_secs(60);
/// The list of games (manifests) is looked for again this often.
const LIST_EVERY: Duration = Duration::from_secs(30);
const PLAYED_FILE: &str = "steam-played.json";
/// Play sessions kept: eight weeks.
const KEEP_MS: u64 = 56 * 24 * 3_600_000;
/// Covers larger than this are not sent to the page.
const MAX_COVER: u64 = 400 * 1024;
/// Covers kept in memory (the game downloading, the ones just told about).
const MAX_COVERS: usize = 8;

static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// What the island shows now (for a page that starts late).
static NOW: Mutex<Option<SteamNow>> = Mutex::new(None);
/// Covers already read, as data URLs (none: there is none).
static COVERS: Mutex<Option<HashMap<u32, Option<String>>>> = Mutex::new(None);

/// What the island shows of Steam: the download going on, with its cover.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamNow {
    #[serde(flatten)]
    pub download: SteamDownload,
    pub cover: Option<String>,
}

/// Something to tell once, with the game's cover.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamTold {
    #[serde(flatten)]
    pub news: SteamNews,
    pub cover: Option<String>,
}

/// One play session, kept for the weekly play time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Played {
    pub app_id: u32,
    pub name: String,
    /// When it ended (ms since the epoch).
    pub ended_ms: u64,
    pub minutes: u64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn start(app: &AppHandle, core: &Arc<AppCore>) {
    if !core.features.lock().steam {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut r = RUNNING.lock();
        if r.is_some() {
            return;
        }
        *r = Some(stop.clone());
    }
    let (app, core) = (app.clone(), core.clone());
    let spawned = std::thread::Builder::new()
        .name("astra-steam".into())
        .spawn(move || watch(&app, &core, &stop));
    if spawned.is_err() {
        *RUNNING.lock() = None;
    }
}

pub fn stop(app: &AppHandle) {
    if let Some(stop) = RUNNING.lock().take() {
        stop.store(true, Ordering::SeqCst);
    }
    if NOW.lock().take().is_some() {
        let _ = app.emit_to(surface::LABEL, "astra://steam", Option::<SteamNow>::None);
    }
}

/// The download going on now, if any (the page asks when it starts).
#[tauri::command]
pub fn steam_now() -> Option<SteamNow> {
    NOW.lock().clone()
}

/// Starts a game through Steam (its `steam://rungameid/<id>` link).
#[tauri::command]
pub fn steam_play(app_id: u32) -> bool {
    if app_id == 0 {
        return false;
    }
    tracing::info!(target: "core", app_id, "play from the island");
    astra_platform::desktop::open_uri(&format!("steam://rungameid/{app_id}")).is_ok()
}

/// Opens Steam on its downloads (a tap on the island's download).
#[tauri::command]
pub fn steam_downloads() -> Result<(), String> {
    astra_platform::desktop::open_uri("steam://open/downloads")
}

/// Minutes played per game over the last seven days, most first (Settings).
#[tauri::command]
pub fn steam_week(core: tauri::State<'_, Arc<AppCore>>) -> Vec<(String, u64)> {
    week_of(&load_played(&core), now_ms())
}

fn week_of(played: &[Played], now: u64) -> Vec<(String, u64)> {
    let mut by: Vec<(String, u64)> = Vec::new();
    for p in played.iter().filter(|p| now.saturating_sub(p.ended_ms) <= 7 * 24 * 3_600_000) {
        match by.iter_mut().find(|(n, _)| *n == p.name) {
            Some((_, m)) => *m += p.minutes,
            None => by.push((p.name.clone(), p.minutes)),
        }
    }
    by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    by
}

fn load_played(core: &AppCore) -> Vec<Played> {
    std::fs::read(core.paths.state.join(PLAYED_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn keep_played(core: &AppCore, p: Played) {
    let mut list = load_played(core);
    let now = p.ended_ms;
    list.retain(|q| now.saturating_sub(q.ended_ms) <= KEEP_MS);
    list.push(p);
    if let Ok(bytes) = serde_json::to_vec(&list) {
        if let Err(err) = astra_core::backup::write_atomic(&core.paths.state.join(PLAYED_FILE), &bytes) {
            tracing::warn!(target: "core", %err, "cannot keep the play time");
        }
    }
}

/// The manifests of every library, read again only when they changed.
#[derive(Default)]
struct Shelf {
    files: Vec<PathBuf>,
    read: HashMap<PathBuf, (SystemTime, Option<Manifest>)>,
    listed_at: Option<std::time::Instant>,
}

impl Shelf {
    fn manifests(&mut self, root: &Path) -> Vec<Manifest> {
        if self.listed_at.is_none_or(|t| t.elapsed() >= LIST_EVERY) {
            self.files = list_manifests(root);
            self.listed_at = Some(std::time::Instant::now());
            self.read.retain(|p, _| self.files.contains(p));
        }
        let mut out = Vec::new();
        for f in &self.files {
            let Ok(modified) = std::fs::metadata(f).and_then(|m| m.modified()) else {
                continue;
            };
            let entry = self.read.entry(f.clone()).or_insert((UNIX_EPOCH, None));
            if entry.0 != modified {
                let text = std::fs::read_to_string(f).unwrap_or_default();
                *entry = (modified, Manifest::parse(&text));
            }
            if let Some(m) = &entry.1 {
                out.push(m.clone());
            }
        }
        out
    }
}

/// Every `appmanifest_*.acf` of every library (the main one first).
fn list_manifests(root: &Path) -> Vec<PathBuf> {
    let mut libraries = vec![root.to_path_buf()];
    if let Ok(text) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        for p in steam::library_paths(&text) {
            let p = PathBuf::from(p);
            if !libraries.contains(&p) {
                libraries.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for lib in libraries.iter().take(16) {
        let Ok(dir) = std::fs::read_dir(lib.join("steamapps")) else {
            continue;
        };
        for e in dir.flatten().take(4_000) {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("appmanifest_") && name.ends_with(".acf") {
                out.push(e.path());
            }
        }
    }
    out
}

/// The game's cover from Steam's library cache, as a data URL.
fn cover(root: &Path, app_id: u32) -> Option<String> {
    let mut covers = COVERS.lock();
    let covers = covers.get_or_insert_with(HashMap::new);
    if let Some(c) = covers.get(&app_id) {
        return c.clone();
    }
    let cache = root.join("appcache").join("librarycache");
    let found = [
        cache.join(app_id.to_string()).join("header.jpg"),
        cache.join(format!("{app_id}_header.jpg")),
        cache.join(app_id.to_string()).join("library_600x900.jpg"),
        cache.join(format!("{app_id}_library_600x900.jpg")),
    ]
    .into_iter()
    .find(|p| std::fs::metadata(p).is_ok_and(|m| m.len() > 0 && m.len() <= MAX_COVER))
    .and_then(|p| std::fs::read(p).ok())
    .map(|bytes| {
        format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    });
    // A few games at a time at most (each up to ~0.5 MB as a data URL).
    if covers.len() >= MAX_COVERS {
        covers.clear();
    }
    covers.insert(app_id, found.clone());
    found
}

fn watch(app: &AppHandle, core: &Arc<AppCore>, stop: &AtomicBool) {
    let mut tracker = Tracker::new();
    let mut shelf = Shelf::default();
    tracing::info!(target: "core", "steam watched");
    while !stop.load(Ordering::SeqCst) {
        let Some(root) = astra_platform::steam::steam_root() else {
            sleep(stop, NO_STEAM_EVERY);
            continue;
        };
        let manifests = shelf.manifests(&root);
        // Steam's own "updating" mark, for those not ready (or moving).
        let waiting: Vec<u32> = manifests
            .iter()
            .filter(|m| !m.ready() || m.busy(false))
            .map(|m| m.app_id)
            .collect();
        let updating = astra_platform::steam::updating(&waiting);
        let running = astra_platform::steam::running_app();
        let at = now_ms();
        let (download, news) = tracker.read(&manifests, &updating, running, at);
        let now = download.map(|d| SteamNow {
            cover: cover(&root, d.app_id),
            download: d,
        });
        {
            let mut last = NOW.lock();
            if stop.load(Ordering::SeqCst) {
                return;
            }
            if *last != now {
                // The cover (hundreds of KB as a data URL) goes with the first
                // update of a game only: progress comes every couple of
                // seconds, and the page keeps the cover it has (state/steam.ts).
                let same_game = matches!((&*last, &now), (Some(a), Some(b)) if a.download.app_id == b.download.app_id);
                (*last).clone_from(&now);
                drop(last);
                let sent = match &now {
                    Some(n) if same_game => Some(SteamNow {
                        cover: None,
                        download: n.download.clone(),
                    }),
                    _ => now.clone(),
                };
                let _ = app.emit_to(surface::LABEL, "astra://steam", &sent);
            }
        }
        for n in news {
            match &n {
                SteamNews::Ready { app_id, update, .. } => {
                    tracing::info!(target: "core", app_id, update, "steam: ready to play");
                }
                SteamNews::Played { app_id, name, minutes } => {
                    tracing::info!(target: "core", app_id, minutes, "steam: played");
                    keep_played(
                        core,
                        Played {
                            app_id: *app_id,
                            name: name.clone(),
                            ended_ms: at,
                            minutes: *minutes,
                        },
                    );
                }
            }
            let app_id = match &n {
                SteamNews::Ready { app_id, .. } | SteamNews::Played { app_id, .. } => *app_id,
            };
            let told = SteamTold {
                cover: cover(&root, app_id),
                news: n,
            };
            let _ = app.emit_to(surface::LABEL, "astra://steam-news", &told);
            if !crate::notifications::quiet(core) && !surface::fullscreen_in_front() {
                if let Some(s) = surface::surface() {
                    s.alert(false);
                }
            }
        }
        sleep(stop, EVERY);
    }
}

fn sleep(stop: &AtomicBool, d: Duration) {
    let step = Duration::from_millis(250);
    let mut left = d;
    while !left.is_zero() && !stop.load(Ordering::SeqCst) {
        let s = left.min(step);
        std::thread::sleep(s);
        left -= s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_week_adds_each_games_sessions_most_first() {
        let day = 24 * 3_600_000;
        let now = 100 * day;
        let p = |name: &str, ago: u64, minutes: u64| Played {
            app_id: 1,
            name: name.into(),
            ended_ms: now - ago,
            minutes,
        };
        let list = [
            p("Hades", day, 40),
            p("Celeste", 2 * day, 90),
            p("Hades", 3 * day, 70),
            p("Old", 9 * day, 500),
        ];
        assert_eq!(
            week_of(&list, now),
            vec![("Hades".to_string(), 110), ("Celeste".to_string(), 90)]
        );
    }

    #[test]
    fn finds_the_manifests_of_every_library() {
        let dir = std::env::temp_dir().join(format!("astra-steam-{}", std::process::id()));
        let lib2 = dir.join("lib2");
        std::fs::create_dir_all(dir.join("steamapps")).unwrap();
        std::fs::create_dir_all(lib2.join("steamapps")).unwrap();
        // Steam writes a path's backslashes doubled (C:\\Program Files…).
        let vdf = |p: &Path| p.display().to_string().replace('\\', "\\\\");
        let folders = format!(
            "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} }}",
            vdf(&dir),
            vdf(&lib2)
        );
        std::fs::write(dir.join("steamapps/libraryfolders.vdf"), folders).unwrap();
        std::fs::write(
            dir.join("steamapps/appmanifest_10.acf"),
            "\"AppState\" { \"appid\" \"10\" \"name\" \"Hades\" \"StateFlags\" \"4\" }",
        )
        .unwrap();
        std::fs::write(
            lib2.join("steamapps/appmanifest_20.acf"),
            "\"AppState\" { \"appid\" \"20\" \"name\" \"Celeste\" \"StateFlags\" \"1026\" }",
        )
        .unwrap();
        std::fs::write(lib2.join("steamapps/other.txt"), "").unwrap();
        let mut shelf = Shelf::default();
        let mut names: Vec<String> = shelf.manifests(&dir).into_iter().map(|m| m.name).collect();
        names.sort();
        assert_eq!(names, vec!["Celeste", "Hades"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
