//! «Mandar al PC» (`astra_core::upload` has the rules and their tests):
//! photos, videos and files from the iPhone's share sheet, through a
//! Shortcut that posts them to `POST /upload` on the Shortcuts listener
//! (`crate::shortcuts`: the same token, home network only, POST only). Off
//! until switched on in Settings › iPhone (`general.iphone.send_to_pc`);
//! off, the path answers 404.
//!
//! The body is streamed to a hidden `.part` file in the chosen folder
//! (Downloads\ASTRA del iPhone by default) — never held in memory — and
//! renamed to its own safe name once whole, never over another file. Larger
//! than the size set in Settings, or not enough free space, and it is
//! refused (before reading it when the size is announced). Each file is
//! marked as downloaded from the internet (Windows asks before running a
//! program), goes on the Files page tagged «Del iPhone» (`Source::Iphone`,
//! as the iCloud photos) and shows on a card in the island; files that land
//! close together share one card («3 archivos del iPhone»). Programs and
//! scripts are kept but never opened from ASTRA: only shown in the folder.
//!
//! What arrives is never logged: only how many files and their size.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::shortcuts::{Endpoint, Reject};
use astra_core::upload::{self, BodyKind, Event, Kind, Multipart};
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::{Request, Response};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::AsyncWriteExt;

use crate::shortcuts::{reply, Body, Deadline};
use crate::{surface, AppCore};

/// No byte for this long and the upload is given up.
const STALLED: Duration = Duration::from_secs(30);
/// The longest one request may take (a 2 GB video on slow Wi-Fi).
const LONGEST: Duration = Duration::from_secs(30 * 60);
/// Free space is looked at again after this many bytes.
const SPACE_EVERY: u64 = 64 * 1024 * 1024;

/// A file on the card.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Landed {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub kind: Kind,
    /// A program or a script: never opened from here.
    pub program: bool,
    pub thumb: Option<String>,
}

/// The card in the island (`astra://iphone-files`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IphoneFiles {
    pub id: String,
    /// Newest last.
    pub files: Vec<Landed>,
    /// How many landed in all (the card keeps `upload::CARD_FILES`).
    pub count: usize,
    /// Files can be dragged out of the island here.
    pub drag: bool,
}

struct Card {
    id: String,
    files: Vec<Landed>,
    count: usize,
    last_ms: u64,
}

static CARD: Mutex<Option<Card>> = Mutex::new(None);
/// Names being placed right now (two uploads at once never take the same).
static RESERVED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The same file name, as Windows (and macOS) see it: case does not count.
fn same_name(a: &Path, b: &Path) -> bool {
    a.parent() == b.parent()
        && match (a.file_name(), b.file_name()) {
            (Some(x), Some(y)) => x.to_string_lossy().to_lowercase() == y.to_string_lossy().to_lowercase(),
            _ => false,
        }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn random_id() -> String {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Where files land: the folder chosen in Settings, or Downloads\ASTRA del iPhone.
pub fn folder(core: &AppCore) -> Option<PathBuf> {
    let chosen = core.general.lock().iphone.upload_folder.clone();
    if !chosen.trim().is_empty() {
        return Some(PathBuf::from(chosen));
    }
    astra_platform::folders::downloads()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .map(|d| d.join(upload::FOLDER))
}

fn refuse(r: Reject) -> Response<Body> {
    reply(
        r.status(),
        serde_json::json!({ "ok": false, "error": r.word_for(Endpoint::Upload) }),
    )
}

fn failed(word: &str) -> Response<Body> {
    reply(500, serde_json::json!({ "ok": false, "error": word }))
}

/// Why an upload stopped, answered at the end.
#[derive(Debug, Clone, Copy)]
enum Fail {
    Refused(Reject),
    /// Something on the PC (the folder): its word.
    Pc(&'static str),
    Stalled,
}

impl From<Reject> for Fail {
    fn from(r: Reject) -> Self {
        Fail::Refused(r)
    }
}

fn answer(f: Fail) -> Response<Body> {
    match f {
        Fail::Refused(r) => refuse(r),
        Fail::Pc(word) => failed(word),
        Fail::Stalled => reply(408, serde_json::json!({ "ok": false, "error": "the iPhone stopped sending" })),
    }
}

/// A `.part` file being written: removed if it is not placed.
struct Part {
    path: PathBuf,
    file: Option<tokio::fs::File>,
    offered: Option<String>,
    mime: Option<String>,
    written: u64,
}

impl Drop for Part {
    fn drop(&mut self) {
        self.file.take();
        if !self.path.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

async fn new_part(dir: &Path, offered: Option<String>, mime: Option<String>) -> Result<Part, Fail> {
    let path = dir.join(format!(".astra-{}.part", random_id()));
    let file = tokio::fs::File::create(&path).await.map_err(|err| {
        tracing::warn!(target: "phone", %err, "upload: cannot write in the folder");
        Fail::Pc("cannot write in the PC's folder")
    })?;
    Ok(Part {
        path,
        file: Some(file),
        offered,
        mime,
        written: 0,
    })
}

/// The finished part under its own name in `dir` (never over another file,
/// nor over one being placed at the same moment).
async fn place(dir: &Path, mut part: Part) -> Option<(PathBuf, u64)> {
    if let Some(mut f) = part.file.take() {
        f.flush().await.ok()?;
        f.sync_all().await.ok()?;
    }
    let name = upload::file_name(part.offered.as_deref(), part.mime.as_deref());
    let target = {
        let mut reserved = RESERVED.lock();
        let free = upload::free_name(&name, |n| {
            let p = dir.join(n);
            // Windows' names don't tell case apart: neither does the reservation.
            p.exists() || reserved.iter().any(|r| same_name(r, &p))
        });
        let target = dir.join(free);
        reserved.push(target.clone());
        target
    };
    let moved = tokio::fs::rename(&part.path, &target).await;
    RESERVED.lock().retain(|p| *p != target);
    moved.ok()?;
    // Placed: the guard must not remove it.
    part.path = PathBuf::new();
    crate::phone::mark_downloaded(&target);
    Some((target, part.written))
}

async fn write(part: &mut Part, data: &[u8]) -> Result<(), Fail> {
    let Some(f) = part.file.as_mut() else { return Ok(()) };
    f.write_all(data).await.map_err(|err| {
        tracing::warn!(target: "phone", %err, "upload: writing failed");
        if err.kind() == std::io::ErrorKind::StorageFull {
            Fail::Refused(Reject::NoSpace)
        } else {
            Fail::Pc("cannot write in the PC's folder")
        }
    })?;
    part.written += data.len() as u64;
    Ok(())
}

/// `POST /upload`, its head already checked (token, path, method): the
/// body streamed to disk.
pub(crate) async fn handle(app: &AppHandle, core: &Arc<AppCore>, req: Request<Incoming>, deadline: &Deadline) -> Response<Body> {
    let cap = upload::cap_bytes(core.general.lock().iphone.upload_max_mb);
    let headers = req.headers();
    let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let announced: Option<u64> = text("content-length").and_then(|v| v.trim().parse().ok());
    if announced.is_some_and(|n| n > cap) {
        return refuse(Reject::TooLarge);
    }
    let kind = match upload::body_kind(
        text("content-type"),
        text("content-disposition"),
        headers.get("x-filename").map(|v| v.as_bytes()),
    ) {
        Ok(k) => k,
        Err(r) => return refuse(r),
    };
    let Some(dir) = folder(core) else {
        return failed("no folder on the PC");
    };
    if let Err(err) = tokio::fs::create_dir_all(&dir).await {
        tracing::warn!(target: "phone", %err, "upload: cannot make the folder");
        return failed("cannot make the PC's folder");
    }
    let free = |dir: &Path| astra_platform::folders::free_bytes(dir);
    if !upload::space_ok(free(&dir), announced.unwrap_or(0)) {
        tracing::info!(target: "phone", "upload: not enough free space");
        return refuse(Reject::NoSpace);
    }
    deadline.extend(LONGEST);

    let mut body = req.into_body();
    let mut total = 0u64;
    let mut checked = 0u64;
    let mut saved: Vec<(PathBuf, u64)> = Vec::new();
    let mut part: Option<Part> = None;
    let mut parser = match &kind {
        BodyKind::Multipart(b) => Some(Multipart::new(b)),
        BodyKind::Raw { name, mime } => {
            match new_part(&dir, name.clone(), mime.clone()).await {
                Ok(p) => part = Some(p),
                Err(f) => return answer(f),
            }
            None
        }
    };
    let mut events = Vec::new();
    let outcome: Result<(), Fail> = async {
        loop {
            let frame = match tokio::time::timeout(STALLED, body.frame()).await {
                Ok(Some(Ok(f))) => f,
                Ok(None) => break,
                Ok(Some(Err(_))) => return Err(Reject::BadRequest.into()),
                Err(_) => {
                    tracing::info!(target: "phone", "upload: the iPhone stopped sending");
                    return Err(Fail::Stalled);
                }
            };
            let Ok(data) = frame.into_data() else { continue };
            total += data.len() as u64;
            if total > cap {
                return Err(Reject::TooLarge.into());
            }
            if total - checked >= SPACE_EVERY {
                checked = total;
                if !upload::space_ok(free(&dir), 0) {
                    return Err(Reject::NoSpace.into());
                }
            }
            let Some(m) = parser.as_mut() else {
                if let Some(p) = part.as_mut() {
                    write(p, &data).await?;
                }
                continue;
            };
            m.feed(&data, &mut events)?;
            for e in events.drain(..) {
                match e {
                    Event::Start(head) => {
                        part = None;
                        if head.is_file() {
                            if saved.len() >= upload::MAX_FILES {
                                return Err(Reject::TooLarge.into());
                            }
                            part = Some(new_part(&dir, head.filename, head.mime).await?);
                        }
                    }
                    Event::Data(d) => {
                        if let Some(p) = part.as_mut() {
                            write(p, &d).await?;
                        }
                    }
                    Event::End => {
                        if let Some(p) = part.take() {
                            saved.push(place(&dir, p).await.ok_or(Fail::Pc("cannot save the file"))?);
                        }
                    }
                }
            }
        }
        match parser.as_ref() {
            Some(m) => m.finish()?,
            None => {
                if let Some(p) = part.take() {
                    if p.written == 0 {
                        return Err(Reject::BadRequest.into());
                    }
                    saved.push(place(&dir, p).await.ok_or(Fail::Pc("cannot save the file"))?);
                }
            }
        }
        Ok(())
    }
    .await;
    // A part not finished is removed (its guard).
    drop(part);
    let bytes: u64 = saved.iter().map(|(_, n)| n).sum();
    tracing::info!(target: "phone", files = saved.len(), bytes, ok = outcome.is_ok(), "upload: received");
    // What arrived whole is kept and shown, even if the rest failed.
    let names: Vec<String> = saved
        .iter()
        .filter_map(|(p, _)| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .collect();
    if !saved.is_empty() {
        landed(app, core, saved.into_iter().map(|(p, _)| p).collect());
    }
    match outcome {
        Err(f) => answer(f),
        Ok(()) if names.is_empty() => refuse(Reject::BadRequest),
        Ok(()) => reply(200, serde_json::json!({ "ok": true, "saved": names })),
    }
}

/// Files that landed: on the Files page, and on the card (with the ones
/// that came just before).
fn landed(app: &AppHandle, core: &Arc<AppCore>, paths: Vec<PathBuf>) {
    crate::recent::add_from_iphone(app, core, &paths);
    let (app, core) = (app.clone(), core.clone());
    // Thumbnails come from the shell: off the listener's thread.
    tauri::async_runtime::spawn_blocking(move || {
        let now = unix_ms();
        let new: Vec<Landed> = paths
            .iter()
            .filter_map(|p| {
                let name = p.file_name()?.to_string_lossy().to_string();
                let size = std::fs::metadata(p).ok()?.len();
                let kind = upload::kind_of(&name);
                let path = p.display().to_string();
                let thumb = matches!(kind, Kind::Image | Kind::Video)
                    .then(|| crate::recent::thumb(&path))
                    .flatten();
                Some(Landed {
                    path,
                    name,
                    size,
                    kind,
                    program: kind == Kind::Program,
                    thumb,
                })
            })
            .collect();
        if new.is_empty() {
            return;
        }
        let shown = {
            let mut slot = CARD.lock();
            let joins = upload::joins_batch(slot.as_ref().map(|c| c.last_ms), now);
            let card = match slot.as_mut() {
                Some(c) if joins => c,
                _ => slot.insert(Card {
                    id: random_id(),
                    files: Vec::new(),
                    count: 0,
                    last_ms: now,
                }),
            };
            card.count += new.len();
            card.files.extend(new);
            let extra = card.files.len().saturating_sub(upload::CARD_FILES);
            card.files.drain(..extra);
            card.last_ms = now;
            IphoneFiles {
                id: card.id.clone(),
                files: card.files.clone(),
                count: card.count,
                drag: astra_platform::desktop::drag_available(),
            }
        };
        let _ = app.emit_to(surface::LABEL, "astra://iphone-files", &shown);
        if !crate::notifications::quiet(&core) && !surface::fullscreen_in_front() {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
    });
}

/// Settings changed: switched off, the card's files are forgotten.
pub fn settings_changed(before: &astra_core::config::IphoneSettings, after: &astra_core::config::IphoneSettings) {
    if before.send_to_pc && !after.send_to_pc {
        CARD.lock().take();
    }
}

// ── Commands (Settings) ───────────────────────────────────────────────────────

/// «Elegir carpeta…»: where files from the iPhone land. None if cancelled.
#[tauri::command]
pub async fn iphone_upload_pick(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let title = core.catalog.lock().t("settings.apple.iphSendPickTitle", &[]);
    let window = app.get_webview_window(crate::settings::LABEL);
    let start = folder(&core).filter(|p| p.is_dir());
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut d = dialog.file().set_title(&title);
        if let Some(dir) = start {
            d = d.set_directory(dir);
        }
        if let Some(w) = window.as_ref() {
            d = d.set_parent(w);
        }
        d.blocking_pick_folder()
    })
    .await
    .map_err(|_| "system".to_string())?;
    let Some(dir) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let chosen = dir.display().to_string();
    let kept = chosen.clone();
    crate::settings::change_general(&app, &core, move |g| g.iphone.upload_folder = kept)?;
    tracing::info!(target: "phone", "upload: folder chosen");
    Ok(Some(chosen))
}

/// «Abrir carpeta»: the folder files land in (made if it is not there yet).
#[tauri::command]
pub async fn iphone_upload_open(core: State<'_, Arc<AppCore>>) -> Result<(), String> {
    let dir = folder(&core).ok_or("gone")?;
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&dir).map_err(|_| "folder".to_string())?;
        if astra_platform::open::open_folder(&dir) {
            Ok(())
        } else {
            Err("system".to_string())
        }
    })
    .await
    .map_err(|_| "system".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("astra-upload-{name}-{}", random_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_that_differ_only_in_case_are_the_same_file() {
        let dir = Path::new("/tmp/astra-upload");
        assert!(same_name(&dir.join("IMG_1.HEIC"), &dir.join("img_1.heic")));
        assert!(!same_name(&dir.join("IMG_1.HEIC"), &dir.join("IMG_2.HEIC")));
        assert!(!same_name(&dir.join("a.txt"), &Path::new("/tmp/other").join("a.txt")));
    }

    #[test]
    fn a_file_lands_under_a_free_name_and_no_part_is_left() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let dir = temp_dir("place");
        std::fs::write(dir.join("foto.jpg"), b"old").unwrap();
        rt.block_on(async {
            let mut p = new_part(&dir, Some("../foto.jpg".into()), Some("image/jpeg".into()))
                .await
                .unwrap();
            write(&mut p, b"new photo").await.unwrap();
            let (path, n) = place(&dir, p).await.unwrap();
            assert_eq!(path.file_name().unwrap(), "foto (2).jpg");
            assert_eq!(n, 9);
            assert_eq!(std::fs::read(&path).unwrap(), b"new photo");
            assert_eq!(
                std::fs::read(dir.join("foto.jpg")).unwrap(),
                b"old",
                "never over another file"
            );
            // One that was not finished (the iPhone stopped): its .part goes.
            let mut q = new_part(&dir, Some("v.mov".into()), None).await.unwrap();
            write(&mut q, b"half").await.unwrap();
            drop(q);
        });
        let left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert!(left.iter().all(|n| !n.ends_with(".part")), "{left:?}");
        assert_eq!(left.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
