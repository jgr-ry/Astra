//! The island on the phone: a small web page the phone opens on the home
//! network (the same listener as iPhone Shortcuts, `shortcuts`), to see and
//! control the music, see the code agents and answer their permission
//! requests, see the PC's latest notifications and pass text between the
//! clipboards — only when asked for. Pure: the paths, what each takes and
//! what may be shown; the app serves it (crates/astra-app/src/remote.rs).
//!
//! Off by default. Its own secret, separate from the Shortcut's: the page
//! is opened from a link `http://<pc>:<port>/r#k=<secret>` (a QR code in
//! Settings); the part after `#` never travels in a request — the page keeps
//! it on the phone and sends it as `Authorization: Bearer`. The page itself
//! (`GET /r`, its manifest and icon) holds no data and needs no secret.

use serde::Deserialize;

use crate::shortcuts::{bearer, clean, same_secret, valid_token, Reject};

/// Where the page lives.
pub const PREFIX: &str = "/r";
/// The longest text taken from the phone (to the PC's clipboard).
pub const MAX_TEXT: usize = 16 * 1024;
/// The longest body taken.
pub const MAX_BODY: usize = 20 * 1024;
/// Notifications sent to the phone at most.
pub const MAX_NOTES: usize = 8;
/// A notification's text shown on the phone, in characters.
pub const MAX_NOTE_TEXT: usize = 240;
/// Requests a minute: one address (the page asks every 3 s while open, and
/// each button is one more), and all together.
pub const PER_ADDRESS: u32 = 90;
pub const PER_ALL: u32 = 240;

/// What a request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// The page (HTML), its manifest and its icon: no secret, no data.
    Page,
    Manifest,
    Icon,
    /// The authority's certificate, for the phone to trust once (HTTPS on).
    Authority,
    /// What is going on now (JSON).
    State,
    /// The cover art of what is playing (the image).
    Art,
    /// Play/pause, next, previous, volume.
    Media,
    /// Allow or deny the permission request on screen.
    Decide,
    /// The PC's clipboard text, read now (never a private copy).
    ClipFromPc,
    /// Text for the PC's clipboard.
    ClipToPc,
    /// The phone copied what the PC sent: it can go.
    SentTaken,
    /// The service worker (`/r/sw.js`) that shows the PC's alerts: no data,
    /// but only over HTTPS (a service worker needs a secure context).
    Worker,
    /// ASTRA's VAPID public key, for `pushManager.subscribe`.
    PushKey,
    /// The phone's push subscription (`crate::webpush::parse_subscription`).
    PushSubscribe,
    /// The phone stopped its subscription.
    PushStop,
    /// «Probar» on the phone: one alert, now.
    PushTest,
}

impl Route {
    /// Whether it needs the secret.
    pub fn private(self) -> bool {
        !matches!(
            self,
            Route::Page | Route::Manifest | Route::Icon | Route::Authority | Route::Worker
        )
    }

    /// Whether it may go over plain HTTP while HTTPS is on: only what sets
    /// the phone up (the page explains it, the authority's certificate).
    pub fn plain_ok(self) -> bool {
        matches!(self, Route::Page | Route::Manifest | Route::Icon | Route::Authority)
    }

    /// Whether it carries a JSON body.
    pub fn has_body(self) -> bool {
        matches!(
            self,
            Route::Media | Route::Decide | Route::ClipToPc | Route::PushSubscribe | Route::PushStop
        )
    }

    /// Web Push's own (they answer 404 while its switches are off).
    pub fn push(self) -> bool {
        matches!(
            self,
            Route::Worker | Route::PushKey | Route::PushSubscribe | Route::PushStop | Route::PushTest
        )
    }
}

/// The route for a method and a path (no query string, a trailing slash is
/// the same), or why not.
pub fn route(method: &str, path: &str) -> Result<Route, Reject> {
    let path = path.split('?').next().unwrap_or("");
    let rest = path.strip_prefix(PREFIX).ok_or(Reject::NotFound)?;
    let rest = rest.trim_end_matches('/');
    let (get, route) = match rest {
        "" => (true, Route::Page),
        "/manifest.json" => (true, Route::Manifest),
        "/icon.svg" => (true, Route::Icon),
        "/ca.cer" => (true, Route::Authority),
        "/state" => (true, Route::State),
        "/art" => (true, Route::Art),
        "/clip" if method.eq_ignore_ascii_case("GET") => (true, Route::ClipFromPc),
        "/clip" => (false, Route::ClipToPc),
        "/media" => (false, Route::Media),
        "/decide" => (false, Route::Decide),
        "/sent" => (false, Route::SentTaken),
        "/sw.js" => (true, Route::Worker),
        "/push/key" => (true, Route::PushKey),
        "/push" => (false, Route::PushSubscribe),
        "/push/stop" => (false, Route::PushStop),
        "/push/test" => (false, Route::PushTest),
        _ => return Err(Reject::NotFound),
    };
    let wanted = if get { "GET" } else { "POST" };
    if !method.eq_ignore_ascii_case(wanted) {
        return Err(Reject::Method);
    }
    Ok(route)
}

/// Whether the `Authorization` header carries the secret.
pub fn authorized(authorization: Option<&str>, secret: &str) -> bool {
    matches!(bearer(authorization), Some(t) if valid_token(secret) && same_secret(t, secret))
}

/// A button the phone pressed for the music.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAction {
    Toggle,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Mute,
}

#[derive(Deserialize)]
struct MediaBody {
    action: String,
}

pub fn parse_media(body: &[u8]) -> Result<MediaAction, Reject> {
    let b: MediaBody = serde_json::from_slice(body).map_err(|_| Reject::BadRequest)?;
    Ok(match b.action.as_str() {
        "toggle" => MediaAction::Toggle,
        "next" => MediaAction::Next,
        "previous" => MediaAction::Previous,
        "volumeUp" => MediaAction::VolumeUp,
        "volumeDown" => MediaAction::VolumeDown,
        "mute" => MediaAction::Mute,
        _ => return Err(Reject::BadRequest),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DecideBody {
    request_id: String,
    allow: bool,
}

/// The request answered and whether it is allowed. Only allow or deny: the
/// phone never adds a standing rule ("Allow always" stays on the PC).
pub fn parse_decide(body: &[u8]) -> Result<(String, bool), Reject> {
    let b: DecideBody = serde_json::from_slice(body).map_err(|_| Reject::BadRequest)?;
    let id = b.request_id.trim();
    if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
        return Err(Reject::BadRequest);
    }
    Ok((id.to_string(), b.allow))
}

#[derive(Deserialize)]
struct ClipBody {
    text: String,
}

/// Text for the PC's clipboard: cleaned, not empty, at most `MAX_TEXT`.
pub fn parse_clip(body: &[u8]) -> Result<String, Reject> {
    if body.len() > MAX_BODY {
        return Err(Reject::TooLarge);
    }
    let b: ClipBody = serde_json::from_slice(body).map_err(|_| Reject::BadRequest)?;
    let text = clean(&b.text);
    if text.is_empty() {
        return Err(Reject::BadRequest);
    }
    if text.len() > MAX_TEXT {
        return Err(Reject::TooLarge);
    }
    Ok(text)
}

/// A notification's text as the phone may show it: one line, shortened.
/// One that carries a one-time code shows none of its text (the page goes
/// over the home network unencrypted): `None` then, and the page says
/// "verification code".
pub fn note_text(title: &str, body: &str, has_code: bool) -> Option<(String, String)> {
    if has_code {
        return None;
    }
    Some((shorten(title, 80), shorten(body, MAX_NOTE_TEXT)))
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

/// The link the phone opens (the secret after `#`).
pub fn link(base: &str, secret: &str) -> String {
    format!("{base}{PREFIX}#k={secret}")
}

/// `http://…` as `https://…` (same address and port).
pub fn secure_base(base: &str) -> String {
    match base.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => base.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";

    #[test]
    fn routes_take_their_own_method_only() {
        assert_eq!(route("GET", "/r"), Ok(Route::Page));
        assert_eq!(route("GET", "/r/"), Ok(Route::Page));
        assert_eq!(route("GET", "/r/state?x=1"), Ok(Route::State));
        assert_eq!(route("get", "/r/clip"), Ok(Route::ClipFromPc));
        assert_eq!(route("POST", "/r/clip"), Ok(Route::ClipToPc));
        assert_eq!(route("POST", "/r/decide"), Ok(Route::Decide));
        assert_eq!(route("GET", "/r/decide"), Err(Reject::Method));
        assert_eq!(route("POST", "/r/state"), Err(Reject::Method));
        assert_eq!(route("DELETE", "/r/clip"), Err(Reject::Method));
        assert_eq!(route("GET", "/rx"), Err(Reject::NotFound));
        assert_eq!(route("GET", "/r/../push"), Err(Reject::NotFound));
        assert_eq!(route("POST", "/push"), Err(Reject::NotFound));
        assert_eq!(route("GET", "/r/sw.js"), Ok(Route::Worker));
        assert_eq!(route("POST", "/r/sw.js"), Err(Reject::Method));
        assert_eq!(route("GET", "/r/push/key"), Ok(Route::PushKey));
        assert_eq!(route("POST", "/r/push"), Ok(Route::PushSubscribe));
        assert_eq!(route("GET", "/r/push"), Err(Reject::Method));
        assert_eq!(route("POST", "/r/push/stop"), Ok(Route::PushStop));
        assert_eq!(route("POST", "/r/push/test"), Ok(Route::PushTest));
    }

    #[test]
    fn the_service_worker_needs_no_secret_but_never_goes_over_plain_http() {
        assert!(!Route::Worker.private() && !Route::Worker.plain_ok());
        for r in [Route::PushKey, Route::PushSubscribe, Route::PushStop, Route::PushTest] {
            assert!(r.private() && !r.plain_ok() && r.push());
        }
        assert!(Route::PushSubscribe.has_body() && Route::PushStop.has_body() && !Route::PushTest.has_body());
        assert!(!Route::State.push());
    }

    #[test]
    fn only_the_empty_page_goes_without_the_secret() {
        for r in [Route::Page, Route::Manifest, Route::Icon, Route::Authority] {
            assert!(!r.private());
            assert!(r.plain_ok());
        }
        assert_eq!(route("GET", "/r/ca.cer"), Ok(Route::Authority));
        for r in [
            Route::State,
            Route::Art,
            Route::Media,
            Route::Decide,
            Route::ClipFromPc,
            Route::ClipToPc,
            Route::SentTaken,
        ] {
            assert!(r.private());
        }
    }

    #[test]
    fn the_secret_must_match_whole() {
        assert!(authorized(Some(&format!("Bearer {SECRET}")), SECRET));
        assert!(!authorized(Some("Bearer abc"), SECRET));
        assert!(!authorized(None, SECRET));
        // No secret kept: nothing gets in, not even an empty one.
        assert!(!authorized(Some("Bearer "), ""));
        assert!(!authorized(Some(&format!("Bearer {SECRET}")), "short"));
    }

    #[test]
    fn the_phone_can_only_allow_or_deny() {
        assert_eq!(parse_decide(br#"{"requestId":"r1","allow":true}"#), Ok(("r1".into(), true)));
        assert_eq!(parse_decide(br#"{"requestId":"r1","allow":false}"#), Ok(("r1".into(), false)));
        assert_eq!(
            parse_decide(br#"{"requestId":"r1","allow":"always"}"#),
            Err(Reject::BadRequest)
        );
        assert_eq!(parse_decide(br#"{"requestId":"  ","allow":true}"#), Err(Reject::BadRequest));
        assert_eq!(parse_decide(br#"{"requestId":"a\nb","allow":true}"#), Err(Reject::BadRequest));
    }

    #[test]
    fn music_buttons_are_a_closed_list() {
        assert_eq!(parse_media(br#"{"action":"toggle"}"#), Ok(MediaAction::Toggle));
        assert_eq!(parse_media(br#"{"action":"volumeUp"}"#), Ok(MediaAction::VolumeUp));
        assert_eq!(parse_media(br#"{"action":"seek"}"#), Err(Reject::BadRequest));
        assert_eq!(parse_media(b"nope"), Err(Reject::BadRequest));
    }

    #[test]
    fn clipboard_text_is_cleaned_and_bounded() {
        assert_eq!(parse_clip(br#"{"text":"  hola\r\nadios\u0007 "}"#), Ok("hola\nadios".into()));
        assert_eq!(parse_clip(br#"{"text":"   "}"#), Err(Reject::BadRequest));
        let big = format!(r#"{{"text":"{}"}}"#, "x".repeat(MAX_TEXT + 1));
        assert_eq!(parse_clip(big.as_bytes()), Err(Reject::TooLarge));
    }

    #[test]
    fn a_code_never_reaches_the_phone() {
        assert_eq!(note_text("Banco", "Tu código es 123456", true), None);
        let (t, b) = note_text("Marta", "hola\n\nqué tal", false).unwrap();
        assert_eq!((t.as_str(), b.as_str()), ("Marta", "hola qué tal"));
        let (_, long) = note_text("x", &"a".repeat(500), false).unwrap();
        assert_eq!(long.chars().count(), MAX_NOTE_TEXT);
    }

    #[test]
    fn https_keeps_the_address_and_port() {
        assert_eq!(secure_base("http://192.168.1.20:50123"), "https://192.168.1.20:50123");
        assert_eq!(secure_base("https://x:1"), "https://x:1");
    }

    #[test]
    fn the_secret_goes_after_the_hash() {
        assert_eq!(
            link("http://192.168.1.20:50123", SECRET),
            format!("http://192.168.1.20:50123/r#k={SECRET}")
        );
    }
}
