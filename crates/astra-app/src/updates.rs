//! Updates from Settings › Updates: ASTRA asks its release server whether
//! there is a newer version, downloads it, checks its signature and installs
//! it (ADR 0010).
//!
//! Tauri's updater plugin does the work: the manifest (`latest.json`) names
//! each platform's package and its minisign signature, and a package whose
//! signature does not match ASTRA's public key is never installed. On Windows
//! the NSIS installer takes over (ASTRA exits, the installer starts it again);
//! on Linux only the AppImage can replace itself — .deb/.rpm come from the
//! releases page or the package manager.
//!
//! Where to ask and which key to trust live in `updater.json` (beside this
//! crate, read at build time). Until both are set this build has no update
//! server, and Settings says so: nothing is asked of any server.

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::AppCore;

#[derive(Deserialize)]
struct Server {
    pubkey: String,
    endpoint: String,
}

/// The release server, if this build has one.
fn server() -> Option<Server> {
    // A BOM (a file saved by an older Windows editor) is not an error.
    let s: Server = serde_json::from_str(include_str!("../updater.json").trim_start_matches('\u{feff}')).ok()?;
    let ok = !s.pubkey.trim().is_empty() && s.endpoint.starts_with("https://");
    ok.then_some(s)
}

/// What Settings shows before anything is asked.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesInfo {
    pub current: &'static str,
    /// A release server is set up in this build.
    pub configured: bool,
    /// Where it is (its host), to say who is asked.
    pub host: Option<String>,
    /// This copy of ASTRA can replace itself (not a .deb/.rpm install).
    pub supported: bool,
}

pub fn info() -> UpdatesInfo {
    let server = server();
    UpdatesInfo {
        current: env!("CARGO_PKG_VERSION"),
        configured: server.is_some(),
        host: server.as_ref().and_then(|s| url_host(&s.endpoint)).map(str::to_string),
        supported: self_updating(),
    }
}

fn url_host(url: &str) -> Option<&str> {
    url.strip_prefix("https://")?.split('/').next().filter(|h| !h.is_empty())
}

/// Windows always (the installer); Linux only when running as an AppImage.
fn self_updating() -> bool {
    if cfg!(windows) {
        return true;
    }
    cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some_and(|p| !p.is_empty())
}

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
/// A version already downloaded (and its signature checked) by the automatic
/// update, waiting for a quiet moment to be installed.
static READY: Mutex<Option<(Update, Vec<u8>)>> = Mutex::new(None);
/// One check or install at a time.
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// A download or install is under way (a manual check is refused meanwhile).
static INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Installing;

impl Drop for Installing {
    fn drop(&mut self) {
        INSTALLING.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Progress {
    Downloading { done: u64, total: Option<u64> },
    Installing,
}

async fn check(app: &AppHandle) -> Result<Option<Available>, String> {
    let server = server().ok_or_else(|| "notConfigured".to_string())?;
    if !self_updating() {
        return Err("unsupported".into());
    }
    let endpoint = server.endpoint.parse().map_err(|_| "notConfigured".to_string())?;
    // Windows: the installer is started and ASTRA exits without its usual
    // goodbye, so it is said here (Windows' banners come back).
    let goodbye = {
        let app = app.clone();
        move || {
            tracing::info!(target: "updates", "handing over to the installer");
            let core = app.state::<Arc<AppCore>>().inner().clone();
            crate::notifications::restore_banners(&app, &core);
            crate::logging::flush();
            // The tray icon goes now, or Windows keeps a ghost of it after
            // the process is gone. Nothing else: `cleanup_before_exit` would
            // also hide every window, and if the installer then fails to
            // start ASTRA is still running, invisible.
            drop(app.remove_tray_by_id(crate::tray::ID));
        }
    };
    let updater = app
        .updater_builder()
        .pubkey(server.pubkey)
        .on_before_exit(goodbye)
        .endpoints(vec![endpoint])
        .and_then(|b| b.timeout(Duration::from_secs(30)).build())
        .map_err(|e| {
            tracing::warn!(target: "updates", "updater: {e}");
            "notConfigured".to_string()
        })?;
    let found = updater.check().await.map_err(|e| {
        tracing::warn!(target: "updates", "check failed: {e}");
        check_error(&e).to_string()
    })?;
    let available = found.as_ref().map(|u| Available {
        version: u.version.clone(),
        notes: u.body.clone().filter(|b| !b.trim().is_empty()),
        date: u.raw_json.get("pub_date").and_then(|d| d.as_str()).map(str::to_string),
    });
    tracing::info!(target: "updates", available = ?available.as_ref().map(|a| &a.version), "checked");
    *FOUND.lock() = found;
    Ok(available)
}

/// Why a check failed, for Settings: no connection, or the server answered
/// with something that is not a release for this PC (wrong or missing file).
fn check_error(e: &tauri_plugin_updater::Error) -> &'static str {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Reqwest(r) if r.is_connect() || r.is_timeout() => "network",
        // An answer that is not the manifest (a captive portal's page, a proxy's
        // error with a 200, a file published broken): the server's doing.
        E::Reqwest(r) if r.status().is_some() || r.is_decode() => "server",
        E::Reqwest(_) | E::Network(_) | E::Io(_) => "network",
        E::ReleaseNotFound | E::Serialization(_) | E::Semver(_) | E::UrlParse(_) => "server",
        E::TargetNotFound(_) | E::TargetsNotFound(_) => "noBuild",
        _ => "server",
    }
}

/// Asks the release server for a newer version. A check already running (the
/// 6-hourly one, say) is waited for, not refused: the button just takes a
/// moment longer. An install in progress is refused.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Available>, String> {
    if INSTALLING.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("busy".into());
    }
    let _busy = BUSY.lock().await;
    check(&app).await
}

/// Downloads the version found, checks its signature and installs it. On
/// Windows ASTRA exits here and the installer starts it again; on Linux the
/// AppImage is replaced and ASTRA restarts.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let _busy = BUSY.try_lock().map_err(|_| "busy".to_string())?;
    let mut update = FOUND.lock().clone().ok_or_else(|| "noUpdate".to_string())?;
    INSTALLING.store(true, std::sync::atomic::Ordering::Relaxed);
    let _done = Installing;
    // Already downloaded by the automatic update: installed straight away.
    let ready = READY.lock().take().filter(|(u, _)| u.version == update.version);
    if let Some((ready, bytes)) = ready {
        let _ = app.emit_to(crate::settings::LABEL, "astra://update", Progress::Installing);
        return install_now(&app, &ready, &bytes);
    }
    // The download gets its own limit (the check's 30 s would cut it short);
    // a download that stalls longer than this is given up, and can be retried.
    update.timeout = Some(DOWNLOAD_LIMIT);
    tracing::info!(target: "updates", version = %update.version, "installing");
    let emit = {
        let app = app.clone();
        move |p: Progress| {
            let _ = app.emit_to(crate::settings::LABEL, "astra://update", p);
        }
    };
    let mut done = 0u64;
    // Progress to Settings a few times a second, not once per chunk (hundreds
    // of events for a few MB made the window stutter on slower PCs).
    let mut told_at = std::time::Instant::now() - Duration::from_secs(1);
    update
        .download_and_install(
            |chunk, total| {
                done += chunk as u64;
                let finished = total.is_some_and(|t| done >= t);
                if finished || told_at.elapsed() >= Duration::from_millis(120) {
                    told_at = std::time::Instant::now();
                    emit(Progress::Downloading { done, total });
                }
            },
            || emit(Progress::Installing),
        )
        .await
        .map_err(|e| {
            // Whatever was said goodbye to before starting the installer
            // comes back: ASTRA is still running.
            crate::logging::reopen();
            let core = app.state::<Arc<AppCore>>().inner().clone();
            crate::notifications::resume(&app, &core);
            if app.tray_by_id(crate::tray::ID).is_none() {
                let (dnd, catalog) = (core.general.lock().do_not_disturb, core.catalog.lock().clone());
                if let Err(err) = crate::tray::build(&app, &catalog, dnd) {
                    tracing::warn!(target: "updates", %err, "tray icon not back");
                }
            }
            tracing::warn!(target: "updates", "install failed: {e}");
            match e {
                tauri_plugin_updater::Error::Minisign(_)
                | tauri_plugin_updater::Error::SignatureUtf8(_)
                | tauri_plugin_updater::Error::SignedVersionMismatch { .. } => "signature",
                tauri_plugin_updater::Error::Reqwest(_) | tauri_plugin_updater::Error::Network(_) => "network",
                _ => "install",
            }
            .to_string()
        })?;
    tracing::info!(target: "updates", "installed; restarting");
    app.restart();
}

/// Installs a downloaded version: on Windows ASTRA exits and the installer
/// starts it again; on Linux the AppImage is replaced and ASTRA restarts.
fn install_now(app: &AppHandle, update: &Update, bytes: &[u8]) -> Result<(), String> {
    tracing::info!(target: "updates", version = %update.version, "installing");
    if let Err(e) = update.install(bytes) {
        crate::logging::reopen();
        let core = app.state::<Arc<AppCore>>().inner().clone();
        crate::notifications::resume(app, &core);
        if app.tray_by_id(crate::tray::ID).is_none() {
            let (dnd, catalog) = (core.general.lock().do_not_disturb, core.catalog.lock().clone());
            if let Err(err) = crate::tray::build(app, &catalog, dnd) {
                tracing::warn!(target: "updates", %err, "tray icon not back");
            }
        }
        tracing::warn!(target: "updates", "install failed: {e}");
        return Err("install".into());
    }
    tracing::info!(target: "updates", "installed; restarting");
    app.restart();
}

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
    let used = astra_platform::inuse::read();
    is_quiet(away, false, false, !used.camera.is_empty() || !used.microphone.is_empty())
}

/// The rule itself. Where the system does not say how long the PC has been
/// idle, never by itself (the island has said there is a new version). A
/// call or a recording elsewhere shows as the camera or the microphone in use.
fn is_quiet(away: Option<Duration>, fullscreen: bool, recording: bool, camera_or_mic: bool) -> bool {
    away.is_some_and(|a| a >= QUIET_FOR) && !fullscreen && !recording && !camera_or_mic
}

/// Downloads `update` quietly (signature checked against ASTRA's key) for
/// the automatic update. Kept in memory until it is installed.
async fn download_quietly(update: Update) -> Result<(), String> {
    let mut update = update;
    update.timeout = Some(DOWNLOAD_LIMIT);
    tracing::info!(target: "updates", version = %update.version, "downloading in the background");
    let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| {
        tracing::warn!(target: "updates", "background download failed: {e}");
        "network".to_string()
    })?;
    tracing::info!(target: "updates", version = %update.version, bytes = bytes.len(), "downloaded; waiting for a quiet moment");
    *READY.lock() = Some((update, bytes));
    Ok(())
}

/// How long a download may take in all.
const DOWNLOAD_LIMIT: Duration = Duration::from_secs(20 * 60);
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
    // Sweeping %TEMP% can take a while on a slow disk: not on the UI thread.
    let sweeper = app.clone();
    let _ = std::thread::Builder::new()
        .name("astra-sweep".into())
        .spawn(move || sweep_old_downloads(&sweeper));
    if server().is_none() || !self_updating() {
        return;
    }
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_LOOK).await;
        let mut last: Option<std::time::SystemTime> = None;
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
                    if let Some((update, bytes)) = ready {
                        INSTALLING.store(true, std::sync::atomic::Ordering::Relaxed);
                        let _done = Installing;
                        // On success ASTRA restarts here; a failure keeps the
                        // version for Settings' «Instalar».
                        let _ = install_now(&app, &update, &bytes);
                    }
                }
            }
            let due = last.is_none_or(|t| t.elapsed().map_or(true, |e| e >= EVERY));
            if due && checking {
                if let Ok(_busy) = BUSY.try_lock() {
                    match check(&app).await {
                        Ok(found) => {
                            last = Some(std::time::SystemTime::now());
                            if let Some(found) = found {
                                if told.as_deref() != Some(found.version.as_str()) {
                                    tell(&app, &core, &found, auto);
                                    told = Some(found.version.clone());
                                }
                                let have = READY.lock().as_ref().map(|(u, _)| u.version.clone());
                                let update = FOUND.lock().clone();
                                if let (true, Some(update)) = (auto && have.as_deref() != Some(found.version.as_str()), update) {
                                    // A failed download is tried again at the next look.
                                    if download_quietly(update).await.is_err() {
                                        last = None;
                                    }
                                }
                            }
                        }
                        // No answer (a laptop whose Wi-Fi is not up yet at
                        // start): not a look that counts; the next nap tries
                        // again, not six hours from now. An answer that is
                        // wrong (a manifest not published, no build for this
                        // PC) counts: asking again in ten minutes changes nothing.
                        Err(e) if e == "network" => last = None,
                        Err(_) => last = Some(std::time::SystemTime::now()),
                    }
                }
            }
            // Short naps: the wall clock decides, so sleep is counted; a
            // version waiting to be installed looks for its moment every minute.
            let nap = if READY.lock().is_some() { 60 } else { 10 * 60 };
            tokio::time::sleep(Duration::from_secs(nap)).await;
        }
    });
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

/// The plugin leaves each downloaded installer in a temporary folder of its
/// own (`<name>-<version>-updater-…`): the ones from earlier updates go.
fn sweep_old_downloads(app: &AppHandle) {
    let prefix = format!("{}-", app.package_info().name);
    let Ok(dir) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(&prefix) && name.contains("-updater-") && entry.path().is_dir() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn hosts_are_read_from_https_addresses_only() {
        assert_eq!(
            url_host("https://github.com/jgr-ry/Astra/releases/latest/download/latest.json"),
            Some("github.com")
        );
        assert_eq!(url_host("http://example.com/latest.json"), None);
        assert_eq!(url_host("https:///x"), None);
    }

    #[test]
    fn the_shipped_server_file_reads() {
        // Empty until the release keys exist (tools/release/README.md).
        let s: Server = serde_json::from_str(include_str!("../updater.json").trim_start_matches('\u{feff}')).unwrap();
        assert!(s.pubkey.is_empty() || s.endpoint.starts_with("https://"));
    }
}
