//! «Avisos del PC en el iPhone»: Web Push from the PC to the island on the
//! phone, kept on the iPhone's Home Screen (iOS 16.4+ lets a Home Screen web
//! app subscribe to pushes: WebKit, "Web Push for Web Apps on iOS and
//! iPadOS", https://webkit.org/blog/13878/). Pure: the subscription the page
//! sends, the message's encryption, the server's signature, what may be said
//! and how often; the app sends it (crates/astra-app/src/push.rs).
//!
//! - The message goes to the push service the phone chose (Apple's,
//!   `https://web.push.apple.com/…`) over the internet: RFC 8030. Only Apple's
//!   endpoints are taken (`push_host_ok`): the PC never posts anywhere else.
//! - Encrypted for the phone (RFC 8291, "aes128gcm" of RFC 8188): a new
//!   P-256 key and salt for each message, ECDH with the phone's key, HKDF
//!   with its 16-byte secret; Apple carries it but cannot read it.
//! - Signed by ASTRA (VAPID, RFC 8292): a JWT (ES256) with the push
//!   service's origin, an expiry under a day (Apple refuses more,
//!   `BadJwtToken`) and a subject that is an https URL or `mailto:`.
//!   Apple: "Sending web push notifications in web apps and browsers",
//!   https://developer.apple.com/documentation/usernotifications/sending-web-push-notifications-in-web-apps-and-browsers
//! - What is said is short, one line, and never a one-time code or a key
//!   (`message`).

use std::collections::VecDeque;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes128Gcm, KeyInit, Nonce};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::shortcuts::Reject;

/// The record size written in the header (RFC 8291 §4: more than the
/// message, its delimiter and the tag; 4096 as in its example).
pub const RECORD_SIZE: u32 = 4096;
/// The most a message may say (RFC 8291 §4: 4096 octets of body, less the
/// 86-octet header, one of padding and the 16 of the tag). Apple's limit is
/// the same 4 KB (`PayloadTooLarge`).
pub const MAX_PLAINTEXT: usize = 3993;
/// iPhones kept at most (each with its own subscription).
pub const MAX_PHONES: usize = 4;
/// The longest endpoint taken (Apple's are some 150 characters).
pub const MAX_ENDPOINT: usize = 512;
/// The JWT's subject: who runs the server, an https URL (Apple refuses
/// one that is neither a URL nor `mailto:`). ASTRA's project page: no
/// address of the user's ever goes to Apple.
pub const SUBJECT: &str = "https://github.com/jgr-ry/ASTRA-UPDATES";
/// A JWT is made for 12 hours (Apple: at most a day ahead) and used again
/// until an hour is left (Apple: "Don't refresh your JWT more frequently
/// than once per hour").
pub const JWT_LIFETIME_SECS: i64 = 12 * 3600;
pub const JWT_RENEW_BEFORE_SECS: i64 = 3600;
/// The longest title and text said (the lock screen shows two lines).
pub const MAX_TITLE: usize = 60;
pub const MAX_BODY: usize = 160;
/// Messages a minute, all together; and the pause after Apple said "too many".
pub const PER_MINUTE: usize = 12;
pub const BACKOFF_MS: i64 = 60_000;

/// What the push failed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A key that is not a P-256 key (the phone's, or a stored one).
    Key,
    /// The phone's secret is not 16 bytes.
    Auth,
    /// More than `MAX_PLAINTEXT`.
    TooLong,
    /// The cipher refused (never with valid keys).
    Cipher,
}

// ── The subscription the page sends ─────────────────────────────────────────

/// An iPhone that asked for the PC's alerts: where its push service takes
/// them and its keys (base64url, as `PushSubscription.toJSON()` gives them).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub endpoint: String,
    /// The phone's P-256 public key, 65 bytes uncompressed.
    pub p256dh: String,
    /// Its 16-byte authentication secret.
    pub auth: String,
    /// When it was added (Unix ms): the oldest goes first when full.
    #[serde(default)]
    pub added_ms: i64,
}

#[derive(Deserialize)]
struct SubscriptionJson {
    endpoint: String,
    keys: KeysJson,
}

#[derive(Deserialize)]
struct KeysJson {
    p256dh: String,
    auth: String,
}

/// Whether the endpoint is Apple's push service: `https://`, a host under
/// `push.apple.com` (Apple: "allow access for `https://*.push.apple.com`"),
/// the default port, no user or odd characters. Anything else is refused,
/// so a page that holds the secret cannot make the PC post elsewhere.
pub fn push_host_ok(endpoint: &str) -> bool {
    let Some(rest) = endpoint.strip_prefix("https://") else {
        return false;
    };
    if endpoint.len() > MAX_ENDPOINT
        || endpoint
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\' | '@' | '#' | '<' | '>'))
    {
        return false;
    }
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.strip_suffix(":443").unwrap_or(host);
    let labels_ok = host
        .split('.')
        .all(|l| !l.is_empty() && l.len() <= 63 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    labels_ok && host.ends_with(".push.apple.com") && !path.is_empty()
}

/// The push service's origin, the JWT's audience: `https://<host>`.
pub fn audience(endpoint: &str) -> Option<String> {
    let rest = endpoint.strip_prefix("https://")?;
    let host = rest.split(['/', '?']).next()?;
    let host = host.strip_suffix(":443").unwrap_or(host);
    (!host.is_empty()).then(|| format!("https://{host}"))
}

/// The page's subscription, checked: Apple's endpoint, a P-256 key and a
/// 16-byte secret.
pub fn parse_subscription(body: &[u8], now_ms: i64) -> Result<Subscription, Reject> {
    if body.len() > 2048 {
        return Err(Reject::TooLarge);
    }
    let s: SubscriptionJson = serde_json::from_slice(body).map_err(|_| Reject::BadRequest)?;
    if !push_host_ok(&s.endpoint) {
        return Err(Reject::BadRequest);
    }
    let key = B64
        .decode(s.keys.p256dh.trim_end_matches('='))
        .map_err(|_| Reject::BadRequest)?;
    let auth = B64
        .decode(s.keys.auth.trim_end_matches('='))
        .map_err(|_| Reject::BadRequest)?;
    if key.len() != 65 || PublicKey::from_sec1_bytes(&key).is_err() || auth.len() != 16 {
        return Err(Reject::BadRequest);
    }
    Ok(Subscription {
        endpoint: s.endpoint,
        p256dh: B64.encode(key),
        auth: B64.encode(auth),
        added_ms: now_ms,
    })
}

#[derive(Deserialize)]
struct EndpointJson {
    endpoint: String,
}

/// The endpoint the page stopped (its own unsubscribe).
pub fn parse_endpoint(body: &[u8]) -> Result<String, Reject> {
    if body.len() > 2048 {
        return Err(Reject::TooLarge);
    }
    let e: EndpointJson = serde_json::from_slice(body).map_err(|_| Reject::BadRequest)?;
    if !push_host_ok(&e.endpoint) {
        return Err(Reject::BadRequest);
    }
    Ok(e.endpoint)
}

/// Adds the phone (the same endpoint again replaces it, keeping its first
/// date); full, the oldest goes.
pub fn keep(list: &mut Vec<Subscription>, s: Subscription) {
    if let Some(old) = list.iter_mut().find(|x| x.endpoint == s.endpoint) {
        let added = old.added_ms;
        *old = Subscription { added_ms: added, ..s };
        return;
    }
    list.push(s);
    list.sort_by_key(|x| x.added_ms);
    while list.len() > MAX_PHONES {
        list.remove(0);
    }
}

/// The kept list as stored (a secret: the endpoints and keys reach the phone).
pub fn read_list(stored: Option<&str>) -> Vec<Subscription> {
    let mut list: Vec<Subscription> = stored.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
    list.retain(|s| push_host_ok(&s.endpoint));
    list.truncate(MAX_PHONES);
    list
}

// ── Keys ────────────────────────────────────────────────────────────────────

/// Whether 32 bytes are a P-256 private key (almost every random value is).
pub fn valid_secret(bytes: &[u8]) -> bool {
    bytes.len() == 32 && SecretKey::from_slice(bytes).is_ok()
}

/// The public key of a private one, 65 bytes uncompressed (what the page
/// passes as `applicationServerKey`).
pub fn public_key(secret: &[u8]) -> Result<Vec<u8>, Error> {
    let sk = SecretKey::from_slice(secret).map_err(|_| Error::Key)?;
    Ok(sk.public_key().to_encoded_point(false).as_bytes().to_vec())
}

pub fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

pub fn unb64(s: &str) -> Option<Vec<u8>> {
    B64.decode(s.trim_end_matches('=')).ok()
}

// ── RFC 8291: the message, encrypted for the phone ──────────────────────────

/// The body to post: the 86-octet "aes128gcm" header (salt, record size,
/// the server's one-message public key) and the single record. `as_secret`
/// and `salt` must be new random values for every message (the app's).
pub fn encrypt(plaintext: &[u8], ua_public: &[u8], auth: &[u8], as_secret: &[u8], salt: &[u8; 16]) -> Result<Vec<u8>, Error> {
    if plaintext.len() > MAX_PLAINTEXT {
        return Err(Error::TooLong);
    }
    if auth.len() != 16 {
        return Err(Error::Auth);
    }
    let ua = PublicKey::from_sec1_bytes(ua_public).map_err(|_| Error::Key)?;
    let sk = SecretKey::from_slice(as_secret).map_err(|_| Error::Key)?;
    let as_public = sk.public_key().to_encoded_point(false);
    let as_public = as_public.as_bytes();
    let ua_public = ua.to_encoded_point(false);
    let ua_public = ua_public.as_bytes();
    // §3.1: ECDH(as_private, ua_public).
    let shared = p256::ecdh::diffie_hellman(sk.to_nonzero_scalar(), ua.as_affine());
    // §3.3: HKDF(salt = auth, IKM = ecdh, info = "WebPush: info" 0 ua as, L = 32).
    let mut key_info = Vec::with_capacity(14 + 130);
    key_info.extend_from_slice(b"WebPush: info\0");
    key_info.extend_from_slice(ua_public);
    key_info.extend_from_slice(as_public);
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes())
        .expand(&key_info, &mut ikm)
        .map_err(|_| Error::Cipher)?;
    // RFC 8188 §2.2–2.3: the content key and the nonce from the salt.
    let prk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    prk.expand(b"Content-Encoding: aes128gcm\0", &mut cek)
        .map_err(|_| Error::Cipher)?;
    prk.expand(b"Content-Encoding: nonce\0", &mut nonce)
        .map_err(|_| Error::Cipher)?;
    // One record: the message, then the last record's delimiter 0x02 (RFC 8188 §2).
    let mut record = Vec::with_capacity(plaintext.len() + 1);
    record.extend_from_slice(plaintext);
    record.push(2);
    let sealed = Aes128Gcm::new_from_slice(&cek)
        .map_err(|_| Error::Cipher)?
        .encrypt(Nonce::from_slice(&nonce), record.as_slice())
        .map_err(|_| Error::Cipher)?;
    let mut out = Vec::with_capacity(86 + sealed.len());
    out.extend_from_slice(salt);
    out.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    out.push(as_public.len() as u8);
    out.extend_from_slice(as_public);
    out.extend_from_slice(&sealed);
    Ok(out)
}

// ── RFC 8292: ASTRA's signature ─────────────────────────────────────────────

/// The JWT for `aud` until `exp` (Unix seconds): ES256 over
/// `{"typ":"JWT","alg":"ES256"}` and `{"aud","exp","sub"}` (RFC 8292 §2),
/// the signature as r‖s (RFC 7518 §3.4).
pub fn vapid_jwt(aud: &str, exp: i64, sub: &str, key: &[u8]) -> Result<String, Error> {
    let signer = SigningKey::from_slice(key).map_err(|_| Error::Key)?;
    let header = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = serde_json::json!({ "aud": aud, "exp": exp, "sub": sub });
    let claims = B64.encode(serde_json::to_vec(&claims).map_err(|_| Error::Cipher)?);
    let input = format!("{header}.{claims}");
    let sig: Signature = signer.sign(input.as_bytes());
    Ok(format!("{input}.{}", B64.encode(sig.to_bytes())))
}

/// The `Authorization` header (RFC 8292 §3): `vapid t=<jwt>, k=<public key>`.
pub fn authorization(jwt: &str, public: &[u8]) -> String {
    format!("vapid t={jwt}, k={}", B64.encode(public))
}

/// A JWT kept for an audience until it is due for renewal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub aud: String,
    pub exp: i64,
    pub jwt: String,
}

impl Token {
    pub fn fresh(&self, aud: &str, now_secs: i64) -> bool {
        self.aud == aud && self.exp - now_secs > JWT_RENEW_BEFORE_SECS
    }
}

// ── What is said, and how often ─────────────────────────────────────────────

/// What the PC tells the iPhone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A code agent waits for a permission.
    Agent,
    /// The timer ended.
    Timer,
    /// A reminder's time came.
    Reminder,
    /// A download finished.
    Download,
    /// A call missed on the PC.
    Call,
    /// The PC's battery is low.
    Battery,
    /// «Buscar mi iPhone»: the PC is looking for it.
    Find,
    /// «Probar» in Settings.
    Test,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Agent,
        Kind::Timer,
        Kind::Reminder,
        Kind::Download,
        Kind::Call,
        Kind::Battery,
        Kind::Find,
        Kind::Test,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Agent => "agent",
            Kind::Timer => "timer",
            Kind::Reminder => "reminder",
            Kind::Download => "download",
            Kind::Call => "call",
            Kind::Battery => "battery",
            Kind::Find => "find",
            Kind::Test => "test",
        }
    }

    /// How long Apple may keep it for a phone that is off (`TTL`): what is
    /// news now is no use tomorrow; the search is no use in two minutes.
    pub fn ttl(self) -> u32 {
        match self {
            Kind::Find => 120,
            Kind::Agent | Kind::Test => 600,
            Kind::Timer | Kind::Reminder | Kind::Call => 3600,
            Kind::Download | Kind::Battery => 1800,
        }
    }

    /// `Urgency`: "high" is delivered at once (Apple: "To attempt to
    /// deliver the notification immediately, specify `high`").
    pub fn urgency(self) -> &'static str {
        match self {
            Kind::Download | Kind::Battery => "normal",
            _ => "high",
        }
    }

    /// The least time between two of the same kind (ms): an agent that
    /// asks and asks again, a burst of downloads, says it once.
    fn gap_ms(self) -> i64 {
        match self {
            Kind::Agent => 20_000,
            Kind::Download => 15_000,
            Kind::Battery => 30 * 60_000,
            Kind::Find => 5_000,
            Kind::Timer | Kind::Reminder | Kind::Call | Kind::Test => 2_000,
        }
    }

    fn slot(self) -> usize {
        Kind::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }
}

/// The message as the service worker reads it: `t` title, `b` text, `k` its
/// kind, `tag` (the same tag replaces the one before on the phone).
/// One line each, shortened; a one-time code or a key never goes: a text
/// with one says nothing of it (`None`: nothing is sent).
pub fn message(kind: Kind, title: &str, body: &str) -> Option<String> {
    if crate::otp::find_code(title, body).is_some() {
        return None;
    }
    let title = shorten(&crate::redact::redact(title), MAX_TITLE);
    let body = shorten(&crate::redact::redact(body), MAX_BODY);
    if title.is_empty() {
        return None;
    }
    let tag = match kind {
        Kind::Agent | Kind::Timer | Kind::Battery | Kind::Find => format!("astra-{}", kind.id()),
        _ => format!("astra-{}-{}", kind.id(), stamp(&title, &body)),
    };
    let v = serde_json::json!({ "t": title, "b": body, "k": kind.id(), "tag": tag });
    let s = serde_json::to_string(&v).ok()?;
    (s.len() <= MAX_PLAINTEXT).then_some(s)
}

fn stamp(title: &str, body: &str) -> String {
    use sha2::Digest;
    let d = Sha256::digest(format!("{title}\n{body}").as_bytes());
    B64.encode(&d[..6])
}

fn shorten(s: &str, max: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max {
        one
    } else {
        let mut out: String = one.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// How often: each kind its own gap, `PER_MINUTE` all together, and a
/// pause after Apple said "too many" (429).
#[derive(Debug, Clone, Default)]
pub struct Pacer {
    last: [Option<i64>; Kind::ALL.len()],
    recent: VecDeque<i64>,
    paused_until: i64,
}

impl Pacer {
    pub fn allow(&mut self, kind: Kind, now_ms: i64) -> bool {
        if now_ms < self.paused_until {
            return false;
        }
        while self.recent.front().is_some_and(|t| now_ms - t >= 60_000) {
            self.recent.pop_front();
        }
        // The search is asked for by a person, now: only its own gap.
        if kind != Kind::Find && self.recent.len() >= PER_MINUTE {
            return false;
        }
        if self.last[kind.slot()].is_some_and(|t| now_ms - t < kind.gap_ms()) {
            return false;
        }
        self.last[kind.slot()] = Some(now_ms);
        self.recent.push_back(now_ms);
        true
    }

    /// Apple asked to slow down.
    pub fn back_off(&mut self, now_ms: i64) {
        self.paused_until = now_ms + BACKOFF_MS;
    }
}

/// What Apple's answer means (its table of status codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// 201 (any 2xx).
    Delivered,
    /// 404 or 410: the subscription is gone; forget the phone.
    Gone,
    /// 429: too many; wait.
    TooMany,
    /// 413: too large (never with `message`).
    TooLarge,
    /// 400/403 (a request or a signature refused), 5xx: kept, said in Settings.
    Refused,
}

pub fn answer(status: u16) -> Answer {
    match status {
        200..=299 => Answer::Delivered,
        404 | 410 => Answer::Gone,
        429 => Answer::TooMany,
        413 => Answer::TooLarge,
        _ => Answer::Refused,
    }
}

/// Apple's `reason` (`BadJwtToken`…), if its answer has one: only a known
/// word, for the log and Settings.
pub fn reason(body: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    let r = v.get("reason")?.as_str()?;
    (r.len() <= 40 && r.chars().all(|c| c.is_ascii_alphanumeric())).then(|| r.to_string())
}

/// A countdown's length as the alert says it: "45 s", "5 min", "1 h 30 min".
pub fn length(ms: u64) -> String {
    let s = (ms + 500) / 1000;
    if s < 60 {
        return format!("{s} s");
    }
    let m = (s + 30) / 60;
    match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// The PC's battery went low just now: on battery, from above `threshold`
/// to at or under it (once per discharge; plugging in starts over).
pub fn battery_went_low(before: Option<(u8, bool)>, now: (u8, bool), threshold: u8) -> bool {
    let (level, on_battery) = now;
    if !on_battery || level > threshold {
        return false;
    }
    match before {
        Some((was, was_on_battery)) => !was_on_battery || was > threshold,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::VerifyingKey;

    fn d(s: &str) -> Vec<u8> {
        let clean: String = s.split_whitespace().collect();
        B64.decode(clean).unwrap()
    }

    // RFC 8291 §5 and Appendix A: the example message, keys and result.
    const PLAINTEXT: &[u8] = b"When I grow up, I want to be a watermelon";
    const AUTH: &str = "BTBZMqHH6r4Tts7J_aSIgg";
    const UA_PRIVATE: &str = "q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94";
    const UA_PUBLIC: &str = "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcx aOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
    const AS_PRIVATE: &str = "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw";
    const AS_PUBLIC: &str = "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIg Dll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8";
    const SALT: &str = "DGv6ra1nlYgDCS1FRnbzlw";
    const BODY: &str = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml
        mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT
        pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";

    #[test]
    fn the_rfc_8291_example_comes_out_byte_for_byte() {
        let salt: [u8; 16] = d(SALT).try_into().unwrap();
        let out = encrypt(PLAINTEXT, &d(UA_PUBLIC), &d(AUTH), &d(AS_PRIVATE), &salt).unwrap();
        assert_eq!(out, d(BODY));
        // The 86-octet header of Appendix A, and the sender's key inside it.
        assert_eq!(out.len(), 86 + PLAINTEXT.len() + 1 + 16);
        assert_eq!(&out[16..20], &4096u32.to_be_bytes());
        assert_eq!(out[20], 65);
        assert_eq!(&out[21..86], d(AS_PUBLIC).as_slice());
        assert_eq!(public_key(&d(AS_PRIVATE)).unwrap(), d(AS_PUBLIC));
    }

    /// The phone's side (RFC 8291 §3.4 "for a user agent"), to read back
    /// what `encrypt` made with keys of its own.
    fn decrypt(body: &[u8], ua_private: &[u8], auth: &[u8]) -> Vec<u8> {
        let salt = &body[..16];
        let id_len = body[20] as usize;
        let as_public = &body[21..21 + id_len];
        let sk = SecretKey::from_slice(ua_private).unwrap();
        let ua_public = sk.public_key().to_encoded_point(false);
        let as_key = PublicKey::from_sec1_bytes(as_public).unwrap();
        let shared = p256::ecdh::diffie_hellman(sk.to_nonzero_scalar(), as_key.as_affine());
        let mut info = b"WebPush: info\0".to_vec();
        info.extend_from_slice(ua_public.as_bytes());
        info.extend_from_slice(as_public);
        let mut ikm = [0u8; 32];
        Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes())
            .expand(&info, &mut ikm)
            .unwrap();
        let prk = Hkdf::<Sha256>::new(Some(salt), &ikm);
        let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
        prk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).unwrap();
        prk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
        let mut plain = Aes128Gcm::new_from_slice(&cek)
            .unwrap()
            .decrypt(Nonce::from_slice(&nonce), &body[21 + id_len..])
            .unwrap();
        assert_eq!(plain.pop(), Some(2), "the last record's delimiter");
        plain
    }

    #[test]
    fn the_phone_reads_what_was_sealed_and_only_with_its_secret() {
        let salt: [u8; 16] = d(SALT).try_into().unwrap();
        let rfc = decrypt(&d(BODY), &d(UA_PRIVATE), &d(AUTH));
        assert_eq!(rfc, PLAINTEXT);
        // Another one-message key and salt: other bytes, same message.
        let key = [7u8; 32];
        let msg = message(Kind::Timer, "Temporizador", "5 min · ha terminado").unwrap();
        let out = encrypt(msg.as_bytes(), &d(UA_PUBLIC), &d(AUTH), &key, &[9; 16]).unwrap();
        assert_ne!(out[86..], d(BODY)[86..]);
        assert_eq!(decrypt(&out, &d(UA_PRIVATE), &d(AUTH)), msg.as_bytes());
        // With another secret the tag does not hold.
        let other = encrypt(PLAINTEXT, &d(UA_PUBLIC), &[1; 16], &d(AS_PRIVATE), &salt).unwrap();
        assert_ne!(other, d(BODY));
    }

    #[test]
    fn bad_keys_and_long_messages_are_refused() {
        let salt = [0; 16];
        assert_eq!(encrypt(b"x", &[4; 65], &d(AUTH), &d(AS_PRIVATE), &salt), Err(Error::Key));
        assert_eq!(
            encrypt(b"x", &d(UA_PUBLIC), &[0; 15], &d(AS_PRIVATE), &salt),
            Err(Error::Auth)
        );
        assert_eq!(encrypt(b"x", &d(UA_PUBLIC), &d(AUTH), &[0; 32], &salt), Err(Error::Key));
        let long = vec![b'a'; MAX_PLAINTEXT + 1];
        assert_eq!(
            encrypt(&long, &d(UA_PUBLIC), &d(AUTH), &d(AS_PRIVATE), &salt),
            Err(Error::TooLong)
        );
        // The longest that fits makes exactly 4096 octets (RFC 8291 §4).
        let most = vec![b'a'; MAX_PLAINTEXT];
        assert_eq!(
            encrypt(&most, &d(UA_PUBLIC), &d(AUTH), &d(AS_PRIVATE), &salt).unwrap().len(),
            4096
        );
        assert!(!valid_secret(&[0; 32]) && !valid_secret(&[1; 31]) && valid_secret(&[1; 32]));
    }

    // RFC 8292 §2.4: the example token, its claims and the key that signed it.
    const RFC_JWT: &str = "eyJ0eXAiOiJKV1QiLCJhbGciOiJFUzI1NiJ9.eyJhdWQiOiJodHRwczovL3
        B1c2guZXhhbXBsZS5uZXQiLCJleHAiOjE0NTM1MjM3NjgsInN1YiI6Im1ha
        Wx0bzpwdXNoQGV4YW1wbGUuY29tIn0.i3CYb7t4xfxCDquptFOepC9GAu_H
        LGkMlMuCGSK2rpiUfnK9ojFwDXb1JrErtmysazNjjvW2L9OkSSHzvoD1oA";
    const RFC_K: &str = "BA1Hxzyi1RUM1b5wjxsn7nGxAszw2u61m164i3MrAIxHF6YK5h4SDYic-dR uU_RCPCfA5aq9ojSwk5Y2EmClBPs";

    fn verifies(jwt: &str, public: &[u8]) -> bool {
        let (input, sig) = jwt.rsplit_once('.').unwrap();
        let sig = Signature::from_slice(&B64.decode(sig).unwrap()).unwrap();
        VerifyingKey::from_sec1_bytes(public)
            .unwrap()
            .verify(input.as_bytes(), &sig)
            .is_ok()
    }

    #[test]
    fn the_rfc_8292_token_checks_out_and_ours_has_its_shape() {
        let rfc: String = RFC_JWT.split_whitespace().collect();
        assert!(verifies(&rfc, &d(RFC_K)), "the RFC's example signature (r‖s, ES256)");
        // Our token for the same claims: the same header and claims, byte
        // for byte; ECDSA signatures differ, ours verifies with our key.
        let key = [3u8; 32];
        let ours = vapid_jwt("https://push.example.net", 1_453_523_768, "mailto:push@example.com", &key).unwrap();
        let rfc_input = rfc.rsplit_once('.').unwrap().0;
        assert_eq!(ours.rsplit_once('.').unwrap().0, rfc_input);
        assert!(verifies(&ours, &public_key(&key).unwrap()));
        assert!(!verifies(&ours, &d(RFC_K)));
        assert_eq!(
            authorization("a.b.c", &d(RFC_K)),
            format!("vapid t=a.b.c, k={}", RFC_K.split_whitespace().collect::<String>())
        );
        assert_eq!(vapid_jwt("x", 0, "y", &[0; 32]), Err(Error::Key));
    }

    #[test]
    fn a_token_is_used_again_until_an_hour_is_left() {
        let t = Token {
            aud: "https://web.push.apple.com".into(),
            exp: 100_000,
            jwt: "j".into(),
        };
        assert!(t.fresh("https://web.push.apple.com", 100_000 - JWT_LIFETIME_SECS));
        assert!(t.fresh("https://web.push.apple.com", 100_000 - 3601));
        assert!(!t.fresh("https://web.push.apple.com", 100_000 - 3600));
        assert!(!t.fresh("https://other.push.apple.com", 0));
        // Apple refuses an expiry more than a day ahead.
        const { assert!(JWT_LIFETIME_SECS < 86_400) };
    }

    const APPLE: &str = "https://web.push.apple.com/QGuQyavXutnMH5bvaX7OV0eNyDLZFKcpqhybmPCQyBAB6jhvb5ypFO-OSZR_lgE5wA-PVMLDHEpi3OMVhbJW5bfbcOcrQhZpvPRDbYMn9KVy2wV4C1BaqyM3gNhq4Qpz2pHCD4v3jcGb39UyZFdQ";

    #[test]
    fn only_apple_s_push_service_is_taken() {
        assert!(push_host_ok(APPLE));
        assert!(push_host_ok("https://web.push.apple.com:443/abc"));
        for bad in [
            "http://web.push.apple.com/abc",
            "https://web.push.apple.com",
            "https://web.push.apple.com/",
            "https://push.apple.com.evil.example/abc",
            "https://evil.example/web.push.apple.com/abc",
            "https://user@web.push.apple.com/abc",
            "https://web.push.apple.com:8443/abc",
            "https://web.push.apple.com\\@evil.example/abc",
            "https://fcm.googleapis.com/fcm/send/abc",
            "https://192.168.1.20/abc",
            "https://web..push.apple.com/abc",
        ] {
            assert!(!push_host_ok(bad), "{bad}");
        }
        assert!(!push_host_ok(&format!("{APPLE}{}", "a".repeat(MAX_ENDPOINT))));
        assert_eq!(audience(APPLE).as_deref(), Some("https://web.push.apple.com"));
        assert_eq!(
            audience("https://web.push.apple.com:443/x").as_deref(),
            Some("https://web.push.apple.com")
        );
    }

    fn sub_json(endpoint: &str, key: &str, auth: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "endpoint": endpoint, "expirationTime": null, "keys": { "p256dh": key, "auth": auth }
        }))
        .unwrap()
    }

    #[test]
    fn the_page_s_subscription_is_checked() {
        let key: String = UA_PUBLIC.split_whitespace().collect();
        let s = parse_subscription(&sub_json(APPLE, &key, AUTH), 5).unwrap();
        assert_eq!((s.endpoint.as_str(), s.auth.as_str(), s.added_ms), (APPLE, AUTH, 5));
        assert_eq!(unb64(&s.p256dh).unwrap(), d(UA_PUBLIC));
        // Padded base64 (some browsers) reads the same.
        assert!(parse_subscription(&sub_json(APPLE, &format!("{key}="), &format!("{AUTH}==")), 0).is_ok());
        for (e, k, a) in [
            ("https://evil.example/x", key.as_str(), AUTH),
            (APPLE, "BAAA", AUTH),
            (APPLE, &key, "c2hvcnQ"),
            (APPLE, &key, "!!"),
        ] {
            assert_eq!(
                parse_subscription(&sub_json(e, k, a), 0),
                Err(Reject::BadRequest),
                "{e} {k} {a}"
            );
        }
        assert_eq!(parse_subscription(b"nope", 0), Err(Reject::BadRequest));
        assert_eq!(parse_subscription(&vec![b' '; 3000], 0), Err(Reject::TooLarge));
        assert_eq!(
            parse_endpoint(format!(r#"{{"endpoint":"{APPLE}"}}"#).as_bytes()).as_deref(),
            Ok(APPLE)
        );
        assert_eq!(
            parse_endpoint(br#"{"endpoint":"https://evil.example/x"}"#),
            Err(Reject::BadRequest)
        );
    }

    fn sub(n: i64) -> Subscription {
        Subscription {
            endpoint: format!("https://web.push.apple.com/p{n}"),
            p256dh: "k".into(),
            auth: "a".into(),
            added_ms: n,
        }
    }

    #[test]
    fn phones_are_kept_once_and_the_oldest_goes_when_full() {
        let mut list = Vec::new();
        for n in 1..=MAX_PHONES as i64 {
            keep(&mut list, sub(n));
        }
        // The same phone again: its keys are new, its place is the same.
        keep(
            &mut list,
            Subscription {
                auth: "b".into(),
                added_ms: 99,
                ..sub(2)
            },
        );
        assert_eq!(list.len(), MAX_PHONES);
        assert_eq!((list[1].auth.as_str(), list[1].added_ms), ("b", 2));
        keep(&mut list, sub(50));
        assert_eq!(list.len(), MAX_PHONES);
        assert!(!list.iter().any(|s| s.endpoint.ends_with("/p1")));
        let stored = serde_json::to_string(&list).unwrap();
        assert_eq!(read_list(Some(&stored)), list);
        assert!(read_list(Some("garbage")).is_empty() && read_list(None).is_empty());
        let odd = r#"[{"endpoint":"https://evil.example/x","p256dh":"k","auth":"a"}]"#;
        assert!(read_list(Some(odd)).is_empty());
        // Four of Apple's full-length ones fit in one Credential Manager secret.
        let big: Vec<Subscription> = (0..MAX_PHONES as i64)
            .map(|n| Subscription {
                endpoint: format!("{APPLE}{n}"),
                p256dh: UA_PUBLIC.split_whitespace().collect(),
                auth: AUTH.into(),
                added_ms: 1_765_000_000_000 + n,
            })
            .collect();
        assert!(serde_json::to_string(&big).unwrap().len() < 2560);
    }

    #[test]
    fn a_code_or_a_key_never_goes_to_the_phone() {
        assert_eq!(message(Kind::Call, "Banco", "Tu código de verificación es 482913"), None);
        let m = message(
            Kind::Agent,
            "Claude espera tu permiso",
            "Bash · curl -H 'Authorization: Bearer sk-ant-api03-abcdefghijklmnop'",
        )
        .unwrap();
        assert!(!m.contains("abcdefghijklmnop"), "{m}");
        let v: serde_json::Value = serde_json::from_str(&m).unwrap();
        assert_eq!((v["k"].as_str(), v["tag"].as_str()), (Some("agent"), Some("astra-agent")));
        // One line, shortened.
        let long = message(Kind::Download, "Descarga\nterminada", &"palabra ".repeat(80)).unwrap();
        let v: serde_json::Value = serde_json::from_str(&long).unwrap();
        assert_eq!(v["t"], "Descarga terminada");
        assert_eq!(v["b"].as_str().unwrap().chars().count(), MAX_BODY);
        assert!(v["tag"].as_str().unwrap().starts_with("astra-download-"));
        assert_eq!(message(Kind::Test, "  ", "x"), None);
    }

    #[test]
    fn the_pace_holds_each_kind_and_all_together() {
        let mut p = Pacer::default();
        assert!(p.allow(Kind::Agent, 0));
        assert!(!p.allow(Kind::Agent, 10_000), "an agent asking again");
        assert!(p.allow(Kind::Agent, 20_000));
        assert!(p.allow(Kind::Timer, 20_000));
        let mut p = Pacer::default();
        let mut sent = 0;
        for i in 0..40 {
            if p.allow(Kind::Reminder, i * 2_000) {
                sent += 1;
            }
        }
        // 80 s of reminders every 2 s: 12 in the first minute, then one as each
        // leaves the window (60 s…78 s).
        assert_eq!(sent, 22);
        let mut p = Pacer::default();
        for i in 0..PER_MINUTE as i64 {
            assert!(p.allow(Kind::Timer, i * 2_000));
        }
        assert!(!p.allow(Kind::Call, 30_000));
        assert!(p.allow(Kind::Find, 30_000), "the search is never held by the rest");
        assert!(p.allow(Kind::Call, 83_000), "a minute after the burst");
        p.back_off(83_000);
        assert!(!p.allow(Kind::Find, 100_000));
        assert!(p.allow(Kind::Find, 83_000 + BACKOFF_MS));
    }

    #[test]
    fn apple_s_answers() {
        assert_eq!(answer(201), Answer::Delivered);
        assert_eq!(answer(410), Answer::Gone);
        assert_eq!(answer(404), Answer::Gone);
        assert_eq!(answer(429), Answer::TooMany);
        assert_eq!(answer(413), Answer::TooLarge);
        assert_eq!(answer(403), Answer::Refused);
        assert_eq!(answer(500), Answer::Refused);
        assert_eq!(reason(br#"{"reason":"BadJwtToken"}"#).as_deref(), Some("BadJwtToken"));
        assert_eq!(reason(br#"{"reason":"<script>"}"#), None);
        assert_eq!(reason(b"x"), None);
    }

    #[test]
    fn a_countdown_s_length_reads_short() {
        assert_eq!(length(45_000), "45 s");
        assert_eq!(length(300_000), "5 min");
        assert_eq!(length(299_600), "5 min");
        assert_eq!(length(5_400_000), "1 h 30 min");
        assert_eq!(length(7_200_000), "2 h");
    }

    #[test]
    fn the_battery_says_low_once_per_discharge() {
        assert!(battery_went_low(Some((21, true)), (20, true), 20));
        assert!(!battery_went_low(Some((20, true)), (19, true), 20), "already said");
        assert!(battery_went_low(Some((15, false)), (15, true), 20), "unplugged low");
        assert!(!battery_went_low(Some((21, true)), (20, false), 20), "plugged in");
        assert!(!battery_went_low(None, (10, true), 20), "at start: not news");
        assert!(!battery_went_low(Some((50, true)), (40, true), 20));
    }

    #[test]
    fn every_kind_has_a_lifetime_and_an_urgency_apple_takes() {
        for k in Kind::ALL {
            assert!(k.ttl() > 0 && k.ttl() <= 30 * 86_400);
            assert!(["very-low", "low", "normal", "high"].contains(&k.urgency()));
            assert!(k.id().len() <= 32);
        }
    }
}
