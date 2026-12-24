//! «Te quedaste en…» (Settings › Funciones, off until asked for; needs
//! Media): where the user left each series and film.
//!
//! The media service hands every report of Windows' media session here
//! (`observe`), and while one plays a tick looks again every few seconds so
//! the place is kept current (`astra_core::watching::Tracker` decides: a
//! sitting counts after two minutes watched, and is written every 30 s, on a
//! pause and when it ends). For a browser, the titles of its windows are read
//! once per new session to tell which service plays (Windows' own captions,
//! `astra_platform::window_titles`). The list lives in `state/watching.json`
//! (50 titles at most, the oldest dropped), never in a backup and never sent
//! anywhere; the drop shows it in Music as «Seguir viendo» (`astra://watching`).
//!
//! When the same show starts again and the player did not go back to where
//! the user was, a quick alert says «Te quedaste en T2E5 · 31:20».
//!
//! «Seguir» opens the service's own page (its search for the show, or its
//! home page) or, for a file VLC opened lately (VLC's own recent list,
//! `%APPDATA%\vlc\vlc-qt-interface.ini`), the file in VLC at that point
//! (`--start-time`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use astra_core::media::MediaInfo;
use astra_core::watching::{self, Entry, Hint, Resume, Seen, Tracker, Watching};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::quick::{self, Hud};
use crate::{surface, AppCore};

const FILE: &str = "watching.json";
/// A look at the session while it plays.
const TICK: Duration = Duration::from_secs(15);
/// The file is written at most this often while something plays (and at
/// once when it stops, is paused or the list is changed by hand).
const SAVE_EVERY: Duration = Duration::from_secs(60);

struct Live {
    /// Loaded when first needed.
    list: Option<Watching>,
    tracker: Tracker,
    dirty: bool,
    saved_at: Option<Instant>,
    /// The session the windows were read for, and what they said.
    windows_for: String,
    windows: Vec<String>,
}

static LIVE: Mutex<Live> = Mutex::new(Live {
    list: None,
    tracker: Tracker::new(),
    dirty: false,
    saved_at: None,
    windows_for: String::new(),
    windows: Vec::new(),
});

/// The tick's stop flag while it runs.
static TICKER: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

/// One title for the page: what is kept, what comes next, whether «Seguir»
/// can open something.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchingItem {
    #[serde(flatten)]
    pub entry: Entry,
    /// The episode that probably comes next (season, episode).
    pub next: Option<(Option<u16>, u16)>,
    /// «Seguir» opens something (a service's page, or a file whose folder is known).
    pub resumable: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchingPayload {
    pub items: Vec<WatchingItem>,
    /// The key of what is being watched now (not shown as «Seguir»).
    pub current: Option<String>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn on(core: &AppCore) -> bool {
    let f = core.features.lock();
    f.watching && f.media
}

fn load(core: &AppCore) -> Watching {
    std::fs::read(core.paths.state.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Watching>(&b).ok())
        .map(Watching::sanitized)
        .unwrap_or_default()
}

fn save(core: &AppCore, list: &Watching) {
    match serde_json::to_vec(list) {
        Ok(bytes) => {
            if let Err(err) = astra_core::backup::write_atomic(&core.paths.state.join(FILE), &bytes) {
                tracing::warn!(target: "media", %err, "cannot keep «Te quedaste en»");
            }
        }
        Err(err) => tracing::warn!(target: "media", %err, "cannot write «Te quedaste en»"),
    }
}

fn list_of<'a>(live: &'a mut Live, core: &AppCore) -> &'a mut Watching {
    live.list.get_or_insert_with(|| load(core))
}

/// Writes the list now if it changed (or at most every `SAVE_EVERY` unless `now`).
fn keep(live: &mut Live, core: &AppCore, now: bool) {
    if !live.dirty || (!now && live.saved_at.is_some_and(|t| t.elapsed() < SAVE_EVERY)) {
        return;
    }
    if let Some(list) = &live.list {
        save(core, list);
    }
    live.dirty = false;
    live.saved_at = Some(Instant::now());
}

fn payload(live: &mut Live, core: &AppCore) -> WatchingPayload {
    let youtube = core.general.lock().watching_youtube;
    let current = live.tracker.current().map(str::to_string);
    let items = list_of(live, core)
        .shown(youtube)
        .into_iter()
        .map(|entry| WatchingItem {
            next: entry.next(),
            resumable: !matches!(watching::resume(&entry), Resume::Nothing) || (entry.file.is_some() && is_vlc(&entry)),
            entry,
        })
        .collect();
    WatchingPayload { items, current }
}

fn emit(app: &AppHandle, live: &mut Live, core: &AppCore) {
    let p = payload(live, core);
    let _ = app.emit_to(surface::LABEL, "astra://watching", p);
}

/// Feature switched (or Media, or the YouTube switch): starts or stops the
/// tick; off keeps what was being watched and empties the drop's list.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    if on(core) {
        start_tick(app, core);
        let mut live = LIVE.lock();
        emit(app, &mut live, core);
    } else {
        stop_tick();
        let mut live = LIVE.lock();
        stop_sitting(&mut live);
        keep(&mut live, core, true);
        live.list = None;
        live.windows_for.clear();
        live.windows.clear();
        let _ = app.emit_to(surface::LABEL, "astra://watching", WatchingPayload::default());
    }
}

/// ASTRA quits: what is being watched is kept where it is.
pub fn at_exit(core: &AppCore) {
    stop_tick();
    let mut live = LIVE.lock();
    stop_sitting(&mut live);
    keep(&mut live, core, true);
}

/// The sitting going on ends where it is (kept if it counted).
fn stop_sitting(live: &mut Live) {
    let Live {
        list, tracker, dirty, ..
    } = live;
    if let Some(list) = list.as_mut() {
        if tracker.stop(list, now_ms()) {
            *dirty = true;
        }
    }
}

fn start_tick(app: &AppHandle, core: &Arc<AppCore>) {
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut t = TICKER.lock();
        if t.is_some() {
            return;
        }
        *t = Some(stop.clone());
    }
    let (app, core) = (app.clone(), core.clone());
    let spawned = std::thread::Builder::new().name("astra-watching".into()).spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            sleep(&stop, TICK);
            if stop.load(Ordering::SeqCst) {
                break;
            }
            // Only while something plays: a paused or empty session has
            // nothing to add between its own reports.
            let info = crate::media::snapshot().info;
            if info.as_ref().is_some_and(|i| i.playing) {
                observe(&app, &core, info.as_ref());
            }
        }
    });
    if spawned.is_err() {
        *TICKER.lock() = None;
    }
}

fn stop_tick() {
    if let Some(stop) = TICKER.lock().take() {
        stop.store(true, Ordering::SeqCst);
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

/// The session as the media service reported it (or the tick looked again).
pub fn observe(app: &AppHandle, core: &Arc<AppCore>, info: Option<&MediaInfo>) {
    if !on(core) {
        return;
    }
    let youtube = core.general.lock().watching_youtube;
    let now = now_ms();
    // The browser's windows, read once per new session (outside the lock).
    let session = info
        .map(|i| format!("{}\u{1}{}\u{1}{}", i.app_id, i.title, i.artist))
        .unwrap_or_default();
    let fresh_windows = {
        let live = LIVE.lock();
        (live.windows_for != session).then(|| info.map(|i| i.app_id.clone()).unwrap_or_default())
    };
    let windows = fresh_windows.map(|app_id| {
        let exes = watching::browser_exes(&app_id);
        astra_platform::window_titles::titles_of(exes)
    });

    let mut live = LIVE.lock();
    if let Some(w) = windows {
        live.windows_for = session;
        live.windows = w;
    }
    let sighting = info.and_then(|i| {
        watching::sight(
            &Seen {
                app_id: &i.app_id,
                app: &i.app,
                title: &i.title,
                artist: &i.artist,
                album: &i.album,
                duration_ms: i.duration_ms,
                windows: &live.windows,
            },
            youtube,
        )
    });
    let (position, playing) = info.map_or((0, false), |i| {
        (
            watching::position_now(i.position_ms, i.updated_at_ms, i.playing, i.duration_ms, now as i64),
            i.playing,
        )
    });
    let before = live.tracker.current().map(str::to_string);
    let step = {
        let Live { list, tracker, .. } = &mut *live;
        let list = list.get_or_insert_with(|| load(core));
        tracker.look(list, sighting, position, playing, now)
    };
    let switched = before.as_deref() != live.tracker.current();
    if step.changed {
        live.dirty = true;
        // Paused or ended: written now; playing: at most every minute.
        let now_write = !playing || switched;
        keep(&mut live, core, now_write);
    }
    if step.changed || switched {
        emit(app, &mut live, core);
    }
    drop(live);
    if let Some(h) = step.hint {
        hint(app, core, h);
    }
}

fn hint(app: &AppHandle, core: &AppCore, h: Hint) {
    tracing::info!(target: "media", "«Te quedaste en» hint");
    quick::show(
        app,
        core,
        Hud::Watching {
            show: h.show,
            season: h.season,
            episode: h.episode,
            position_ms: h.position_ms,
        },
    );
}

fn is_vlc(e: &Entry) -> bool {
    e.player.to_ascii_lowercase().contains("vlc")
}

/// VLC's own list of files opened lately (`%APPDATA%\vlc\vlc-qt-interface.ini`).
fn vlc_ini() -> Option<String> {
    let appdata = std::env::var_os("APPDATA")?;
    std::fs::read_to_string(std::path::Path::new(&appdata).join("vlc").join("vlc-qt-interface.ini")).ok()
}

/// VLC's program file, where its installer puts it.
fn vlc_exe() -> Option<std::path::PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| std::path::Path::new(&d).join("VideoLAN").join("VLC").join("vlc.exe"))
        .find(|p| p.is_file())
}

/// The drop's list (Music › «Seguir viendo»).
#[tauri::command]
pub fn watching_list(core: State<'_, Arc<AppCore>>) -> WatchingPayload {
    if !on(&core) {
        return WatchingPayload::default();
    }
    let mut live = LIVE.lock();
    payload(&mut live, &core)
}

/// «Quitar» on one title.
#[tauri::command]
pub fn watching_remove(app: AppHandle, core: State<'_, Arc<AppCore>>, key: String) -> Result<(), String> {
    let mut live = LIVE.lock();
    if list_of(&mut live, &core).remove(&key) {
        live.dirty = true;
        keep(&mut live, &core, true);
        tracing::info!(target: "media", "«Te quedaste en»: one title removed");
    }
    if on(&core) {
        emit(&app, &mut live, &core);
    }
    Ok(())
}

/// «Borrar historial» (Settings › Panel): everything kept goes (the switch
/// stays as it is).
#[tauri::command]
pub fn watching_clear(app: AppHandle, core: State<'_, Arc<AppCore>>) -> Result<(), String> {
    let mut live = LIVE.lock();
    live.list = Some(Watching::default());
    live.tracker = Tracker::new();
    live.dirty = false;
    match std::fs::remove_file(core.paths.state.join(FILE)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("disk".into()),
    }
    tracing::info!(target: "media", "«Te quedaste en» cleared");
    if on(&core) {
        emit(&app, &mut live, &core);
    }
    Ok(())
}

/// «Seguir»: the service's page for the show, or the file in its player.
#[tauri::command]
pub async fn watching_open(core: State<'_, Arc<AppCore>>, key: String) -> Result<(), String> {
    if !on(&core) {
        return Err("off".into());
    }
    let entry = {
        let mut live = LIVE.lock();
        let entry = list_of(&mut live, &core).get(&key).cloned();
        entry.ok_or_else(|| "unknown".to_string())?
    };
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || open_entry(&core, entry))
        .await
        .map_err(|_| "system".to_string())?
}

fn open_entry(core: &AppCore, mut entry: Entry) -> Result<(), String> {
    // A file VLC opened: its folder from VLC's own recent list, kept.
    if entry.path.is_none() && is_vlc(&entry) {
        if let (Some(file), Some(ini)) = (entry.file.clone(), vlc_ini()) {
            if let Some(path) = watching::vlc_recent_path(&ini, &file) {
                entry.path = Some(path.clone());
                let mut live = LIVE.lock();
                if let Some(e) = list_of(&mut live, core).entries.iter_mut().find(|e| e.key == entry.key) {
                    e.path = Some(path);
                    live.dirty = true;
                    keep(&mut live, core, true);
                }
            }
        }
    }
    match watching::resume(&entry) {
        Resume::Url(url) => {
            if astra_platform::open::open_url(&url) {
                Ok(())
            } else {
                Err("open".into())
            }
        }
        Resume::File { path, start_secs, vlc } => {
            let p = std::path::PathBuf::from(&path);
            if !p.is_file() {
                return Err("gone".into());
            }
            if vlc {
                if let Some(exe) = vlc_exe() {
                    let spawned = std::process::Command::new(exe)
                        .arg(format!("--start-time={start_secs}"))
                        .arg(&p)
                        .spawn();
                    if let Ok(child) = spawned {
                        std::thread::spawn(move || {
                            let mut child = child;
                            let _ = child.wait();
                        });
                        return Ok(());
                    }
                }
            }
            astra_platform::desktop::open_path(&p)
        }
        Resume::Nothing => Err("nothing".into()),
    }
}
