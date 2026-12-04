//! A new screenshot's thumbnail with its actions (Settings › Top › "After a
//! screenshot": Show actions, the default): after Win+Shift+S or Print
//! Screen the drop opens on it for a few seconds — Copy, Edit, Send to
//! phone, Ask the AI and, when it is only on the clipboard, Save. A screen
//! recording that ends shows the same way (Open, Send to phone).
//!
//! A capture reaches ASTRA two ways, often both: the clipboard (Snipping
//! Tool puts it there; only pictures from a capture tool count, see
//! `astra_core::shots::from_screenshot_tool`) and the screenshots folder
//! (Snipping Tool's automatic save, Win+Print Screen). The two of one
//! capture are one thumbnail: the file found a few seconds after the
//! clipboard becomes that thumbnail's file (`astra_core::shots::same_capture`).
//!
//! Only the newest capture is kept (in memory), with its pixels while it is
//! only on the clipboard; a copy is written to ASTRA's own temporary folder
//! only when an action needs a file (edit, send, ask, drag), and deleted
//! with the next one. "Only into Files" keeps the behaviour from before:
//! nothing here runs, the clipboard is not read for pictures.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use astra_core::config::ShotAfter;
use astra_core::recent::{RecentFile, Source};
use astra_core::{screenshot, shots};
use astra_platform::ClipImage;
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

static APP: OnceLock<AppHandle> = OnceLock::new();
static CURRENT: Mutex<Option<Shot>> = Mutex::new(None);
static SEQ: AtomicU64 = AtomicU64::new(0);
/// Files handed to the chat or the phone (`shot_file`), newest last: they
/// may still be sent after another capture took the thumbnail's place.
static OFFERED: Mutex<Vec<(PathBuf, bool, u64)>> = Mutex::new(Vec::new());
const MAX_OFFERED: usize = 12;
/// The same picture put on the clipboard twice in a row (Snipping Tool adds
/// its formats in two steps) is one capture.
const SAME_PICTURE_MS: u64 = 2_000;

/// The capture on show.
#[derive(Clone)]
struct Shot {
    id: u64,
    /// When it arrived (ms since the epoch).
    at: u64,
    video: bool,
    /// Its file where it belongs (Screenshots, Videos\ASTRA).
    path: Option<PathBuf>,
    /// A copy in ASTRA's temporary folder, made for an action.
    temp: Option<PathBuf>,
    /// What the clipboard had (only while it has no file).
    pixels: Option<Arc<ClipImage>>,
    /// It came through the clipboard (and so is on it).
    clipboard: bool,
    thumb: Option<String>,
    width: u32,
    height: u32,
    duration_ms: Option<u64>,
    audio: bool,
}

/// What the drop shows of it (`astra://shot`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotPayload {
    pub id: u64,
    /// "image" or "video".
    pub kind: &'static str,
    pub name: String,
    /// Its file, once it has one where it belongs.
    pub path: Option<String>,
    pub thumb: Option<String>,
    /// It is on the clipboard (Copy only confirms).
    pub clipboard: bool,
    pub width: u32,
    pub height: u32,
    pub duration_ms: Option<u64>,
    pub audio: bool,
    /// It can be dragged out to another app here.
    pub drag: bool,
    /// It can be put on the clipboard (Windows; elsewhere only one already there).
    pub copy: bool,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn payload(s: &Shot) -> ShotPayload {
    let name = s
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    ShotPayload {
        id: s.id,
        kind: if s.video { "video" } else { "image" },
        name,
        path: s.path.as_ref().map(|p| p.display().to_string()),
        thumb: s.thumb.clone(),
        clipboard: s.clipboard,
        width: s.width,
        height: s.height,
        duration_ms: s.duration_ms,
        audio: s.audio,
        drag: astra_platform::desktop::drag_available(),
        copy: !s.video && (s.clipboard || cfg!(windows)),
    }
}

/// ASTRA's temporary folder for copies of clipboard captures.
fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("ASTRA")
}

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    // Copies from earlier days are of no use any more.
    std::thread::spawn(|| {
        let Ok(dir) = std::fs::read_dir(temp_dir()) else { return };
        let day = std::time::Duration::from_secs(24 * 3600);
        for e in dir.flatten() {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > day);
            if old && e.path().extension().is_some_and(|x| x == "png") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    });
}

/// The thumbnail and its actions are what a screenshot does now.
fn wants_actions(core: &AppCore) -> bool {
    core.features.lock().screenshots && core.general.lock().shot_after == ShotAfter::Actions
}

/// The clipboard is read for screenshots (Windows; with the actions on).
pub fn wants_clipboard(core: &AppCore) -> bool {
    cfg!(windows) && wants_actions(core)
}

/// A file in the screenshots folder is shown with its actions (not the
/// quick alert or the panel opening on it in Files).
pub fn takes_files(core: &AppCore) -> bool {
    wants_actions(core)
}

fn data_url(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

fn thumb_of_pixels(img: &ClipImage) -> Option<String> {
    let rgb = shots::rgb_of(img.width, img.height, &img.rgba);
    let small = screenshot::shrink(&rgb, shots::THUMB_EDGE);
    screenshot::png(&small).ok().map(|p| data_url(&p))
}

/// The picture's thumbnail (a PNG is read here; anything else, and videos,
/// as the shell draws it), with its size when known.
fn thumb_of_file(path: &Path) -> (Option<String>, u32, u32) {
    let png = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if png {
        if let Ok((w, h, rgba)) = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| screenshot::decode_png_rgba(&b))
        {
            let img = ClipImage {
                width: w,
                height: h,
                rgba,
            };
            return (thumb_of_pixels(&img), w, h);
        }
    }
    let t = astra_platform::desktop::thumbnail(path, shots::THUMB_EDGE).map(|p| data_url(&p));
    (t, 0, 0)
}

/// Shows `shot` (a new one opens the drop when nothing asks for quiet; an
/// update only refreshes what is on show).
fn show(app: &AppHandle, core: &AppCore, shot: &Shot, open: bool) {
    let _ = app.emit_to(surface::LABEL, "astra://shot", payload(shot));
    // Not over a game or a film full screen, nor with Do not disturb: the
    // thumbnail waits for the next time the drop opens.
    if open && !core.general.lock().do_not_disturb && !surface::fullscreen_in_front() {
        if let Some(s) = surface::surface() {
            s.alert(false);
        }
    }
}

/// Replaces the capture on show. Its temporary copy stays: the chat or the
/// phone may still be sending it (`init` clears old ones).
fn replace(next: Shot) {
    *CURRENT.lock() = Some(next);
}

/// A picture reached the clipboard from a capture tool (the clipboard's own
/// thread calls this).
pub fn on_clip_image(img: ClipImage) {
    let Some(app) = APP.get() else { return };
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !wants_actions(&core) {
        return;
    }
    let now = now_ms();
    let img = Arc::new(img);
    {
        let mut cur = CURRENT.lock();
        if let Some(s) = cur.as_mut().filter(|s| !s.video) {
            // The same picture again: nothing new.
            let again = s
                .pixels
                .as_ref()
                .is_some_and(|p| now.saturating_sub(s.at) < SAME_PICTURE_MS && p.width == img.width && p.height == img.height);
            if again {
                return;
            }
            // Its file came first (Win+Print Screen): the same capture, on the clipboard too.
            if s.path.is_some() && !s.clipboard && shots::same_capture(s.at, now) {
                s.clipboard = true;
                let p = payload(s);
                drop(cur);
                let _ = app.emit_to(surface::LABEL, "astra://shot", p);
                return;
            }
        }
    }
    let Some(thumb) = thumb_of_pixels(&img) else { return };
    let shot = Shot {
        id: SEQ.fetch_add(1, Ordering::Relaxed) + 1,
        at: now,
        video: false,
        path: None,
        temp: None,
        width: img.width,
        height: img.height,
        pixels: Some(img),
        clipboard: true,
        thumb: Some(thumb),
        duration_ms: None,
        audio: false,
    };
    tracing::info!(target: "core", "a screenshot on the clipboard");
    replace(shot.clone());
    show(app, &core, &shot, true);
}

/// A new screenshot file (recent.rs, once it settled): the clipboard's
/// capture it became, or a new one. False when the actions are off (Files
/// does what it did before).
pub fn on_file(app: &AppHandle, core: &Arc<AppCore>, f: &RecentFile) -> bool {
    if f.source != Source::Screenshot || !takes_files(core) {
        return false;
    }
    let (app, core, path, at) = (app.clone(), core.clone(), PathBuf::from(&f.path), now_ms());
    tauri::async_runtime::spawn_blocking(move || {
        {
            let mut cur = CURRENT.lock();
            if let Some(s) = cur.as_mut().filter(|s| !s.video && s.path.is_none()) {
                if shots::same_capture(s.at, at) {
                    // The clipboard's capture, saved by Snipping Tool: its file now.
                    s.path = Some(path);
                    s.pixels = None;
                    let p = payload(s);
                    drop(cur);
                    let _ = app.emit_to(surface::LABEL, "astra://shot", p);
                    return;
                }
            }
            // Saved from here ("Save"): already the one on show.
            if cur.as_ref().is_some_and(|s| s.path.as_deref() == Some(path.as_path())) {
                return;
            }
        }
        let (thumb, width, height) = thumb_of_file(&path);
        let shot = Shot {
            id: SEQ.fetch_add(1, Ordering::Relaxed) + 1,
            at,
            video: false,
            path: Some(path),
            temp: None,
            pixels: None,
            clipboard: false,
            thumb,
            width,
            height,
            duration_ms: None,
            audio: false,
        };
        replace(shot.clone());
        show(&app, &core, &shot, true);
    });
    true
}

/// A screen recording was saved: shown like a screenshot.
pub fn on_video(app: &AppHandle, core: &AppCore, fin: &astra_platform::record::Finished, open: bool) {
    // The shell draws a video's first frame once the file is closed; a
    // moment later if it is not ready yet.
    let mut thumb = astra_platform::desktop::thumbnail(&fin.path, shots::THUMB_EDGE);
    if thumb.is_none() {
        std::thread::sleep(std::time::Duration::from_millis(600));
        thumb = astra_platform::desktop::thumbnail(&fin.path, shots::THUMB_EDGE);
    }
    let shot = Shot {
        id: SEQ.fetch_add(1, Ordering::Relaxed) + 1,
        at: now_ms(),
        video: true,
        path: Some(fin.path.clone()),
        temp: None,
        pixels: None,
        clipboard: false,
        thumb: thumb.map(|p| data_url(&p)),
        width: fin.width,
        height: fin.height,
        duration_ms: Some(fin.duration_ms),
        audio: fin.audio,
    };
    replace(shot.clone());
    show(app, core, &shot, open);
}

/// The capture on show, if it is `id`.
fn current(id: u64) -> Result<Shot, String> {
    CURRENT
        .lock()
        .as_ref()
        .filter(|s| s.id == id)
        .cloned()
        .ok_or_else(|| "gone".to_string())
}

/// The file name for a capture saved now ("Captura 2026-12-04 153012").
fn base_name(core: &AppCore) -> String {
    let stamp = shots::stamp(&chrono::Local::now().naive_local());
    core.catalog.lock().t("snip.fileName", &[("stamp", &stamp)])
}

/// A file of the capture: its own, or a copy in ASTRA's temporary folder
/// (made once) while it is only on the clipboard.
fn file_of(core: &AppCore, id: u64) -> Result<PathBuf, String> {
    let s = current(id)?;
    if let Some(p) = s.path.filter(|p| p.is_file()) {
        return Ok(p);
    }
    if let Some(t) = s.temp.filter(|p| p.is_file()) {
        return Ok(t);
    }
    let px = s.pixels.ok_or("gone")?;
    let png = screenshot::png(&shots::rgb_of(px.width, px.height, &px.rgba))?;
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).map_err(|_| "folder".to_string())?;
    let path = shots::unique_path(&dir, &base_name(core), "png", Path::exists);
    astra_core::backup::write_atomic(&path, &png).map_err(|_| "folder".to_string())?;
    if let Some(c) = CURRENT.lock().as_mut().filter(|c| c.id == id) {
        c.temp = Some(path.clone());
    }
    Ok(path)
}

/// The capture's file as the Files page lists one (for sending it to the
/// phone): only the capture on show, never a path the page made up.
pub fn listed_file(path: &str) -> Option<RecentFile> {
    let (p, video, at) = OFFERED
        .lock()
        .iter()
        .find(|(p, _, _)| p.as_os_str() == std::ffi::OsStr::new(path))
        .cloned()?;
    let meta = std::fs::metadata(&p).ok()?;
    let name = p.file_name()?.to_string_lossy().to_string();
    Some(RecentFile {
        path: p.display().to_string(),
        image: !video,
        name,
        size: meta.len(),
        source: if video { Source::Recording } else { Source::Screenshot },
        at,
        program: false,
    })
}

#[tauri::command]
pub fn shot_current() -> Option<ShotPayload> {
    CURRENT.lock().as_ref().map(payload)
}

/// Puts the capture on the clipboard ("already": it is there).
#[tauri::command]
pub async fn shot_copy(app: AppHandle, id: u64) -> Result<&'static str, String> {
    let s = current(id)?;
    if s.video {
        return Err("video".into());
    }
    if s.clipboard {
        return Ok("already");
    }
    let path = s.path.ok_or("gone")?;
    let (w, h, rgba) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&path).map_err(|_| "gone".to_string())?;
        screenshot::decode_png_rgba(&bytes)
    })
    .await
    .map_err(|_| "system".to_string())??;
    if !crate::input::write_image(&app, w, h, rgba).await? {
        return Err("clipboard".into());
    }
    if let Some(c) = CURRENT.lock().as_mut().filter(|c| c.id == id) {
        c.clipboard = true;
    }
    Ok("copied")
}

/// Opens the picture in Snipping Tool's editor (or the picture's Edit app).
#[tauri::command]
pub async fn shot_edit(app: AppHandle, id: u64) -> Result<(), String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if current(id)?.video {
        return Err("video".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let path = file_of(&core, id)?;
        astra_platform::desktop::edit_image(&path)
    })
    .await
    .map_err(|_| "system".to_string())?
}

/// Saves a capture that is only on the clipboard with the screenshots (so
/// it lands in Files too); returns where.
#[tauri::command]
pub async fn shot_save(app: AppHandle, id: u64) -> Result<String, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let s = current(id)?;
    if let Some(p) = s.path {
        return Ok(p.display().to_string());
    }
    let px = s.pixels.ok_or("gone")?;
    let name = base_name(&core);
    let path = tauri::async_runtime::spawn_blocking(move || {
        let png = screenshot::png(&shots::rgb_of(px.width, px.height, &px.rgba))?;
        let dir = astra_platform::folders::screenshots().ok_or("folder")?;
        std::fs::create_dir_all(&dir).map_err(|_| "folder".to_string())?;
        let path = shots::unique_path(&dir, &name, "png", Path::exists);
        // Its file before it lands, so the folder's watch knows it as this one.
        if let Some(c) = CURRENT.lock().as_mut().filter(|c| c.id == id) {
            c.path = Some(path.clone());
        }
        if let Err(e) = astra_core::backup::write_atomic(&path, &png) {
            if let Some(c) = CURRENT.lock().as_mut().filter(|c| c.id == id) {
                c.path = None;
            }
            tracing::warn!(target: "core", %e, "screenshot not saved");
            return Err("folder".to_string());
        }
        Ok::<_, String>(path)
    })
    .await
    .map_err(|_| "system".to_string())??;
    tracing::info!(target: "core", "a screenshot from the clipboard saved");
    if let Some(c) = CURRENT.lock().as_mut().filter(|c| c.id == id) {
        c.pixels = None;
        let _ = app.emit_to(surface::LABEL, "astra://shot", payload(c));
    }
    Ok(path.display().to_string())
}

/// A file of the capture for the chat or the phone (a temporary copy while
/// it is only on the clipboard): the chat may attach it.
#[tauri::command]
pub async fn shot_file(app: AppHandle, id: u64) -> Result<String, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let s = current(id)?;
    let path = tauri::async_runtime::spawn_blocking(move || file_of(&core, id))
        .await
        .map_err(|_| "system".to_string())??;
    crate::actions::know(std::slice::from_ref(&path));
    let mut offered = OFFERED.lock();
    offered.retain(|(p, _, _)| *p != path);
    offered.push((path.clone(), s.video, s.at));
    let extra = offered.len().saturating_sub(MAX_OFFERED);
    offered.drain(..extra);
    Ok(path.display().to_string())
}

/// Opens the capture with its app, or shows it in its folder.
#[tauri::command]
pub async fn shot_open(app: AppHandle, id: u64, reveal: bool) -> Result<(), String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = file_of(&core, id)?;
        if reveal {
            astra_platform::desktop::reveal(&path)
        } else {
            astra_platform::desktop::open_path(&path)
        }
    })
    .await
    .map_err(|_| "system".to_string())?
}

/// Drags the capture out of the drop to another app (the button is down).
#[tauri::command]
pub async fn shot_drag(app: AppHandle, id: u64) -> Result<(), String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let path = tauri::async_runtime::spawn_blocking(move || file_of(&core, id))
        .await
        .map_err(|_| "system".to_string())??;
    crate::recent::drag_path(&app, path)
}

/// The thumbnail went (the drop closed): forgotten.
#[tauri::command]
pub fn shot_dismiss(id: u64) {
    let mut cur = CURRENT.lock();
    if cur.as_ref().is_some_and(|s| s.id == id) {
        *cur = None;
    }
}
