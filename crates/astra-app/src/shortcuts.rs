//! iPhone Shortcuts → the island (`astra_core::shortcuts` has the rules and
//! their tests). Off by default (Settings › Features, and the iPhone page);
//! on, a small HTTP listener on the PC's home-network addresses only — one
//! per address, never 0.0.0.0 — on a random port kept in
//! `state/shortcuts.json`, that takes `POST /push` with the pairing token
//! (OS keyring) and shows what came: a note with Copy, a link with Open
//! (opened only after a click), or text put on the PC's clipboard.
//!
//! Plain HTTP, because an iOS Shortcut cannot trust a self-signed
//! certificate: the token crosses the home Wi-Fi unencrypted, which Settings
//! says. It only lets someone on that network show a note in the island:
//! nothing is ever run, no file is taken, links wait for a click.
//!
//! The same listener serves the island on the phone (`remote`, under
//! `/r`, with its own secret) while that is on, and the iPhone's own
//! endpoints (`crate::iphone`: its Focus, «Abrir en el PC», its battery;
//! «Oye Siri» `/do`; the clipboard both ways, Reminders, notes;
//! `crate::upload`: «Mandar al PC», files streamed to disk — each with its
//! own switch, with this token): it runs while any is on.
//!
//! Off means off: no socket is open.

use std::collections::BTreeSet;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use astra_core::qr;
use astra_core::shortcuts::{self, Endpoint, Head, Limiter, Push, Reject};
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::{Request, Response, StatusCode};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;

use crate::{surface, AppCore};

const TOKEN_SECRET: &str = "shortcuts-token";
const STATE_FILE: &str = "shortcuts.json";
/// Connections at once (a Shortcut makes one).
const MAX_CONNECTIONS: usize = 8;
/// The addresses are looked at again this often (Wi-Fi changed, the PC woke).
const RECHECK: Duration = Duration::from_secs(20);

/// Something an iPhone sent, as the island shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pushed {
    pub id: String,
    #[serde(flatten)]
    pub push: Push,
    /// From «Abrir en el PC» (the iPhone's share sheet), not `/push`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub handoff: bool,
    /// The text was longer and was cut (`iphone::MAX_TEXT`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

/// How the listener stands, for Settings.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutsStatus {
    pub on: bool,
    pub port: u16,
    /// One URL per home-network address listened on.
    pub urls: Vec<String>,
    /// Why it is not listening: "network" (no home network), "port", "keyStore".
    pub error: Option<String>,
}

/// What Settings shows to set the Shortcut up.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutsSetup {
    pub url: Option<String>,
    /// `http://<address>:<port>`, for the iPhone's own paths (`/focus`…).
    pub base: Option<String>,
    pub token: Option<String>,
    pub url_qr: Option<QrView>,
    pub token_qr: Option<QrView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QrView {
    pub size: usize,
    /// An SVG path in module units.
    pub path: String,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
struct Saved {
    port: u16,
}

static GENERATION: AtomicU64 = AtomicU64::new(0);
static RUN: Mutex<Option<watch::Sender<bool>>> = Mutex::new(None);
static STATUS: Mutex<Option<ShortcutsStatus>> = Mutex::new(None);
static TOKEN: Mutex<Option<String>> = Mutex::new(None);
static LIMITER: Mutex<Option<Limiter>> = Mutex::new(None);
/// «Mandar al PC» sends a share's files one request each: its own, larger
/// count (wrong tokens still lock out through `LIMITER`).
static UPLOADS: Mutex<Option<Limiter>> = Mutex::new(None);
/// Uploads per minute: from one address, and from all.
const UPLOADS_PER_MINUTE: (u32, u32) = (120, 240);
/// How long a connection may last, unless its request asks for more (a file).
const CONNECTION: Duration = Duration::from_secs(30);
/// The last text or link on show, for Copy and Open (by its id).
static LAST: Mutex<Option<Pushed>> = Mutex::new(None);
static START: OnceLock<Instant> = OnceLock::new();

pub(crate) fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn status() -> ShortcutsStatus {
    STATUS.lock().clone().unwrap_or_default()
}

pub(crate) fn emit(app: &AppHandle) {
    let _ = app.emit("astra://shortcuts", status());
}

fn state_file(core: &AppCore) -> PathBuf {
    core.paths.state.join(STATE_FILE)
}

fn random_port() -> u16 {
    let mut b = [0u8; 2];
    let _ = getrandom::fill(&mut b);
    let span = (shortcuts::PORTS.end() - shortcuts::PORTS.start()) as u32 + 1;
    shortcuts::PORTS.start() + (u16::from_le_bytes(b) as u32 % span) as u16
}

/// The port kept from before, or a new random one (kept).
fn port(core: &AppCore, fresh: bool) -> u16 {
    let path = state_file(core);
    if !fresh {
        let saved: Option<Saved> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
        if let Some(s) = saved.filter(|s| shortcuts::PORTS.contains(&s.port)) {
            return s.port;
        }
    }
    let port = random_port();
    let _ = std::fs::create_dir_all(&core.paths.state);
    let _ = astra_core::backup::write_atomic(&path, &serde_json::to_vec(&Saved { port }).unwrap_or_default());
    port
}

fn new_token() -> Option<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).ok()?;
    Some(shortcuts::token_from(&b))
}

/// The token kept in the keyring as `name`, or a new one (saved there). Blocks.
pub(crate) fn token_or_new(name: &str) -> Result<String, String> {
    if let Some(t) = astra_platform::secrets::read_secret(name).filter(|t| shortcuts::valid_token(t)) {
        return Ok(t);
    }
    let t = new_token().ok_or("keyStore")?;
    astra_platform::secrets::write_secret(name, &t).map_err(|_| "keyStore".to_string())?;
    Ok(t)
}

/// A new token in the keyring as `name` (the old one stops working). Blocks.
pub(crate) fn renew_token(name: &str) -> Result<String, String> {
    let t = new_token().ok_or("keyStore")?;
    astra_platform::secrets::write_secret(name, &t).map_err(|_| "keyStore".to_string())?;
    Ok(t)
}

/// `http://<address>:<port>` for each address listened on.
pub(crate) fn bases() -> Vec<String> {
    status()
        .urls
        .iter()
        .map(|u| u.strip_suffix(shortcuts::PATH).unwrap_or(u).to_string())
        .collect()
}

/// Whether the Shortcuts token is needed: `/push` or any of the iPhone's own.
fn wants_token(core: &AppCore) -> bool {
    let push = core.features.lock().shortcuts;
    push || core.general.lock().iphone.any()
}

/// The PC's home-network addresses (IPv4 private ranges).
fn home_addresses() -> BTreeSet<IpAddr> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .map(|i| i.ip())
        .filter(|ip| ip.is_ipv4() && shortcuts::is_home_network(*ip))
        .collect()
}

/// Starts or stops listening, as Settings asks (Shortcuts or the island on
/// the phone: either keeps it open).
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let sc_on = wants_token(core);
    let remote_on = core.features.lock().remote;
    let on = sc_on || remote_on;
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if let Some(stop) = RUN.lock().take() {
        let _ = stop.send(true);
        tracing::info!(target: "phone", "shortcuts: stopped");
    }
    LAST.lock().take();
    TOKEN.lock().take();
    crate::remote::set_secret(None);
    if !on {
        *STATUS.lock() = None;
        emit(app);
        return;
    }
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        let tokens = tauri::async_runtime::spawn_blocking(move || -> Result<(Option<String>, Option<String>), String> {
            let sc = if sc_on { Some(token_or_new(TOKEN_SECRET)?) } else { None };
            let remote = if remote_on {
                Some(token_or_new(crate::remote::SECRET)?)
            } else {
                None
            };
            Ok((sc, remote))
        })
        .await
        .unwrap_or(Err("keyStore".into()));
        if GENERATION.load(Ordering::SeqCst) != generation {
            return;
        }
        let (token, remote) = match tokens {
            Ok(t) => t,
            Err(e) => {
                *STATUS.lock() = Some(ShortcutsStatus {
                    error: Some(e),
                    ..Default::default()
                });
                emit(&app);
                return;
            }
        };
        *TOKEN.lock() = token;
        crate::remote::set_secret(remote);
        *LIMITER.lock() = Some(Limiter::new());
        *UPLOADS.lock() = Some(Limiter::with_limits(UPLOADS_PER_MINUTE.0, UPLOADS_PER_MINUTE.1));
        let (tx, rx) = watch::channel(false);
        {
            let mut run = RUN.lock();
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            *run = Some(tx);
        }
        supervise(app, core, rx).await;
    });
}

/// Listens on every home-network address, again whenever they change.
async fn supervise(app: AppHandle, core: Arc<AppCore>, mut stop: watch::Receiver<bool>) {
    let mut port = port(&core, false);
    let mut retried = false;
    loop {
        let addresses = home_addresses();
        // The island on the phone over HTTPS: a server certificate for these
        // addresses (the same port tells TLS from plain HTTP).
        let wants_tls = core.features.lock().remote && core.general.lock().remote_https;
        let tls = if wants_tls && !addresses.is_empty() {
            let (core2, ips) = (core.clone(), addresses.iter().copied().collect::<Vec<_>>());
            match tauri::async_runtime::spawn_blocking(move || crate::remote::tls_for(&core2, &ips)).await {
                Ok(Ok(a)) => Some(Arc::new(a)),
                Ok(Err(e)) => {
                    tracing::warn!(target: "phone", error = %e, "remote: no certificate: plain HTTP only");
                    None
                }
                Err(_) => None,
            }
        } else {
            None
        };
        crate::remote::set_secure(tls.is_some());
        let (inner_tx, inner_rx) = watch::channel(false);
        let mut bound = Vec::new();
        let mut in_use = false;
        for ip in &addresses {
            match tokio::net::TcpListener::bind(SocketAddr::new(*ip, port)).await {
                Ok(l) => {
                    tauri::async_runtime::spawn(serve(app.clone(), core.clone(), l, tls.clone(), inner_rx.clone()));
                    bound.push(*ip);
                }
                Err(e) => {
                    in_use |= e.kind() == std::io::ErrorKind::AddrInUse;
                    tracing::info!(target: "phone", error = %e, "shortcuts: cannot listen on one address");
                }
            }
        }
        // The port taken by something else: another one, once.
        if bound.is_empty() && in_use && !retried {
            retried = true;
            port = self::port(&core, true);
            continue;
        }
        let error = match (bound.is_empty(), in_use) {
            (false, _) => None,
            (true, true) => Some("port".to_string()),
            (true, false) => Some("network".to_string()),
        };
        tracing::info!(target: "phone", port, addresses = bound.len(), "shortcuts: listening");
        *STATUS.lock() = Some(ShortcutsStatus {
            on: !bound.is_empty(),
            port,
            urls: bound.iter().map(|ip| shortcuts::url(*ip, port)).collect(),
            error,
        });
        emit(&app);
        loop {
            tokio::select! {
                _ = stop.changed() => {
                    let _ = inner_tx.send(true);
                    return;
                }
                _ = tokio::time::sleep(RECHECK) => {
                    if home_addresses() != addresses {
                        let _ = inner_tx.send(true);
                        break;
                    }
                }
            }
        }
    }
}

pub(crate) type Body = Full<Bytes>;

/// When a connection is closed: `CONNECTION` after it opened, later once a
/// request that may take long (a file) has passed its checks.
#[derive(Clone)]
pub(crate) struct Deadline(Arc<AtomicU64>);

impl Deadline {
    fn new() -> Self {
        Deadline(Arc::new(AtomicU64::new(now_ms() + CONNECTION.as_millis() as u64)))
    }

    /// At least `by` from now.
    pub(crate) fn extend(&self, by: Duration) {
        self.0.fetch_max(now_ms() + by.as_millis() as u64, Ordering::SeqCst);
    }

    async fn passed(&self) {
        loop {
            let left = self.0.load(Ordering::SeqCst).saturating_sub(now_ms());
            if left == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(left.min(1000))).await;
        }
    }
}

pub(crate) fn reply(status: u16, body: serde_json::Value) -> Response<Body> {
    let mut r = Response::new(Full::new(Bytes::from(serde_json::to_vec(&body).unwrap_or_default())));
    *r.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
    r.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/json"),
    );
    r
}

pub(crate) fn refuse(r: Reject) -> Response<Body> {
    reply(r.status(), serde_json::json!({ "ok": false, "error": r.word() }))
}

fn refuse_for(r: Reject, endpoint: Endpoint) -> Response<Body> {
    reply(r.status(), serde_json::json!({ "ok": false, "error": r.word_for(endpoint) }))
}

async fn serve(
    app: AppHandle,
    core: Arc<AppCore>,
    listener: tokio::net::TcpListener,
    tls: Option<Arc<tokio_native_tls::TlsAcceptor>>,
    mut stop: watch::Receiver<bool>,
) {
    let slots = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    loop {
        let accepted = tokio::select! {
            _ = stop.changed() => break,
            a = listener.accept() => a,
        };
        let Ok((tcp, from)) = accepted else { continue };
        // Only from the home network: anything else is closed at once.
        if !shortcuts::is_home_network(from.ip()) {
            continue;
        }
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let (app, core, mut stop, tls) = (app.clone(), core.clone(), stop.clone(), tls.clone());
        tauri::async_runtime::spawn(async move {
            let _slot = slot;
            let deadline = Deadline::new();
            let ip = from.ip();
            // TLS starts with a handshake record (0x16); anything else is plain HTTP.
            let secure = match &tls {
                Some(_) => {
                    let mut first = [0u8; 1];
                    match tokio::time::timeout(Duration::from_secs(10), tcp.peek(&mut first)).await {
                        Ok(Ok(1)) => first[0] == 0x16,
                        _ => return,
                    }
                }
                None => false,
            };
            let builder = {
                let mut b = hyper::server::conn::http1::Builder::new();
                b.timer(hyper_util::rt::TokioTimer::new())
                    .header_read_timeout(Duration::from_secs(10))
                    .keep_alive(false);
                b
            };
            let until = deadline.clone();
            let service = hyper::service::service_fn(move |req| {
                let (app, core, deadline) = (app.clone(), core.clone(), deadline.clone());
                async move { Ok::<_, std::convert::Infallible>(route(&app, &core, ip, req, secure, &deadline).await) }
            });
            if secure {
                let Some(acceptor) = tls else { return };
                let stream = match tokio::time::timeout(Duration::from_secs(10), acceptor.accept(tcp)).await {
                    Ok(Ok(s)) => s,
                    _ => return,
                };
                let conn = builder.serve_connection(hyper_util::rt::TokioIo::new(stream), service);
                tokio::select! {
                    _ = conn => {}
                    _ = stop.changed() => {}
                    _ = until.passed() => {}
                }
            } else {
                let conn = builder.serve_connection(hyper_util::rt::TokioIo::new(tcp), service);
                tokio::select! {
                    _ = conn => {}
                    _ = stop.changed() => {}
                    _ = until.passed() => {}
                }
            }
        });
    }
}

async fn route(
    app: &AppHandle,
    core: &Arc<AppCore>,
    ip: IpAddr,
    req: Request<Incoming>,
    secure: bool,
    deadline: &Deadline,
) -> Response<Body> {
    if !shortcuts::is_home_network(ip) {
        return refuse(Reject::Forbidden);
    }
    // The island on the phone: its own secret, its own limits.
    let path = req.uri().path();
    if path == astra_core::remote::PREFIX || path.starts_with(&format!("{}/", astra_core::remote::PREFIX)) {
        return crate::remote::handle(app, core, ip, req, secure).await;
    }
    // Each endpoint has its own switch: one that is off does not exist.
    let Some(endpoint) = Endpoint::of_path(path).filter(|e| crate::iphone::enabled(core, *e)) else {
        return refuse(Reject::NotFound);
    };
    let allowed = if endpoint == Endpoint::Upload {
        let locked = LIMITER.lock().as_ref().is_none_or(|l| l.locked(ip, now_ms()));
        !locked && UPLOADS.lock().as_mut().is_some_and(|l| l.allow(ip, now_ms()))
    } else {
        LIMITER.lock().as_mut().is_some_and(|l| l.allow(ip, now_ms()))
    };
    if !allowed {
        return refuse(Reject::TooMany);
    }
    let token = TOKEN.lock().clone().unwrap_or_default();
    let header = |name: hyper::header::HeaderName| req.headers().get(name).and_then(|v| v.to_str().ok());
    let head = Head {
        method: req.method().as_str(),
        path: req.uri().path(),
        authorization: header(hyper::header::AUTHORIZATION),
        content_length: header(hyper::header::CONTENT_LENGTH).and_then(|v| v.trim().parse().ok()),
    };
    if let Err(r) = shortcuts::check_head_for(&head, &token) {
        if r == Reject::Unauthorized {
            if let Some(l) = LIMITER.lock().as_mut() {
                l.failed(ip, now_ms());
            }
            tracing::info!(target: "phone", "shortcuts: a request with a wrong token");
        }
        return refuse_for(r, endpoint);
    }
    // A file: streamed to disk, never read whole here.
    if endpoint == Endpoint::Upload {
        return crate::upload::handle(app, core, req, deadline).await;
    }
    let body = match tokio::time::timeout(
        Duration::from_secs(10),
        Limited::new(req.into_body(), endpoint.max_body()).collect(),
    )
    .await
    {
        Ok(Ok(b)) => b.to_bytes(),
        Ok(Err(_)) => return refuse_for(Reject::TooLarge, endpoint),
        Err(_) => return refuse_for(Reject::BadRequest, endpoint),
    };
    if endpoint != Endpoint::Push {
        return match crate::iphone::take(app, core, endpoint, &body).await {
            Ok(answer) => reply(200, answer),
            Err(r) => refuse_for(r, endpoint),
        };
    }
    let push = match shortcuts::parse_body(&body) {
        Ok(p) => p,
        Err(r) => return refuse(r),
    };
    match take(app, core, push).await {
        Ok(()) => reply(200, serde_json::json!({ "ok": true })),
        Err(e) => reply(500, serde_json::json!({ "ok": false, "error": e })),
    }
}

fn random_id() -> String {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// What came: on the clipboard (then said), or shown in the island.
pub(crate) async fn take(app: &AppHandle, core: &Arc<AppCore>, push: Push) -> Result<(), String> {
    show(app, core, push, false, false).await
}

/// What came, from `/push` or (`handoff`) «Abrir en el PC»; `cut`: text
/// that was cut to fit.
pub(crate) async fn show(app: &AppHandle, core: &Arc<AppCore>, push: Push, handoff: bool, cut: bool) -> Result<(), String> {
    if let Push::Clipboard(text) = &push {
        if !crate::input::write_text(app, text.clone()).await? {
            return Err("clipboard".into());
        }
    }
    let kind = match &push {
        Push::Text(_) => "text",
        Push::Link(_) => "link",
        Push::Clipboard(_) => "clipboard",
    };
    // What arrived is never logged, only its kind.
    tracing::info!(target: "phone", kind, "shortcuts: received");
    let pushed = Pushed {
        id: random_id(),
        push,
        handoff,
        cut,
    };
    *LAST.lock() = Some(pushed.clone());
    let _ = app.emit_to(surface::LABEL, "astra://shortcut", &pushed);
    if !crate::notifications::quiet(core) && !surface::fullscreen_in_front() {
        if let Some(s) = surface::surface() {
            s.alert(false);
        }
    }
    Ok(())
}

pub(crate) fn qr_of(text: &str) -> Option<QrView> {
    qr::encode(text.as_bytes()).map(|q| QrView {
        size: q.size,
        path: q.svg_path(),
    })
}

// ── Commands ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn shortcuts_status() -> ShortcutsStatus {
    status()
}

/// The URL and the token (with their QR codes), for Settings.
#[tauri::command]
pub fn shortcuts_setup() -> ShortcutsSetup {
    let url = status().urls.first().cloned();
    let token = TOKEN.lock().clone();
    ShortcutsSetup {
        url_qr: url.as_deref().and_then(qr_of),
        token_qr: token.as_deref().and_then(qr_of),
        base: bases().into_iter().next(),
        url,
        token,
    }
}

/// A new token: the old one stops working (the Shortcut needs the new one).
#[tauri::command]
pub async fn shortcuts_new_token(app: AppHandle) -> Result<(), String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !wants_token(&core) {
        return Err("off".into());
    }
    let t = tauri::async_runtime::spawn_blocking(|| renew_token(TOKEN_SECRET))
        .await
        .map_err(|_| "keyStore".to_string())??;
    *TOKEN.lock() = Some(t);
    tracing::info!(target: "phone", "shortcuts: new token");
    emit(&app);
    Ok(())
}

/// Copies the URL, the token, the URL of one of the iPhone's own (`focus`,
/// `open`, `battery`, `upload`, `do`, `clipboard`, `clipboardGet`,
/// `reminders`, `notesPending`, `notesDone`) or (`body:<action>`) the JSON
/// body of a «Oye Siri» action (Settings; the page never writes the clipboard).
#[tauri::command]
pub async fn shortcuts_copy_setup(app: AppHandle, what: String) -> Result<(), String> {
    let own = |e: Endpoint| bases().into_iter().next().map(|b| format!("{b}{}", e.path()));
    let text = match what.as_str() {
        "url" => status().urls.first().cloned(),
        "token" => TOKEN.lock().clone(),
        "focus" => own(Endpoint::Focus),
        "open" => own(Endpoint::Open),
        "battery" => own(Endpoint::Battery),
        "do" => own(Endpoint::Do),
        "clipboard" => own(Endpoint::Clipboard),
        "clipboardGet" => own(Endpoint::ClipboardGet),
        "reminders" => own(Endpoint::Reminders),
        "notesPending" => own(Endpoint::NotesPending),
        "notesDone" => own(Endpoint::NotesDone),
        "upload" => own(Endpoint::Upload),
        w => w
            .strip_prefix("body:")
            .and_then(astra_core::siri::action_named)
            .map(astra_core::siri::body_for),
    }
    .ok_or("gone")?;
    if crate::input::write_text(&app, text).await? {
        Ok(())
    } else {
        Err("clipboard".into())
    }
}

/// Copies the text on show in the island.
#[tauri::command]
pub async fn shortcuts_copy(app: AppHandle, id: String) -> Result<(), String> {
    let text = match &*LAST.lock() {
        Some(p) if p.id == id => p.push.value().to_string(),
        _ => return Err("gone".into()),
    };
    if crate::input::write_text(&app, text).await? {
        Ok(())
    } else {
        Err("clipboard".into())
    }
}

/// Opens the link on show, after the user clicked Open (http/https only:
/// checked when it arrived and again here).
#[tauri::command]
pub fn shortcuts_open(id: String) -> Result<(), String> {
    let link = match &*LAST.lock() {
        Some(Pushed {
            id: pid,
            push: Push::Link(l),
            ..
        }) if *pid == id => l.clone(),
        _ => return Err("gone".into()),
    };
    let link = shortcuts::safe_link(&link).ok_or("invalid")?;
    if astra_platform::open::open_url(&link) {
        Ok(())
    } else {
        Err("system".into())
    }
}
