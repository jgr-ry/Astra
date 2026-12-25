//! Phone ↔ PC with LocalSend (ADR 0015). Off by default (Settings › Features);
//! on, this PC is a LocalSend device on the home network: it announces itself
//! (multicast 224.0.0.167:53317), answers on HTTPS 53317 with a certificate of
//! its own, asks before taking anything (Accept or Decline in the drop, and an
//! optional PIN), saves into Downloads\ASTRA and never opens what arrives. The
//! Files page sends its files to a phone the same way.
//!
//! TLS is the system's (schannel on Windows, OpenSSL on Linux, through
//! native-tls, like the rest of ASTRA). It cannot pin a certificate during the
//! handshake, so when sending, each connection's certificate is checked against
//! the fingerprint the phone announced right after the handshake, before a
//! single request goes over it (`Link`).
//!
//! Off means off: no socket is open, nothing is announced.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_core::phone::{self, Accepted, DeviceInfo, FileMeta, Offer, Refusal};
use astra_core::recent::RecentFile;
use base64::Engine;
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use parking_lot::Mutex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio::net::UdpSocket;
use tokio::sync::{oneshot, watch};

use crate::{surface, AppCore};

/// Where received files go, inside Downloads.
const FOLDER: &str = "ASTRA";
const CERT_FILE: &str = "phone-cert.der";
const KEY_SECRET: &str = "phone-key";
const PIN_SECRET: &str = "phone-pin";
/// A device not heard from for this long is forgotten.
const PEER_TTL: Duration = Duration::from_secs(10 * 60);
/// An accepted transfer with nothing arriving for this long is given up.
const IDLE: Duration = Duration::from_secs(120);
/// At most this many connections at once.
const MAX_CONNECTIONS: usize = 32;
/// Connections from one address at once (a phone uses a few).
const MAX_PER_ADDRESS: usize = 6;
/// A `register` is a device's card: a few hundred bytes.
const MAX_REGISTER: usize = 16 * 1024;
/// Devices remembered at most (the oldest go first).
const MAX_PEERS: usize = 64;
/// A request's body must keep arriving: this long without a byte and it goes.
const STALLED: Duration = Duration::from_secs(30);
/// Wrong PINs from anywhere in a minute before every device waits.
const PIN_FAILS_GLOBAL: usize = 10;
/// Announcements are repeated: one datagram is easily lost (as LocalSend does).
const BURST: [u64; 3] = [100, 500, 2000];

// ── What the drop and Settings see ────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    pub name: String,
    pub size: u64,
    pub kind: String,
}

/// What the phone view of the drop shows.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Activity {
    /// A device wants to send files: Accept or Decline.
    Offer {
        id: String,
        from: String,
        model: Option<String>,
        files: Vec<FileView>,
        count: usize,
        total: u64,
    },
    /// A text message (shown, never acted on).
    Message {
        id: String,
        from: String,
        text: String,
    },
    Receiving {
        id: String,
        from: String,
        count: usize,
        done: usize,
        bytes: u64,
        total: u64,
    },
    Received {
        from: String,
        count: usize,
        /// Offered but not saved (failed their check, or cancelled).
        missed: usize,
        /// The first file, to show it in its folder.
        path: Option<String>,
    },
    Sending {
        id: String,
        to: String,
        count: usize,
        done: usize,
        bytes: u64,
        total: u64,
        /// Waiting for the phone to accept.
        waiting: bool,
    },
    Sent {
        to: String,
        count: usize,
    },
    /// `reason`: rejected, busy, pin, tooMany, identity, network, cancelled, failed.
    Failed {
        reason: String,
        to: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PhonePayload {
    /// Listening and announced.
    pub on: bool,
    /// How phones see this PC.
    pub name: String,
    /// Why it could not start: "port" (in use), "certificate", "network".
    pub error: Option<String>,
    pub activity: Option<Activity>,
    /// Where received files go.
    pub folder: Option<String>,
    /// A PIN is asked for.
    pub pin: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerView {
    pub id: String,
    pub name: String,
    pub model: Option<String>,
    pub kind: Option<String>,
}

// ── State ─────────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct Me {
    info: DeviceInfo,
    /// The client side of TLS (sending), with this PC's certificate, built
    /// once per start.
    connector: tokio_native_tls::TlsConnector,
}

struct Running {
    stop: watch::Sender<bool>,
    me: Me,
}

#[derive(Debug, Clone)]
struct Peer {
    info: DeviceInfo,
    ip: IpAddr,
    port: u16,
    seen: Instant,
}

enum Upload {
    Waiting,
    Busy,
    Done,
    Failed,
}

struct Wanted {
    token: String,
    meta: FileMeta,
    state: Upload,
}

struct Session {
    id: String,
    ip: IpAddr,
    from: String,
    files: HashMap<String, Wanted>,
    bytes: u64,
    total: u64,
    saved: Vec<PathBuf>,
    last: Instant,
    cancelled: Arc<AtomicBool>,
}

static RUN: Mutex<Option<Running>> = Mutex::new(None);
static STATUS: Mutex<Option<String>> = Mutex::new(None);
static ACTIVITY: Mutex<Option<Activity>> = Mutex::new(None);
static PEERS: Mutex<Vec<Peer>> = Mutex::new(Vec::new());
static DECIDE: Mutex<Option<(String, oneshot::Sender<bool>)>> = Mutex::new(None);
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static SENDING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static PIN: Mutex<Option<String>> = Mutex::new(None);
static TRIES: Mutex<Vec<(IpAddr, u32, Instant)>> = Mutex::new(Vec::new());
/// Every wrong PIN of the last minute, whatever the address (many addresses
/// on the network cannot share out the guesses).
static PIN_FAILS: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
/// Names being written right now in the receiving folder.
static RESERVED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// Bumped by each `apply`: a start that finds it changed gives up.
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// One start at a time (the port is bound by one of them only).
static STARTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Wakes the announcer (an announcement burst now).
static ANNOUNCE: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// Files dropped on the island (the surface window's own drag-and-drop):
/// with the Files page's, the only ones that may be sent.
static DROPPED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// The device files were last sent to (its fingerprint): a file dropped on
/// the island goes there while it is around.
static LAST_SENT: Mutex<Option<String>> = Mutex::new(None);

fn emit(app: &AppHandle) {
    let p = payload();
    let _ = app.emit_to(surface::LABEL, "astra://phone", p.clone());
    let _ = app.emit_to(crate::settings::LABEL, "astra://phone", p);
}

fn payload() -> PhonePayload {
    let run = RUN.lock();
    PhonePayload {
        on: run.is_some(),
        name: run.as_ref().map(|r| r.me.info.alias.clone()).unwrap_or_default(),
        error: STATUS.lock().clone(),
        activity: ACTIVITY.lock().clone(),
        folder: folder().map(|p| p.display().to_string()),
        pin: PIN.lock().is_some(),
    }
}

fn set_activity(app: &AppHandle, a: Option<Activity>) {
    *ACTIVITY.lock() = a;
    emit(app);
}

fn folder() -> Option<PathBuf> {
    // A system without a Downloads folder set up: the usual place.
    astra_platform::folders::downloads()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .map(|d| d.join(FOLDER))
}

fn random_id() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The SHA-256 of a certificate (DER), as LocalSend writes it.
pub fn fingerprint(der: &[u8]) -> String {
    Sha256::digest(der).iter().map(|b| format!("{b:02X}")).collect()
}

pub(crate) fn pem(label: &str, der: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for line in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).unwrap_or_default());
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

/// The PC's own name.
pub(crate) fn pc_name() -> String {
    let n = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    let n = n.trim();
    if n.is_empty() {
        "ASTRA".to_string()
    } else {
        n.to_string()
    }
}

// ── Identity ──────────────────────────────────────────────────────────────────

/// This PC's certificate and key: made once, the key in the system's secret
/// store, the certificate (public) in ASTRA's state folder.
fn identity(core: &AppCore) -> Result<(Vec<u8>, Vec<u8>), String> {
    let path = core.paths.state.join(CERT_FILE);
    let cert = std::fs::read(&path).ok();
    let key = astra_platform::secrets::read_secret(KEY_SECRET)
        .and_then(|k| base64::engine::general_purpose::STANDARD.decode(k.trim()).ok());
    if let (Some(cert), Some(key)) = (cert, key) {
        if native_tls::Identity::from_pkcs8(pem("CERTIFICATE", &cert).as_bytes(), pem("PRIVATE KEY", &key).as_bytes()).is_ok() {
            return Ok((cert, key));
        }
        tracing::warn!(target: "phone", "the saved certificate cannot be used: a new one is made");
    }
    let made = astra_platform::certificate::self_signed("ASTRA")?;
    astra_platform::secrets::write_secret(
        KEY_SECRET,
        &base64::engine::general_purpose::STANDARD.encode(&made.key_pkcs8_der),
    )
    .map_err(|_| "keyStore".to_string())?;
    astra_core::backup::write_atomic(&path, &made.cert_der).map_err(|_| "disk".to_string())?;
    tracing::info!(target: "phone", "certificate made");
    Ok((made.cert_der, made.key_pkcs8_der))
}

// ── Start and stop ────────────────────────────────────────────────────────────

/// At start, and when Features or the name change.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let on = core.features.lock().phone;
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    stop(app);
    if on {
        let (app, core) = (app.clone(), core.clone());
        tauri::async_runtime::spawn(async move {
            // After any start still under way (it lets the port go when it
            // sees it is not the latest).
            let _one_at_a_time = STARTING.lock().await;
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            if let Err(e) = start(&app, &core, generation).await {
                tracing::warn!(target: "phone", error = %e, "not started");
                *STATUS.lock() = Some(e);
                emit(&app);
            }
        });
    } else {
        *STATUS.lock() = None;
        emit(app);
    }
}

fn stop(app: &AppHandle) {
    let Some(run) = RUN.lock().take() else { return };
    let _ = run.stop.send(true);
    if let Some(s) = SESSION.lock().take() {
        s.cancelled.store(true, Ordering::Relaxed);
    }
    if let Some(c) = SENDING.lock().take() {
        c.store(true, Ordering::Relaxed);
    }
    DECIDE.lock().take();
    PEERS.lock().clear();
    *ACTIVITY.lock() = None;
    tracing::info!(target: "phone", "stopped");
    emit(app);
}

async fn start(app: &AppHandle, core: &Arc<AppCore>, generation: u64) -> Result<(), String> {
    let core2 = core.clone();
    let (cert, key) = tauri::async_runtime::spawn_blocking(move || identity(&core2))
        .await
        .map_err(|_| "certificate".to_string())?
        .map_err(|e| {
            tracing::warn!(target: "phone", error = %e, "no certificate");
            "certificate".to_string()
        })?;
    let (cert_pem, key_pem) = (pem("CERTIFICATE", &cert), pem("PRIVATE KEY", &key));
    let tls_identity =
        native_tls::Identity::from_pkcs8(cert_pem.as_bytes(), key_pem.as_bytes()).map_err(|_| "certificate".to_string())?;
    let mut acceptor = native_tls::TlsAcceptor::builder(tls_identity);
    acceptor.min_protocol_version(Some(native_tls::Protocol::Tlsv12));
    // Schannel signs TLS 1.3 handshakes with RSA-PSS, which a key imported
    // this way cannot do: TLS 1.2 (ECDHE, AES-GCM) on Windows.
    #[cfg(windows)]
    acceptor.max_protocol_version(Some(native_tls::Protocol::Tlsv12));
    let acceptor = tokio_native_tls::TlsAcceptor::from(acceptor.build().map_err(|_| "certificate".to_string())?);

    let client_identity =
        native_tls::Identity::from_pkcs8(cert_pem.as_bytes(), key_pem.as_bytes()).map_err(|_| "certificate".to_string())?;
    let mut connector = native_tls::TlsConnector::builder();
    connector
        .identity(client_identity)
        // Self-signed, as every LocalSend device: the fingerprint is checked instead.
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .min_protocol_version(Some(native_tls::Protocol::Tlsv12));
    #[cfg(windows)]
    connector.max_protocol_version(Some(native_tls::Protocol::Tlsv12));
    let connector = tokio_native_tls::TlsConnector::from(connector.build().map_err(|_| "certificate".to_string())?);

    let listener = tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, phone::PORT)))
        .await
        .map_err(|e| {
            tracing::warn!(target: "phone", error = %e, "port 53317 is taken");
            "port".to_string()
        })?;

    let name = {
        let n = core.general.lock().phone_name.clone();
        if n.is_empty() {
            pc_name()
        } else {
            n
        }
    };
    let info = DeviceInfo {
        alias: name,
        version: phone::VERSION.into(),
        device_model: Some(if cfg!(windows) { "Windows" } else { "Linux" }.into()),
        device_type: Some("desktop".into()),
        fingerprint: fingerprint(&cert),
        port: Some(phone::PORT),
        protocol: Some("https".into()),
        download: false,
        announce: None,
    };
    *PIN.lock() = tauri::async_runtime::spawn_blocking(|| astra_platform::secrets::read_secret(PIN_SECRET))
        .await
        .ok()
        .flatten()
        .filter(|p| phone::valid_pin(p));
    let (stop_tx, stop_rx) = watch::channel(false);
    let me = Me { info, connector };
    let sockets = Arc::new(Mutex::new(Vec::new()));
    {
        let mut run = RUN.lock();
        // Switched off (or the name changed) while this was starting: the
        // listener goes with this function, nothing is announced.
        if GENERATION.load(Ordering::SeqCst) != generation || !core.features.lock().phone {
            tracing::info!(target: "phone", "start given up: switched off meanwhile");
            return Ok(());
        }
        *run = Some(Running {
            stop: stop_tx,
            me: me.clone(),
        });
    }
    sweep_parts();
    *STATUS.lock() = None;
    tracing::info!(target: "phone", name = %me.info.alias, "listening on 53317");
    emit(app);

    tauri::async_runtime::spawn(serve(
        app.clone(),
        core.clone(),
        listener,
        acceptor,
        me.clone(),
        stop_rx.clone(),
    ));
    tauri::async_runtime::spawn(discovery(me, sockets, stop_rx));
    Ok(())
}

// ── Discovery (multicast) ─────────────────────────────────────────────────────

/// The IPv4 addresses of this PC's network interfaces (not loopback, not
/// link-local: no LocalSend device is there).
fn interfaces() -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified() => Some(v4),
            _ => None,
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A UDP socket on the multicast group, on one interface (a socket sends on
/// one interface only, so there is one per interface).
fn multicast_socket(interface: Ipv4Addr) -> std::io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let group = Ipv4Addr::from(phone::GROUP);
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    #[cfg(unix)]
    s.set_reuse_port(true)?;
    s.bind(&SocketAddr::from(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, phone::PORT)).into())?;
    s.join_multicast_v4(&group, &interface)?;
    s.set_multicast_if_v4(&interface)?;
    s.set_multicast_loop_v4(true)?;
    s.set_multicast_ttl_v4(1)?;
    s.set_nonblocking(true)?;
    UdpSocket::from_std(s.into())
}

fn group() -> SocketAddr {
    SocketAddr::from(SocketAddrV4::new(Ipv4Addr::from(phone::GROUP), phone::PORT))
}

async fn discovery(me: Me, sockets: Arc<Mutex<Vec<Arc<UdpSocket>>>>, mut stop: watch::Receiver<bool>) {
    let mut bound: Vec<Ipv4Addr> = Vec::new();
    // Each socket's reader ends with this (when the interfaces change).
    let (mut rebind_tx, _) = watch::channel(false);
    let mut first = true;
    loop {
        let now = interfaces();
        if now != bound {
            let _ = rebind_tx.send(true);
            let (tx, rx) = watch::channel(false);
            rebind_tx = tx;
            let mut fresh = Vec::new();
            for ip in &now {
                match multicast_socket(*ip) {
                    Ok(s) => {
                        let s = Arc::new(s);
                        fresh.push(s.clone());
                        tauri::async_runtime::spawn(listen(s, me.clone(), stop.clone(), rx.clone()));
                    }
                    Err(e) => tracing::debug!(target: "phone", %ip, error = %e, "no multicast on this interface"),
                }
            }
            tracing::info!(target: "phone", interfaces = fresh.len(), "multicast");
            *sockets.lock() = fresh;
            bound = now;
            ANNOUNCE.notify_one();
        }
        if first {
            first = false;
            ANNOUNCE.notify_one();
        }
        tokio::select! {
            _ = stop.changed() => break,
            _ = ANNOUNCE.notified() => announce(&me, &sockets).await,
            // A new Wi-Fi, a cable plugged in: looked at again every minute.
            _ = tokio::time::sleep(Duration::from_secs(60)) => {}
        }
        if *stop.borrow() {
            break;
        }
    }
    let _ = rebind_tx.send(true);
    sockets.lock().clear();
}

async fn announce(me: &Me, sockets: &Arc<Mutex<Vec<Arc<UdpSocket>>>>) {
    let mut msg = me.info.clone();
    msg.announce = Some(true);
    let Ok(bytes) = serde_json::to_vec(&msg) else { return };
    let mut waited = 0;
    for at in BURST {
        tokio::time::sleep(Duration::from_millis(at - waited)).await;
        waited = at;
        let list = sockets.lock().clone();
        for s in list {
            let _ = s.send_to(&bytes, group()).await;
        }
    }
}

async fn listen(socket: Arc<UdpSocket>, me: Me, mut stop: watch::Receiver<bool>, mut rebind: watch::Receiver<bool>) {
    let mut buf = vec![0u8; 65536];
    let mut answered: HashMap<IpAddr, Instant> = HashMap::new();
    let mut errors = 0;
    loop {
        let got = tokio::select! {
            _ = stop.changed() => return,
            _ = rebind.changed() => return,
            got = socket.recv_from(&mut buf) => got,
        };
        let (n, from) = match got {
            Ok(x) => {
                errors = 0;
                x
            }
            Err(_) => {
                // Windows reports an ICMP error of an earlier send on the next receive.
                errors += 1;
                if errors > 10 {
                    return;
                }
                continue;
            }
        };
        let Ok(info) = serde_json::from_slice::<DeviceInfo>(&buf[..n]) else {
            continue;
        };
        if info.fingerprint == me.info.fingerprint {
            continue;
        }
        let port = info.port.unwrap_or(phone::PORT);
        let announce = info.announce == Some(true);
        remember(from.ip(), port, info);
        // Answered by multicast (the protocol's fallback): the device then
        // registers with this PC over HTTPS. At most once a second per device.
        if announce && answered.get(&from.ip()).is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            if answered.len() > 256 {
                answered.retain(|_, t| t.elapsed() <= Duration::from_secs(1));
            }
            answered.insert(from.ip(), Instant::now());
            let mut msg = me.info.clone();
            msg.announce = Some(false);
            if let Ok(bytes) = serde_json::to_vec(&msg) {
                let _ = socket.send_to(&bytes, group()).await;
            }
        }
    }
}

fn clip(s: &mut String, max: usize) {
    if s.len() > max {
        *s = s.chars().take(max).collect();
    }
}

fn remember(ip: IpAddr, port: u16, mut info: DeviceInfo) {
    // Anyone on the network can send these: kept small and few.
    clip(&mut info.alias, 64);
    clip(&mut info.version, 16);
    clip(&mut info.fingerprint, 128);
    for field in [&mut info.device_model, &mut info.device_type, &mut info.protocol] {
        if let Some(v) = field.as_mut() {
            clip(v, 64);
        }
    }
    let mut peers = PEERS.lock();
    peers.retain(|p| p.info.fingerprint != info.fingerprint && p.seen.elapsed() < PEER_TTL);
    if peers.len() >= MAX_PEERS {
        if let Some(oldest) = peers.iter().enumerate().min_by_key(|(_, p)| p.seen).map(|(i, _)| i) {
            peers.remove(oldest);
        }
    }
    peers.push(Peer {
        info,
        ip,
        port,
        seen: Instant::now(),
    });
}

// ── The HTTPS server ──────────────────────────────────────────────────────────

type Body = Full<Bytes>;

fn reply(status: StatusCode, body: impl Into<Bytes>) -> Response<Body> {
    let mut r = Response::new(Full::new(body.into()));
    *r.status_mut() = status;
    r
}

fn json<T: Serialize>(value: &T) -> Response<Body> {
    let mut r = reply(StatusCode::OK, serde_json::to_vec(value).unwrap_or_default());
    r.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/json"),
    );
    r
}

async fn serve(
    app: AppHandle,
    core: Arc<AppCore>,
    listener: tokio::net::TcpListener,
    acceptor: tokio_native_tls::TlsAcceptor,
    me: Me,
    mut stop: watch::Receiver<bool>,
) {
    let slots = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    let per_address: Arc<Mutex<HashMap<IpAddr, usize>>> = Arc::new(Mutex::new(HashMap::new()));
    loop {
        let accepted = tokio::select! {
            _ = stop.changed() => break,
            a = listener.accept() => a,
        };
        let Ok((tcp, from)) = accepted else {
            // Out of sockets, say: a breath, not a busy loop.
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        // One address cannot take every connection (and keep the phones out).
        let Some(mine) = Taken::new(&per_address, from.ip()) else {
            continue;
        };
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let (acceptor, app, core, me, mut stop) = (acceptor.clone(), app.clone(), core.clone(), me.clone(), stop.clone());
        tauri::async_runtime::spawn(async move {
            let _slot = slot;
            let _mine = mine;
            let tls = match tokio::time::timeout(Duration::from_secs(10), acceptor.accept(tcp)).await {
                Ok(Ok(tls)) => tls,
                _ => return,
            };
            let ip = from.ip();
            let service = hyper::service::service_fn(move |req| {
                let (app, core, me) = (app.clone(), core.clone(), me.clone());
                async move { Ok::<_, std::convert::Infallible>(route(&app, &core, &me, ip, req).await) }
            });
            let conn = hyper::server::conn::http1::Builder::new()
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(Duration::from_secs(15))
                .serve_connection(hyper_util::rt::TokioIo::new(tls), service);
            tokio::select! {
                _ = conn => {}
                _ = stop.changed() => {}
            }
        });
    }
    tracing::info!(target: "phone", "server stopped");
}

/// A connection counted against its address while it lives.
struct Taken {
    counts: Arc<Mutex<HashMap<IpAddr, usize>>>,
    ip: IpAddr,
}

impl Taken {
    fn new(counts: &Arc<Mutex<HashMap<IpAddr, usize>>>, ip: IpAddr) -> Option<Taken> {
        let mut c = counts.lock();
        let n = c.entry(ip).or_insert(0);
        if *n >= MAX_PER_ADDRESS {
            return None;
        }
        *n += 1;
        Some(Taken {
            counts: counts.clone(),
            ip,
        })
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        let mut c = self.counts.lock();
        if let Some(n) = c.get_mut(&self.ip) {
            *n -= 1;
            if *n == 0 {
                c.remove(&self.ip);
            }
        }
    }
}

/// A JSON body of at most `limit` bytes that arrives in reasonable time (a
/// connection that announces a body and never sends it does not hold its
/// place for ever).
async fn read_json<T: serde::de::DeserializeOwned>(body: Incoming, limit: usize) -> Option<T> {
    let collected = tokio::time::timeout(Duration::from_secs(15), Limited::new(body, limit).collect())
        .await
        .ok()?
        .ok()?;
    serde_json::from_slice(&collected.to_bytes()).ok()
}

/// Returns once `flag` is set (polled: it is a plain atomic).
async fn until(flag: &AtomicBool) {
    while !flag.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// A `.part` file removed if it is not kept (the transfer failed, was
/// cancelled, or its connection was dropped when the feature went off).
struct Part {
    path: PathBuf,
    keep: bool,
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// `.part` files left behind by an ASTRA that stopped mid-transfer.
fn sweep_parts() {
    let Some(dir) = folder() else { return };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with(".astra-") && name.ends_with(".part") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

async fn route(app: &AppHandle, core: &Arc<AppCore>, me: &Me, ip: IpAddr, req: Request<Incoming>) -> Response<Body> {
    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();
    let Some(endpoint) = path.strip_prefix(phone::API) else {
        return reply(StatusCode::NOT_FOUND, "");
    };
    match (req.method().clone(), endpoint) {
        (Method::POST, "register") => {
            if let Some(info) = read_json::<DeviceInfo>(req.into_body(), MAX_REGISTER).await {
                let port = info.port.unwrap_or(phone::PORT);
                if info.fingerprint != me.info.fingerprint {
                    remember(ip, port, info);
                }
            }
            json(&answer(me))
        }
        (Method::GET, "info") => json(&answer(me)),
        (Method::POST, "prepare-upload") => prepare(app, core, ip, &query, req.into_body()).await,
        (Method::POST, "upload") => upload(app, core, ip, &query, req.into_body()).await,
        (Method::POST, "cancel") => {
            let id = phone::query_param(&query, "sessionId").unwrap_or_default();
            let mine = SESSION.lock().as_ref().is_some_and(|s| s.id == id && s.ip == ip);
            if mine {
                finish(app, Some("cancelled"));
            }
            reply(StatusCode::OK, "")
        }
        _ => reply(StatusCode::NOT_FOUND, ""),
    }
}

/// This PC as a register (or info) answer: no port or protocol.
fn answer(me: &Me) -> DeviceInfo {
    DeviceInfo {
        port: None,
        protocol: None,
        announce: None,
        ..me.info.clone()
    }
}

fn refuse(r: Refusal) -> Response<Body> {
    reply(StatusCode::from_u16(r.status()).unwrap_or(StatusCode::BAD_REQUEST), "")
}

/// The PIN, if one is asked for: three wrong ones and the address waits a minute.
fn check_pin(ip: IpAddr, query: &str) -> Result<(), Refusal> {
    let Some(pin) = PIN.lock().clone() else { return Ok(()) };
    {
        let mut fails = PIN_FAILS.lock();
        fails.retain(|at| at.elapsed() < Duration::from_secs(60));
        if fails.len() >= PIN_FAILS_GLOBAL {
            return Err(Refusal::TooMany);
        }
    }
    let mut tries = TRIES.lock();
    tries.retain(|(_, _, at)| at.elapsed() < Duration::from_secs(60));
    if tries.iter().any(|(a, n, _)| *a == ip && *n >= phone::PIN_TRIES) {
        return Err(Refusal::TooMany);
    }
    match phone::query_param(query, "pin") {
        Some(given) if phone::same_secret(&given, &pin) => {
            tries.retain(|(a, _, _)| *a != ip);
            Ok(())
        }
        Some(_) => {
            PIN_FAILS.lock().push(Instant::now());
            match tries.iter_mut().find(|(a, _, _)| *a == ip) {
                Some(t) => {
                    t.1 += 1;
                    t.2 = Instant::now();
                }
                None => tries.push((ip, 1, Instant::now())),
            }
            Err(Refusal::Pin)
        }
        None => Err(Refusal::Pin),
    }
}

fn busy() -> bool {
    SESSION.lock().is_some() || DECIDE.lock().is_some() || SENDING.lock().is_some()
}

/// Clears a pending offer if its request goes away (the phone gave up).
struct OfferGuard {
    app: AppHandle,
    id: String,
    armed: bool,
}

impl Drop for OfferGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mine = DECIDE.lock().as_ref().is_some_and(|(id, _)| *id == self.id);
        if mine {
            DECIDE.lock().take();
            let showing = matches!(&*ACTIVITY.lock(), Some(Activity::Offer { id, .. }) if *id == self.id);
            if showing {
                set_activity(&self.app, None);
            }
        }
    }
}

async fn prepare(app: &AppHandle, core: &Arc<AppCore>, ip: IpAddr, query: &str, body: Incoming) -> Response<Body> {
    if let Err(r) = check_pin(ip, query) {
        return refuse(r);
    }
    if busy() {
        return refuse(Refusal::Busy);
    }
    let Some(offer) = read_json::<Offer>(body, phone::MAX_JSON).await else {
        return refuse(Refusal::Invalid);
    };
    if let Err(r) = phone::check_offer(&offer) {
        return refuse(r);
    }
    let from = offer.info.name();
    let id = random_id();
    let alert = !core.general.lock().do_not_disturb;

    // A text: shown in the drop, nothing to transfer (204, as LocalSend does).
    if let Some(text) = phone::text_message(&offer) {
        // Asked again: the body may have taken a while, and an offer waiting
        // for its answer must not lose its card to a message.
        if busy() {
            return refuse(Refusal::Busy);
        }
        tracing::info!(target: "phone", "a message arrived");
        set_activity(app, Some(Activity::Message { id, from, text }));
        if alert {
            open_drop();
        }
        return reply(StatusCode::NO_CONTENT, "");
    }

    let (count, total) = phone::totals(&offer);
    let files: Vec<FileView> = offer
        .files
        .values()
        .take(5)
        .map(|f| FileView {
            name: phone::safe_name(&f.file_name),
            size: f.size,
            kind: f.file_type.clone(),
        })
        .collect();
    let (tx, rx) = oneshot::channel();
    {
        // Claimed together with the check: another offer accepted (or a
        // send started) while this body was arriving keeps its place.
        let mut d = DECIDE.lock();
        if d.is_some() || SESSION.lock().is_some() || SENDING.lock().is_some() {
            return refuse(Refusal::Busy);
        }
        *d = Some((id.clone(), tx));
    }
    let mut guard = OfferGuard {
        app: app.clone(),
        id: id.clone(),
        armed: true,
    };
    tracing::info!(target: "phone", count, total, "an offer arrived");
    set_activity(
        app,
        Some(Activity::Offer {
            id: id.clone(),
            from: from.clone(),
            model: offer.info.device_model.clone(),
            files,
            count,
            total,
        }),
    );
    if alert {
        open_drop();
    }
    let yes = matches!(
        tokio::time::timeout(Duration::from_millis(phone::OFFER_MS), rx).await,
        Ok(Ok(true))
    );
    guard.armed = false;
    DECIDE.lock().take();
    if !yes {
        tracing::info!(target: "phone", "offer declined");
        set_activity(app, None);
        return refuse(Refusal::Rejected);
    }
    let ready = match folder() {
        Some(dir) => tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string()),
        None => Err("no Downloads folder".to_string()),
    };
    if let Err(e) = ready {
        tracing::warn!(target: "phone", error = %e, "nowhere to save");
        set_activity(
            app,
            Some(Activity::Failed {
                reason: "failed".into(),
                to: None,
            }),
        );
        return reply(StatusCode::INTERNAL_SERVER_ERROR, "");
    }
    let session_id = random_id();
    let mut wanted = HashMap::new();
    let mut tokens = std::collections::BTreeMap::new();
    for (fid, meta) in offer.files {
        let token = random_id();
        tokens.insert(fid.clone(), token.clone());
        wanted.insert(
            fid,
            Wanted {
                token,
                meta,
                state: Upload::Waiting,
            },
        );
    }
    let cancelled = Arc::new(AtomicBool::new(false));
    {
        let mut session = SESSION.lock();
        if session.is_some() {
            set_activity(app, None);
            return refuse(Refusal::Busy);
        }
        *session = Some(Session {
            id: session_id.clone(),
            ip,
            from: from.clone(),
            files: wanted,
            bytes: 0,
            total,
            saved: Vec::new(),
            last: Instant::now(),
            cancelled: cancelled.clone(),
        });
    }
    set_activity(
        app,
        Some(Activity::Receiving {
            id: session_id.clone(),
            from,
            count,
            done: 0,
            bytes: 0,
            total,
        }),
    );
    watchdog(app.clone(), session_id.clone(), cancelled);
    json(&Accepted {
        session_id,
        files: tokens,
    })
}

/// Opens the drop on the offer (not over a full-screen game: it waits, and
/// an offer not answered in time is declined).
fn open_drop() {
    if let Some(s) = surface::surface() {
        s.alert(false);
    }
}

/// Gives up an accepted transfer that stopped (the phone went away).
fn watchdog(app: AppHandle, id: String, cancelled: Arc<AtomicBool>) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(10)).await;
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            let idle = match &*SESSION.lock() {
                Some(s) if s.id == id => s.last.elapsed() > IDLE,
                _ => return,
            };
            if idle {
                tracing::info!(target: "phone", "a transfer stopped arriving");
                finish(&app, Some("failed"));
                return;
            }
        }
    });
}

/// Ends the session: done (all saved) or `failed` with a reason.
fn finish(app: &AppHandle, failed: Option<&str>) {
    let Some(s) = SESSION.lock().take() else { return };
    s.cancelled.store(true, Ordering::Relaxed);
    let saved = s.saved.len();
    let activity = match failed {
        // Nothing arrived, whatever the reason (every file failed its check,
        // the disk was full): that is not "received".
        _ if saved == 0 => Activity::Failed {
            reason: failed.unwrap_or("failed").to_string(),
            to: None,
        },
        _ => Activity::Received {
            from: s.from.clone(),
            count: saved,
            missed: s.files.len().saturating_sub(saved),
            path: s.saved.first().map(|p| p.display().to_string()),
        },
    };
    tracing::info!(target: "phone", saved, failed = ?failed, "transfer over");
    set_activity(app, Some(activity));
}

fn progress(app: &AppHandle) {
    let a = SESSION.lock().as_ref().map(|s| Activity::Receiving {
        id: s.id.clone(),
        from: s.from.clone(),
        count: s.files.len(),
        done: s
            .files
            .values()
            .filter(|w| matches!(w.state, Upload::Done | Upload::Failed))
            .count(),
        bytes: s.bytes,
        total: s.total,
    });
    if let Some(a) = a {
        set_activity(app, Some(a));
    }
}

async fn upload(app: &AppHandle, core: &Arc<AppCore>, ip: IpAddr, query: &str, body: Incoming) -> Response<Body> {
    let (sid, fid, token) = (
        phone::query_param(query, "sessionId").unwrap_or_default(),
        phone::query_param(query, "fileId").unwrap_or_default(),
        phone::query_param(query, "token").unwrap_or_default(),
    );
    if sid.is_empty() || fid.is_empty() || token.is_empty() {
        return reply(StatusCode::BAD_REQUEST, "");
    }
    // Claim the file: right session, address and token, not taken yet.
    let (meta, cancelled) = {
        let mut guard = SESSION.lock();
        let Some(s) = guard.as_mut() else {
            return reply(StatusCode::CONFLICT, "");
        };
        if s.id != sid || s.ip != ip {
            return reply(StatusCode::FORBIDDEN, "");
        }
        let Some(w) = s.files.get_mut(&fid) else {
            return reply(StatusCode::FORBIDDEN, "");
        };
        if !phone::same_secret(&w.token, &token) || !matches!(w.state, Upload::Waiting) {
            return reply(StatusCode::FORBIDDEN, "");
        }
        w.state = Upload::Busy;
        s.last = Instant::now();
        (w.meta.clone(), s.cancelled.clone())
    };
    let Some(dir) = folder() else {
        set_state(&sid, &fid, Upload::Failed);
        return reply(StatusCode::INTERNAL_SERVER_ERROR, "");
    };
    let mut part = Part {
        path: dir.join(format!(".astra-{}.part", random_id())),
        keep: false,
    };
    let result = receive(app, &sid, body, &part.path, &meta, &cancelled).await;
    let status = match result {
        Ok(()) => match place(&dir, &meta.file_name, &part.path).await {
            Some(target) => {
                part.keep = true;
                mark_downloaded(&target);
                crate::recent::add_received(app, core, &target);
                if let Some(s) = SESSION.lock().as_mut().filter(|s| s.id == sid) {
                    s.saved.push(target.clone());
                    if let Some(w) = s.files.get_mut(&fid) {
                        w.state = Upload::Done;
                    }
                }
                StatusCode::OK
            }
            None => {
                set_state(&sid, &fid, Upload::Failed);
                StatusCode::INTERNAL_SERVER_ERROR
            }
        },
        Err(code) => {
            set_state(&sid, &fid, Upload::Failed);
            code
        }
    };
    drop(part);
    // This session's own end (a newer one is not touched by a late answer).
    let all = SESSION
        .lock()
        .as_ref()
        .filter(|s| s.id == sid)
        .map(|s| s.files.values().all(|w| matches!(w.state, Upload::Done | Upload::Failed)));
    match all {
        Some(true) => finish(app, None),
        Some(false) => progress(app),
        None => {}
    }
    reply(status, "")
}

/// Moves a finished `.part` to its own name in `dir`, never over another
/// file (nor over one being placed at the same moment).
async fn place(dir: &Path, offered: &str, part: &Path) -> Option<PathBuf> {
    let name = phone::safe_name(offered);
    let target = {
        let mut reserved = RESERVED.lock();
        let free = phone::free_name(&name, |n| {
            let p = dir.join(n);
            p.exists() || reserved.contains(&p)
        });
        let target = dir.join(free);
        reserved.push(target.clone());
        target
    };
    let moved = tokio::fs::rename(part, &target).await;
    RESERVED.lock().retain(|p| *p != target);
    moved.ok().map(|()| target)
}

fn set_state(sid: &str, fid: &str, state: Upload) {
    if let Some(s) = SESSION.lock().as_mut().filter(|s| s.id == sid) {
        if let Some(w) = s.files.get_mut(fid) {
            w.state = state;
        }
    }
}

/// Writes the body to `part`: never more than announced, checked against its
/// SHA-256 when the phone gave one. Stops when the transfer is cancelled or
/// the phone stops sending for `STALLED`.
async fn receive(
    app: &AppHandle,
    sid: &str,
    mut body: Incoming,
    part: &Path,
    meta: &FileMeta,
    cancelled: &AtomicBool,
) -> Result<(), StatusCode> {
    let mut file = tokio::fs::File::create(part)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut hasher = meta.sha256.as_ref().map(|_| Sha256::new());
    let mut written = 0u64;
    let mut shown = Instant::now();
    loop {
        let frame = tokio::select! {
            f = tokio::time::timeout(STALLED, body.frame()) => match f {
                Ok(Some(frame)) => frame,
                Ok(None) => break,
                Err(_) => return Err(StatusCode::REQUEST_TIMEOUT),
            },
            _ = until(cancelled) => return Err(StatusCode::CONFLICT),
        };
        let frame = frame.map_err(|_| StatusCode::BAD_REQUEST)?;
        let Ok(data) = frame.into_data() else { continue };
        written += data.len() as u64;
        if written > meta.size {
            return Err(StatusCode::BAD_REQUEST);
        }
        if let Some(h) = hasher.as_mut() {
            h.update(&data);
        }
        file.write_all(&data).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if let Some(s) = SESSION.lock().as_mut().filter(|s| s.id == sid) {
            s.bytes += data.len() as u64;
            s.last = Instant::now();
        }
        if shown.elapsed() > Duration::from_millis(300) {
            shown = Instant::now();
            progress(app);
        }
    }
    file.flush().await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    drop(file);
    if written != meta.size {
        return Err(StatusCode::BAD_REQUEST);
    }
    if let (Some(h), Some(want)) = (hasher, meta.sha256.as_ref()) {
        let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if !got.eq_ignore_ascii_case(want.trim()) {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    Ok(())
}

/// Marks a received file as coming from the network (Windows asks before
/// running it, as for a download).
pub(crate) fn mark_downloaded(path: &Path) {
    #[cfg(windows)]
    {
        let mut ads = path.as_os_str().to_owned();
        ads.push(":Zone.Identifier");
        let _ = std::fs::write(PathBuf::from(ads), "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    #[cfg(not(windows))]
    let _ = path;
}

// ── Sending ───────────────────────────────────────────────────────────────────

fn mime(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "bmp" => "image/bmp",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "zip" => "application/zip",
        "apk" => "application/vnd.android.package-archive",
        _ => "application/octet-stream",
    }
}

// ── Sending ───────────────────────────────────────────────────────────────────

type SendBody = http_body_util::combinators::UnsyncBoxBody<Bytes, std::io::Error>;

fn full_body(bytes: impl Into<Bytes>) -> SendBody {
    Full::new(bytes.into()).map_err(|never| match never {}).boxed_unsync()
}

fn network<E>(_: E) -> String {
    "network".to_string()
}

/// HTTPS to one device. Each connection's certificate is checked against
/// the fingerprint the device announced before a request is written on it:
/// a device that closes the connection gets a new one, checked the same way,
/// so nothing (not even a file name) goes to a stand-in on the network.
struct Link {
    connector: tokio_native_tls::TlsConnector,
    peer: Peer,
    sender: Option<hyper::client::conn::http1::SendRequest<SendBody>>,
}

impl Link {
    fn new(me: &Me, peer: &Peer) -> Link {
        Link {
            connector: me.connector.clone(),
            peer: peer.clone(),
            sender: None,
        }
    }

    async fn open(&mut self) -> Result<(), String> {
        let addr = SocketAddr::new(self.peer.ip, self.peer.port);
        let tcp = tokio::time::timeout(Duration::from_secs(5), tokio::net::TcpStream::connect(addr))
            .await
            .map_err(network)?
            .map_err(network)?;
        let tls = tokio::time::timeout(
            Duration::from_secs(10),
            self.connector.connect(&self.peer.ip.to_string(), tcp),
        )
        .await
        .map_err(network)?
        .map_err(network)?;
        let der = tls.get_ref().peer_certificate().ok().flatten().and_then(|c| c.to_der().ok());
        if !der.is_some_and(|d| fingerprint(&d).eq_ignore_ascii_case(&self.peer.info.fingerprint)) {
            tracing::warn!(target: "phone", "the device's certificate is not the one it announced");
            return Err("identity".into());
        }
        let (sender, conn) = hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(tls))
            .await
            .map_err(network)?;
        tauri::async_runtime::spawn(async move {
            let _ = conn.await;
        });
        self.sender = Some(sender);
        Ok(())
    }

    /// One POST to `path` (under the API, with its query).
    async fn post(&mut self, path: &str, body: SendBody, length: u64, json: bool) -> Result<Response<Incoming>, String> {
        let ready = match self.sender.as_mut() {
            Some(s) => s.ready().await.is_ok(),
            None => false,
        };
        if !ready {
            self.open().await?;
        }
        let host = match self.peer.ip {
            IpAddr::V4(v4) => format!("{v4}:{}", self.peer.port),
            IpAddr::V6(v6) => format!("[{v6}]:{}", self.peer.port),
        };
        let mut req = Request::builder()
            .method(Method::POST)
            .uri(format!("{}{path}", phone::API))
            .header(hyper::header::HOST, host)
            .header(hyper::header::CONTENT_LENGTH, length);
        if json {
            req = req.header(hyper::header::CONTENT_TYPE, "application/json");
        }
        let req = req.body(body).map_err(|_| "failed".to_string())?;
        let sender = self.sender.as_mut().ok_or("network")?;
        sender.send_request(req).await.map_err(network)
    }

    async fn post_json<T: Serialize>(&mut self, path: &str, value: &T) -> Result<Response<Incoming>, String> {
        let bytes = serde_json::to_vec(value).map_err(|_| "failed".to_string())?;
        let length = bytes.len() as u64;
        self.post(path, full_body(bytes), length, true).await
    }
}

/// Reads the rest of an answer, so its connection can carry the next request.
async fn drain(resp: Response<Incoming>) {
    let _ = tokio::time::timeout(Duration::from_secs(5), Limited::new(resp.into_body(), 64 * 1024).collect()).await;
}

/// Returns once `last` (the last byte sent) is older than `limit`.
async fn stalled(last: &Mutex<Instant>, limit: Duration) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if last.lock().elapsed() > limit {
            return;
        }
    }
}

async fn send(app: &AppHandle, me: &Me, peer: Peer, files: Vec<RecentFile>, cancelled: Arc<AtomicBool>) -> Result<usize, String> {
    let to = peer.info.name();
    let mut link = Link::new(me, &peer);
    // Who answers there: its certificate must be the one it announced.
    let mut hello = me.info.clone();
    hello.announce = None;
    let resp = tokio::time::timeout(Duration::from_secs(5), link.post_json("register", &hello))
        .await
        .map_err(network)??;
    drain(resp).await;
    let mut metas = std::collections::BTreeMap::new();
    let mut paths = HashMap::new();
    for (i, f) in files.iter().enumerate() {
        let id = format!("{i}");
        // The size it has now (a listed file may have changed since).
        let size = tokio::fs::metadata(&f.path).await.map_err(|_| "failed".to_string())?.len();
        metas.insert(
            id.clone(),
            FileMeta {
                id: id.clone(),
                file_name: f.name.clone(),
                size,
                file_type: mime(&f.name).to_string(),
                sha256: None,
                preview: None,
                metadata: None,
            },
        );
        paths.insert(id, (PathBuf::from(&f.path), size));
    }
    let shown = Shown {
        id: random_id(),
        to: to.clone(),
        count: files.len(),
        total: paths.values().map(|(_, size)| size).sum(),
    };
    set_activity(app, Some(shown.at(0, 0, true)));
    let offer = Offer {
        info: me.info.clone(),
        files: metas,
    };
    // The phone's owner decides on the phone: waited for up to two minutes,
    // or until Cancel.
    let resp = tokio::select! {
        r = tokio::time::timeout(Duration::from_secs(120), link.post_json("prepare-upload", &offer)) => r.map_err(network)??,
        _ = until(&cancelled) => return Err("cancelled".into()),
    };
    match resp.status().as_u16() {
        200 => {}
        204 => return Ok(0),
        401 => return Err("pin".into()),
        403 => return Err("rejected".into()),
        409 => return Err("busy".into()),
        429 => return Err("tooMany".into()),
        _ => return Err("failed".into()),
    }
    let accepted: Accepted = read_json(resp.into_body(), phone::MAX_JSON).await.ok_or("failed")?;
    let result = upload_all(app, &mut link, &accepted, &paths, &shown, &cancelled).await;
    if result.is_err() {
        // The phone is told, over a connection of its own (this one may be stuck).
        let mut other = Link::new(me, &peer);
        let path = format!("cancel?sessionId={}", enc(&accepted.session_id));
        let _ = tokio::time::timeout(Duration::from_secs(5), other.post(&path, full_body(Bytes::new()), 0, false)).await;
    }
    result
}

async fn upload_all(
    app: &AppHandle,
    link: &mut Link,
    accepted: &Accepted,
    paths: &HashMap<String, (PathBuf, u64)>,
    shown: &Shown,
    cancelled: &Arc<AtomicBool>,
) -> Result<usize, String> {
    let mut done = 0;
    let mut bytes = 0u64;
    for (fid, token) in &accepted.files {
        let Some((path, size)) = paths.get(fid).cloned() else {
            continue;
        };
        if cancelled.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let file = tokio::fs::File::open(&path).await.map_err(|_| "failed".to_string())?;
        let last = Arc::new(Mutex::new(Instant::now()));
        let (app2, cancel2, progress, last2) = (app.clone(), cancelled.clone(), shown.clone(), last.clone());
        let start = bytes;
        let mut sent = 0u64;
        let mut told = Instant::now();
        let stream = tokio_util::io::ReaderStream::with_capacity(file, 64 * 1024);
        let stream = futures_util::StreamExt::map(stream, move |chunk| {
            if cancel2.load(Ordering::Relaxed) {
                return Err(std::io::Error::other("cancelled"));
            }
            if let Ok(c) = &chunk {
                sent += c.len() as u64;
                *last2.lock() = Instant::now();
                if told.elapsed() > Duration::from_millis(300) {
                    told = Instant::now();
                    set_activity(&app2, Some(progress.at(done, start + sent, false)));
                }
            }
            chunk.map(hyper::body::Frame::data)
        });
        let body = http_body_util::StreamBody::new(stream).boxed_unsync();
        let path = format!(
            "upload?sessionId={}&fileId={}&token={}",
            enc(&accepted.session_id),
            enc(fid),
            enc(token)
        );
        // Cancel stops it at once; a phone that stops taking bytes (its app
        // went to the background) gives up after a while instead of for ever.
        let resp = tokio::select! {
            r = link.post(&path, body, size, false) => r.map_err(|e| if cancelled.load(Ordering::Relaxed) { "cancelled".to_string() } else { e })?,
            _ = until(cancelled) => return Err("cancelled".into()),
            _ = stalled(&last, STALLED * 2) => return Err("network".into()),
        };
        let ok = resp.status().is_success();
        drain(resp).await;
        if !ok {
            return Err("failed".into());
        }
        done += 1;
        bytes += size;
        set_activity(app, Some(shown.at(done, bytes, false)));
    }
    Ok(done)
}

/// What the drop shows while sending.
#[derive(Clone)]
struct Shown {
    id: String,
    to: String,
    count: usize,
    total: u64,
}

impl Shown {
    fn at(&self, done: usize, bytes: u64, waiting: bool) -> Activity {
        Activity::Sending {
            id: self.id.clone(),
            to: self.to.clone(),
            count: self.count,
            done,
            bytes,
            total: self.total,
            waiting,
        }
    }
}

/// Percent-encodes a query value.
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

// ── Commands ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn phone_status() -> PhonePayload {
    payload()
}

/// Accept or Decline the offer on show.
#[tauri::command]
pub fn phone_answer(id: String, accept: bool) {
    let pending = DECIDE.lock().take();
    match pending {
        Some((pid, tx)) if pid == id => {
            let _ = tx.send(accept);
        }
        other => *DECIDE.lock() = other,
    }
}

/// Stops what is going on (receiving or sending), or clears what was shown.
#[tauri::command]
pub fn phone_cancel(app: AppHandle) {
    if SESSION.lock().is_some() {
        finish(&app, Some("cancelled"));
        return;
    }
    if let Some(c) = SENDING.lock().as_ref() {
        c.store(true, Ordering::Relaxed);
        return;
    }
    if let Some((_, tx)) = DECIDE.lock().take() {
        let _ = tx.send(false);
        return;
    }
    set_activity(&app, None);
}

/// Copies a message's text.
#[tauri::command]
pub async fn phone_copy(app: AppHandle, id: String) -> Result<(), String> {
    let text = match &*ACTIVITY.lock() {
        Some(Activity::Message { id: mid, text, .. }) if *mid == id => text.clone(),
        _ => return Err("gone".into()),
    };
    if crate::input::write_text(&app, text).await? {
        Ok(())
    } else {
        Err("clipboard".into())
    }
}

/// Shows the received files' folder.
#[tauri::command]
pub async fn phone_reveal(path: Option<String>) -> Result<(), String> {
    let dir = folder().ok_or("gone")?;
    // Only a file in the receiving folder, or the folder itself.
    let target = match path.map(PathBuf::from) {
        Some(p) if p.parent() == Some(dir.as_path()) && p.is_file() => p,
        _ => dir,
    };
    tauri::async_runtime::spawn_blocking(move || {
        if target.is_file() {
            astra_platform::desktop::reveal(&target)
        } else {
            let _ = std::fs::create_dir_all(&target);
            astra_platform::desktop::open_path(&target)
        }
    })
    .await
    .map_err(|_| "system".to_string())?
}

/// The devices around (an announcement, then a moment to hear them).
#[tauri::command]
pub async fn phone_devices() -> Vec<PeerView> {
    if RUN.lock().is_none() {
        return Vec::new();
    }
    ANNOUNCE.notify_one();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let mut peers = PEERS.lock().clone();
    peers.retain(|p| p.seen.elapsed() < PEER_TTL && p.info.https());
    peers.sort_by_key(|p| std::cmp::Reverse(p.seen));
    peers
        .into_iter()
        .map(|p| PeerView {
            id: p.info.fingerprint.clone(),
            name: p.info.name(),
            model: p.info.device_model.clone(),
            kind: p.info.device_type.clone(),
        })
        .collect()
}

/// Sends files of the Files page to a device.
#[tauri::command]
pub async fn phone_send(app: AppHandle, device: String, paths: Vec<String>) -> Result<(), String> {
    let me = RUN.lock().as_ref().map(|r| r.me.clone()).ok_or("off")?;
    let peer = PEERS
        .lock()
        .iter()
        .find(|p| p.info.fingerprint == device)
        .cloned()
        .ok_or("gone")?;
    // Files' own, a capture handed over from its thumbnail (shots.rs), or
    // what was dropped on the island.
    let files: Vec<RecentFile> = paths
        .iter()
        .filter_map(|p| {
            crate::recent::listed_file(p)
                .or_else(|| crate::shots::listed_file(p))
                .or_else(|| dropped_file(p))
        })
        .collect();
    if files.is_empty() || files.len() > phone::MAX_FILES {
        return Err("invalid".into());
    }
    if busy() {
        return Err("busy".into());
    }
    let cancelled = Arc::new(AtomicBool::new(false));
    *SENDING.lock() = Some(cancelled.clone());
    *LAST_SENT.lock() = Some(peer.info.fingerprint.clone());
    tauri::async_runtime::spawn(async move {
        let to = peer.info.name();
        let result = send(&app, &me, peer, files, cancelled).await;
        SENDING.lock().take();
        let activity = match result {
            Ok(count) => {
                tracing::info!(target: "phone", count, "sent");
                Activity::Sent { to, count }
            }
            Err(reason) => {
                tracing::info!(target: "phone", %reason, "not sent");
                Activity::Failed { reason, to: Some(to) }
            }
        };
        set_activity(&app, Some(activity));
    });
    Ok(())
}

/// Files dropped on the island may be sent (as the chat may read them).
pub fn allow_dropped(paths: &[PathBuf]) {
    let mut d = DROPPED.lock();
    d.extend(paths.iter().cloned());
    let extra = d.len().saturating_sub(32);
    d.drain(..extra);
}

/// A file dropped on the island, as the sending code takes it: a regular
/// file that is still there (never a folder).
fn dropped_file(path: &str) -> Option<RecentFile> {
    let p = PathBuf::from(path);
    if !DROPPED.lock().iter().any(|d| d.as_os_str() == p.as_os_str()) {
        return None;
    }
    let meta = std::fs::metadata(&p).ok().filter(|m| m.is_file())?;
    let name = p.file_name()?.to_string_lossy().into_owned();
    Some(RecentFile {
        path: path.to_string(),
        name,
        size: meta.len(),
        source: astra_core::recent::Source::Download,
        at: 0,
        image: false,
        program: false,
    })
}

/// Where a file dropped on the island would go now: the device files went
/// to last, or the only phone around (None: the user picks). Asks the
/// devices around to say themselves again, for next time.
#[tauri::command]
pub fn phone_drop_target() -> Option<PeerView> {
    RUN.lock().as_ref()?;
    ANNOUNCE.notify_one();
    let mut peers = PEERS.lock().clone();
    peers.retain(|p| p.seen.elapsed() < PEER_TTL && p.info.https());
    let around: Vec<(String, Option<String>)> = peers
        .iter()
        .map(|p| (p.info.fingerprint.clone(), p.info.device_type.clone()))
        .collect();
    let last = LAST_SENT.lock().clone();
    let id = phone::drop_target(&around, last.as_deref())?.to_string();
    let p = peers.into_iter().find(|p| p.info.fingerprint == id)?;
    Some(PeerView {
        id: p.info.fingerprint.clone(),
        name: p.info.name(),
        model: p.info.device_model.clone(),
        kind: p.info.device_type.clone(),
    })
}

/// Sets the PIN phones must give (empty: none). Settings only.
#[tauri::command]
pub async fn phone_set_pin(app: AppHandle, pin: String) -> Result<(), String> {
    let pin = pin.trim().to_string();
    if !pin.is_empty() && !phone::valid_pin(&pin) {
        return Err("invalid".into());
    }
    let stored = pin.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if stored.is_empty() {
            astra_platform::secrets::delete_secret(PIN_SECRET)
        } else {
            astra_platform::secrets::write_secret(PIN_SECRET, &stored)
        }
    })
    .await
    .map_err(|_| "keyStore".to_string())?
    .map_err(|_| "keyStore".to_string())?;
    *PIN.lock() = (!pin.is_empty()).then_some(pin);
    emit(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprints_and_pem_are_as_localsend_writes_them() {
        assert_eq!(
            fingerprint(b"abc"),
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
        );
        let p = pem("CERTIFICATE", &[0u8; 100]);
        assert!(p.starts_with("-----BEGIN CERTIFICATE-----\n") && p.ends_with("-----END CERTIFICATE-----\n"));
        assert!(p.lines().all(|l| l.len() <= 64));
        assert_eq!(enc("a b&c"), "a%20b%26c");
        assert_eq!(mime("IMG.JPG"), "image/jpeg");
        assert_eq!(mime("x"), "application/octet-stream");
    }

    #[tokio::test]
    async fn two_files_with_one_name_never_overwrite_anything() {
        let dir = std::env::temp_dir().join(format!("astra-place-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("photo.jpg"), b"mine").unwrap();
        let (p1, p2) = (dir.join("1.part"), dir.join("2.part"));
        std::fs::write(&p1, b"one").unwrap();
        std::fs::write(&p2, b"two").unwrap();
        // Arriving at the same moment, one of them with a path in its name.
        let (a, b) = tokio::join!(place(&dir, "photo.jpg", &p1), place(&dir, "..\\photo.jpg", &p2));
        let (a, b) = (a.unwrap(), b.unwrap());
        assert_ne!(a, b);
        assert!(a.parent() == Some(dir.as_path()) && b.parent() == Some(dir.as_path()));
        assert_eq!(std::fs::read(dir.join("photo.jpg")).unwrap(), b"mine");
        let mut got = [std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap()];
        got.sort();
        assert_eq!(got, [b"one".to_vec(), b"two".to_vec()]);
        assert!(RESERVED.lock().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
