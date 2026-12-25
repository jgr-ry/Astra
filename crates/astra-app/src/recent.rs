//! What arrives for the Files page (ADR 0015, 0026): new screenshots and
//! finished downloads, files from the phone and the iPhone's photos (iCloud
//! for Windows), as they land. What is in the folders, the tray and what can
//! be done with a file is `library.rs`.
//!
//! Watches only the top of the screenshots and Downloads folders (and, with
//! «Fotos del iPhone» on, iCloud Photos' folder), with the system's own
//! change notifications (no polling), and only while its feature is on. Nothing found here is opened by itself; programs are never opened
//! from here (only shown in their folder). The list is kept in
//! `state/recent.json` (paths only).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::recent::{self, Recent, RecentFile, Source};
use base64::Engine;
use notify::{EventKind, RecursiveMode, Watcher};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{surface, AppCore};

const FILE: &str = "recent.json";
/// A file is taken once its size has not changed for this long (a download
/// manager may still be writing after renaming).
const SETTLE: Duration = Duration::from_millis(1500);
/// How many times a new file is looked at before it is given up (a minute).
const SETTLE_TRIES: usize = 40;
/// New files waited on at once: "Extract here" of thousands of files into
/// Downloads takes the first ones, not a task each.
const MAX_SETTLING: usize = 24;
/// The drop opens for an arrival at most this often.
const ALERT_EVERY: Duration = Duration::from_secs(3);

static LIST: Mutex<Recent> = Mutex::new(Recent { items: Vec::new() });
/// The folder watchers (dropping one stops it), and the folder each watches.
static WATCHERS: Mutex<Vec<(Source, PathBuf, notify::RecommendedWatcher)>> = Mutex::new(Vec::new());
/// A file is being dragged out of the drop right now.
static DRAGGING_OUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn dragging_out() -> bool {
    DRAGGING_OUT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Browser downloads going on (partial files in Downloads), and whether the
/// task that follows them runs.
static GROWING: Mutex<Vec<recent::Growing>> = Mutex::new(Vec::new());
static FOLLOWING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Downloads followed at once (a site that starts dozens shows the first ones).
const MAX_GROWING: usize = 8;
/// How often the followed downloads are looked at (and the drop told, when
/// something changed): at most twice a second.
const FOLLOW_EVERY: Duration = Duration::from_millis(500);

/// What the drop shows of the downloads now (for the island on the phone).
static SHOWN: Mutex<Option<recent::Downloading>> = Mutex::new(None);

/// The downloads going on, as the drop shows them (none at rest).
pub fn downloading_now() -> Option<recent::Downloading> {
    SHOWN.lock().clone()
}

/// Files waiting to settle.
static SETTLING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// When the drop last opened for an arrival.
static LAST_ALERT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
/// One save at a time, so an older list is never written after a newer one.
static SAVING: Mutex<()> = Mutex::new(());

/// The file as it is now (size and time), so a thumbnail of an older file
/// with the same name is not shown for a new one.
type ThumbKey = (String, u64, Option<SystemTime>);

/// File → thumbnail (`data:` URL), for the page. Only thumbnails that worked
/// are kept: one that failed (the file still locked) is tried again.
static THUMBS: Mutex<Vec<(ThumbKey, String)>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesPayload {
    pub items: Vec<RecentFile>,
    /// Path → thumbnail, for the pictures listed.
    pub thumbs: std::collections::BTreeMap<String, String>,
    /// What just arrived (the drop opens on it).
    pub arrived: Option<RecentFile>,
    /// Text can be read from pictures here.
    pub ocr: bool,
    /// Files can be dragged out to other apps here.
    pub drag: bool,
    /// What is in the folders, the tray and the pins.
    #[serde(flatten)]
    pub shown: crate::library::Shown,
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub(crate) fn thumb(path: &str) -> Option<String> {
    picture_of(path, |p| astra_platform::desktop::thumbnail(p, 160))
}

/// A file's thumbnail, or its icon when it has none (`icon`: always its icon).
pub(crate) fn picture(path: &str, icon: bool) -> Option<String> {
    picture_of(path, |p| {
        (!icon)
            .then(|| astra_platform::desktop::thumbnail(p, 160))
            .flatten()
            .or_else(|| astra_platform::desktop::file_icon(p, 64))
    })
}

fn picture_of(path: &str, draw: impl FnOnce(&Path) -> Option<Vec<u8>>) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let key: ThumbKey = (path.to_string(), meta.len(), meta.modified().ok());
    if let Some((_, t)) = THUMBS.lock().iter().find(|(k, _)| *k == key) {
        return Some(t.clone());
    }
    let png = draw(Path::new(path))?;
    let url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    );
    let mut thumbs = THUMBS.lock();
    thumbs.retain(|(k, _)| k.0 != key.0);
    if thumbs.len() > 240 {
        thumbs.remove(0);
    }
    thumbs.push((key, url.clone()));
    Some(url)
}

fn payload(core: &AppCore, arrived: Option<RecentFile>) -> FilesPayload {
    let items = LIST.lock().items.clone();
    let mut thumbs = std::collections::BTreeMap::new();
    // The newest at once (what arrives opens the drop on it); the page asks for
    // the rest as they come into view.
    for f in items.iter().filter(|f| f.image).take(3) {
        if let Some(t) = thumb(&f.path) {
            thumbs.insert(f.path.clone(), t);
        }
    }
    FilesPayload {
        shown: crate::library::shown(core, &items),
        items,
        thumbs,
        arrived,
        ocr: astra_platform::ocr::available(),
        drag: astra_platform::desktop::drag_available(),
    }
}

/// Every file on the Files page may be attached to the chat again (after a
/// new conversation forgot what the last one had found).
pub fn know_listed() {
    let paths: Vec<PathBuf> = LIST.lock().items.iter().map(|f| PathBuf::from(&f.path)).collect();
    crate::actions::know(&paths);
}

fn save(core: &AppCore) {
    let _one_at_a_time = SAVING.lock();
    let list = LIST.lock().clone();
    if let Ok(bytes) = serde_json::to_vec(&list) {
        let _ = astra_core::backup::write_atomic(&core.paths.state.join(FILE), &bytes);
    }
}

/// The page's lists changed (the tray, a file moved): sent again.
pub fn refresh(app: &AppHandle) {
    emit(app, None, false);
}

/// Sends the list to the drop; with `alert`, then opens it (only once the
/// page knows what arrived, so it opens on that and not on another page).
fn emit(app: &AppHandle, arrived: Option<RecentFile>, alert: bool) {
    emit_with(app, arrived, alert, None);
}

/// `emit`, then a quick alert (M-6: a screenshot's thumbnail flying to
/// Files) once the drop has the list and its thumbnails.
fn emit_with(app: &AppHandle, arrived: Option<RecentFile>, alert: bool, hud: Option<crate::quick::Hud>) {
    let app2 = app.clone();
    // Thumbnails come from the shell: off the event's thread.
    tauri::async_runtime::spawn_blocking(move || {
        let core = app2.state::<Arc<AppCore>>().inner().clone();
        let p = payload(&core, arrived);
        let _ = app2.emit_to(surface::LABEL, "astra://files", p);
        if let Some(h) = hud {
            let _ = app2.emit_to(surface::LABEL, "astra://hud", h);
        }
        if alert {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
    });
}

fn entry(path: &Path, source: Source) -> Option<RecentFile> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let name = path.file_name()?.to_string_lossy().to_string();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    Some(RecentFile {
        path: path.display().to_string(),
        name: name.clone(),
        size: meta.len(),
        source,
        at: now_ms(),
        // An iPhone's HEIC is a picture too: its thumbnail comes from Windows
        // when it can decode it (Microsoft's HEIF extension), else a generic one.
        image: recent::is_image(&name) || (source == Source::Iphone && recent::is_heic(&name)),
        program: astra_core::actions::runs_something(&ext),
    })
}

fn wanted(source: Source, name: &str) -> bool {
    match source {
        Source::Screenshot => recent::screenshot(name),
        Source::Iphone => recent::iphone_photo(name),
        Source::Download | Source::Phone | Source::Recording => recent::finished_download(name),
    }
}

/// Whether a source is on now (its feature; the iPhone's photos are a
/// switch of their own in Settings › iPhone).
fn source_on(core: &AppCore, source: Source) -> bool {
    if source == Source::Iphone {
        return core.general.lock().iphone_photos;
    }
    let feat = core.features.lock();
    match source {
        Source::Screenshot => feat.screenshots,
        Source::Download => feat.downloads,
        Source::Phone => feat.phone,
        Source::Recording => feat.record,
        Source::Iphone => false,
    }
}

/// A file appeared (or was renamed to its final name): taken once it settles.
fn seen(app: &AppHandle, core: &Arc<AppCore>, path: PathBuf, source: Source) {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
        return;
    };
    if !wanted(source, &name) {
        tracing::debug!(target: "core", ?source, "not a file to show");
        return;
    }
    // Renamed, moved, compressed or brought back from the Files page.
    if crate::library::is_ours(&path) {
        return;
    }

    if let Ok(meta) = std::fs::metadata(&path) {
        if not_new(&meta, source) {
            tracing::debug!(target: "core", ?source, "an old or cloud-only file appeared: not shown");
            return;
        }
    }
    {
        let mut settling = SETTLING.lock();
        if settling.contains(&path) || settling.len() >= MAX_SETTLING {
            return;
        }
        settling.push(path.clone());
    }
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        let taken = settle(&core, &path, source).await;
        SETTLING.lock().retain(|p| p != &path);
        if let Some(f) = taken {
            // A screenshot shown with its actions (shots.rs): the list only.
            if crate::shots::on_file(&app, &core, &f) {
                emit(&app, None, false);
                return;
            }
            // The iPhone's photos: into Files quietly, unless «Nueva foto
            // del iPhone» is on (then the drop opens on it, as a download).
            if f.source == Source::Iphone && !core.general.lock().iphone_photos_alert {
                emit(&app, None, false);
                return;
            }
            // «Abrir la isla con cada descarga» off: into the list quietly.
            if f.source == Source::Download && !core.general.lock().files.open_on_download {
                emit(&app, None, false);
                return;
            }
            // A screenshot with its quick alert on (notch or island): its
            // thumbnail flies to Files instead of the panel opening on it.
            let hud = matches!(f.source, Source::Screenshot)
                .then(|| crate::quick::Hud::Screenshot { path: f.path.clone() })
                .filter(|h| crate::quick::would_show(&core, h));
            let alert = hud.is_none() && !core.general.lock().do_not_disturb && {
                let mut last = LAST_ALERT.lock();
                let due = last.is_none_or(|t| t.elapsed() >= ALERT_EVERY);
                if due {
                    *last = Some(std::time::Instant::now());
                }
                due
            };
            emit_with(&app, Some(f), alert, hud);
        }
    });
}

/// A partial file in Downloads was created, renamed to or written: followed
/// (the drop shows it in progress) until it goes or stalls.
fn growing(app: &AppHandle, core: &Arc<AppCore>, path: &Path) {
    let Some(name) = path.file_name().and_then(|n| recent::partial_download(&n.to_string_lossy())) else {
        return;
    };
    let key = path.display().to_string();
    {
        let mut list = GROWING.lock();
        // Paused long ago: forgotten (a new write brings it back).
        let now = now_ms();
        list.retain(|g| now.saturating_sub(g.grew_at) < 10 * recent::STALLED_MS);
        if let Some(g) = list.iter_mut().find(|g| g.path == key) {
            // Written again after it stalled: it counts as growing from now.
            if g.stalled(now) {
                g.grew_at = now;
            }
        } else {
            if list.len() >= MAX_GROWING {
                return;
            }
            let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            list.push(recent::Growing::new(key, name, bytes, now));
        }
    }
    if !FOLLOWING.swap(true, std::sync::atomic::Ordering::AcqRel) {
        let (app, core) = (app.clone(), core.clone());
        tauri::async_runtime::spawn(async move { follow(app, core).await });
    }
}

/// The name a finished download took: the partial file's name without its
/// partial extension, there now and not empty (Firefox leaves an empty
/// placeholder of that name while it downloads).
fn finished_as(g: &recent::Growing) -> bool {
    if g.name.is_empty() {
        return false;
    }
    Path::new(&g.path)
        .parent()
        .map(|dir| dir.join(&g.name))
        .and_then(|p| std::fs::metadata(p).ok())
        .is_some_and(|m| m.is_file() && m.len() > 0)
}

/// Follows the downloads going on, twice a second at most, telling the drop
/// when what it shows changed; ends when none is left (nothing at rest).
async fn follow(app: AppHandle, core: Arc<AppCore>) {
    let mut shown: Option<recent::Downloading> = None;
    loop {
        tokio::time::sleep(FOLLOW_EVERY).await;
        let on = core.features.lock().downloads;
        let now = now_ms();
        let mut finished: Option<recent::Downloading> = None;
        let next = if on {
            let mut list = GROWING.lock();
            let mut i = 0;
            while i < list.len() {
                match std::fs::metadata(&list[i].path) {
                    Ok(m) => {
                        list[i].sample(m.len(), now);
                        i += 1;
                    }
                    Err(_) => {
                        // Gone: renamed to its name (done) or cancelled.
                        let g = list.remove(i);
                        if !g.stalled(now) && finished_as(&g) {
                            finished = Some(recent::Downloading {
                                name: g.name.clone(),
                                bytes: g.bytes,
                                speed: 0,
                                count: 1,
                                done: true,
                            });
                        }
                    }
                }
            }
            recent::downloading(&list, now)
        } else {
            GROWING.lock().clear();
            None
        };
        if let Some(f) = &finished {
            let name = if f.name.is_empty() { "—" } else { f.name.as_str() };
            crate::push::alert_t(&core, astra_core::webpush::Kind::Download, &[("name", name)]);
        }
        // One that just finished shows its check while no other goes on.
        let next = next.or(finished);
        if next != shown {
            let _ = app.emit_to(surface::LABEL, "astra://downloading", &next);
            SHOWN.lock().clone_from(&next);
            shown = next;
        }
        let idle = GROWING.lock().iter().all(|g| g.stalled(now));
        if !on || (idle && shown.as_ref().is_none_or(|d| d.done)) {
            FOLLOWING.store(false, std::sync::atomic::Ordering::Release);
            SHOWN.lock().take();
            // A download that started between the check and now restarts it.
            if on
                && GROWING.lock().iter().any(|g| !g.stalled(now_ms()))
                && !FOLLOWING.swap(true, std::sync::atomic::Ordering::AcqRel)
            {
                continue;
            }
            return;
        }
    }
}

/// Older than this on both counts (made and changed), a file that appears is
/// not new: a cloud sync (OneDrive bringing old screenshots back), a restore.
const OLD: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// A file that appeared in the folder but is not a new screenshot or
/// download: a cloud placeholder (OneDrive "online-only": reading it would
/// download it) or an old file brought back by a sync. In iCloud Photos'
/// folder a placeholder is how a new photo arrives (iCloud for Windows shows
/// thumbnails until a photo is opened): only its age counts there. ASTRA
/// does not open it by itself (its thumbnail is the shell's; the photo is
/// downloaded when the user opens or drags it).
fn not_new(meta: &std::fs::Metadata, source: Source) -> bool {
    #[cfg(not(windows))]
    let _ = source;
    #[cfg(windows)]
    if source != Source::Iphone {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_OFFLINE, _RECALL_ON_OPEN, _RECALL_ON_DATA_ACCESS.
        const CLOUD: u32 = 0x1000 | 0x40000 | 0x400000;
        if meta.file_attributes() & CLOUD != 0 {
            return true;
        }
    }
    let old = |t: std::io::Result<std::time::SystemTime>| t.ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e > OLD);
    // Without a creation time (some Linux file systems) only a sync of an old
    // file could fool this; it is shown.
    old(meta.created()) && old(meta.modified())
}

/// Waits for a new file to settle and lists it (None: it went, kept changing,
/// or the feature went off).
async fn settle(core: &Arc<AppCore>, path: &Path, source: Source) -> Option<RecentFile> {
    // A new file is often created empty and written after (a screenshot,
    // a copy): taken once its size holds still, given up when it goes.
    let mut before = std::fs::metadata(path).map(|m| m.len()).ok();
    let mut settled = false;
    for _ in 0..SETTLE_TRIES {
        tokio::time::sleep(SETTLE).await;
        let after = std::fs::metadata(path).map(|m| m.len()).ok();
        if after.is_none() {
            tracing::debug!(target: "core", ?source, "a new file went away");
            return None;
        }
        if after == before && after != Some(0) {
            settled = true;
            break;
        }
        before = after;
    }
    if !settled {
        tracing::debug!(target: "core", ?source, "a new file kept changing");
        return None;
    }
    let f = entry(path, source)?;
    // «Mandar al PC» into Downloads itself: the iPhone's, not a download.
    if LIST.lock().get(&f.path).is_some_and(|x| x.source == Source::Iphone) {
        return None;
    }
    // Still on: the feature may have gone off meanwhile.
    if !source_on(core, source) || !LIST.lock().push(f.clone()) {
        return None;
    }
    crate::actions::know(&[PathBuf::from(&f.path)]);
    tracing::info!(target: "core", ?source, "a new file in the drop");
    save(core);
    Some(f)
}

fn watch(app: &AppHandle, core: &Arc<AppCore>, source: Source, dir: PathBuf) {
    let (a, c, top) = (app.clone(), core.clone(), dir.clone());
    let handler = move |res: notify::Result<notify::Event>| {
        let ev = match res {
            Ok(ev) => ev,
            Err(err) => {
                tracing::warn!(target: "core", ?source, %err, "folder watch error");
                return;
            }
        };
        tracing::debug!(target: "core", ?source, kind = ?ev.kind, paths = ?ev.paths, "folder event");
        // A browser writing a download: followed while it grows (M-5).
        if source == Source::Download && !matches!(ev.kind, EventKind::Remove(_) | EventKind::Access(_)) {
            for p in ev.paths.iter().filter(|p| p.parent() == Some(top.as_path())) {
                // Guarded like `seen` below: a panic must not silence the watcher.
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| growing(&a, &c, p))).is_err() {
                    tracing::warn!(target: "core", "a download in progress could not be followed");
                }
            }
        }
        if crate::library::listing_changed(&ev.kind) {
            crate::library::changed(&a);
        }
        // Created, or renamed to its name (browsers rename .crdownload when done).
        let fresh = matches!(
            ev.kind,
            EventKind::Create(_) | EventKind::Modify(notify::event::ModifyKind::Name(_))
        );
        if !fresh {
            return;
        }
        for p in ev.paths {
            // Right in the folder (not deeper: the watch is not recursive anyway).
            if p.parent() != Some(top.as_path()) {
                tracing::debug!(target: "core", path = %p.display(), "not right in the watched folder");
                continue;
            }
            // A panic here would silence the watcher for good (its lock is poisoned).
            let (a, c) = (a.clone(), c.clone());
            let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || seen(&a, &c, p, source)));
            if handled.is_err() {
                tracing::warn!(target: "core", ?source, "a new file could not be handled");
            }
        }
    };
    match notify::recommended_watcher(handler) {
        Ok(mut w) => match w.watch(&dir, RecursiveMode::NonRecursive) {
            Ok(()) => {
                tracing::info!(target: "core", ?source, "watching for new files");
                WATCHERS.lock().push((source, dir, w));
            }
            Err(err) => tracing::warn!(target: "core", ?source, %err, "cannot watch the folder"),
        },
        Err(err) => tracing::warn!(target: "core", %err, "no folder watcher"),
    }
}

/// Where iCloud for Windows keeps the iPhone's photos: the folder the user
/// chose, else the first of the usual ones that is there (or, when none is
/// yet, the most likely one, looked for again later).
pub fn iphone_folder(core: &AppCore) -> Option<PathBuf> {
    let chosen = core.general.lock().iphone_photos_folder.clone();
    if !chosen.is_empty() {
        return Some(PathBuf::from(chosen));
    }
    let found = iphone_candidates();
    found.iter().find(|p| p.is_dir()).or(found.first()).cloned()
}

/// The usual iCloud Photos folders, most likely first (`icloud::photo_folders`).
pub fn iphone_candidates() -> Vec<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    astra_core::icloud::photo_folders(astra_platform::folders::pictures().as_deref(), home.as_deref())
}

/// The folder for a source, if it exists (the screenshots folder appears with
/// the first screenshot: looked for again a minute later).
fn folder(core: &AppCore, source: Source) -> Option<PathBuf> {
    match source {
        Source::Screenshot => astra_platform::folders::screenshots(),
        Source::Download => astra_platform::folders::downloads(),
        Source::Iphone => iphone_folder(core),
        Source::Phone | Source::Recording => None,
    }
}

fn start(app: &AppHandle, core: &Arc<AppCore>, source: Source) {
    if WATCHERS.lock().iter().any(|(s, _, _)| *s == source) {
        return;
    }
    let Some(dir) = folder(core, source) else { return };
    if dir.is_dir() {
        watch(app, core, source, dir);
        return;
    }
    // Not there yet: try again later, while the feature stays on (iCloud
    // for Windows may be installed, or its Photos turned on, meanwhile).
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            if !source_on(&core, source) || WATCHERS.lock().iter().any(|(s, _, _)| *s == source) {
                return;
            }
            // Looked for again: the user may have chosen another one.
            let Some(dir) = folder(&core, source) else { return };
            if dir.is_dir() {
                watch(&app, &core, source, dir);
                return;
            }
        }
    });
}

fn stop(source: Source) {
    WATCHERS.lock().retain(|(s, _, _)| *s != source);
    if source == Source::Download {
        GROWING.lock().clear();
    }
}

/// The folder the iPhone's photos are watched in now, if they are.
pub fn iphone_watching() -> Option<PathBuf> {
    WATCHERS
        .lock()
        .iter()
        .find(|(s, _, _)| *s == Source::Iphone)
        .map(|(_, d, _)| d.clone())
}

/// «Fotos del iPhone» switched, or its folder changed (Settings › iPhone).
pub fn apply_iphone(app: &AppHandle, core: &Arc<AppCore>) {
    if !source_on(core, Source::Iphone) {
        stop(Source::Iphone);
        return;
    }
    // Another folder now: the old watch goes.
    if iphone_watching().is_some_and(|d| Some(d) != folder(core, Source::Iphone)) {
        stop(Source::Iphone);
    }
    start(app, core, Source::Iphone);
}

/// At start, and when Features change.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let (shots, downloads) = {
        let f = core.features.lock();
        (f.screenshots, f.downloads)
    };
    for (source, on) in [(Source::Screenshot, shots), (Source::Download, downloads)] {
        if on {
            start(app, core, source);
        } else {
            stop(source);
        }
    }
    apply_iphone(app, core);
}

pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    let saved: Option<Recent> = std::fs::read(core.paths.state.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(mut list) = saved {
        list.prune(|p| Path::new(p).is_file());
        for f in &list.items {
            crate::actions::know(&[PathBuf::from(&f.path)]);
        }
        *LIST.lock() = list;
    }
    apply(app, core);
}

/// A file that came from the phone (saved by `phone`): on the list, no alert
/// (the drop already shows the transfer).
pub fn add_received(app: &AppHandle, core: &Arc<AppCore>, path: &Path) {
    let Some(f) = entry(path, Source::Phone) else { return };
    if LIST.lock().push(f) {
        crate::actions::know(&[path.to_path_buf()]);
        save(core);
        emit(app, None, false);
    }
}

/// Files from the iPhone's share sheet (saved by `upload`): on the list
/// tagged «Del iPhone», no alert (the island shows their own card).
pub fn add_from_iphone(app: &AppHandle, core: &Arc<AppCore>, paths: &[PathBuf]) {
    let mut added = false;
    for path in paths {
        let Some(f) = entry(path, Source::Iphone) else { continue };
        if LIST.lock().push(f) {
            crate::actions::know(std::slice::from_ref(path));
            added = true;
        }
    }
    if added {
        save(core);
        emit(app, None, false);
    }
}

/// A screen recording just saved: on the list, no alert (its thumbnail
/// shows with its actions, shots.rs).
pub fn add_recording(app: &AppHandle, core: &Arc<AppCore>, path: &Path) {
    let Some(f) = entry(path, Source::Recording) else { return };
    if LIST.lock().push(f) {
        crate::actions::know(&[path.to_path_buf()]);
        save(core);
        emit(app, None, false);
    }
}

/// A file on the page (for sending it to the phone). Blocks for one that did
/// not just arrive.
pub fn listed_file(path: &str) -> Option<RecentFile> {
    listed(path).ok()
}

/// A file that arrived.
pub fn on_list(path: &str) -> bool {
    LIST.lock().get(path).is_some()
}

/// ASTRA gave a file another name or folder: the list follows it.
pub fn moved(core: &AppCore, from: &str, to: &str) {
    let changed = {
        let mut list = LIST.lock();
        let found = list.items.iter_mut().find(|f| f.path == from);
        found.map(|f| {
            f.path = to.to_string();
            if let Some(n) = Path::new(to).file_name() {
                f.name = n.to_string_lossy().into_owned();
            }
        })
    };
    if changed.is_some() {
        save(core);
    }
}

/// Files that went to the Recycle Bin.
pub fn removed(core: &AppCore, paths: &[String]) {
    let changed = {
        let mut list = LIST.lock();
        paths.iter().filter(|p| list.remove(p)).count() > 0
    };
    if changed {
        save(core);
    }
}

/// The list's files that are still there, newest first (for the palette).
/// The disk is asked with the list unlocked. Blocks: call off the main thread.
pub fn present() -> Vec<RecentFile> {
    let items = LIST.lock().items.clone();
    items.into_iter().filter(|f| Path::new(&f.path).is_file()).collect()
}

/// Only what the page lists can be acted on (never a path the page made up).
fn listed(path: &str) -> Result<RecentFile, String> {
    if let Some(f) = LIST.lock().get(path) {
        return Ok(f.clone());
    }
    crate::library::file(path).ok_or_else(|| "gone".to_string())
}

#[tauri::command]
pub async fn files_list(core: State<'_, Arc<AppCore>>) -> Result<FilesPayload, ()> {
    let core = core.inner().clone();
    let list = tauri::async_runtime::spawn_blocking(move || {
        LIST.lock().prune(|p| Path::new(p).is_file());
        payload(&core, None)
    })
    .await
    .unwrap_or_else(|_| FilesPayload {
        items: Vec::new(),
        thumbs: Default::default(),
        arrived: None,
        ocr: false,
        drag: false,
        shown: Default::default(),
    });
    Ok(list)
}

/// Opens it with its app (a program is only shown in its folder; a folder
/// opens in the file manager).
#[tauri::command]
pub async fn files_open(path: String, reveal: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = PathBuf::from(&path);
        if crate::library::is_known_folder(&path) {
            return if reveal {
                astra_platform::desktop::reveal(&p)
            } else {
                astra_platform::desktop::open_path(&p)
            };
        }
        let f = listed(&path)?;
        if reveal || f.program {
            astra_platform::desktop::reveal(&p)
        } else {
            astra_platform::desktop::open_path(&p)
        }
    })
    .await
    .map_err(|_| "system".to_string())?
}

/// Reads the text in a picture and puts it on the clipboard; returns it.
#[tauri::command]
pub async fn files_text(app: AppHandle, path: String) -> Result<String, String> {
    let text = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let f = listed(&path)?;
        if !f.image {
            return Err("notImage".into());
        }
        // Reading it would download it.
        if std::fs::metadata(&f.path).is_ok_and(|m| astra_core::files::online_only(&m)) {
            return Err("cloud".into());
        }
        let bytes = std::fs::read(&f.path).map_err(|_| "gone".to_string())?;
        if let Ok((w, h, rgba)) = astra_core::screenshot::decode_png_rgba(&bytes) {
            return Ok(astra_platform::ocr::recognize(&rgba, w, h)?.text);
        }
        // Not a PNG: decoded by Windows at full size (JPEG, BMP, WebP…). The
        // shell's thumbnail is far too small to read text from.
        match astra_platform::ocr::recognize_file(Path::new(&f.path)) {
            Err(e) if e == "image" => {
                // A format Windows cannot decode here: the shell's picture of it.
                let png = astra_platform::desktop::thumbnail(Path::new(&f.path), 2560).ok_or("image")?;
                let (w, h, rgba) = astra_core::screenshot::decode_png_rgba(&png)?;
                Ok(astra_platform::ocr::recognize(&rgba, w, h)?.text)
            }
            other => Ok(other?.text),
        }
    })
    .await
    .map_err(|_| "system".to_string())??;
    if text.trim().is_empty() {
        return Err("noText".into());
    }
    if !crate::input::write_text(&app, text.clone()).await? {
        return Err("clipboard".into());
    }
    Ok(text)
}

/// The system's own drag of a file out of the drop (the button is down).
pub fn drag_path(app: &AppHandle, path: PathBuf) -> Result<(), String> {
    drag_paths(app, vec![path], |_| {})
}

/// Something dragged out was let go on the drop itself: it went nowhere.
static CAME_BACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn dropped_on_itself() {
    CAME_BACK.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The system's own drag of files; `then` knows whether another app took them.
pub fn drag_paths(app: &AppHandle, paths: Vec<PathBuf>, then: impl FnOnce(bool) + Send + 'static) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::sync::atomic::Ordering::Relaxed;
        let window = app.get_webview_window(surface::LABEL).ok_or("system")?;
        let hwnd = window.hwnd().map_err(|_| "system")?.0 as isize;
        let done = app.clone();
        app.run_on_main_thread(move || {
            DRAGGING_OUT.store(true, Relaxed);
            CAME_BACK.store(false, Relaxed);
            // Modal: returns when the files are dropped somewhere or the drag is cancelled.
            let dropped = astra_platform::desktop::drag_files(hwnd, &paths).unwrap_or_else(|err| {
                tracing::warn!(target: "core", %err, "drag out failed");
                false
            });
            DRAGGING_OUT.store(false, Relaxed);
            let _ = done.emit_to(surface::LABEL, "astra://drag-out", true);
            then(dropped && !CAME_BACK.load(Relaxed));
        })
        .map_err(|_| "system".to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, paths, then);
        Err("unsupported".into())
    }
}
