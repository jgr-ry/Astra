//! Updates from Settings › Updates and by themselves: ASTRA asks GitHub which
//! is the latest release of its repository, downloads that release's installer
//! and runs it (ADR 0024).
//!
//! There is nothing to set up and no key to keep: publishing a version is
//! making a release on GitHub with a `v<version>` tag and its installer
//! attached (by hand on the web page, or by `release.yml`). What is trusted is
//! the repository: only https, only files of `jgr-ry/Astra`'s own releases, and
//! only a download whose size and SHA-256 are the ones GitHub gives for it.
//!
//! On Windows the NSIS installer takes over (ASTRA exits, the installer starts
//! it again); on Linux only the AppImage can replace itself — .deb/.rpm come
//! from the releases page or the package manager.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use parking_lot::Mutex;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};

use crate::AppCore;

/// GitHub's answer for the latest release: never a draft nor a pre-release.
const LATEST: &str = "https://api.github.com/repos/jgr-ry/Astra/releases/latest";
/// Where every file of a release is downloaded from.
const DOWNLOADS: &str = "https://github.com/jgr-ry/Astra/releases/download/";
/// The version the automatic update last tried to install (`state/`).
const TRIED_FILE: &str = "update-tried.json";
/// An installer larger than this is not ASTRA's.
const MAX_SIZE: u64 = 500 * 1024 * 1024;
/// A server that goes quiet for this long is given up on.
const STALL: Duration = Duration::from_secs(30);
/// How long a download may take in all.
const DOWNLOAD_LIMIT: Duration = Duration::from_secs(20 * 60);

/// What Settings shows before anything is asked.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesInfo {
    pub current: &'static str,
    /// This copy of ASTRA can replace itself (not a .deb/.rpm install).
    pub supported: bool,
}

pub fn info() -> UpdatesInfo {
    UpdatesInfo {
        current: env!("CARGO_PKG_VERSION"),
        supported: self_updating(),
    }
}

/// Windows always (the installer); Linux only when running as an AppImage.
fn self_updating() -> bool {
    if cfg!(windows) {
        return true;
    }
    cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some_and(|p| !p.is_empty())
}

// --- The release -------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    /// "uploaded" once it is all there.
    #[serde(default)]
    state: String,
    /// `sha256:<hex>`, worked out by GitHub.
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

/// A newer version and the file that installs it on this PC.
#[derive(Debug, Clone)]
struct Update {
    version: Version,
    notes: Option<String>,
    date: Option<String>,
    asset: Asset,
}

/// The version a tag names, however it was typed by hand: `v0.7.0`, `0.7.0`,
/// `v0.7` or `ASTRA v0.7.0`.
fn tag_version(tag: &str) -> Option<Version> {
    let from = tag.find(|c: char| c.is_ascii_digit())?;
    let text = tag[from..].split_whitespace().next()?;
    if let Ok(v) = Version::parse(text) {
        return Some(v);
    }
    // "0.7" or "1": the missing parts are zeros.
    let dots = text.matches('.').count();
    (dots < 2 && text.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .then(|| Version::parse(&format!("{text}{}", ".0".repeat(2 - dots))).ok())?
}

/// The file of a release that installs ASTRA on this system.
fn pick_asset(assets: &[Asset], windows: bool) -> Option<&Asset> {
    let mut fit: Vec<&Asset> = assets
        .iter()
        .filter(|a| {
            let name = a.name.to_ascii_lowercase();
            let other_cpu = ["arm64", "aarch64", "armv7", "i686", "x86-setup"]
                .iter()
                .any(|c| name.contains(c));
            let kind = if windows {
                name.ends_with(".exe")
            } else {
                name.ends_with(".appimage")
            };
            kind && !other_cpu
                && a.state == "uploaded"
                && (1..=MAX_SIZE).contains(&a.size)
                && a.browser_download_url.starts_with(DOWNLOADS)
        })
        .collect();
    // On Windows only an installer will do: `astra.exe` on its own installs nothing.
    if windows {
        fit.retain(|a| a.name.to_ascii_lowercase().contains("setup"));
    }
    fit.into_iter().next()
}

/// The release as an update for `current`: `None` when it is not newer.
fn newer(release: Release, current: &Version, windows: bool, lang: &str) -> Result<Option<Update>, &'static str> {
    let version = tag_version(&release.tag_name).ok_or("server")?;
    if version <= *current {
        return Ok(None);
    }
    let asset = pick_asset(&release.assets, windows).ok_or("noBuild")?.clone();
    Ok(Some(Update {
        version,
        notes: release.body.as_deref().and_then(|b| notes_for(b, lang)),
        date: release.published_at,
        asset,
    }))
}

/// The release's notes as Settings shows them (plain text): the user's
/// language when both are there, without the download instructions that follow
/// the `---`. Notes written by hand in any other shape are shown as they are.
fn notes_for(body: &str, lang: &str) -> Option<String> {
    let body = body.replace("\r\n", "\n");
    let body = body.split("\n---").next().unwrap_or_default();
    let spanish = body.find("## Novedades");
    let english = body.find("## What's new");
    let part = match (spanish, english) {
        (Some(es), Some(en)) => {
            let first = if lang == "en" { en } else { es };
            let end = [es, en].into_iter().filter(|p| *p > first).min().unwrap_or(body.len());
            &body[first..end]
        }
        _ => body,
    };
    let text: Vec<&str> = part.lines().map(|l| l.trim_start_matches('#').trim()).collect();
    let text = text.join("\n").replace("**", "").replace('`', "");
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(20))
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "network".to_string())
}

async fn latest_release() -> Result<Release, String> {
    let answer = client()?
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .timeout(STALL)
        .send()
        .await
        .map_err(|e| {
            tracing::warn!(target: "updates", "check failed: {e}");
            "network".to_string()
        })?;
    let status = answer.status();
    if !status.is_success() {
        // 403/429 is GitHub's hourly limit for this connection; 404, no release.
        tracing::warn!(target: "updates", %status, "check refused");
        return Err("server".into());
    }
    let body = answer.bytes().await.map_err(|_| "network".to_string())?;
    serde_json::from_slice(&body).map_err(|e| {
        tracing::warn!(target: "updates", "not a release: {e}");
        "server".to_string()
    })
}

// --- The download ------------------------------------------------------------

/// A download that is all there and matches what GitHub says of it.
#[derive(Debug, Clone)]
struct Ready {
    update: Update,
    path: PathBuf,
}

fn folder(core: &AppCore) -> PathBuf {
    core.paths.root.join("updates")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether a file of this size and SHA-256 is the one GitHub has. A release
/// so old that GitHub gives no digest is checked by its size.
fn matches(asset: &Asset, size: u64, sha256: &str) -> bool {
    let digest = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"));
    size == asset.size && digest.is_none_or(|d| d.eq_ignore_ascii_case(sha256))
}

/// The file on disk is still the one that was downloaded.
fn still_good(ready: &Ready) -> bool {
    let Ok(mut file) = std::fs::File::open(&ready.path) else {
        return false;
    };
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).is_ok_and(|size| matches(&ready.update.asset, size, &hex(&hash.finalize())))
}

async fn download(dir: &Path, update: &Update, progress: impl FnMut(u64, u64)) -> Result<Ready, String> {
    tokio::time::timeout(DOWNLOAD_LIMIT, fetch(dir, update, progress))
        .await
        .unwrap_or_else(|_| Err("network".into()))
        .inspect_err(|e| tracing::warn!(target: "updates", version = %update.version, "download failed: {e}"))
}

async fn fetch(dir: &Path, update: &Update, mut progress: impl FnMut(u64, u64)) -> Result<Ready, String> {
    use tokio::io::AsyncWriteExt;
    let disk = |e: std::io::Error| {
        tracing::warn!(target: "updates", "disk: {e}");
        "disk".to_string()
    };
    let asset = &update.asset;
    tokio::fs::create_dir_all(dir).await.map_err(disk)?;
    // ASTRA's own name for it, never the one the release gives.
    let name = if cfg!(windows) { "setup.exe" } else { "AppImage" };
    let path = dir.join(format!("ASTRA-{}-{name}", update.version));
    let part = dir.join("download.part");
    let sent = tokio::time::timeout(STALL, client()?.get(&asset.browser_download_url).send()).await;
    let mut answer = match sent {
        Ok(Ok(r)) if r.status().is_success() => r,
        Ok(Ok(r)) => {
            tracing::warn!(target: "updates", status = %r.status(), "download refused");
            return Err("server".into());
        }
        _ => return Err("network".into()),
    };
    let mut out = tokio::fs::File::create(&part).await.map_err(disk)?;
    let mut hash = Sha256::new();
    let mut done = 0u64;
    loop {
        let chunk = match tokio::time::timeout(STALL, answer.chunk()).await {
            Ok(Ok(Some(c))) => c,
            Ok(Ok(None)) => break,
            _ => return Err("network".into()),
        };
        done += chunk.len() as u64;
        if done > asset.size {
            return Err("corrupt".into());
        }
        hash.update(&chunk);
        out.write_all(&chunk).await.map_err(disk)?;
        progress(done, asset.size);
    }
    out.sync_all().await.map_err(disk)?;
    drop(out);
    if !matches(asset, done, &hex(&hash.finalize())) {
        let _ = tokio::fs::remove_file(&part).await;
        return Err("corrupt".into());
    }
    let _ = tokio::fs::remove_file(&path).await;
    tokio::fs::rename(&part, &path).await.map_err(disk)?;
    Ok(Ready {
        update: update.clone(),
        path,
    })
}

// --- Checking and installing -------------------------------------------------

/// A newer version, as Settings shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    version: String,
    notes: Option<String>,
    /// RFC 3339.
    date: Option<String>,
}

/// The update found by the last check, kept for installing.
static FOUND: Mutex<Option<Update>> = Mutex::new(None);
/// A version already downloaded by the automatic update, waiting for a quiet
/// moment to be installed.
static READY: Mutex<Option<Ready>> = Mutex::new(None);
/// One check or install at a time.
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// A download or install is under way (a manual check is refused meanwhile).
static INSTALLING: AtomicBool = AtomicBool::new(false);

struct Installing;

impl Installing {
    fn begin() -> Installing {
        INSTALLING.store(true, Ordering::Relaxed);
        Installing
    }
}

impl Drop for Installing {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Progress {
    Downloading { done: u64, total: Option<u64> },
    Installing,
}

async fn check(core: &AppCore) -> Result<Option<Available>, String> {
    if !self_updating() {
        return Err("unsupported".into());
    }
    let current = Version::parse(env!("CARGO_PKG_VERSION")).map_err(|_| "server".to_string())?;
    let lang = crate::dictation::language(core);
    let found = newer(latest_release().await?, &current, cfg!(windows), &lang).map_err(|e| {
        tracing::warn!(target: "updates", "the latest release cannot be used: {e}");
        e.to_string()
    })?;
    let available = found.as_ref().map(|u| Available {
        version: u.version.to_string(),
        notes: u.notes.clone(),
        date: u.date.clone(),
    });
    tracing::info!(target: "updates", available = ?available.as_ref().map(|a| &a.version), "checked");
    *FOUND.lock() = found;
    Ok(available)
}

/// Asks GitHub for a newer version. A check already running (the 6-hourly one,
/// say) is waited for, not refused: the button just takes a moment longer. An
/// install in progress is refused.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Available>, String> {
    if INSTALLING.load(Ordering::Relaxed) {
        return Err("busy".into());
    }
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let _busy = BUSY.lock().await;
    check(&core).await
}

/// Downloads the version found and installs it. On Windows ASTRA exits here
/// and the installer starts it again; on Linux the AppImage is replaced and
/// ASTRA restarts.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let _busy = BUSY.try_lock().map_err(|_| "busy".to_string())?;
    let update = FOUND.lock().clone().ok_or_else(|| "noUpdate".to_string())?;
    let _installing = Installing::begin();
    // Already downloaded by the automatic update: installed straight away.
    let ready = READY
        .lock()
        .take()
        .filter(|r| r.update.version == update.version && r.update.asset.digest == update.asset.digest);
    let ready = match ready {
        Some(r) => r,
        None => {
            // Progress to Settings a few times a second, not once per chunk
            // (hundreds of events made the window stutter on slower PCs).
            let mut told: Option<Instant> = None;
            let app = app.clone();
            download(&folder(&core), &update, move |done, total| {
                if done >= total || told.is_none_or(|t| t.elapsed() >= Duration::from_millis(120)) {
                    told = Some(Instant::now());
                    let p = Progress::Downloading {
                        done,
                        total: Some(total),
                    };
                    let _ = app.emit_to(crate::settings::LABEL, "astra://update", p);
                }
            })
            .await?
        }
    };
    let _ = app.emit_to(crate::settings::LABEL, "astra://update", Progress::Installing);
    install(&app, &core, ready).await
}

/// Installs a downloaded version: only comes back when it could not.
async fn install(app: &AppHandle, core: &Arc<AppCore>, ready: Ready) -> Result<(), String> {
    // It may have waited hours on disk for its moment: checked again.
    let (good, ready) = tauri::async_runtime::spawn_blocking(move || (still_good(&ready), ready))
        .await
        .map_err(|_| "install".to_string())?;
    if !good {
        tracing::warn!(target: "updates", "the downloaded file changed or is gone");
        return Err("corrupt".into());
    }
    tracing::info!(target: "updates", version = %ready.update.version, "installing");
    match hand_over(app, core, &ready.path) {
        Ok(never) => match never {},
        Err(e) => {
            tracing::warn!(target: "updates", "install failed: {e}");
            Err("install".into())
        }
    }
}

/// Windows: the installer is started (only a progress bar; it opens ASTRA when
/// it is done) and ASTRA leaves, without its usual goodbye: what matters of it
/// is said here, and taken back if the installer does not start.
#[cfg(windows)]
fn hand_over(app: &AppHandle, core: &Arc<AppCore>, installer: &Path) -> std::io::Result<std::convert::Infallible> {
    crate::presentation::at_exit(core);
    crate::watching::at_exit(core);
    crate::notifications::restore_banners(app, core);
    // The tray icon goes now, or Windows keeps a ghost of it after the process
    // is gone. The windows stay: if the installer does not start, ASTRA is
    // still running, and must not be invisible.
    drop(app.remove_tray_by_id(crate::tray::ID));
    tracing::info!(target: "updates", "handing over to the installer");
    crate::logging::flush();
    let started = std::process::Command::new(installer)
        .args(["/P", "/UPDATE", "/R"])
        // Not ASTRA's own folder: the installer is about to replace it.
        .current_dir(std::env::temp_dir())
        .spawn();
    match started {
        Ok(_) => std::process::exit(0),
        Err(e) => {
            crate::logging::reopen();
            crate::notifications::resume(app, core);
            if app.tray_by_id(crate::tray::ID).is_none() {
                let (dnd, catalog) = (core.general.lock().do_not_disturb, core.catalog.lock().clone());
                if let Err(err) = crate::tray::build(app, &catalog, dnd) {
                    tracing::warn!(target: "updates", %err, "tray icon not back");
                }
            }
            Err(e)
        }
    }
}

/// Linux: the new AppImage takes the old one's place in one step (written
/// beside it first, so a full disk leaves the old one whole) and ASTRA restarts.
#[cfg(not(windows))]
fn hand_over(app: &AppHandle, _core: &Arc<AppCore>, new: &Path) -> std::io::Result<std::convert::Infallible> {
    let current = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .ok_or(std::io::ErrorKind::NotFound)?;
    let beside = current.with_extension("new");
    let placed = std::fs::copy(new, &beside)
        .and_then(|_| std::fs::set_permissions(&beside, std::fs::metadata(&current)?.permissions()))
        .and_then(|()| std::fs::rename(&beside, &current));
    if let Err(e) = placed {
        let _ = std::fs::remove_file(&beside);
        return Err(e);
    }
    tracing::info!(target: "updates", "installed; restarting");
    app.restart()
}

// --- By itself ---------------------------------------------------------------

/// Nobody has touched the keyboard or the mouse for this long: a quiet
/// moment to install (with nothing full screen, no call, no recording).
const QUIET_FOR: Duration = Duration::from_secs(5 * 60);

/// Whether now is a good moment to install by itself: the user is away (or
/// at least not using the PC), and nothing they would lose is going on.
fn quiet_moment(idle: &mut astra_platform::idle::IdleClock) -> bool {
    let away = idle.idle();
    // The cheap questions first; the camera and microphone only then.
    if !is_quiet(
        away,
        crate::surface::fullscreen_in_front(),
        crate::record::recording_since().is_some(),
        false,
    ) {
        return false;
    }
    is_quiet(away, false, false, crate::in_use::by_another_app())
}

/// The rule itself. Where the system does not say how long the PC has been
/// idle, never by itself (the island has said there is a new version). A
/// call or a recording elsewhere shows as the camera or the microphone in use.
fn is_quiet(away: Option<Duration>, fullscreen: bool, recording: bool, camera_or_mic: bool) -> bool {
    away.is_some_and(|a| a >= QUIET_FOR) && !fullscreen && !recording && !camera_or_mic
}

/// The version ASTRA already tried to install by itself. If it is still being
/// offered, that install did not work, or the release carries an installer of
/// another version (easy to do by hand): trying again would close and reopen
/// ASTRA for ever. From then on it only installs when the user says so.
fn tried(core: &AppCore) -> Option<String> {
    let bytes = std::fs::read(core.paths.state.join(TRIED_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn remember_tried(core: &AppCore, version: &Version) -> bool {
    let bytes = serde_json::to_vec(&version.to_string()).unwrap_or_default();
    astra_core::backup::write_atomic(&core.paths.state.join(TRIED_FILE), &bytes)
        .inspect_err(|e| tracing::warn!(target: "updates", "attempt not noted: {e}"))
        .is_ok()
}

/// First look after start, and how often after that while ASTRA runs.
const FIRST_LOOK: Duration = Duration::from_secs(45);
const EVERY: Duration = Duration::from_secs(6 * 3600);

/// When the user wants it (Settings › Updates, on by default): a quiet look
/// for a newer version a little after ASTRA is up and every 6 hours after
/// that (counted on the wall clock: a PC that slept long looks on waking);
/// when there is one, the island says so, once per version. With «Instalar
/// solas» (on by default) it is also downloaded in the background and
/// installed at the first quiet moment (`quiet_moment`): ASTRA restarts on
/// the new version and shows what's new.
pub fn start(app: &AppHandle, core: &Arc<AppCore>) {
    // Installers of earlier updates go. Not on the UI thread: a slow disk.
    let old = folder(core);
    let _ = std::thread::Builder::new()
        .name("astra-sweep".into())
        .spawn(move || sweep(&old));
    if !self_updating() {
        return;
    }
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_LOOK).await;
        let mut last: Option<SystemTime> = None;
        let mut told: Option<String> = None;
        let mut idle = astra_platform::idle::IdleClock::new();
        loop {
            let (checking, auto) = {
                let g = core.general.lock();
                (g.check_updates, g.check_updates && g.auto_update)
            };
            // A downloaded version, at the first quiet moment.
            if auto && READY.lock().is_some() && quiet_moment(&mut idle) {
                if let Ok(_busy) = BUSY.try_lock() {
                    let ready = READY.lock().take();
                    if let Some(ready) = ready {
                        let _installing = Installing::begin();
                        // Without a note of the attempt it could repeat for ever.
                        if remember_tried(&core, &ready.update.version) {
                            // On success ASTRA is gone here; a failure leaves
                            // the version for Settings' «Instalar».
                            let _ = install(&app, &core, ready).await;
                        }
                    }
                }
            }
            let due = last.is_none_or(|t| t.elapsed().map_or(true, |e| e >= EVERY));
            if due && checking {
                if let Ok(_busy) = BUSY.try_lock() {
                    last = look(&app, &core, auto, &mut told).await.then(SystemTime::now);
                }
            }
            // Short naps: the wall clock decides, so sleep is counted; a
            // version waiting to be installed looks for its moment every minute.
            let nap = if READY.lock().is_some() { 60 } else { 10 * 60 };
            tokio::time::sleep(Duration::from_secs(nap)).await;
        }
    });
}

/// One look by itself. `false` when it does not count (no connection yet, a
/// download cut short): the next nap tries again, not six hours from now. An
/// answer that is wrong (no installer in the release) does count: asking again
/// in ten minutes changes nothing.
async fn look(app: &AppHandle, core: &Arc<AppCore>, auto: bool, told: &mut Option<String>) -> bool {
    let found = match check(core).await {
        Ok(Some(found)) => found,
        Ok(None) => return true,
        Err(e) => return e != "network",
    };
    let auto = auto && tried(core).as_deref() != Some(found.version.as_str());
    if told.as_deref() != Some(found.version.as_str()) {
        tell(app, core, &found, auto);
        *told = Some(found.version.clone());
    }
    let have = READY.lock().as_ref().map(|r| r.update.version.to_string());
    let update = FOUND.lock().clone();
    let (true, Some(update)) = (auto && have.as_deref() != Some(found.version.as_str()), update) else {
        return true;
    };
    tracing::info!(target: "updates", version = %update.version, "downloading in the background");
    match download(&folder(core), &update, |_, _| {}).await {
        Ok(ready) => {
            tracing::info!(target: "updates", version = %update.version, "downloaded; waiting for a quiet moment");
            *READY.lock() = Some(ready);
            true
        }
        Err(e) => e != "network",
    }
}

fn tell(app: &AppHandle, core: &Arc<AppCore>, found: &Available, auto: bool) {
    let (title, text) = {
        let c = core.catalog.lock();
        let text = if auto { "updates.noticeAuto" } else { "updates.noticeText" };
        (c.t("updates.noticeTitle", &[]), c.t(text, &[("version", &found.version)]))
    };
    crate::surface::notice(
        app,
        json!({ "id": format!("update-{}", found.version), "title": title, "text": text, "settings": "updates" }),
    );
}

/// Empties the downloads' folder. Runs at start, well before the first look;
/// one still in use (the installer that has just opened ASTRA) goes next time.
fn sweep(dir: &Path) {
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    for file in files.flatten() {
        let _ = std::fs::remove_file(file.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> Asset {
        Asset {
            name: name.into(),
            size: 10,
            state: "uploaded".into(),
            digest: None,
            browser_download_url: format!("{DOWNLOADS}v9.0.0/{name}"),
        }
    }

    fn release(tag: &str, names: &[&str]) -> Release {
        Release {
            tag_name: tag.into(),
            body: None,
            published_at: None,
            assets: names.iter().map(|n| asset(n)).collect(),
        }
    }

    #[test]
    fn installs_by_itself_only_when_the_pc_is_quiet() {
        let away = Some(Duration::from_secs(6 * 60));
        assert!(is_quiet(away, false, false, false));
        // Someone is using it, or the system does not say.
        assert!(!is_quiet(Some(Duration::from_secs(30)), false, false, false));
        assert!(!is_quiet(None, false, false, false));
        // A game or a film full screen, ASTRA recording, a call.
        assert!(!is_quiet(away, true, false, false));
        assert!(!is_quiet(away, false, true, false));
        assert!(!is_quiet(away, false, false, true));
    }

    #[test]
    fn tags_typed_by_hand_are_understood() {
        let v = |t: &str| tag_version(t).map(|v| v.to_string());
        assert_eq!(v("v0.7.0").as_deref(), Some("0.7.0"));
        assert_eq!(v("0.7.0").as_deref(), Some("0.7.0"));
        assert_eq!(v("V0.7").as_deref(), Some("0.7.0"));
        assert_eq!(v("v1").as_deref(), Some("1.0.0"));
        assert_eq!(v("ASTRA v0.7.1").as_deref(), Some("0.7.1"));
        assert_eq!(v("v0.7.0-beta.1").as_deref(), Some("0.7.0-beta.1"));
        assert_eq!(v("latest"), None);
        assert_eq!(v("v0.7.0.1"), None);
    }

    #[test]
    fn only_a_newer_release_is_offered() {
        let now = Version::new(0, 6, 4);
        let files = ["ASTRA_x64-setup.exe"];
        let offered = |tag: &str| newer(release(tag, &files), &now, true, "es").map(|u| u.is_some());
        assert_eq!(offered("v0.6.5"), Ok(true));
        assert_eq!(offered("v0.10.0"), Ok(true));
        assert_eq!(offered("v0.6.4"), Ok(false));
        assert_eq!(offered("v0.6.0"), Ok(false));
        assert_eq!(offered("nightly"), Err("server"));
        // Newer, but without its installer yet.
        assert_eq!(newer(release("v0.6.5", &["x.deb"]), &now, true, "es").err(), Some("noBuild"));
    }

    #[test]
    fn each_system_takes_its_own_file() {
        let all = release(
            "v9.0.0",
            &[
                "ASTRA-9.0.0-1.x86_64.rpm",
                "ASTRA_9.0.0_amd64.AppImage",
                "astra.exe",
                "ASTRA_9.0.0_arm64-setup.exe",
                "ASTRA_9.0.0_x64-setup.exe",
            ],
        );
        assert_eq!(pick_asset(&all.assets, true).unwrap().name, "ASTRA_9.0.0_x64-setup.exe");
        assert_eq!(pick_asset(&all.assets, false).unwrap().name, "ASTRA_9.0.0_amd64.AppImage");
        // Never a file from anywhere else, nor one still uploading.
        let mut elsewhere = asset("ASTRA_x64-setup.exe");
        elsewhere.browser_download_url = "https://github.com/other/Astra/releases/download/v9/ASTRA_x64-setup.exe".into();
        assert!(pick_asset(&[elsewhere], true).is_none());
        let mut half = asset("ASTRA_x64-setup.exe");
        half.state = "starter".into();
        assert!(pick_asset(&[half], true).is_none());
    }

    #[test]
    fn a_download_must_be_the_file_github_has() {
        let mut a = asset("ASTRA_x64-setup.exe");
        assert!(matches(&a, 10, "ab12"));
        assert!(!matches(&a, 9, "ab12"));
        a.digest = Some("sha256:AB12".into());
        assert!(matches(&a, 10, "ab12"));
        assert!(!matches(&a, 10, "ab13"));
    }

    #[test]
    fn notes_come_in_the_users_language() {
        let body = "## Novedades\r\n\r\n- Uno\r\n\r\n## What's new\r\n\r\n- One\r\n\r\n---\r\n\r\n**Windows:** download";
        assert_eq!(notes_for(body, "es").as_deref(), Some("Novedades\n\n- Uno"));
        assert_eq!(notes_for(body, "ca").as_deref(), Some("Novedades\n\n- Uno"));
        assert_eq!(notes_for(body, "en").as_deref(), Some("What's new\n\n- One"));
        assert_eq!(notes_for("Arreglos **varios**", "en").as_deref(), Some("Arreglos varios"));
        assert_eq!(notes_for("  \n", "es"), None);
    }

    /// The real thing, up to the point of running it:
    /// `cargo test -p astra-app the_published_release -- --ignored`
    #[tokio::test]
    #[ignore = "asks GitHub and downloads the latest release"]
    async fn the_published_release_downloads_and_matches() {
        let old = Version::new(0, 0, 1);
        let update = newer(latest_release().await.unwrap(), &old, cfg!(windows), "es")
            .unwrap()
            .unwrap();
        assert!(update.asset.digest.is_some() && update.notes.is_some());
        let dir = std::env::temp_dir().join(format!("astra-update-test-{}", std::process::id()));
        let ready = download(&dir, &update, |_, _| {}).await.unwrap();
        assert!(still_good(&ready));
        std::fs::write(&ready.path, b"something else").unwrap();
        assert!(!still_good(&ready));
        sweep(&dir);
        assert!(!ready.path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
