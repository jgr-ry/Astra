//! The island on the phone (`astra_core::remote` has the rules and their
//! tests). Off by default (Settings › iPhone); on, the home-network listener
//! of `shortcuts` also answers under `/r`: a page the phone keeps on its home
//! screen, which asks every few seconds what is going on (the music, the
//! agents, the latest notifications) and sends what the user presses.
//!
//! Its own secret (OS keyring), in the link after `#`: the page sends it as
//! `Authorization: Bearer`. Plain HTTP, like Shortcuts (a phone cannot trust a
//! self-signed certificate without installing it): Settings says it. What
//! the phone may do is small and closed: music buttons, the volume, allow
//! or deny the permission request on screen (never "always", never one cut
//! short), and text between the clipboards when the user asks. A one-time
//! code's notification shows none of its text. What travels is never logged.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_core::remote::{self, MediaAction, Route};
use astra_core::shortcuts::{Limiter, Push, Reject};
use base64::Engine;
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::header::{HeaderName, HeaderValue};
use hyper::{Request, Response};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::shortcuts::{self as listener, Body, QrView};
use crate::AppCore;

/// The secret's name in the keyring.
pub const SECRET: &str = "remote-token";
/// What the PC sent waits this long for the phone.
const SENT_FOR: Duration = Duration::from_secs(10 * 60);
const PAGE: &str = include_str!("../assets/remote/index.html");
const ICON: &str = include_str!("../assets/remote/icon.svg");
/// The service worker that shows the PC's alerts (Web Push, `push.rs`).
const WORKER: &str = include_str!("../assets/remote/sw.js");

/// The authority's certificate (state folder) and its key (keyring).
const AUTHORITY_FILE: &str = "remote-ca.der";
const AUTHORITY_KEY: &str = "remote-ca-key";

static SECRET_VALUE: Mutex<Option<String>> = Mutex::new(None);
/// The listener speaks HTTPS now (the authority's certificate, to serve).
static SECURE: Mutex<Option<Vec<u8>>> = Mutex::new(None);
static LIMITER: Mutex<Option<Limiter>> = Mutex::new(None);
/// Text the PC sent to the phone ("Send to phone"), until taken or old.
static SENT: Mutex<Option<Sent>> = Mutex::new(None);

struct Sent {
    id: u64,
    text: String,
    at: Instant,
}

fn now_secs() -> i64 {
    chrono_now_ms() / 1000
}

/// The authority kept from before, or a new one (key in the keyring). Blocks.
fn authority(core: &AppCore) -> Result<(Vec<u8>, Vec<u8>), String> {
    use base64::Engine;
    let path = core.paths.state.join(AUTHORITY_FILE);
    let cert = std::fs::read(&path).ok();
    let key = astra_platform::secrets::read_secret(AUTHORITY_KEY)
        .and_then(|k| base64::engine::general_purpose::STANDARD.decode(k.trim()).ok());
    if let (Some(cert), Some(key)) = (cert, key) {
        if astra_core::x509::key_id_in(&cert).is_some() {
            return Ok((cert, key));
        }
    }
    let made = astra_platform::certificate::authority(now_secs())?;
    astra_platform::secrets::write_secret(
        AUTHORITY_KEY,
        &base64::engine::general_purpose::STANDARD.encode(&made.key_pkcs8_der),
    )
    .map_err(|_| "keyStore".to_string())?;
    astra_core::backup::write_atomic(&path, &made.cert_der).map_err(|_| "disk".to_string())?;
    tracing::info!(target: "phone", "remote: authority made");
    Ok((made.cert_der, made.key_pkcs8_der))
}

/// TLS for the listener: a server certificate for `ips`, made now (in
/// memory) and signed by the authority. Blocks.
pub(crate) fn tls_for(core: &AppCore, ips: &[IpAddr]) -> Result<tokio_native_tls::TlsAcceptor, String> {
    let (ca, ca_key) = authority(core)?;
    let acceptor = acceptor_for(&ca, &ca_key, ips)?;
    *SECURE.lock() = Some(ca);
    Ok(acceptor)
}

fn acceptor_for(ca: &[u8], ca_key: &[u8], ips: &[IpAddr]) -> Result<tokio_native_tls::TlsAcceptor, String> {
    let server = astra_platform::certificate::server_for(ca, ca_key, ips, now_secs())?;
    // The chain: the server's certificate, then the authority's.
    let mut chain = crate::phone::pem("CERTIFICATE", &server.cert_der);
    chain.push_str(&crate::phone::pem("CERTIFICATE", ca));
    let identity = native_tls::Identity::from_pkcs8(
        chain.as_bytes(),
        crate::phone::pem("PRIVATE KEY", &server.key_pkcs8_der).as_bytes(),
    )
    .map_err(|_| "certificate".to_string())?;
    let mut builder = native_tls::TlsAcceptor::builder(identity);
    builder.min_protocol_version(Some(native_tls::Protocol::Tlsv12));
    // As LocalSend's: Schannel cannot sign TLS 1.3 with a key imported this way.
    #[cfg(windows)]
    builder.max_protocol_version(Some(native_tls::Protocol::Tlsv12));
    let acceptor = builder.build().map_err(|_| "certificate".to_string())?;
    Ok(tokio_native_tls::TlsAcceptor::from(acceptor))
}

/// Whether the listener speaks HTTPS now (false clears the authority served).
pub(crate) fn set_secure(on: bool) {
    if !on {
        SECURE.lock().take();
    }
}

fn secure_now() -> bool {
    SECURE.lock().is_some()
}

/// The secret now (none while off): set by the listener as it starts.
pub(crate) fn set_secret(secret: Option<String>) {
    let on = secret.is_some();
    *SECRET_VALUE.lock() = secret;
    *LIMITER.lock() = on.then(|| Limiter::with_limits(remote::PER_ADDRESS, remote::PER_ALL));
    if !on {
        SENT.lock().take();
    }
}

fn with_headers(mut r: Response<Body>, kind: &'static str) -> Response<Body> {
    let h = r.headers_mut();
    h.insert(hyper::header::CONTENT_TYPE, HeaderValue::from_static(kind));
    h.insert(hyper::header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(
            "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' blob: data:; connect-src 'self'; manifest-src 'self'; worker-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
    );
    r
}

fn bytes(status: u16, body: Vec<u8>, kind: &'static str) -> Response<Body> {
    let mut r = Response::new(Full::new(Bytes::from(body)));
    *r.status_mut() = hyper::StatusCode::from_u16(status).unwrap_or(hyper::StatusCode::OK);
    with_headers(r, kind)
}

fn json(status: u16, v: serde_json::Value) -> Response<Body> {
    bytes(status, serde_json::to_vec(&v).unwrap_or_default(), "application/json")
}

/// The page, with its words in the user's language.
fn page(core: &AppCore) -> String {
    let (words, tag) = {
        let c = core.catalog.lock();
        (c.section("remote.page"), c.tag.clone())
    };
    // `</` cannot end the script from inside the words.
    let words = serde_json::to_string(&words)
        .unwrap_or_else(|_| "{}".into())
        .replace("</", "<\\/");
    PAGE.replace("/*WORDS*/{}", &words)
        .replace("/*HTTPS*/false", if secure_now() { "true" } else { "false" })
        .replace("{{LANG}}", tag.split('-').next().unwrap_or("en"))
}

fn manifest(core: &AppCore) -> serde_json::Value {
    let name = core.catalog.lock().t("remote.page.appName", &[]);
    serde_json::json!({
        "name": name,
        "short_name": "ASTRA",
        // No start_url: the icon opens the address it was added from, with
        // the secret after its `#`.
        "scope": "/r",
        "display": "standalone",
        "background_color": "#000000",
        "theme_color": "#000000",
        "icons": [{ "src": "/r/icon.svg", "sizes": "any", "type": "image/svg+xml" }],
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaView {
    app: String,
    title: String,
    artist: String,
    playing: bool,
    can_toggle: bool,
    can_next: bool,
    can_previous: bool,
    position_ms: Option<u64>,
    duration_ms: Option<u64>,
    updated_at_ms: Option<i64>,
    artwork_id: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteView {
    id: u32,
    app: String,
    title: String,
    body: String,
    /// It carries a one-time code: none of its text is sent.
    code: bool,
    call: bool,
    at_ms: i64,
}

fn notes() -> Vec<NoteView> {
    let mut items = crate::notifications::shown();
    items.sort_by_key(|n| std::cmp::Reverse(n.created_at_ms));
    items
        .into_iter()
        .take(remote::MAX_NOTES)
        .map(|n| {
            let has_code = astra_core::otp::find_code(&n.title, &n.body).is_some();
            let call = astra_core::calls::call_signal(&n.title, &n.body).is_some();
            let (title, body) = remote::note_text(&n.title, &n.body, has_code).unwrap_or_default();
            NoteView {
                id: n.id,
                app: n.app,
                title,
                body,
                code: has_code,
                call,
                at_ms: n.created_at_ms,
            }
        })
        .collect()
}

async fn state(core: &Arc<AppCore>) -> serde_json::Value {
    let f = core.features.lock().clone();
    let media = f.media.then(crate::media::snapshot).and_then(|m| m.info).map(|i| MediaView {
        app: i.app,
        title: i.title,
        artist: i.artist,
        playing: i.playing,
        can_toggle: i.can_toggle,
        can_next: i.can_next,
        can_previous: i.can_previous,
        position_ms: i.position_ms,
        duration_ms: i.duration_ms,
        updated_at_ms: i.updated_at_ms,
        artwork_id: i.artwork_id,
    });
    let volume = if astra_platform::desktop::volume_available() {
        tauri::async_runtime::spawn_blocking(|| astra_platform::desktop::set_volume(None, None, None).ok())
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let sent = {
        let mut s = SENT.lock();
        if s.as_ref().is_some_and(|x| x.at.elapsed() > SENT_FOR) {
            s.take();
        }
        s.as_ref()
            .map(|x| serde_json::json!({ "id": x.id.to_string(), "text": x.text }))
    };
    let (push, live_on) = {
        let g = core.general.lock();
        (g.phone_push.any() && g.remote_https, g.remote_live)
    };
    serde_json::json!({
        "features": { "media": f.media, "agents": f.agents, "notifications": f.notifications, "push": push, "live": live_on },
        "live": if live_on { live() } else { serde_json::Value::Null },
        "media": media,
        "volume": volume.map(|(level, muted)| serde_json::json!({ "level": level, "muted": muted })),
        "agents": if f.agents { crate::agents::remote_view() } else { None },
        "notes": if f.notifications { notes() } else { Vec::new() },
        "sent": sent,
        "nowMs": chrono_now_ms(),
    })
}

/// «Actividad en directo»: what goes on on the PC now, for the top of the
/// page (the agents at work are in `agents` already). Nothing is there
/// while nothing goes on.
fn live() -> serde_json::Value {
    let t = crate::timer::timer_get();
    let timer = (t.state != "idle")
        .then(|| serde_json::json!({ "state": t.state, "leftMs": t.left, "totalMs": t.total, "endsAtMs": t.ends_at }));
    let download = crate::recent::downloading_now().map(|d| {
        // Only its name: never the folder it is in.
        serde_json::json!({ "name": d.name, "bytes": d.bytes, "speed": d.speed, "count": d.count, "done": d.done })
    });
    let recording = crate::record::recording_since().map(|since| serde_json::json!({ "sinceMs": since }));
    serde_json::json!({ "timer": timer, "download": download, "recording": recording })
}

fn chrono_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The cover art of what plays now, as the image it is.
fn art() -> Option<(Vec<u8>, &'static str)> {
    let url = crate::media::snapshot().artwork?;
    let (head, data) = url.strip_prefix("data:")?.split_once(";base64,")?;
    let kind = match head {
        "image/png" => "image/png",
        "image/jpeg" | "image/jpg" => "image/jpeg",
        "image/gif" => "image/gif",
        "image/bmp" => "image/bmp",
        "image/webp" => "image/webp",
        _ => return None,
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
    Some((bytes, kind))
}

async fn media(action: MediaAction) -> serde_json::Value {
    use astra_core::media::MediaCommand;
    let change = match action {
        MediaAction::Toggle => {
            crate::media::command(MediaCommand::TogglePlayPause);
            None
        }
        MediaAction::Next => {
            crate::media::command(MediaCommand::Next);
            None
        }
        MediaAction::Previous => {
            crate::media::command(MediaCommand::Previous);
            None
        }
        MediaAction::VolumeUp => Some((Some(5), None)),
        MediaAction::VolumeDown => Some((Some(-5), None)),
        MediaAction::Mute => Some((None, Some(()))),
    };
    let Some((step, mute)) = change else {
        return serde_json::json!({ "ok": true });
    };
    let done = tauri::async_runtime::spawn_blocking(move || {
        // "Mute" toggles: muted → sound back.
        let mute = mute.map(|()| {
            !astra_platform::desktop::set_volume(None, None, None)
                .map(|(_, m)| m)
                .unwrap_or(false)
        });
        astra_platform::desktop::set_volume(None, step, mute).ok()
    })
    .await
    .ok()
    .flatten();
    match done {
        Some((level, muted)) => serde_json::json!({ "ok": true, "volume": { "level": level, "muted": muted } }),
        None => serde_json::json!({ "ok": false, "error": "noAudio" }),
    }
}

/// A request under `/r` from an address of the home network.
pub(crate) async fn handle(
    app: &AppHandle,
    core: &Arc<AppCore>,
    ip: IpAddr,
    req: Request<Incoming>,
    secure: bool,
) -> Response<Body> {
    if !core.features.lock().remote {
        return listener::refuse(Reject::NotFound);
    }
    let allowed = LIMITER.lock().as_mut().is_some_and(|l| l.allow(ip, listener::now_ms()));
    if !allowed {
        return listener::refuse(Reject::TooMany);
    }
    let route = match remote::route(req.method().as_str(), req.uri().path()) {
        Ok(r) => r,
        Err(r) => return listener::refuse(r),
    };
    // With HTTPS on, plain HTTP only sets the phone up: never the secret,
    // never what is going on.
    if !secure && secure_now() && !route.plain_ok() {
        return json(403, serde_json::json!({ "ok": false, "error": "https" }));
    }
    if route.push() {
        // Its switches off: as if it did not exist. A service worker needs
        // HTTPS (a secure context): never over plain HTTP.
        let on = {
            let g = core.general.lock();
            g.phone_push.any() && g.remote_https
        };
        if !on {
            return listener::refuse(Reject::NotFound);
        }
        if !secure {
            return json(403, serde_json::json!({ "ok": false, "error": "https" }));
        }
    }
    if route.private() {
        let secret = SECRET_VALUE.lock().clone().unwrap_or_default();
        let auth = req.headers().get(hyper::header::AUTHORIZATION).and_then(|v| v.to_str().ok());
        if !remote::authorized(auth, &secret) {
            if let Some(l) = LIMITER.lock().as_mut() {
                l.failed(ip, listener::now_ms());
            }
            tracing::info!(target: "phone", "remote: a request with a wrong secret");
            return listener::refuse(Reject::Unauthorized);
        }
    }
    let body = if route.has_body() {
        match tokio::time::timeout(
            Duration::from_secs(10),
            Limited::new(req.into_body(), remote::MAX_BODY).collect(),
        )
        .await
        {
            Ok(Ok(b)) => b.to_bytes(),
            Ok(Err(_)) => return listener::refuse(Reject::TooLarge),
            Err(_) => return listener::refuse(Reject::BadRequest),
        }
    } else {
        Bytes::new()
    };
    match route {
        Route::Page => bytes(200, page(core).into_bytes(), "text/html; charset=utf-8"),
        Route::Manifest => bytes(
            200,
            serde_json::to_vec(&manifest(core)).unwrap_or_default(),
            "application/manifest+json",
        ),
        Route::Icon => bytes(200, ICON.as_bytes().to_vec(), "image/svg+xml"),
        // The certificate as iOS takes it: Safari offers to install it as a profile.
        Route::Authority => match SECURE.lock().clone() {
            Some(der) => {
                let mut r = bytes(200, der, "application/x-x509-ca-cert");
                r.headers_mut().insert(
                    hyper::header::CONTENT_DISPOSITION,
                    HeaderValue::from_static("attachment; filename=\"ASTRA.cer\""),
                );
                r
            }
            None => listener::refuse(Reject::NotFound),
        },
        Route::State => json(200, state(core).await),
        Route::Art => match art() {
            Some((b, kind)) => bytes(200, b, kind),
            None => listener::refuse(Reject::NotFound),
        },
        Route::Media => match remote::parse_media(&body) {
            Ok(a)
                if core.features.lock().media
                    || !matches!(a, MediaAction::Toggle | MediaAction::Next | MediaAction::Previous) =>
            {
                tracing::info!(target: "phone", action = ?a, "remote: music");
                json(200, media(a).await)
            }
            Ok(_) => json(409, serde_json::json!({ "ok": false, "error": "off" })),
            Err(r) => listener::refuse(r),
        },
        Route::Decide => match remote::parse_decide(&body) {
            Ok((id, allow)) => {
                if core.features.lock().agents && crate::agents::decide_remote(&id, allow) {
                    json(200, serde_json::json!({ "ok": true }))
                } else {
                    json(409, serde_json::json!({ "ok": false, "error": "gone" }))
                }
            }
            Err(r) => listener::refuse(r),
        },
        Route::ClipFromPc => {
            // Read now, because the user pressed it; a private copy (a
            // password manager's, a code ASTRA copied) reads as nothing.
            let text = tauri::async_runtime::spawn_blocking(astra_platform::clipboard_text)
                .await
                .ok()
                .flatten()
                .map(|t| t.chars().take(remote::MAX_TEXT).collect::<String>());
            tracing::info!(target: "phone", some = text.is_some(), "remote: the PC's clipboard asked for");
            json(200, serde_json::json!({ "ok": true, "text": text }))
        }
        Route::ClipToPc => match remote::parse_clip(&body) {
            Ok(text) => match listener::take(app, core, Push::Clipboard(text)).await {
                Ok(()) => json(200, serde_json::json!({ "ok": true })),
                Err(e) => json(500, serde_json::json!({ "ok": false, "error": e })),
            },
            Err(r) => listener::refuse(r),
        },
        Route::SentTaken => {
            SENT.lock().take();
            json(200, serde_json::json!({ "ok": true }))
        }
        Route::Worker => {
            let mut r = bytes(200, WORKER.as_bytes().to_vec(), "text/javascript; charset=utf-8");
            // Its scope is the page's, `/r` (without it, at most `/r/`).
            r.headers_mut().insert(
                HeaderName::from_static("service-worker-allowed"),
                HeaderValue::from_static("/r"),
            );
            r
        }
        Route::PushKey => match crate::push::public_key().await {
            Ok(k) => json(200, serde_json::json!({ "ok": true, "key": k })),
            Err(e) => json(500, serde_json::json!({ "ok": false, "error": e })),
        },
        Route::PushSubscribe => match astra_core::webpush::parse_subscription(&body, chrono_now_ms()) {
            Ok(sub) => match crate::push::subscribe(sub).await {
                Ok(n) => json(200, serde_json::json!({ "ok": true, "phones": n })),
                Err(e) => json(500, serde_json::json!({ "ok": false, "error": e })),
            },
            Err(r) => listener::refuse(r),
        },
        Route::PushStop => match astra_core::webpush::parse_endpoint(&body) {
            Ok(endpoint) => match crate::push::unsubscribe(&endpoint).await {
                Ok(n) => json(200, serde_json::json!({ "ok": true, "phones": n })),
                Err(e) => json(500, serde_json::json!({ "ok": false, "error": e })),
            },
            Err(r) => listener::refuse(r),
        },
        Route::PushTest => match crate::push::test(core).await {
            Ok(n) => json(200, serde_json::json!({ "ok": true, "delivered": n })),
            Err(e) => json(409, serde_json::json!({ "ok": false, "error": e })),
        },
    }
}

// ── Commands ──────────────────────────────────────────────────────────────────

/// The phone's link (with its secret) and its QR code, for Settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSetup {
    pub link: Option<String>,
    pub qr: Option<QrView>,
    /// HTTPS on: where the phone gets the authority to trust (plain HTTP).
    pub authority_link: Option<String>,
    pub authority_qr: Option<QrView>,
    pub secure: bool,
}

#[tauri::command]
pub fn remote_setup() -> RemoteSetup {
    let secret = SECRET_VALUE.lock().clone();
    let secure = secure_now();
    let base = listener::bases().first().cloned();
    let link = match (&base, secret) {
        (Some(base), Some(s)) if secure => Some(remote::link(&remote::secure_base(base), &s)),
        (Some(base), Some(s)) => Some(remote::link(base, &s)),
        _ => None,
    };
    let authority_link = base.filter(|_| secure).map(|b| format!("{b}{}/ca.cer", remote::PREFIX));
    RemoteSetup {
        qr: link.as_deref().and_then(listener::qr_of),
        link,
        authority_qr: authority_link.as_deref().and_then(listener::qr_of),
        authority_link,
        secure,
    }
}

/// A new secret: the phone that had the old link must scan the new one.
#[tauri::command]
pub async fn remote_new_secret(app: AppHandle) -> Result<(), String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().remote {
        return Err("off".into());
    }
    let s = tauri::async_runtime::spawn_blocking(|| listener::renew_token(SECRET))
        .await
        .map_err(|_| "keyStore".to_string())??;
    set_secret(Some(s));
    // The phone that had the old link gets no more of the PC's alerts.
    let _ = crate::push::forget_all().await;
    tracing::info!(target: "phone", "remote: new secret");
    listener::emit(&app);
    Ok(())
}

/// Copies the phone's link (Settings never writes the clipboard itself).
#[tauri::command]
pub async fn remote_copy_link(app: AppHandle) -> Result<(), String> {
    let link = remote_setup().link.ok_or("gone")?;
    if crate::input::write_text(&app, link).await? {
        Ok(())
    } else {
        Err("clipboard".into())
    }
}

/// "Send to the phone": the PC's clipboard text waits on the phone's page
/// (until copied there, or ten minutes). False when there is nothing to send
/// (no text, or a private copy).
#[tauri::command]
pub async fn remote_send_clipboard(app: AppHandle) -> Result<bool, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().remote || SECRET_VALUE.lock().is_none() {
        return Err("off".into());
    }
    let text = tauri::async_runtime::spawn_blocking(astra_platform::clipboard_text)
        .await
        .map_err(|_| "system".to_string())?;
    let Some(text) = text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else {
        return Ok(false);
    };
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    *SENT.lock() = Some(Sent {
        id,
        text: text.chars().take(remote::MAX_TEXT).collect(),
        at: Instant::now(),
    });
    tracing::info!(target: "phone", "remote: clipboard sent to the phone");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_has_one_place_for_its_words_and_its_language() {
        assert_eq!(PAGE.matches("/*WORDS*/{}").count(), 1);
        assert_eq!(PAGE.matches("{{LANG}}").count(), 1);
        assert_eq!(PAGE.matches("/*HTTPS*/false").count(), 1);
        // Everything it needs comes from the PC itself: nothing from elsewhere.
        assert!(!PAGE.contains("https://") && !PAGE.contains("http://"));
        assert!(ICON.starts_with("<svg"));
        // The service worker shows what arrives and opens the page: nothing else.
        assert!(!WORKER.contains("http://") && !WORKER.contains("https://") && !WORKER.contains("fetch("));
        assert!(WORKER.contains("showNotification") && PAGE.contains("/r/sw.js"));
    }

    #[test]
    fn every_word_the_page_uses_is_in_every_language() {
        let used: std::collections::BTreeSet<String> = {
            let mut out = std::collections::BTreeSet::new();
            for (open, close) in [("w(\"", "\""), ("data-w=\"", "\"")] {
                let mut rest = PAGE;
                while let Some(i) = rest.find(open) {
                    rest = &rest[i + open.len()..];
                    if let Some(j) = rest.find(close) {
                        out.insert(rest[..j].to_string());
                    }
                }
            }
            out
        };
        assert!(used.len() > 20);
        for tag in ["es-ES", "en-US", "ca-ES"] {
            let words = astra_core::i18n::Catalog::bundled(tag).section("remote.page");
            for k in &used {
                // Built by joining: `state.` + the agent's state, `httpsStep` + 1–4.
                if k == "state." {
                    continue;
                }
                if k == "httpsStep" {
                    for n in 1..=4 {
                        assert!(words.contains_key(&format!("httpsStep{n}")), "{tag} lacks httpsStep{n}");
                    }
                    continue;
                }
                assert!(words.contains_key(k), "{tag} lacks remote.page.{k}");
            }
            for s in [
                "idle",
                "thinking",
                "working",
                "approval",
                "question",
                "finished",
                "error",
                "rateLimited",
            ] {
                assert!(words.contains_key(&format!("state.{s}")), "{tag} lacks state.{s}");
            }
        }
    }

    /// A phone that trusts only ASTRA's authority connects by address and
    /// the handshake checks out (OpenSSL here; Schannel on Windows).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_phone_trusting_the_authority_connects_by_address() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let ca = astra_platform::certificate::authority(now_secs()).unwrap();
            let ip: IpAddr = "127.0.0.1".parse().unwrap();
            let acceptor = acceptor_for(&ca.cert_der, &ca.key_pkcs8_der, &[ip]).unwrap();
            let listener = tokio::net::TcpListener::bind((ip, 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(async move {
                let (tcp, _) = listener.accept().await.unwrap();
                let mut tls = acceptor.accept(tcp).await.unwrap();
                use tokio::io::AsyncWriteExt;
                tls.write_all(b"hola").await.unwrap();
                tls.shutdown().await.ok();
            });
            let root = native_tls::Certificate::from_der(&ca.cert_der).unwrap();
            let connector = native_tls::TlsConnector::builder()
                .disable_built_in_roots(true)
                .add_root_certificate(root)
                .build()
                .unwrap();
            let connector = tokio_native_tls::TlsConnector::from(connector);
            let tcp = tokio::net::TcpStream::connect((ip, port)).await.unwrap();
            let mut tls = connector.connect("127.0.0.1", tcp).await.expect("trusted by address");
            use tokio::io::AsyncReadExt;
            let mut got = Vec::new();
            tls.read_to_end(&mut got).await.ok();
            assert_eq!(got, b"hola");
            server.await.unwrap();

            // Without the authority, the phone refuses it.
            let ip2 = ip;
            let acceptor = acceptor_for(&ca.cert_der, &ca.key_pkcs8_der, &[ip2]).unwrap();
            let listener = tokio::net::TcpListener::bind((ip2, 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(async move {
                if let Ok((tcp, _)) = listener.accept().await {
                    let _ = acceptor.accept(tcp).await;
                }
            });
            let plain = tokio_native_tls::TlsConnector::from(
                native_tls::TlsConnector::builder()
                    .disable_built_in_roots(true)
                    .build()
                    .unwrap(),
            );
            let tcp = tokio::net::TcpStream::connect((ip2, port)).await.unwrap();
            assert!(plain.connect("127.0.0.1", tcp).await.is_err());
        });
    }
}
