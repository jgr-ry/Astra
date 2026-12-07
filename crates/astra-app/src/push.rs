//! «Avisos del PC en el iPhone» and «Buscar mi iPhone» (`astra_core::webpush`
//! has the rules and their tests): the PC's alerts as the iPhone's own
//! notifications, through Web Push to the island on the phone kept on the
//! Home Screen (iOS 16.4+, HTTPS only: crates/astra-app/assets/remote/sw.js).
//!
//! - ASTRA's VAPID key: a P-256 key made once, kept in the system's secret
//!   store (`remote-push-key`); its public half goes to the page.
//! - The phones that subscribed (their endpoint and keys) are a secret too
//!   (`remote-push-phones`): with them, anyone holding ASTRA's key could
//!   reach the phone.
//! - Each alert is encrypted for the phone and posted to Apple's push
//!   service (`*.push.apple.com` only, no redirects): the one data flow that
//!   leaves the home network for this. Apple sees that a message goes to
//!   the phone, its size and when; not what it says.
//! - Off unless switched on (Settings › iPhone); each kind ticked, paced, a
//!   phone Apple says is gone (404/410) forgotten. Nothing that is said is
//!   logged, nor the endpoints.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use astra_core::webpush::{self, Answer, Kind, Pacer, Subscription, Token};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::AppCore;

/// The VAPID private key (base64url, 32 bytes) in the keyring.
const KEY: &str = "remote-push-key";
/// The phones subscribed (JSON) in the keyring.
const PHONES: &str = "remote-push-phones";
const TIMEOUT: Duration = Duration::from_secs(15);

static PACER: Mutex<Option<Pacer>> = Mutex::new(None);
static TOKEN: Mutex<Option<Token>> = Mutex::new(None);
/// The phones as last read or written (None: not read yet).
static LIST: Mutex<Option<Vec<Subscription>>> = Mutex::new(None);
static LAST: Mutex<Option<Last>> = Mutex::new(None);
/// One change of the stored list at a time.
static WRITING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// How the last send went, for Settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Last {
    pub at_ms: i64,
    /// Phones Apple took it for.
    pub delivered: usize,
    /// Why not, for the others: "gone", "tooMany", "network", Apple's reason…
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushStatus {
    /// iPhones subscribed.
    pub phones: usize,
    pub last: Option<Last>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(TIMEOUT)
                .https_only(true)
                // Apple's endpoint is posted to as it is: never somewhere it points.
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
                .build()
                .ok()
        })
        .as_ref()
}

/// ASTRA's VAPID private key: the one kept, or a new one. Blocks (keyring).
fn key() -> Result<Vec<u8>, String> {
    if let Some(k) = astra_platform::secrets::read_secret(KEY).and_then(|s| webpush::unb64(s.trim())) {
        if webpush::valid_secret(&k) {
            return Ok(k);
        }
    }
    let k = random_secret()?;
    astra_platform::secrets::write_secret(KEY, &webpush::b64(&k)).map_err(|_| "keyStore".to_string())?;
    tracing::info!(target: "phone", "push: key made");
    Ok(k)
}

fn random_secret() -> Result<Vec<u8>, String> {
    // Almost every 32 random bytes are a P-256 key; one in ~2^32 is not.
    for _ in 0..8 {
        let mut b = [0u8; 32];
        getrandom::fill(&mut b).map_err(|_| "system".to_string())?;
        if webpush::valid_secret(&b) {
            return Ok(b.to_vec());
        }
    }
    Err("system".into())
}

/// The public key for the page's `applicationServerKey` (base64url).
pub(crate) async fn public_key() -> Result<String, String> {
    let k = tauri::async_runtime::spawn_blocking(key)
        .await
        .map_err(|_| "system".to_string())??;
    webpush::public_key(&k)
        .map(|p| webpush::b64(&p))
        .map_err(|_| "key".to_string())
}

async fn phones() -> Vec<Subscription> {
    if let Some(l) = LIST.lock().clone() {
        return l;
    }
    let stored = tauri::async_runtime::spawn_blocking(|| astra_platform::secrets::read_secret(PHONES))
        .await
        .ok()
        .flatten();
    let list = webpush::read_list(stored.as_deref());
    *LIST.lock() = Some(list.clone());
    list
}

/// Changes the stored list (one change at a time).
async fn change(f: impl FnOnce(&mut Vec<Subscription>)) -> Result<usize, String> {
    let _one = WRITING.lock().await;
    let mut list = phones().await;
    let before = list.clone();
    f(&mut list);
    if list == before {
        return Ok(list.len());
    }
    let n = list.len();
    let json = serde_json::to_string(&list).map_err(|_| "system".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        if n == 0 {
            astra_platform::secrets::delete_secret(PHONES)
        } else {
            astra_platform::secrets::write_secret(PHONES, &json)
        }
    })
    .await
    .map_err(|_| "keyStore".to_string())?
    .map_err(|_| "keyStore".to_string())?;
    *LIST.lock() = Some(list);
    Ok(n)
}

/// A phone subscribed (from its page, with the island's secret).
pub(crate) async fn subscribe(s: Subscription) -> Result<usize, String> {
    let n = change(|l| webpush::keep(l, s)).await?;
    tracing::info!(target: "phone", phones = n, "push: a phone subscribed");
    Ok(n)
}

/// A phone stopped (its page's switch).
pub(crate) async fn unsubscribe(endpoint: &str) -> Result<usize, String> {
    let n = change(|l| l.retain(|s| s.endpoint != endpoint)).await?;
    tracing::info!(target: "phone", phones = n, "push: a phone unsubscribed");
    Ok(n)
}

/// Every phone forgotten (Settings, or a new link for the island).
pub(crate) async fn forget_all() -> Result<(), String> {
    change(Vec::clear).await?;
    LAST.lock().take();
    tracing::info!(target: "phone", "push: phones forgotten");
    Ok(())
}

/// The JWT for this audience: the one kept while fresh, else a new one.
fn token(aud: &str, key: &[u8]) -> Result<String, String> {
    let now = now_ms() / 1000;
    let mut t = TOKEN.lock();
    if let Some(t) = t.as_ref().filter(|t| t.fresh(aud, now)) {
        return Ok(t.jwt.clone());
    }
    let exp = now + webpush::JWT_LIFETIME_SECS;
    let jwt = webpush::vapid_jwt(aud, exp, webpush::SUBJECT, key).map_err(|_| "key".to_string())?;
    *t = Some(Token {
        aud: aud.to_string(),
        exp,
        jwt: jwt.clone(),
    });
    Ok(jwt)
}

/// Posts one message to one phone; what Apple said.
async fn post(http: &reqwest::Client, key: &[u8], public: &[u8], s: &Subscription, kind: Kind, msg: &[u8]) -> Result<(), String> {
    let aud = webpush::audience(&s.endpoint).ok_or("endpoint")?;
    let ua = webpush::unb64(&s.p256dh).ok_or("endpoint")?;
    let auth = webpush::unb64(&s.auth).ok_or("endpoint")?;
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|_| "system".to_string())?;
    let one = random_secret()?;
    let body = webpush::encrypt(msg, &ua, &auth, &one, &salt).map_err(|_| "key".to_string())?;
    let jwt = token(&aud, key)?;
    let mut req = http
        .post(&s.endpoint)
        .header("TTL", kind.ttl().to_string())
        .header("Urgency", kind.urgency())
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("Authorization", webpush::authorization(&jwt, public))
        .body(body);
    // One of these replaces the one before it not yet delivered (RFC 8030 §5.4).
    if matches!(kind, Kind::Agent | Kind::Timer | Kind::Battery | Kind::Find) {
        req = req.header("Topic", kind.id());
    }
    let r = req.send().await.map_err(|_| "network".to_string())?;
    let status = r.status().as_u16();
    match webpush::answer(status) {
        Answer::Delivered => Ok(()),
        Answer::Gone => Err("gone".into()),
        Answer::TooMany => Err("tooMany".into()),
        Answer::TooLarge => Err("tooLarge".into()),
        Answer::Refused => {
            let body = r.bytes().await.unwrap_or_default();
            Err(webpush::reason(&body).unwrap_or_else(|| format!("http{status}")))
        }
    }
}

/// Sends one message to every phone; how many took it.
async fn send_all(kind: Kind, msg: String) -> Result<usize, String> {
    let list = phones().await;
    if list.is_empty() {
        return Err("noPhone".into());
    }
    let http = client().ok_or("network")?;
    let key = tauri::async_runtime::spawn_blocking(key)
        .await
        .map_err(|_| "system".to_string())??;
    let public = webpush::public_key(&key).map_err(|_| "key".to_string())?;
    let mut delivered = 0;
    let mut error = None;
    let mut gone = Vec::new();
    for s in &list {
        match post(http, &key, &public, s, kind, msg.as_bytes()).await {
            Ok(()) => delivered += 1,
            Err(e) => {
                if e == "gone" {
                    gone.push(s.endpoint.clone());
                } else if e == "tooMany" {
                    if let Some(p) = PACER.lock().as_mut() {
                        p.back_off(now_ms());
                    }
                }
                error = Some(e);
            }
        }
    }
    if !gone.is_empty() {
        let _ = change(|l| l.retain(|s| !gone.contains(&s.endpoint))).await;
    }
    tracing::info!(target: "phone", kind = kind.id(), delivered, error = error.as_deref().unwrap_or(""), "push: sent");
    *LAST.lock() = Some(Last {
        at_ms: now_ms(),
        delivered,
        error: error.clone(),
    });
    match (delivered, error) {
        (0, Some(e)) => Err(e),
        (n, _) => Ok(n),
    }
}

/// Whether this kind may go now: its switch, the island on the phone on,
/// HTTPS on (a service worker needs it), the pace.
fn may(core: &AppCore, kind: Kind) -> bool {
    let wanted = core.features.lock().remote && {
        let g = core.general.lock();
        g.remote_https && g.phone_push.wants(kind)
    };
    wanted && PACER.lock().get_or_insert_with(Pacer::default).allow(kind, now_ms())
}

/// An alert of the PC's, to the iPhone when its kind is ticked. Returns at
/// once (the send runs on its own); a text with a code says nothing.
pub fn alert(core: &AppCore, kind: Kind, title: &str, body: &str) {
    if !may(core, kind) {
        return;
    }
    let Some(msg) = webpush::message(kind, title, body) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let _ = send_all(kind, msg).await;
    });
}

/// The same, with the words from the catalogue (`push.<kind>Title/Body`).
pub fn alert_t(core: &AppCore, kind: Kind, args: &[(&str, &str)]) {
    // The catalogue is read only for a kind that is on.
    let on = core.features.lock().remote && core.general.lock().phone_push.wants(kind);
    if !on {
        return;
    }
    let (title, body) = {
        let c = core.catalog.lock();
        (
            c.t(&format!("push.{}Title", kind.id()), args),
            c.t(&format!("push.{}Body", kind.id()), args),
        )
    };
    alert(core, kind, &title, &body);
}

/// The PC's battery as last seen, to tell the moment it goes low.
static BATTERY: Mutex<Option<(u8, bool)>> = Mutex::new(None);
/// Under this percent on battery (the same as the battery saver's "low").
const LOW_BATTERY: u8 = 20;

/// After a power change: the PC's battery, if it just went low.
pub fn power_changed(core: &AppCore, p: astra_platform::power::PowerState) {
    let Some(level) = p.battery else { return };
    let now = (level, p.on_battery);
    let before = BATTERY.lock().replace(now);
    if webpush::battery_went_low(before, now, LOW_BATTERY) {
        let percent = level.to_string();
        alert_t(core, Kind::Battery, &[("percent", &percent)]);
    }
}

// ── Commands ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn push_status() -> PushStatus {
    PushStatus {
        phones: phones().await.len(),
        last: LAST.lock().clone(),
    }
}

/// «Probar» (Settings): one alert to every phone, now.
#[tauri::command]
pub async fn push_test(app: AppHandle) -> Result<usize, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    test(&core).await
}

pub(crate) async fn test(core: &AppCore) -> Result<usize, String> {
    if !core.features.lock().remote || !core.general.lock().phone_push.any() {
        return Err("off".into());
    }
    if !core.general.lock().remote_https {
        return Err("https".into());
    }
    if !PACER.lock().get_or_insert_with(Pacer::default).allow(Kind::Test, now_ms()) {
        return Err("tooMany".into());
    }
    let (title, body) = {
        let c = core.catalog.lock();
        (c.t("push.testTitle", &[]), c.t("push.testBody", &[]))
    };
    let msg = webpush::message(Kind::Test, &title, &body).ok_or("system")?;
    send_all(Kind::Test, msg).await
}

/// «Olvidar los iPhone» (Settings).
#[tauri::command]
pub async fn push_forget() -> Result<(), String> {
    forget_all().await
}

/// «Buscar mi iPhone» (the palette): a notification with sound on every
/// subscribed phone. How many took it; "noPhone", "off", "https"…
#[tauri::command]
pub async fn push_find_phone(app: AppHandle) -> Result<usize, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().remote || !core.general.lock().phone_push.find {
        return Err("off".into());
    }
    if !core.general.lock().remote_https {
        return Err("https".into());
    }
    if !PACER.lock().get_or_insert_with(Pacer::default).allow(Kind::Find, now_ms()) {
        return Err("tooMany".into());
    }
    // The name phones know this PC by (Settings › Phone), else its own.
    let pc = Some(core.general.lock().phone_name.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(crate::phone::pc_name);
    let (title, body) = {
        let c = core.catalog.lock();
        (c.t("push.findTitle", &[]), c.t("push.findBody", &[("pc", &pc)]))
    };
    let msg = webpush::message(Kind::Find, &title, &body).ok_or("system")?;
    tracing::info!(target: "phone", "push: looking for the iPhone");
    let result = send_all(Kind::Find, msg).await;
    // Said honestly in the island, with «Abrir Buscar» (icloud.com/find
    // rings it even on silent): a notification only sounds if the iPhone
    // is not silenced.
    let (title, text) = {
        let c = core.catalog.lock();
        match &result {
            Ok(_) => (c.t("push.sentTitle", &[]), c.t("push.sentText", &[])),
            Err(e) if e == "noPhone" || e == "network" => (c.t("push.notSentTitle", &[]), c.t(&format!("push.notSent.{e}"), &[])),
            Err(e) => (c.t("push.notSentTitle", &[]), c.t("push.notSent.other", &[("why", e)])),
        }
    };
    crate::surface::notice(
        &app,
        serde_json::json!({ "id": format!("find-{}", now_ms()), "title": title, "text": text, "find": true }),
    );
    result
}
