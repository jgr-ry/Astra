//! iCloud (Settings › iPhone, and Today): the iCloud calendar's events on the
//! Today page, read over CalDAV from caldav.icloud.com with the user's Apple
//! ID and an app-specific password, and the iPhone's photos that iCloud for
//! Windows syncs, in Files (`recent`).
//!
//! The password is a secret (`icloud-password`: Windows' Credential Manager,
//! the Secret Service on Linux), read here just before a request and never
//! sent to a page, a log, the config or a backup. Requests go only to
//! `https://*.icloud.com` (`astra_core::icloud::allowed`), redirects included.
//! Read with the other calendars (`today`): every 15 minutes, sooner after a
//! network error; a wrong password stops the reading until it is connected
//! again (no point asking Apple every half minute).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use astra_core::config::{IcloudCalendar, IcloudCalendars};
use astra_core::icloud::{self, Discovery, Failure, Progress, Reply, Request};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::today::DayEvent;
use crate::AppCore;

/// The app-specific password's name in the secret store.
pub const SECRET: &str = "icloud-password";
/// The biggest reply read (a week of events is a few KB per event).
const MAX_REPLY: usize = 8 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);

/// iCloud said the password is wrong: not asked again until it is connected again.
static AUTH_FAILED: AtomicBool = AtomicBool::new(false);
/// How the last reading went, for Settings.
static LAST: Mutex<Last> = Mutex::new(Last {
    at: None,
    error: None,
    events: 0,
});

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Last {
    /// When it last read (Unix ms).
    at: Option<i64>,
    error: Option<String>,
    events: usize,
}

pub(crate) fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        // Followed by `astra_core::icloud` (same method and body, iCloud only).
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "network".to_string())
}

/// Sends one request with Basic authentication; the status, the Location
/// header and the body (capped).
pub(crate) async fn send(
    http: &reqwest::Client,
    req: &Request,
    user: &str,
    password: &str,
) -> Result<(u16, Option<String>, String), String> {
    if !icloud::allowed(&req.url) {
        return Err("icloudBad".into());
    }
    let method = reqwest::Method::from_bytes(req.method.as_bytes()).map_err(|_| "icloudBad".to_string())?;
    let mut resp = http
        .request(method, &req.url)
        .basic_auth(user, Some(password))
        .header("Depth", req.depth)
        .header("Content-Type", "application/xml; charset=utf-8")
        .header("Accept", "application/xml, text/xml")
        .body(req.body.clone())
        .send()
        .await
        .map_err(|_| "network".to_string())?;
    let status = resp.status().as_u16();
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let body = if matches!(status, 200 | 207) {
        let bytes = crate::today::read_capped(&mut resp, MAX_REPLY).await?;
        String::from_utf8(bytes).map_err(|_| "icloudBad".to_string())?
    } else {
        String::new()
    };
    Ok((status, location, body))
}

/// Steps 1–3 (`astra_core::icloud::Discovery`): the calendar home and its calendars.
async fn discover(user: &str, password: &str) -> Result<icloud::Discovered, String> {
    let http = client()?;
    let mut d = Discovery::new();
    let mut req = d.request();
    // Three steps and a few redirects at most.
    for _ in 0..(3 + 3 * icloud::MAX_REDIRECTS as usize) {
        let (status, location, body) = send(&http, &req, user, password).await?;
        match d.feed(status, location.as_deref(), &body).map_err(|f| failure(f, password))? {
            Progress::Next(next) => req = next,
            Progress::Done(found) => return Ok(found),
        }
    }
    Err("icloudBad".into())
}

/// A failure's code; a wrong password that is not shaped like Apple's
/// app-specific ones is most likely the Apple ID's own.
pub(crate) fn failure(f: Failure, password: &str) -> String {
    if f == Failure::Auth && !icloud::looks_like_app_password(password) {
        return "icloudNotAppPassword".into();
    }
    f.code().into()
}

/// One calendar's events in [from, to), following redirects (iCloud only).
async fn calendar_events(
    http: &reqwest::Client,
    url: &str,
    user: &str,
    password: &str,
    from: i64,
    to: i64,
) -> Result<Vec<astra_core::calendar::Event>, Failure> {
    let mut req = icloud::events_request(url, from, to);
    for _ in 0..=icloud::MAX_REDIRECTS {
        let (status, location, body) =
            send(http, &req, user, password).await.map_err(
                |e| {
                    if e == "network" {
                        Failure::Server
                    } else {
                        Failure::BadReply
                    }
                },
            )?;
        match icloud::classify(status, location.as_deref(), &req.url)? {
            Reply::Redirect(to_url) => req.url = to_url,
            Reply::Body => return icloud::upcoming(&body, from, to, 500, &crate::today::local),
        }
    }
    Err(Failure::BadRedirect)
}

pub(crate) fn password() -> Option<String> {
    astra_platform::secrets::read_secret(SECRET)
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn note(error: Option<String>, events: usize) {
    let mut last = LAST.lock();
    if error.is_none() {
        last.at = Some(now_ms());
        last.events = events;
    }
    last.error = error;
}

/// The chosen calendars' events in [from, to) for Today (`today`), each
/// with its calendar's name. Errors: "icloudAuth" (wrong password: the
/// events go), "icloudNoPassword", "network" (the last ones stay), "icloudBad".
pub async fn read(cfg: &IcloudCalendars, from: i64, to: i64) -> Result<Vec<DayEvent>, String> {
    if AUTH_FAILED.load(Ordering::Relaxed) {
        return Err("icloudAuth".into());
    }
    let Some(password) = tauri::async_runtime::spawn_blocking(password).await.ok().flatten() else {
        note(Some("icloudNoPassword".into()), 0);
        return Err("icloudNoPassword".into());
    };
    let http = client()?;
    let mut out = Vec::new();
    for cal in cfg.calendars.iter().filter(|c| c.on) {
        match calendar_events(&http, &cal.url, &cfg.account, &password, from, to).await {
            Ok(events) => out.extend(events.into_iter().map(|event| DayEvent {
                event,
                calendar: cal.name.clone(),
            })),
            // A calendar deleted on the iPhone: the others still count.
            Err(Failure::NotFound) => tracing::info!(target: "core", "an iCloud calendar is gone"),
            Err(f) => {
                let code = failure(f, &password);
                if f == Failure::Auth {
                    AUTH_FAILED.store(true, Ordering::Relaxed);
                }
                tracing::info!(target: "core", reason = %code, "iCloud calendar not read");
                note(Some(code.clone()), 0);
                return Err(code);
            }
        }
    }
    note(None, out.len());
    Ok(out)
}

/// The calendars found, with the user's earlier choices kept (new ones show).
fn merged(found: Vec<icloud::RemoteCalendar>, before: &[IcloudCalendar]) -> Vec<IcloudCalendar> {
    found
        .into_iter()
        .map(|c| IcloudCalendar {
            on: before.iter().find(|b| b.url == c.url).is_none_or(|b| b.on),
            url: c.url,
            name: c.name,
            color: c.color.unwrap_or_default(),
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connected {
    pub account: String,
    pub calendars: Vec<IcloudCalendar>,
}

fn core_of(app: &AppHandle) -> Arc<AppCore> {
    app.state::<Arc<AppCore>>().inner().clone()
}

/// «Conectar» › the page where app-specific passwords are made (account.apple.com).
#[tauri::command]
pub fn icloud_open_page() -> Result<(), String> {
    crate::setup::not_gated()?;
    astra_platform::open::open_url(icloud::APP_PASSWORDS_PAGE)
        .then_some(())
        .ok_or_else(|| "open".to_string())
}

/// «Conectar» › Guardar: checks the Apple ID and the app-specific password
/// with iCloud (finding the calendars), then keeps the password in the
/// system's secret store and turns the calendar on. Nothing of the password
/// comes back.
#[tauri::command]
pub async fn icloud_connect(app: AppHandle, account: String, password: String) -> Result<Connected, String> {
    crate::setup::not_gated()?;
    let account = icloud::apple_id(&account).ok_or("icloudBadId")?;
    let password = icloud::password(&password).ok_or("icloudNoPassword")?;
    let found = discover(&account, &password).await.inspect_err(|reason| {
        tracing::info!(target: "core", %reason, "iCloud turned the connection down");
    })?;
    let stored = password.clone();
    tauri::async_runtime::spawn_blocking(move || astra_platform::secrets::write_secret(SECRET, &stored))
        .await
        .map_err(|_| "keyStore".to_string())?
        .map_err(|_| "keyStore".to_string())?;
    AUTH_FAILED.store(false, Ordering::Relaxed);
    *LAST.lock() = Last {
        at: None,
        error: None,
        events: 0,
    };
    let core = core_of(&app);
    let before = core.general.lock().today.icloud.clone();
    let same = before.account.eq_ignore_ascii_case(&account);
    let calendars = merged(found.calendars, if same { &before.calendars } else { &[] });
    let next = IcloudCalendars {
        on: true,
        account: account.clone(),
        home: found.home,
        calendars: calendars.clone(),
    };
    crate::settings::change_general(&app, &core, move |g| g.today.icloud = next)?;
    tracing::info!(target: "core", calendars = calendars.len(), "iCloud calendar connected");
    crate::today::refresh();
    // Another account's contacts are not kept; this one's are read (if on).
    crate::contacts::apply(&core);
    Ok(Connected { account, calendars })
}

/// Finds the calendars again (one added on the iPhone), keeping the choices.
#[tauri::command]
pub async fn icloud_reload(app: AppHandle) -> Result<Vec<IcloudCalendar>, String> {
    crate::setup::not_gated()?;
    let core = core_of(&app);
    let before = core.general.lock().today.icloud.clone();
    if before.account.is_empty() {
        return Err("icloudNotConnected".into());
    }
    let password = tauri::async_runtime::spawn_blocking(password)
        .await
        .ok()
        .flatten()
        .ok_or("icloudNoPassword")?;
    let found = discover(&before.account, &password).await.inspect_err(|code| {
        if code == "icloudAuth" || code == "icloudNotAppPassword" {
            AUTH_FAILED.store(true, Ordering::Relaxed);
        }
    })?;
    AUTH_FAILED.store(false, Ordering::Relaxed);
    let calendars = merged(found.calendars, &before.calendars);
    let (home, list) = (found.home, calendars.clone());
    crate::settings::change_general(&app, &core, move |g| {
        g.today.icloud.home = home;
        g.today.icloud.calendars = list;
    })?;
    crate::today::refresh();
    Ok(calendars)
}

/// Disconnects: the password leaves the secret store and the calendar goes off.
#[tauri::command]
pub async fn icloud_disconnect(app: AppHandle) -> Result<(), String> {
    let _ = tauri::async_runtime::spawn_blocking(|| astra_platform::secrets::delete_secret(SECRET)).await;
    AUTH_FAILED.store(false, Ordering::Relaxed);
    *LAST.lock() = Last {
        at: None,
        error: None,
        events: 0,
    };
    let core = core_of(&app);
    crate::settings::change_general(&app, &core, |g| g.today.icloud = IcloudCalendars::default())?;
    tracing::info!(target: "core", "iCloud calendar disconnected");
    // The contacts kept with that account go too.
    crate::contacts::apply(&core);
    crate::today::refresh();
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IcloudStatus {
    /// The password is in the secret store.
    pub password: bool,
    /// When the calendars were last read (Unix ms).
    pub read_at: Option<i64>,
    /// Events read then.
    pub events: usize,
    /// Why the last reading failed.
    pub error: Option<String>,
    /// iCloud Photos: the folder watched now, if it is.
    pub photos_watching: Option<String>,
    /// The folder it would watch (chosen, found, or the most likely one).
    pub photos_folder: Option<String>,
    /// That folder is there (iCloud for Windows with Photos on).
    pub photos_found: bool,
}

/// How iCloud stands, for Settings › iPhone and Today.
#[tauri::command]
pub async fn icloud_status(core: State<'_, Arc<AppCore>>) -> Result<IcloudStatus, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let last = LAST.lock().clone();
        let folder = crate::recent::iphone_folder(&core);
        IcloudStatus {
            password: password().is_some(),
            read_at: last.at,
            events: last.events,
            error: last
                .error
                .or_else(|| AUTH_FAILED.load(Ordering::Relaxed).then(|| "icloudAuth".to_string())),
            photos_watching: crate::recent::iphone_watching().map(|p| p.display().to_string()),
            photos_found: folder.as_ref().is_some_and(|p| p.is_dir()),
            photos_folder: folder.map(|p| p.display().to_string()),
        }
    })
    .await
    .map_err(|_| "system".to_string())
}

/// «Elegir carpeta…»: the folder iCloud Photos syncs to, when it is not the
/// usual one. None if the dialog was cancelled.
#[tauri::command]
pub async fn icloud_photos_pick(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let core = core_of(&app);
    let title = core.catalog.lock().t("settings.apple.photosPickTitle", &[]);
    let window = app.get_webview_window(crate::settings::LABEL);
    let start = crate::recent::iphone_folder(&core).filter(|p| p.is_dir());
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
    crate::settings::change_general(&app, &core, move |g| g.iphone_photos_folder = kept)?;
    // `change_general` runs no apply hook: the watch moves to the new folder now.
    crate::recent::apply_iphone(&app, &core);
    tracing::info!(target: "core", "iPhone photos folder chosen");
    Ok(Some(chosen))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_kept_and_new_calendars_show() {
        let remote = |url: &str, name: &str| icloud::RemoteCalendar {
            url: url.into(),
            name: name.into(),
            color: Some("#34aadc".into()),
        };
        let before = vec![IcloudCalendar {
            url: "https://p1-caldav.icloud.com/1/calendars/work/".into(),
            name: "Trabajo".into(),
            color: String::new(),
            on: false,
        }];
        let list = merged(
            vec![
                remote("https://p1-caldav.icloud.com/1/calendars/home/", "Casa"),
                remote("https://p1-caldav.icloud.com/1/calendars/work/", "Trabajo (nuevo nombre)"),
            ],
            &before,
        );
        assert_eq!(list.len(), 2);
        assert!(list[0].on, "a new calendar shows");
        assert!(!list[1].on, "the user's choice stays");
        assert_eq!(list[1].name, "Trabajo (nuevo nombre)");
        assert_eq!(list[0].color, "#34aadc");
    }

    #[test]
    fn a_wrong_apple_id_password_is_told_apart() {
        assert_eq!(failure(Failure::Auth, "abcd-efgh-ijkl-mnop"), "icloudAuth");
        assert_eq!(failure(Failure::Auth, "MiContraseñaDeApple1"), "icloudNotAppPassword");
        assert_eq!(failure(Failure::Server, "x"), "network");
    }
}
