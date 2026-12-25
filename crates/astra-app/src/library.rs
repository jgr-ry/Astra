//! The Files page's own work (ADR 0026): the tray, the pins, what is recent
//! in the user's folders, and what can be done with a file.
//!
//! `recent.rs` tells when something new lands; this lists what is there and
//! acts on it. The page never names a file ASTRA did not list for it
//! (`KNOWN`): any other path is refused. Every action keeps the user's files
//! safe — nothing is replaced, nothing is deleted for good (Recycle Bin, with
//! undo), a file only in the cloud is never downloaded by ASTRA itself — and a
//! folder that does not answer (a network that is off) never holds the rest.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_core::archive;
use astra_core::library::{self, Entry, Kept, Known, Library, Place};
use astra_core::recent::{RecentFile, Source};
use astra_platform::filing::{self, Trashed};
use notify::{EventKind, RecursiveMode, Watcher};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{recent, surface, AppCore};

const FILE: &str = "library.json";
/// A folder (or a disk) that takes longer than this is left out this time.
const PATIENCE: Duration = Duration::from_millis(1800);
/// How long a search of the user's folders may take.
const SEARCH_FOR: Duration = Duration::from_millis(2500);
const SEARCH_MAX: usize = 60;
/// Files one action takes at most.
const MAX_AT_ONCE: usize = 200;
/// What ASTRA itself just made or moved is not "a new file" for this long.
const OURS_FOR: Duration = Duration::from_secs(60);

static KEPT: Mutex<Library> = Mutex::new(Library::new());
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
static UNDO: Mutex<Option<Undo>> = Mutex::new(None);
static OURS: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());
/// One look at the folders at a time; what still has not answered from before.
static LISTING: Mutex<()> = Mutex::new(());
static WAITING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static SAVING: Mutex<()> = Mutex::new(());
static WATCHED: Mutex<Vec<(PathBuf, notify::RecommendedWatcher)>> = Mutex::new(Vec::new());
static CHANGED: AtomicBool = AtomicBool::new(false);
/// The compression or extraction going on (one at a time), to stop it.
static JOB: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

enum Undo {
    Trash { files: Vec<Trashed>, before: Library },
    Moved(Vec<(PathBuf, PathBuf)>),
}

/// What the page shows besides what arrived.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    /// What is recent in the folders followed, newest first.
    pub files: Vec<Entry>,
    pub tray: Vec<Entry>,
    pub pins: Vec<Entry>,
    /// Folders that did not answer (a network that is off), by name.
    pub unreachable: Vec<String>,
    pub tray_used: bool,
    /// Files can be put on the clipboard / opened with another app here.
    pub can_copy: bool,
    pub can_open_with: bool,
}

/// What an action did.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    pub count: usize,
    /// The one file it was about, or the one it made: its name now.
    pub name: String,
    pub path: String,
    /// Why some (or all) were left as they were.
    pub failed: Option<String>,
    pub left: usize,
    pub undo: bool,
}

// ── What is known ───────────────────────────────────────────────────────────

fn know<'a>(paths: impl IntoIterator<Item = &'a str>) {
    KNOWN.lock().get_or_insert_with(Known::default).add(paths);
}

fn known(path: &str) -> bool {
    KNOWN.lock().as_ref().is_some_and(|k| k.has(path))
}

/// What was dropped on the island: the page may keep it.
pub fn allow_dropped(paths: &[PathBuf]) {
    let paths: Vec<String> = paths.iter().filter_map(|p| p.to_str().map(str::to_string)).collect();
    know(paths.iter().map(String::as_str));
}

/// A path the page may act on, as it is now. Blocks (asks the disk).
fn entry(path: &str) -> Result<Entry, String> {
    if !known(path) {
        return Err("gone".into());
    }
    let p = Path::new(path);
    std::fs::metadata(p)
        .ok()
        .and_then(|m| Entry::new(p, &m))
        .ok_or_else(|| "gone".to_string())
}

/// A folder the page listed. Blocks.
pub fn is_known_folder(path: &str) -> bool {
    known(path) && Path::new(path).is_dir()
}

/// Files only (a folder is opened, kept, copied or compressed, but never
/// renamed, moved or deleted from here).
fn files(paths: &[String]) -> Result<Vec<Entry>, String> {
    if paths.is_empty() || paths.len() > MAX_AT_ONCE {
        return Err("tooMany".into());
    }
    Ok(paths.iter().filter_map(|p| entry(p).ok()).filter(|e| !e.dir).collect())
}

/// A listed file, for sending it to the phone. Blocks.
pub fn file(path: &str) -> Option<RecentFile> {
    let e = entry(path).ok().filter(|e| !e.dir)?;
    Some(RecentFile {
        path: e.path,
        name: e.name,
        size: e.size,
        source: e.source.unwrap_or(Source::Download),
        at: e.at,
        image: e.image,
        program: e.program,
    })
}

/// ASTRA made or moved this one: its folder's watch must not announce it.
fn ours(path: &Path) {
    let mut o = OURS.lock();
    o.retain(|(_, t)| t.elapsed() < OURS_FOR);
    o.push((library::key(&path.to_string_lossy()), Instant::now()));
}

pub fn is_ours(path: &Path) -> bool {
    let k = library::key(&path.to_string_lossy());
    OURS.lock().iter().any(|(p, t)| *p == k && t.elapsed() < OURS_FOR)
}

// ── Listing ─────────────────────────────────────────────────────────────────

/// Runs `f` on a thread of its own and waits a little for it. None: it did not
/// answer in time, or still has not from the last time (never a second thread
/// for a network folder that hangs).
fn within<T: Send + 'static>(what: &str, f: impl FnOnce() -> T + Send + 'static) -> impl FnOnce(Instant) -> Option<T> {
    let key = what.to_string();
    let free = WAITING.lock().get_or_insert_with(HashSet::new).insert(key.clone());
    let rx = free.then(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("astra-files".into()).spawn({
            let key = key.clone();
            move || {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
                if let Some(w) = WAITING.lock().as_mut() {
                    w.remove(&key);
                }
                if let Ok(r) = r {
                    let _ = tx.send(r);
                }
            }
        });
        if spawned.is_err() {
            if let Some(w) = WAITING.lock().as_mut() {
                w.remove(&key);
            }
        }
        rx
    });
    move |until| rx?.recv_timeout(until.saturating_duration_since(Instant::now())).ok()
}

/// The folders whose files are "recent": the ones the features follow and the
/// ones the user added.
fn folders(core: &AppCore) -> Vec<PathBuf> {
    let (shots, downloads) = {
        let f = core.features.lock();
        (f.screenshots, f.downloads)
    };
    let mut out: Vec<PathBuf> = Vec::new();
    if downloads {
        out.extend(astra_platform::folders::downloads());
    }
    if shots {
        out.extend(astra_platform::folders::screenshots());
    }
    out.extend(core.general.lock().files.folders.iter().map(PathBuf::from));
    let mut seen = HashSet::new();
    out.retain(|p| seen.insert(library::key(&p.to_string_lossy())));
    out
}

/// The disk a path is on, to ask each disk once ("C:", "\\server\share").
fn disk(path: &str) -> String {
    match Path::new(path).components().next() {
        Some(std::path::Component::Prefix(p)) => p.as_os_str().to_string_lossy().to_lowercase(),
        _ => String::new(),
    }
}

/// The tray's and the pins' files as they are now, and those found again
/// somewhere else (renamed or moved outside ASTRA): from → to.
fn look_up(kept: Vec<Kept>) -> Vec<(Kept, Option<Entry>, Option<String>)> {
    kept.into_iter()
        .map(|k| {
            let p = Path::new(&k.path);
            if let Some(e) = std::fs::metadata(p).ok().and_then(|m| Entry::new(p, &m)) {
                return (k, Some(e), None);
            }
            let found = k.id.as_deref().and_then(|id| filing::find_by_id(id, p));
            let e = found.and_then(|p| Entry::new(&p, &std::fs::metadata(&p).ok()?));
            let to = e.as_ref().map(|e| e.path.clone());
            (k, e, to)
        })
        .collect()
}

/// Everything the page shows. Blocks, never for long.
pub fn shown(core: &AppCore, arrivals: &[RecentFile]) -> Shown {
    let _one = LISTING.lock();
    let until = Instant::now() + PATIENCE;
    let lib = KEPT.lock().clone();
    let scans: Vec<_> = folders(core)
        .into_iter()
        .map(|dir| {
            let d = dir.clone();
            let got = within(&format!("list {}", dir.display()), move || {
                library::list_folder(&d, false, library::MAX_RECENT)
            });
            (dir, got)
        })
        .collect();
    let mut disks: HashMap<String, Vec<Kept>> = HashMap::new();
    for k in lib.tray.iter().chain(&lib.pins) {
        let on = disks.entry(disk(&k.path)).or_default();
        if !on.iter().any(|x| x.path == k.path) {
            on.push(k.clone());
        }
    }
    let looks: Vec<_> = disks
        .into_iter()
        .map(|(d, kept)| within(&format!("kept {d}"), move || look_up(kept)))
        .collect();

    let mut out = Shown {
        tray_used: lib.tray_used,
        can_copy: filing::copy_available(),
        can_open_with: filing::open_with_available(),
        ..Shown::default()
    };
    let mut found = Vec::new();
    for (dir, got) in scans {
        match got(until) {
            Some(Ok(list)) => found.extend(list),
            // Not there yet (the screenshots folder before the first one): nothing to say.
            Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound && dir.parent().is_some_and(Path::is_dir) => {}
            _ => out.unreachable.push(
                dir.file_name()
                    .map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned()),
            ),
        }
    }
    let mut now: HashMap<String, Entry> = HashMap::new();
    let mut moved: Vec<(String, String)> = Vec::new();
    for look in looks {
        for (k, e, to) in look(until).unwrap_or_default() {
            if let Some(to) = to {
                moved.push((k.path.clone(), to));
            }
            if let Some(e) = e {
                now.insert(k.path, e);
            }
        }
    }
    let as_now = |list: &[Kept]| -> Vec<Entry> {
        list.iter()
            .filter_map(|k| {
                let mut e = now.get(&k.path).cloned().or_else(|| Entry::gone(k))?;
                e.at = k.at;
                Some(e)
            })
            .collect()
    };
    out.tray = as_now(&lib.tray);
    out.pins = as_now(&lib.pins);
    if !moved.is_empty() {
        let mut lib = KEPT.lock();
        for (from, to) in &moved {
            lib.moved(from, to);
        }
        drop(lib);
        save(core);
    }
    out.files = library::recents(found, arrivals, library::MAX_RECENT);
    know(out.files.iter().chain(&out.tray).chain(&out.pins).map(|e| e.path.as_str()));
    out
}

fn save(core: &AppCore) {
    let _one_at_a_time = SAVING.lock();
    let lib = KEPT.lock().clone();
    if let Ok(bytes) = serde_json::to_vec(&lib) {
        if let Err(err) = astra_core::backup::write_atomic(&core.paths.state.join(FILE), &bytes) {
            tracing::warn!(target: "core", %err, "the tray could not be saved");
        }
    }
}

/// The page is told to look again (many changes at once: one time).
pub fn changed(app: &AppHandle) {
    if CHANGED.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(700)).await;
        CHANGED.store(false, Ordering::Release);
        let _ = app.emit_to(surface::LABEL, "astra://files-changed", ());
    });
}

/// Follows the user's folders (Settings › Archivos): what changes there shows
/// on the page while it is open. No alert: only Downloads and the
/// screenshots open the island.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let app = app.clone();
    let core = core.clone();
    // A network folder can take its time to be watched.
    tauri::async_runtime::spawn_blocking(move || {
        let wanted: Vec<PathBuf> = core.general.lock().files.folders.iter().map(PathBuf::from).collect();
        let had: Vec<PathBuf> = {
            let mut w = WATCHED.lock();
            w.retain(|(d, _)| wanted.contains(d));
            w.iter().map(|(d, _)| d.clone()).collect()
        };
        for dir in wanted.into_iter().filter(|d| !had.contains(d)) {
            let a = app.clone();
            let handler = move |res: notify::Result<notify::Event>| {
                if res.is_ok_and(|e| listing_changed(&e.kind)) {
                    changed(&a);
                }
            };
            match notify::recommended_watcher(handler).and_then(|mut w| w.watch(&dir, RecursiveMode::NonRecursive).map(|()| w)) {
                Ok(w) => {
                    // Taken off the settings meanwhile: not followed.
                    let still = core.general.lock().files.folders.iter().any(|f| Path::new(f) == dir);
                    let mut list = WATCHED.lock();
                    if still && !list.iter().any(|(d, _)| *d == dir) {
                        list.push((dir, w));
                    }
                }
                // It is still listed when the page opens.
                Err(err) => tracing::warn!(target: "core", %err, "a folder of the Files page cannot be followed"),
            }
        }
        changed(&app);
    });
}

/// A file came, went or took another name (not each write into one).
pub fn listing_changed(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(notify::event::ModifyKind::Name(_))
    )
}

pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    if let Some(lib) = std::fs::read(core.paths.state.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Library>(&b).ok())
    {
        *KEPT.lock() = lib;
    }
    if !core.general.lock().files.folders.is_empty() {
        apply(app, core);
    }
}

// ── Commands ────────────────────────────────────────────────────────────────

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "other".to_string())?
}

/// A file's picture: its thumbnail, else its app's icon.
#[tauri::command]
pub async fn files_thumb(path: String) -> Option<String> {
    // A few at a time: the shell is slow with many big videos.
    static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let _turn = TURNS.acquire().await.ok()?;
    blocking(move || {
        let e = entry(&path)?;
        // A shortcut's icon can be anywhere (a server of someone else's), and
        // a file in the cloud would come down for its picture.
        let name = e.name.to_ascii_lowercase();
        let elsewhere = [
            ".lnk",
            ".url",
            ".scf",
            ".website",
            ".library-ms",
            ".searchconnector-ms",
            ".desktop",
        ]
        .iter()
        .any(|x| name.ends_with(x));
        if e.cloud || elsewhere {
            return Err("none".into());
        }
        recent::picture(&e.path, e.dir || e.program).ok_or_else(|| "none".to_string())
    })
    .await
    .ok()
}

/// What a listed folder holds (its folders first, then the newest).
#[tauri::command]
pub async fn files_browse(path: String) -> Result<Vec<Entry>, String> {
    if !known(&path) {
        return Err("gone".into());
    }
    blocking(move || {
        let dir = PathBuf::from(&path);
        let got = {
            let _one = LISTING.lock();
            within(&format!("browse {path}"), move || {
                library::list_folder(&dir, true, library::MAX_FOLDER)
            })(Instant::now() + 2 * PATIENCE)
        };
        let list = got
            .ok_or("unreachable")?
            .map_err(|e| archive::Fail::from(e).code().to_string())?;
        know(list.iter().map(|e| e.path.as_str()));
        Ok(list)
    })
    .await
}

#[derive(Debug, Serialize)]
pub struct Search {
    found: Vec<Entry>,
    /// Every folder was looked through (false: it ran out of time).
    complete: bool,
}

/// Looks for a file by its name in the user's folders (Desktop, Documents…
/// and the ones added to the page).
#[tauri::command]
pub async fn files_search(core: State<'_, Arc<AppCore>>, text: String) -> Result<Search, String> {
    let extra: Vec<PathBuf> = core.general.lock().files.folders.iter().map(PathBuf::from).collect();
    if text.trim().chars().count() < 2 || text.len() > 200 {
        return Err("short".into());
    }
    blocking(move || {
        // Added folders inside the usual ones are looked through with them.
        let mut roots = crate::actions::search_roots();
        for d in extra {
            if !roots.iter().any(|r| d.starts_with(r)) {
                roots.push(d);
            }
        }
        let now = chrono::Utc::now().timestamp().max(0) as u64;
        let r = astra_core::files::search(
            &roots,
            &text,
            astra_core::actions::FileKind::Any,
            None,
            SEARCH_MAX,
            SEARCH_FOR,
            now,
        );
        let found: Vec<Entry> = r
            .found
            .iter()
            .filter_map(|f| Entry::new(Path::new(&f.path), &std::fs::metadata(&f.path).ok()?))
            .collect();
        know(found.iter().map(|e| e.path.as_str()));
        Ok(Search {
            found,
            complete: r.complete,
        })
    })
    .await
}

/// Puts files or folders on the tray (or pins them), or takes them off.
#[tauri::command]
pub async fn files_keep(
    app: AppHandle,
    core: State<'_, Arc<AppCore>>,
    place: Place,
    paths: Vec<String>,
    on: bool,
) -> Result<usize, String> {
    let core = core.inner().clone();
    if place == Place::Tray && on && !core.general.lock().files.tray {
        return Err("off".into());
    }
    let count = blocking(move || {
        let count = if on {
            let at = recent::now_ms();
            let kept: Vec<Kept> = paths
                .iter()
                .take(MAX_AT_ONCE)
                .filter_map(|p| entry(p).ok())
                .map(|e| Kept {
                    id: filing::file_id(Path::new(&e.path)),
                    path: e.path,
                    at,
                    dir: e.dir,
                })
                .collect();
            if kept.is_empty() {
                return Err("gone".into());
            }
            let wanted = kept.len();
            let mut lib = KEPT.lock();
            let added = lib.add(place, kept);
            let max = if place == Place::Tray {
                library::MAX_TRAY
            } else {
                library::MAX_PINS
            };
            if added < wanted && lib.list(place).len() >= max {
                drop(lib);
                save(&core);
                return Err("full".into());
            }
            added
        } else {
            usize::from(KEPT.lock().remove(place, &paths))
        };
        save(&core);
        Ok(count)
    })
    .await;
    recent::refresh(&app);
    count
}

/// Pins a folder chosen in the system's dialog.
#[tauri::command]
pub async fn files_pin_folder(app: AppHandle, core: State<'_, Arc<AppCore>>) -> Result<bool, String> {
    let Some(dir) = pick_folder(&app, surface::LABEL, "files.pickPin").await? else {
        return Ok(false);
    };
    let core = core.inner().clone();
    blocking(move || {
        let path = dir.to_str().ok_or("gone")?.to_string();
        let kept = Kept {
            id: filing::file_id(&dir),
            path,
            at: recent::now_ms(),
            dir: true,
        };
        KEPT.lock().add(Place::Pins, vec![kept]);
        save(&core);
        Ok(())
    })
    .await?;
    recent::refresh(&app);
    Ok(true)
}

async fn pick_folder(app: &AppHandle, window: &str, title: &str) -> Result<Option<PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let title = core.catalog.lock().t(title, &[]);
    let window = app.get_webview_window(window);
    let dialog = app.dialog().clone();
    let picked = blocking(move || {
        let mut d = dialog.file().set_title(&title);
        if let Some(w) = window.as_ref() {
            d = d.set_parent(w);
        }
        Ok(d.blocking_pick_folder())
    })
    .await?;
    Ok(picked.and_then(|p| p.into_path().ok()))
}

/// «Añadir carpeta…» in Settings › Archivos. False: closed without choosing.
#[tauri::command]
pub async fn files_folder_add(app: AppHandle, core: State<'_, Arc<AppCore>>) -> Result<bool, String> {
    let Some(dir) = pick_folder(&app, crate::settings::LABEL, "files.pickFolder").await? else {
        return Ok(false);
    };
    let path = dir.to_str().ok_or("other")?.to_string();
    if core.general.lock().files.folders.len() >= astra_core::config::FilesSettings::MAX_FOLDERS {
        return Err("full".into());
    }
    crate::settings::change_general(&app, &core, move |g| g.files.folders.push(path))?;
    // `change_general` runs no apply hook.
    apply(&app, core.inner());
    tracing::info!(target: "core", "a folder was added to the Files page");
    Ok(true)
}

/// Opens a file with an app chosen in Windows' own dialog.
#[tauri::command]
pub async fn files_open_with(path: String) -> Result<(), String> {
    let e = blocking(move || entry(&path)).await?;
    if e.dir || e.program {
        return Err("program".into());
    }
    // Waits for an answer: not for the page.
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(err) = astra_platform::desktop::open_with(Path::new(&e.path)) {
            tracing::info!(target: "core", %err, "open with did not open");
        }
    });
    Ok(())
}

/// Copies files, to paste them in a folder or in a message.
#[tauri::command]
pub async fn files_copy(app: AppHandle, paths: Vec<String>) -> Result<usize, String> {
    let paths = blocking(move || {
        if paths.len() > MAX_AT_ONCE {
            return Err("tooMany".into());
        }
        let there: Vec<PathBuf> = paths.iter().filter_map(|p| entry(p).ok()).map(|e| e.path.into()).collect();
        (!there.is_empty()).then_some(there).ok_or_else(|| "gone".to_string())
    })
    .await?;
    let count = paths.len();
    #[cfg(windows)]
    let ok = {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || {
            let window = handle
                .get_webview_window(surface::LABEL)
                .and_then(|w| crate::host::raw_of(&w));
            let _ = tx.send(window.is_some_and(|w| filing::copy_files(w, &paths)));
        })
        .map_err(|_| "clipboard".to_string())?;
        rx.await.unwrap_or(false)
    };
    #[cfg(not(windows))]
    let ok = {
        let _ = app;
        blocking(move || Ok(filing::copy_files(0, &paths))).await?
    };
    if ok {
        Ok(count)
    } else {
        Err("clipboard".into())
    }
}

/// Copies where files are, one path per line.
#[tauri::command]
pub async fn files_copy_path(app: AppHandle, paths: Vec<String>) -> Result<(), String> {
    if paths.is_empty() || paths.len() > MAX_AT_ONCE || !paths.iter().all(|p| known(p)) {
        return Err("gone".into());
    }
    let text = paths.join(if cfg!(windows) { "\r\n" } else { "\n" });
    if crate::input::write_text(&app, text).await? {
        Ok(())
    } else {
        Err("clipboard".into())
    }
}

/// A file has another path now: the lists follow it.
fn follow(core: &AppCore, from: &str, to: &Path) {
    let Some(to) = to.to_str() else { return };
    know([to]);
    recent::moved(core, from, to);
    if KEPT.lock().moved(from, to) {
        save(core);
    }
}

fn why(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::AlreadyExists {
        return "taken".into();
    }
    archive::Fail::from(e).code().into()
}

/// Gives a file another name (its extension stays).
#[tauri::command]
pub async fn files_rename(app: AppHandle, core: State<'_, Arc<AppCore>>, path: String, stem: String) -> Result<Done, String> {
    let core = core.inner().clone();
    let done = blocking(move || {
        let e = entry(&path)?;
        if e.dir {
            return Err("folder".into());
        }
        let name = library::renamed(&e.name, &stem).map_err(|e| e.code().to_string())?;
        let from = PathBuf::from(&e.path);
        let to = from.with_file_name(&name);
        if name != e.name {
            ours(&to);
            filing::move_new(&from, &to).map_err(why)?;
            follow(&core, &e.path, &to);
            ours(&from);
            *UNDO.lock() = Some(Undo::Moved(vec![(from, to.clone())]));
        }
        Ok(Done {
            count: 1,
            undo: name != e.name,
            name,
            path: to.display().to_string(),
            ..Done::default()
        })
    })
    .await?;
    recent::refresh(&app);
    Ok(done)
}

/// Runs `f` for each file and says what became of them all.
fn each(list: Vec<Entry>, mut f: impl FnMut(&Entry) -> Result<PathBuf, String>) -> Done {
    let mut done = Done::default();
    for e in list {
        match f(&e) {
            Ok(now) => {
                done.count += 1;
                if done.count == 1 {
                    done.name = e.name.clone();
                    done.path = now.display().to_string();
                }
            }
            Err(why) => {
                done.left += 1;
                done.failed.get_or_insert(why);
            }
        }
    }
    done
}

/// Moves files to a listed folder, or (without one) to the folder chosen in
/// the system's dialog. A name taken there gets a number: nothing is replaced.
#[tauri::command]
pub async fn files_move(
    app: AppHandle,
    core: State<'_, Arc<AppCore>>,
    paths: Vec<String>,
    to: Option<String>,
) -> Result<Done, String> {
    let core = core.inner().clone();
    let dir = match to {
        Some(d) if known(&d) || core.general.lock().files.folders.contains(&d) => PathBuf::from(d),
        Some(_) => return Err("gone".into()),
        None => match pick_folder(&app, surface::LABEL, "files.pickMove").await? {
            Some(d) => d,
            None => return Ok(Done::default()),
        },
    };
    let done = blocking(move || {
        if !dir.is_dir() {
            return Err("unreachable".into());
        }
        let mut undo = Vec::new();
        let mut done = each(files(&paths)?, |e| {
            // To another disk, or out of the cloud's folder, it would come down.
            if e.cloud {
                return Err("cloud".into());
            }
            let from = PathBuf::from(&e.path);
            // Already there.
            if from
                .parent()
                .is_some_and(|p| library::key(&p.to_string_lossy()) == library::key(&dir.to_string_lossy()))
            {
                return Err("same".into());
            }
            let to = archive::settle(&from, &dir, &e.name, &|a, b| {
                ours(b);
                filing::move_new(a, b)
            })
            .map_err(|f| f.code().to_string())?;
            follow(&core, &e.path, &to);
            undo.push((from, to.clone()));
            Ok(to)
        });
        done.undo = !undo.is_empty();
        if done.undo {
            *UNDO.lock() = Some(Undo::Moved(undo));
        }
        Ok(done)
    })
    .await?;
    recent::refresh(&app);
    Ok(done)
}

/// Sends files to the Recycle Bin.
#[tauri::command]
pub async fn files_trash(app: AppHandle, core: State<'_, Arc<AppCore>>, paths: Vec<String>) -> Result<Done, String> {
    let core = core.inner().clone();
    let done = blocking(move || {
        let list = files(&paths)?;
        let before = KEPT.lock().clone();
        let mut trashed = Vec::new();
        let mut done = each(list, |e| {
            // Its trash would be the cloud's, not one this can bring it back from.
            if e.cloud {
                return Err("cloud".into());
            }
            let t = filing::trash(Path::new(&e.path))?;
            trashed.push(t);
            Ok(PathBuf::from(&e.path))
        });
        if !trashed.is_empty() {
            let gone: Vec<String> = trashed.iter().map(|t| t.from.display().to_string()).collect();
            {
                let mut lib = KEPT.lock();
                lib.remove(Place::Tray, &gone);
                lib.remove(Place::Pins, &gone);
            }
            save(&core);
            recent::removed(&core, &gone);
            done.undo = trashed.iter().all(|t| t.bin.is_some());
            *UNDO.lock() = done.undo.then_some(Undo::Trash { files: trashed, before });
        }
        tracing::info!(target: "core", count = done.count, left = done.left, "files sent to the Recycle Bin");
        Ok(done)
    })
    .await?;
    recent::refresh(&app);
    Ok(done)
}

/// Undoes the last move, new name or trip to the Recycle Bin (once).
#[tauri::command]
pub async fn files_undo(app: AppHandle, core: State<'_, Arc<AppCore>>) -> Result<Done, String> {
    let core = core.inner().clone();
    let done = blocking(move || {
        let last = UNDO.lock().take().ok_or("gone")?;
        let mut done = Done::default();
        let mut tell = |r: Result<PathBuf, archive::Fail>| match r {
            Ok(p) => {
                know(p.to_str());
                done.count += 1;
                done.name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                done.path = p.display().to_string();
            }
            Err(e) => {
                done.left += 1;
                done.failed.get_or_insert(e.code().to_string());
            }
        };
        // Back to its name, or to the first free one if something took it.
        let back = |from: &Path, was: &Path, put: &dyn Fn(&Path) -> std::io::Result<()>| {
            let (Some(dir), Some(name)) = (was.parent(), was.file_name()) else {
                return Err(archive::Fail::Other);
            };
            archive::settle(from, dir, &name.to_string_lossy(), &|_, to| {
                ours(to);
                put(to)
            })
        };
        match last {
            Undo::Moved(list) => {
                for (was, now) in list.iter().rev() {
                    let r = back(now, was, &|to| filing::move_new(now, to));
                    if let (Ok(p), Some(now)) = (&r, now.to_str()) {
                        follow(&core, now, p);
                    }
                    tell(r);
                }
            }
            Undo::Trash { files, before } => {
                for t in &files {
                    let r = back(&t.from, &t.from, &|to| filing::restore(t, to));
                    if let (Ok(p), Some(was)) = (&r, t.from.to_str()) {
                        let mut lib = KEPT.lock();
                        for place in [Place::Tray, Place::Pins] {
                            let k = library::key(was);
                            let kept = before.list(place).iter().find(|x| library::key(&x.path) == k).cloned();
                            if let Some(kept) = kept {
                                lib.add(
                                    place,
                                    vec![Kept {
                                        path: p.display().to_string(),
                                        ..kept
                                    }],
                                );
                            }
                        }
                    }
                    tell(r);
                }
                save(&core);
            }
        }
        Ok(done)
    })
    .await?;
    recent::refresh(&app);
    Ok(done)
}

/// Runs a compression or an extraction, one at a time.
async fn job(work: impl FnOnce(&AtomicBool) -> Result<PathBuf, archive::Fail> + Send + 'static) -> Result<Done, String> {
    let cancelled = Arc::new(AtomicBool::new(false));
    {
        let mut j = JOB.lock();
        if j.is_some() {
            return Err("busy".into());
        }
        *j = Some(cancelled.clone());
    }
    let r = blocking(move || work(&cancelled).map_err(|f| f.code().to_string())).await;
    JOB.lock().take();
    let path = r?;
    know(path.to_str());
    Ok(Done {
        count: 1,
        name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        path: path.display().to_string(),
        ..Done::default()
    })
}

fn place_ours(from: &Path, to: &Path) -> std::io::Result<()> {
    ours(to);
    filing::move_new(from, to)
}

/// Compresses files and folders into a new zip beside the first one.
#[tauri::command]
pub async fn files_zip(app: AppHandle, core: State<'_, Arc<AppCore>>, paths: Vec<String>) -> Result<Done, String> {
    if paths.is_empty() || paths.len() > MAX_AT_ONCE {
        return Err("tooMany".into());
    }
    if !paths.iter().all(|p| known(p)) {
        return Err("gone".into());
    }
    let many = core.catalog.lock().t("files.zipName", &[]);
    let done = job(move |cancelled| {
        let sources: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let dir = sources[0].parent().ok_or(archive::Fail::Other)?.to_path_buf();
        archive::compress(&sources, &dir, &library::zip_name(&sources, &many), &place_ours, cancelled)
    })
    .await;
    recent::refresh(&app);
    done
}

/// Extracts a zip into a new folder beside it.
#[tauri::command]
pub async fn files_unzip(app: AppHandle, path: String) -> Result<Done, String> {
    if !known(&path) || !path.to_ascii_lowercase().ends_with(".zip") {
        return Err("broken".into());
    }
    let done = job(move |cancelled| {
        let zip = PathBuf::from(path);
        let free = zip.parent().and_then(astra_platform::folders::free_bytes);
        let name = zip.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        archive::extract(&zip, &name, free, &place_ours, cancelled)
    })
    .await;
    recent::refresh(&app);
    done
}

/// Stops the compression or extraction going on (nothing half done is left).
#[tauri::command]
pub fn files_cancel() {
    if let Some(j) = JOB.lock().as_ref() {
        j.store(true, Ordering::Relaxed);
    }
}

/// «Preguntar a la IA»: from now on the chat may read this file. Until then
/// the AI does not know what the page lists.
#[tauri::command]
pub async fn files_give(path: String) -> Result<(), String> {
    let e = blocking(move || entry(&path)).await?;
    if e.dir {
        return Err("folder".into());
    }
    crate::actions::know(&[PathBuf::from(e.path)]);
    Ok(())
}

/// Drags files out of the drop to another app (the mouse button is down).
/// `tray`: they come from the tray, and leave it if the user chose so.
#[tauri::command]
pub fn files_drag(app: AppHandle, core: State<'_, Arc<AppCore>>, paths: Vec<String>, tray: bool) -> Result<(), String> {
    if paths.is_empty() || paths.len() > MAX_AT_ONCE || !paths.iter().all(|p| known(p) || recent::on_list(p)) {
        return Err("gone".into());
    }
    let empties = tray && core.general.lock().files.tray_empties;
    let core = core.inner().clone();
    let handle = app.clone();
    let list = paths.iter().map(PathBuf::from).collect();
    recent::drag_paths(&app, list, move |dropped| {
        if dropped && empties && KEPT.lock().remove(Place::Tray, &paths) {
            tauri::async_runtime::spawn_blocking(move || {
                save(&core);
                recent::refresh(&handle);
            });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_the_page_made_up_is_refused() {
        let d = std::env::temp_dir().join(format!("astra-library-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.txt");
        std::fs::write(&f, b"x").unwrap();
        let p = f.to_str().unwrap().to_string();
        assert_eq!(entry(&p).unwrap_err(), "gone");
        allow_dropped(&[f.clone(), d.clone()]);
        assert_eq!(entry(&p).unwrap().name, "a.txt");
        // Another spelling of a known one was never listed.
        let odd = d.join(".").join("a.txt");
        assert!(entry(odd.to_str().unwrap()).is_err() || odd == f);
        // Folders are known, but no file action takes them.
        assert!(files(&[d.to_str().unwrap().to_string()]).unwrap().is_empty());
        assert_eq!(files(&vec![p.clone(); MAX_AT_ONCE + 1]).unwrap_err(), "tooMany");
        std::fs::remove_file(&f).unwrap();
        assert_eq!(entry(&p).unwrap_err(), "gone");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_folder_that_hangs_is_left_behind_and_not_asked_twice() {
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let slow = within("test-slow", move || wait.recv().is_ok());
        let quick = within("test-quick", || 7);
        assert_eq!(quick(Instant::now() + Duration::from_secs(5)), Some(7));
        assert_eq!(slow(Instant::now() + Duration::from_millis(30)), None);
        assert_eq!(within("test-slow", || true)(Instant::now() + Duration::from_secs(5)), None);
        go.send(()).unwrap();
        for _ in 0..100 {
            if within("test-slow", || true)(Instant::now() + Duration::from_secs(5)) == Some(true) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("it never came back");
    }

    /// The tray's promise: a file renamed or moved outside ASTRA is still
    /// there; one that was deleted shows as gone, not as something else.
    #[cfg(windows)]
    #[test]
    fn the_tray_follows_a_file_that_moved() {
        let d = std::env::temp_dir().join(format!("astra-tray-{}", std::process::id()));
        std::fs::create_dir_all(d.join("otra")).unwrap();
        let (a, b) = (d.join("a.txt"), d.join("b.txt"));
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"y").unwrap();
        let kept = |p: &Path| Kept {
            path: p.to_str().unwrap().into(),
            at: 5,
            dir: false,
            id: filing::file_id(p),
        };
        let list = vec![kept(&a), kept(&b)];
        std::fs::rename(&a, d.join("otra").join("nuevo.txt")).unwrap();
        std::fs::remove_file(&b).unwrap();
        let seen = look_up(list);
        assert_eq!(seen[0].1.as_ref().unwrap().name, "nuevo.txt");
        assert!(seen[0].2.as_ref().unwrap().ends_with("otra\\nuevo.txt"));
        assert!(seen[1].1.is_none() && seen[1].2.is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn what_astra_moves_is_not_news() {
        let p = Path::new("/tmp/astra-ours.pdf");
        assert!(!is_ours(p));
        ours(p);
        assert!(is_ours(p));
    }

    #[test]
    fn one_that_fails_does_not_stop_the_rest() {
        let e = |n: &str| {
            Entry::gone(&Kept {
                path: format!("/x/{n}"),
                at: 0,
                dir: false,
                id: None,
            })
            .unwrap()
        };
        let d = each(vec![e("a"), e("b"), e("c")], |e| {
            if e.name == "b" {
                Err("locked".into())
            } else {
                Ok(PathBuf::from(&e.path))
            }
        });
        assert_eq!(
            (d.count, d.left, d.failed.as_deref(), d.name.as_str()),
            (2, 1, Some("locked"), "a")
        );
    }
}
