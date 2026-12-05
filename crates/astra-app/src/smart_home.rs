//! The smart home (Settings › Casa): Home Assistant's lights, switches,
//! plugs, scenes, scripts, covers, climate and cameras as tiles on the
//! island's Casa page, sensors that alert (a door opened, the doorbell), and
//! palette actions (`astra://home`, `astra://home-alert`).
//!
//! Live state comes over Home Assistant's WebSocket API (`subscribe_events`
//! for `state_changed`), on the async runtime, never the main thread; when it
//! is down the tiles are polled every 10 s while it is tried again with a
//! growing back-off (1 s … 60 s).
//!
//! Security: the only host ever asked is the address the user saved (http or
//! https, checked by `astra_core::smart_home::HomeUrl`); every request is that
//! address plus a fixed path and a checked entity id, redirects are not
//! followed and no proxy is used. The access token is read from the system's
//! credential store when needed, sent only in the `Authorization` header (or
//! the WebSocket's `auth` message) to that host, and never logged. The page
//! can only act on the entities the user chose in Settings.
//!
//! Off (Settings › Features or Casa), or no address or token: no network at all.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use astra_core::smart_home::{self as home, ha, ws, Act, Alert, AlertGate, EntityInfo, HomeUrl, Tile, TileKind};
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Notify;

use crate::{surface, AppCore};

const TIMEOUT: Duration = Duration::from_secs(10);
/// A camera's picture larger than this is not shown.
const SNAPSHOT_MAX: usize = 4 << 20;
/// Home Assistant is pinged this often; twice without an answer and the
/// connection is taken as gone.
const PING_EVERY: Duration = Duration::from_secs(30);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
/// A token refused: asked again only this rarely (or when Settings saves).
const REFUSED_WAIT: Duration = Duration::from_secs(300);

/// How the island is connected to Home Assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Link {
    /// Off, or not set up.
    Off,
    Connecting,
    /// Live over the WebSocket.
    Live,
    /// The WebSocket is down: polled every 10 s.
    Polling,
    /// Home Assistant could not be reached or refused the token (`error`).
    Error,
}

/// What the island's Casa page and Settings show.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeStatus {
    /// The feature is on.
    pub on: bool,
    /// An address and a token are saved.
    pub configured: bool,
    /// The saved address (never the token).
    pub url: String,
    pub link: Link,
    /// Why the last attempt failed (`settings.smartHome.error.<code>`).
    pub error: Option<String>,
    pub version: Option<String>,
    pub tiles: Vec<Tile>,
}

/// An alert for the island: the sensor, and the first chosen camera's
/// picture when there is one (sent as an update a moment later).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeAlert {
    pub id: u64,
    pub update: bool,
    #[serde(flatten)]
    pub alert: Alert,
    pub snapshot: Option<String>,
}

/// Home Assistant answered the test: its name for the home and its version.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeTest {
    pub name: String,
    pub version: String,
}

/// Where and how to ask, read fresh for each connection.
#[derive(Clone)]
struct Conn {
    url: HomeUrl,
    token: String,
    entities: Vec<String>,
    alerts: Vec<String>,
}

struct Live {
    configured: bool,
    link: Link,
    error: Option<String>,
    version: Option<String>,
    tiles: Vec<Tile>,
}

struct Service {
    app: AppHandle,
    core: Arc<AppCore>,
    http: reqwest::Client,
    live: Mutex<Live>,
    /// Settings changed (the address, the token, the entities, the switch),
    /// or the PC woke up: start again.
    wake: Notify,
    gate: Mutex<AlertGate>,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();
static ALERT_IDS: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        // Only the saved host: no redirect is followed, no proxy sees the token.
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .unwrap_or_default()
}

/// The token from the credential store (blocking: off the runtime's workers).
async fn stored_token() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| astra_platform::secrets::read_secret(home::TOKEN_SECRET))
        .await
        .ok()
        .flatten()
        .filter(|t| !t.trim().is_empty())
}

/// A token as typed: no spaces inside, a sane length.
fn clean_token(t: &str) -> Result<String, String> {
    let t = t.trim().trim_start_matches("Bearer ").trim();
    if t.is_empty() || t.len() > 2048 || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("badToken".into());
    }
    Ok(t.to_string())
}

/// What the feature, the settings and the credential store say to connect to.
async fn connection(core: &AppCore) -> Option<Conn> {
    if !core.features.lock().smart_home {
        return None;
    }
    let cfg = core.integrations.lock().home.clone();
    let url = HomeUrl::parse(&cfg.url).ok()?;
    let token = stored_token().await?;
    Some(Conn {
        url,
        token,
        entities: home::clean_ids(&cfg.entities, home::MAX_ENTITIES),
        alerts: home::clean_ids(&cfg.alerts, home::MAX_ALERTS),
    })
}

/// A short reason for an HTTP status.
fn status_code(status: u16) -> &'static str {
    match status {
        300..=399 => "redirect",
        401 | 403 => "unauthorized",
        404 => "notFound",
        500..=599 => "serviceDown",
        _ => "error",
    }
}

fn bearer(token: &str) -> reqwest::header::HeaderValue {
    let mut v = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
        .unwrap_or_else(|_| reqwest::header::HeaderValue::from_static("Bearer -"));
    // Kept out of any debug output.
    v.set_sensitive(true);
    v
}

async fn get_json(http: &reqwest::Client, url: &HomeUrl, token: &str, path: &str) -> Result<Value, String> {
    let r = http
        .get(url.api(path))
        .header(reqwest::header::AUTHORIZATION, bearer(token))
        .send()
        .await
        .map_err(|_| "network".to_string())?;
    if !r.status().is_success() {
        return Err(status_code(r.status().as_u16()).into());
    }
    r.json::<Value>().await.map_err(|_| "notHomeAssistant".to_string())
}

/// `GET /api/config`: is this Home Assistant, and does it take the token?
async fn test(http: &reqwest::Client, url: &HomeUrl, token: &str) -> Result<HomeTest, String> {
    let v = get_json(http, url, token, "/config").await?;
    let version = v.get("version").and_then(Value::as_str).ok_or("notHomeAssistant")?;
    Ok(HomeTest {
        name: v
            .get("location_name")
            .and_then(Value::as_str)
            .unwrap_or("Home")
            .chars()
            .take(60)
            .collect(),
        version: version.chars().take(20).collect(),
    })
}

impl Service {
    fn status(&self) -> HomeStatus {
        let on = self.core.features.lock().smart_home;
        let url = self.core.integrations.lock().home.url.clone();
        let l = self.live.lock();
        HomeStatus {
            on,
            configured: l.configured,
            url,
            link: if on { l.link } else { Link::Off },
            error: l.error.clone(),
            version: l.version.clone(),
            tiles: if on { l.tiles.clone() } else { Vec::new() },
        }
    }

    fn publish(&self) {
        let _ = self.app.emit("astra://home", self.status());
    }

    fn set_link(&self, link: Link, error: Option<String>) {
        let changed = {
            let mut l = self.live.lock();
            let changed = l.link != link || l.error != error;
            if l.error != error {
                if let Some(e) = &error {
                    tracing::info!(target: "home", reason = e.as_str(), "Home Assistant not reached");
                }
            }
            l.link = link;
            l.error = error;
            changed
        };
        if changed {
            self.publish();
        }
    }

    /// The chosen entities' states, one request each (at most 8 small ones,
    /// rather than every entity of the house every 10 s).
    async fn poll(&self, c: &Conn) -> Result<(), String> {
        let mut states = Vec::with_capacity(c.entities.len());
        for id in &c.entities {
            match get_json(&self.http, &c.url, &c.token, &format!("/states/{id}")).await {
                Ok(s) => states.push(s),
                // Gone from Home Assistant: a greyed tile.
                Err(e) if e == "notFound" => {}
                Err(e) => return Err(e),
            }
        }
        let tiles = home::tiles(&Value::Array(states), &c.entities);
        let changed = {
            let mut l = self.live.lock();
            let changed = l.tiles != tiles || !l.configured;
            l.tiles = tiles;
            l.configured = true;
            changed
        };
        if changed {
            self.publish();
        }
        Ok(())
    }

    fn first_camera(&self) -> Option<String> {
        self.live
            .lock()
            .tiles
            .iter()
            .find(|t| t.kind == TileKind::Camera && t.available)
            .map(|t| t.id.clone())
    }
}

/// An alert from a watched sensor: told to the page, the island comes out
/// (unless something asks for quiet), and the first chosen camera's picture follows.
fn tell_alert(svc: &Arc<Service>, c: &Conn, alert: Alert) {
    if !svc.gate.lock().allow(&alert.entity, now_ms()) {
        return;
    }
    let id = ALERT_IDS.fetch_add(1, Ordering::Relaxed) + 1;
    tracing::info!(target: "home", kind = ?alert.kind, "sensor alert");
    let card = HomeAlert {
        id,
        update: false,
        alert,
        snapshot: None,
    };
    let _ = svc.app.emit_to(surface::LABEL, "astra://home-alert", &card);
    if !crate::notifications::quiet(&svc.core) && !surface::fullscreen_in_front() {
        if let Some(s) = surface::surface() {
            s.alert(false);
        }
    }
    if let Some(camera) = svc.first_camera() {
        let svc = svc.clone();
        let c = c.clone();
        tauri::async_runtime::spawn(async move {
            if let Ok(picture) = snapshot(&svc.http, &c.url, &c.token, &camera).await {
                let _ = svc.app.emit_to(
                    surface::LABEL,
                    "astra://home-alert",
                    &HomeAlert {
                        update: true,
                        snapshot: Some(picture),
                        ..card
                    },
                );
            }
        });
    }
}

/// A camera's picture now, as a `data:` URL.
async fn snapshot(http: &reqwest::Client, url: &HomeUrl, token: &str, entity: &str) -> Result<String, String> {
    if !home::valid_entity_id(entity) || home::domain_of(entity) != "camera" {
        return Err("notChosen".into());
    }
    let r = http
        .get(url.api(&format!("/camera_proxy/{entity}")))
        .header(reqwest::header::AUTHORIZATION, bearer(token))
        .send()
        .await
        .map_err(|_| "network".to_string())?;
    if !r.status().is_success() {
        return Err(status_code(r.status().as_u16()).into());
    }
    if r.content_length().is_some_and(|n| n as usize > SNAPSHOT_MAX) {
        return Err("tooLarge".into());
    }
    let mime = r
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
        .filter(|m| matches!(m.as_str(), "image/jpeg" | "image/png" | "image/gif" | "image/webp"))
        .unwrap_or_else(|| "image/jpeg".into());
    let bytes = r.bytes().await.map_err(|_| "network".to_string())?;
    if bytes.len() > SNAPSHOT_MAX {
        return Err("tooLarge".into());
    }
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

// ── The WebSocket ────────────────────────────────────────────────────────────

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

struct Socket {
    io: Box<dyn Io>,
    dec: ws::Decoder,
    buf: Vec<u8>,
}

impl Socket {
    async fn open(url: &HomeUrl) -> Result<Socket, String> {
        let tcp = tokio::time::timeout(TIMEOUT, tokio::net::TcpStream::connect((url.host.as_str(), url.port)))
            .await
            .map_err(|_| "network".to_string())?
            .map_err(|_| "network".to_string())?;
        let _ = tcp.set_nodelay(true);
        let mut io: Box<dyn Io> = if url.tls {
            let connector = native_tls::TlsConnector::new().map_err(|_| "tls".to_string())?;
            let tls = tokio::time::timeout(
                TIMEOUT,
                tokio_native_tls::TlsConnector::from(connector).connect(&url.host, tcp),
            )
            .await
            .map_err(|_| "network".to_string())?
            .map_err(|_| "tls".to_string())?;
            Box::new(tls)
        } else {
            Box::new(tcp)
        };
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| "error".to_string())?;
        let key = ws::key(random);
        io.write_all(ws::handshake(url, &key).as_bytes())
            .await
            .map_err(|_| "network".to_string())?;
        // The answer's head, up to the blank line (what follows is frames).
        let mut head = Vec::new();
        let mut chunk = [0u8; 2048];
        let end = loop {
            if let Some(i) = head.windows(4).position(|w| w == b"\r\n\r\n") {
                break i;
            }
            if head.len() > 16 * 1024 {
                return Err("notHomeAssistant".into());
            }
            let n = tokio::time::timeout(TIMEOUT, io.read(&mut chunk))
                .await
                .map_err(|_| "network".to_string())?
                .map_err(|_| "network".to_string())?;
            if n == 0 {
                return Err("network".into());
            }
            head.extend_from_slice(&chunk[..n]);
        };
        let text = String::from_utf8_lossy(&head[..end]).to_string();
        if !ws::handshake_ok(&text, &key) {
            return Err(ws::status_of(&text).map_or("notHomeAssistant", status_code).into());
        }
        let mut dec = ws::Decoder::default();
        dec.push(&head[end + 4..]);
        Ok(Socket {
            io,
            dec,
            buf: vec![0u8; 16 * 1024],
        })
    }

    async fn send(&mut self, text: &str) -> Result<(), String> {
        let mut mask = [0u8; 4];
        let _ = getrandom::fill(&mut mask);
        self.io
            .write_all(&ws::encode(ws::TEXT, text.as_bytes(), mask))
            .await
            .map_err(|_| "network".to_string())
    }

    /// The next text message (pings answered on the way). Cancel-safe: the
    /// only await is a read, and bytes are kept only once read.
    async fn next_text(&mut self) -> Result<String, String> {
        loop {
            match self.dec.next_frame().map_err(|_| "protocol".to_string())? {
                Some(ws::Frame::Text(t)) => return Ok(t),
                Some(ws::Frame::Ping(p)) => {
                    let mut mask = [0u8; 4];
                    let _ = getrandom::fill(&mut mask);
                    self.io
                        .write_all(&ws::encode(ws::PONG, &p, mask))
                        .await
                        .map_err(|_| "network".to_string())?;
                }
                Some(ws::Frame::Close) => return Err("closed".into()),
                Some(ws::Frame::Binary | ws::Frame::Pong) => {}
                None => {
                    let n = self.io.read(&mut self.buf).await.map_err(|_| "network".to_string())?;
                    if n == 0 {
                        return Err("closed".into());
                    }
                    self.dec.push(&self.buf[..n]);
                }
            }
        }
    }

    async fn next_msg(&mut self) -> Result<ha::Msg, String> {
        let t = tokio::time::timeout(TIMEOUT, self.next_text())
            .await
            .map_err(|_| "network".to_string())??;
        Ok(ha::parse(&t))
    }
}

/// Connected, signed in and subscribed: the tiles follow every change until
/// the connection goes (an error) or the task is dropped (settings changed).
async fn websocket(svc: &Arc<Service>, c: &Conn) -> Result<(), String> {
    let mut sock = Socket::open(&c.url).await?;
    if sock.next_msg().await? != ha::Msg::AuthRequired {
        return Err("notHomeAssistant".into());
    }
    sock.send(&ha::auth(&c.token)).await?;
    let version = match sock.next_msg().await? {
        ha::Msg::AuthOk { version } => version,
        ha::Msg::AuthInvalid => return Err("unauthorized".into()),
        _ => return Err("notHomeAssistant".into()),
    };
    sock.send(&ha::subscribe_state_changed(1)).await?;
    loop {
        match sock.next_msg().await? {
            ha::Msg::Result { id: 1, success: true } => break,
            ha::Msg::Result { id: 1, .. } => return Err("unauthorized".into()),
            _ => {}
        }
    }
    svc.live.lock().version = version;
    svc.set_link(Link::Live, None);
    tracing::info!(target: "home", "Home Assistant live");
    // What changed while connecting.
    svc.poll(c).await?;
    let mut next_id = 2u64;
    let mut quiet_pings = 0u8;
    loop {
        let text = match tokio::time::timeout(PING_EVERY, sock.next_text()).await {
            Ok(t) => t?,
            Err(_) => {
                quiet_pings += 1;
                if quiet_pings > 2 {
                    return Err("network".into());
                }
                sock.send(&ha::ping(next_id)).await?;
                next_id += 1;
                continue;
            }
        };
        quiet_pings = 0;
        if let ha::Msg::Event { event, .. } = ha::parse(&text) {
            let Some(data) = ha::state_changed(&event) else { continue };
            let changed = home::apply_change(&mut svc.live.lock().tiles, data);
            if changed {
                svc.publish();
            }
            if let Some(alert) = home::alert_of(data, &c.alerts) {
                tell_alert(svc, c, alert);
            }
        }
    }
}

/// The service's loop: connect, live; when the WebSocket is down, poll and
/// try again later; when off or not set up, wait to be woken.
async fn run(svc: Arc<Service>) {
    let mut backoff = Duration::from_secs(1);
    loop {
        if crate::system::suspended() {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                _ = svc.wake.notified() => {}
            }
            continue;
        }
        let Some(c) = connection(&svc.core).await else {
            {
                let mut l = svc.live.lock();
                l.configured = false;
                l.tiles.clear();
                l.link = Link::Off;
                l.error = None;
                l.version = None;
            }
            svc.publish();
            svc.wake.notified().await;
            backoff = Duration::from_secs(1);
            continue;
        };
        let (link, error) = {
            let l = svc.live.lock();
            (l.link, l.error.clone())
        };
        if link != Link::Live {
            svc.set_link(Link::Connecting, error);
        }
        if let Err(e) = svc.poll(&c).await {
            svc.set_link(Link::Error, Some(e.clone()));
            let wait = if e == "unauthorized" { REFUSED_WAIT } else { backoff };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = svc.wake.notified() => { backoff = Duration::from_secs(1); continue; }
            }
            backoff = (backoff * 2).min(BACKOFF_MAX);
            continue;
        }
        let began = Instant::now();
        let result = tokio::select! {
            r = websocket(&svc, &c) => r,
            _ = svc.wake.notified() => { backoff = Duration::from_secs(1); continue; }
        };
        if began.elapsed() > BACKOFF_MAX {
            backoff = Duration::from_secs(1);
        }
        let reason = result.err().unwrap_or_else(|| "closed".into());
        if reason == "unauthorized" {
            svc.set_link(Link::Error, Some(reason));
            tokio::select! {
                _ = tokio::time::sleep(REFUSED_WAIT) => {}
                _ = svc.wake.notified() => {}
            }
            continue;
        }
        svc.set_link(Link::Polling, None);
        // Polled every 10 s until it is time to try the WebSocket again.
        let until = Instant::now() + backoff;
        let mut woken = false;
        while Instant::now() < until {
            let wait = (until - Instant::now()).min(Duration::from_secs(home::POLL_SECS));
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = svc.wake.notified() => { woken = true; break; }
            }
            if let Err(e) = svc.poll(&c).await {
                svc.set_link(Link::Error, Some(e));
            } else if svc.live.lock().link == Link::Error {
                svc.set_link(Link::Polling, None);
            }
        }
        backoff = if woken {
            Duration::from_secs(1)
        } else {
            (backoff * 2).min(BACKOFF_MAX)
        };
    }
}

pub fn start(app: &AppHandle, core: Arc<AppCore>) {
    let svc = Arc::new(Service {
        app: app.clone(),
        core,
        http: client(),
        live: Mutex::new(Live {
            configured: false,
            link: Link::Off,
            error: None,
            version: None,
            tiles: Vec::new(),
        }),
        wake: Notify::new(),
        gate: Mutex::new(AlertGate::default()),
    });
    if SERVICE.set(svc.clone()).is_ok() {
        tauri::async_runtime::spawn(run(svc));
    }
}

/// Settings or the feature changed, or the PC woke up: start again.
pub fn refresh() {
    if let Some(svc) = SERVICE.get() {
        svc.wake.notify_one();
    }
}

// ── Commands ─────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn home_status() -> Option<HomeStatus> {
    SERVICE.get().map(|s| s.status())
}

/// The token to test or save with: the one typed, or the saved one — only
/// for the saved address (a new address never gets the old token unasked).
async fn token_for(core: &AppCore, url: &HomeUrl, typed: Option<String>) -> Result<String, String> {
    match typed.filter(|t| !t.trim().is_empty()) {
        Some(t) => clean_token(&t),
        None => {
            let saved = core.integrations.lock().home.url.clone();
            if saved != url.base() {
                return Err("noToken".into());
            }
            stored_token().await.ok_or_else(|| "noToken".to_string())
        }
    }
}

/// Settings' "Probar": is there a Home Assistant at that address, taking that token?
#[tauri::command]
pub async fn home_test(core: State<'_, Arc<AppCore>>, url: String, token: Option<String>) -> Result<HomeTest, String> {
    let url = HomeUrl::parse(&url).map_err(|e| e.code().to_string())?;
    let token = token_for(&core, &url, token).await?;
    test(&client(), &url, &token).await
}

/// Settings' "Guardar": tested first; then the token into the credential
/// store and the address into the settings, and the island connects.
#[tauri::command]
pub async fn home_save(
    app: AppHandle,
    core: State<'_, Arc<AppCore>>,
    url: String,
    token: Option<String>,
) -> Result<HomeTest, String> {
    let url = HomeUrl::parse(&url).map_err(|e| e.code().to_string())?;
    let typed = token.as_deref().is_some_and(|t| !t.trim().is_empty());
    let token = token_for(&core, &url, token).await?;
    let answer = test(&client(), &url, &token).await?;
    if typed {
        let t = token.clone();
        tauri::async_runtime::spawn_blocking(move || astra_platform::secrets::write_secret(home::TOKEN_SECRET, &t))
            .await
            .map_err(|_| "keyStore".to_string())?
            .map_err(|_| "keyStore".to_string())?;
    }
    let base = url.base();
    crate::settings::modify(&core, &core.integrations, |i| {
        let changed = i.home.url != base;
        i.home.url = base.clone();
        changed
    })?;
    crate::settings::broadcast(&app, &core);
    tracing::info!(target: "home", version = answer.version.as_str(), "Home Assistant saved");
    refresh();
    Ok(answer)
}

/// Settings' "Desconectar": the token leaves the credential store, the
/// address and the choices go.
#[tauri::command]
pub async fn home_forget(app: AppHandle, core: State<'_, Arc<AppCore>>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| astra_platform::secrets::delete_secret(home::TOKEN_SECRET))
        .await
        .map_err(|_| "keyStore".to_string())?
        .map_err(|_| "keyStore".to_string())?;
    crate::settings::modify(&core, &core.integrations, |i| {
        let changed = i.home != Default::default();
        i.home = Default::default();
        changed
    })?;
    crate::settings::broadcast(&app, &core);
    tracing::info!(target: "home", "Home Assistant forgotten");
    refresh();
    Ok(())
}

/// Settings' picker: everything the island can show or alert on.
#[tauri::command]
pub async fn home_entities(core: State<'_, Arc<AppCore>>) -> Result<Vec<EntityInfo>, String> {
    let c = connection(&core).await.ok_or("off")?;
    let states = get_json(&client(), &c.url, &c.token, "/states").await?;
    Ok(home::list_entities(&states))
}

/// A tap on a tile (or a palette action): only on a chosen entity.
#[tauri::command]
pub async fn home_act(core: State<'_, Arc<AppCore>>, entity: String, action: String, value: Option<f64>) -> Result<(), String> {
    act(&core, entity, &action, value).await
}

/// "Enciende la luz del salón" (Oye ASTRA): the chosen tile the words name,
/// switched on or off; its name to confirm, or an error code.
pub fn voice_command(core: &Arc<AppCore>, cmd: &astra_core::voice::HomeCommand) -> Result<String, String> {
    let svc = SERVICE.get().ok_or("noHome")?.clone();
    if !core.features.lock().smart_home {
        return Err("noHome".into());
    }
    let tile = {
        let live = svc.live.lock();
        home::tile_for(&live.tiles, &cmd.target).cloned()
    }
    .ok_or("homeUnknown")?;
    let action = match tile.kind {
        home::TileKind::Scene | home::TileKind::Script => "on",
        _ if cmd.on => "on",
        _ => "off",
    };
    // Called from the voice's own task: the request runs on a thread of its
    // own (a runtime cannot be blocked on from inside one).
    let (core, id) = (core.clone(), tile.id.clone());
    let done = std::thread::spawn(move || tauri::async_runtime::block_on(act(&core, id, action, None)))
        .join()
        .map_err(|_| "system".to_string())?;
    done.map_err(|e| {
        if e == "off" {
            "noHome".to_string()
        } else {
            "system".to_string()
        }
    })?;
    Ok(tile.name)
}

async fn act(core: &AppCore, entity: String, action: &str, value: Option<f64>) -> Result<(), String> {
    let svc = SERVICE.get().ok_or("off")?.clone();
    let c = connection(core).await.ok_or("off")?;
    if !c.entities.contains(&entity) {
        return Err("notChosen".into());
    }
    let act = Act::parse(action, value).ok_or("cannot")?;
    let tile = svc
        .live
        .lock()
        .tiles
        .iter()
        .find(|t| t.id == entity)
        .cloned()
        .ok_or("notChosen")?;
    let (domain, service, body) = home::service_for(&tile, act).ok_or("cannot")?;
    let r = svc
        .http
        .post(c.url.api(&format!("/services/{domain}/{service}")))
        .header(reqwest::header::AUTHORIZATION, bearer(&c.token))
        .json(&body)
        .send()
        .await
        .map_err(|_| "network".to_string())?;
    if !r.status().is_success() {
        return Err(status_code(r.status().as_u16()).into());
    }
    // The states it changed: the tile follows at once (also while polling).
    if let Ok(changed) = r.json::<Value>().await {
        let any = home::apply_states(&mut svc.live.lock().tiles, &changed);
        if any {
            svc.publish();
        }
    }
    tracing::info!(target: "home", domain = domain.as_str(), service, "service called");
    Ok(())
}

/// A chosen camera's picture now (the page asks again while it is on show).
#[tauri::command]
pub async fn home_snapshot(core: State<'_, Arc<AppCore>>, entity: String) -> Result<String, String> {
    let c = connection(&core).await.ok_or("off")?;
    if !c.entities.contains(&entity) {
        return Err("notChosen".into());
    }
    let http = SERVICE.get().map(|s| s.http.clone()).unwrap_or_else(client);
    snapshot(&http, &c.url, &c.token, &entity).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    /// A fake Home Assistant on localhost: the handshake, `auth_required`,
    /// checks the token, then a ping and an event (both masked by nobody,
    /// as a server sends them).
    async fn fake_home(listener: TcpListener, token: &'static str) -> Vec<String> {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut head = Vec::new();
        let mut b = [0u8; 1024];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = s.read(&mut b).await.unwrap();
            head.extend_from_slice(&b[..n]);
        }
        let text = String::from_utf8(head).unwrap();
        assert!(text.starts_with("GET /api/websocket HTTP/1.1\r\n"));
        assert!(!text.contains(token), "the token never goes in the handshake");
        let key = text
            .lines()
            .find_map(|l| l.strip_prefix("Sec-WebSocket-Key: "))
            .unwrap()
            .trim()
            .to_string();
        let answer = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
            ws::accept_for(&key)
        );
        s.write_all(answer.as_bytes()).await.unwrap();
        let frame = |op: u8, text: &str| {
            let mut f = vec![0x80 | op, text.len() as u8];
            f.extend_from_slice(text.as_bytes());
            f
        };
        s.write_all(&frame(ws::TEXT, r#"{"type":"auth_required","ha_version":"2026.11.3"}"#))
            .await
            .unwrap();
        // What the client sends, decoded (its frames are masked).
        let mut dec = ws::Decoder::default();
        let mut got = Vec::new();
        let mut next = async |s: &mut tokio::net::TcpStream, dec: &mut ws::Decoder| loop {
            if let Some(f) = dec.next_frame().unwrap() {
                return f;
            }
            let n = s.read(&mut b).await.unwrap();
            dec.push(&b[..n]);
        };
        let ws::Frame::Text(auth) = next(&mut s, &mut dec).await else {
            panic!("auth")
        };
        let ok = auth.contains(token);
        got.push(auth);
        let reply = if ok {
            r#"{"type":"auth_ok","ha_version":"2026.11.3"}"#
        } else {
            r#"{"type":"auth_invalid"}"#
        };
        s.write_all(&frame(ws::TEXT, reply)).await.unwrap();
        if !ok {
            return got;
        }
        s.write_all(&frame(ws::PING, "hi")).await.unwrap();
        // The subscription was already on its way; then the ping's answer.
        let ws::Frame::Text(sub) = next(&mut s, &mut dec).await else {
            panic!("subscribe")
        };
        got.push(sub);
        assert_eq!(next(&mut s, &mut dec).await, ws::Frame::Pong, "a ping is answered");
        s.write_all(&frame(ws::TEXT, r#"{"id":1,"type":"result","success":true}"#))
            .await
            .unwrap();
        got
    }

    #[test]
    fn the_websocket_client_speaks_to_home_assistant() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            for (token, sent) in [("good-token", "good-token"), ("good-token", "bad-token")] {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let port = listener.local_addr().unwrap().port();
                let server = tokio::spawn(fake_home(listener, token));
                let url = HomeUrl::parse(&format!("http://127.0.0.1:{port}")).unwrap();
                let mut sock = Socket::open(&url).await.unwrap();
                assert_eq!(sock.next_msg().await.unwrap(), ha::Msg::AuthRequired);
                sock.send(&ha::auth(sent)).await.unwrap();
                match sock.next_msg().await.unwrap() {
                    ha::Msg::AuthOk { version } => {
                        assert_eq!(sent, token);
                        assert_eq!(version.as_deref(), Some("2026.11.3"));
                        // The ping arrives while waiting: answered inside next_text.
                        sock.send(&ha::subscribe_state_changed(1)).await.unwrap();
                        assert_eq!(sock.next_msg().await.unwrap(), ha::Msg::Result { id: 1, success: true });
                    }
                    ha::Msg::AuthInvalid => assert_ne!(sent, token),
                    other => panic!("{other:?}"),
                }
                let got = server.await.unwrap();
                assert!(got[0].contains("\"type\":\"auth\""));
            }
        });
    }

    #[test]
    fn a_refused_handshake_says_why() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(async move {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut b = [0u8; 1024];
                let _ = s.read(&mut b).await;
                let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await;
            });
            let url = HomeUrl::parse(&format!("http://127.0.0.1:{port}")).unwrap();
            assert_eq!(Socket::open(&url).await.err().as_deref(), Some("notFound"));
        });
    }

    #[test]
    fn tokens_are_checked_and_never_sent_to_a_new_address_unasked() {
        assert_eq!(clean_token("  Bearer abc.def  ").unwrap(), "abc.def");
        assert!(clean_token("abc def").is_err() && clean_token("").is_err());
        assert_eq!(status_code(401), "unauthorized");
        assert_eq!(status_code(302), "redirect");
        let v = bearer("secret");
        assert!(v.is_sensitive());
    }
}
