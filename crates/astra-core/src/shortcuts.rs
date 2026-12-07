//! iPhone Shortcuts → the island: what an iOS Shortcut may send to ASTRA over
//! the home network, and every check it must pass. Pure; the app runs the
//! listener (crates/astra-app/src/shortcuts.rs).
//!
//! Off by default. On, ASTRA listens on the PC's private network addresses
//! only, on a random port, and takes one request: `POST /push` with
//! `Authorization: Bearer <token>` (a long random token kept in the OS
//! keyring) and a JSON body of at most 64 KB:
//!
//! ```json
//! {"type": "text" | "link" | "clipboard", "value": "…"}
//! ```
//!
//! Text only: no files, nothing is ever run. A text shows as a note with
//! Copy; a link as a card with Open (opened only after a click, and only
//! `http`/`https`); "clipboard" goes to the PC's clipboard. Too many
//! requests from one address, or a wrong token a few times, and that address
//! waits.

use std::collections::HashMap;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// The longest body taken.
pub const MAX_BODY: usize = 64 * 1024;
/// The longest link taken.
pub const MAX_LINK: usize = 2048;
/// The path the Shortcut posts to.
pub const PATH: &str = "/push";
/// The token's length in characters (base64url of 32 random bytes).
pub const TOKEN_LEN: usize = 43;
/// The ports a random one is picked from (the dynamic range).
pub const PORTS: std::ops::RangeInclusive<u16> = 49_152..=65_000;

/// What the Shortcut sends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum Push {
    /// Shown as a note, with Copy.
    Text(String),
    /// Shown with Open (http or https only).
    Link(String),
    /// Put on the PC's clipboard.
    Clipboard(String),
}

impl Push {
    pub fn value(&self) -> &str {
        match self {
            Push::Text(v) | Push::Link(v) | Push::Clipboard(v) => v,
        }
    }
}

/// Why a request is turned away, with the status it gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    /// 404: not `/push`.
    NotFound,
    /// 405: not POST.
    Method,
    /// 401: no token, or not this one.
    Unauthorized,
    /// 403: not from the home network.
    Forbidden,
    /// 413: more than `MAX_BODY`.
    TooLarge,
    /// 400: not the JSON asked for, an empty value, a link that is not one.
    BadRequest,
    /// 429: too many requests (or wrong tokens) from that address.
    TooMany,
    /// 400: «Oye Siri»: an action ASTRA does not have (`crate::siri`).
    UnknownAction,
    /// 403: «Oye Siri»: an action switched off in Settings › iPhone.
    ActionOff,
    /// 423: the PC is locked (nothing of its clipboard is given, nothing
    /// shown on its screen).
    Locked,
    /// 409: it cannot be done on this PC now; the word says why.
    Cannot(&'static str),
    /// 507: not enough free space on the PC for a file (`crate::upload`).
    NoSpace,
}

impl Reject {
    pub fn status(self) -> u16 {
        match self {
            Reject::NotFound => 404,
            Reject::Method => 405,
            Reject::Unauthorized => 401,
            Reject::Forbidden => 403,
            Reject::TooLarge => 413,
            Reject::BadRequest => 400,
            Reject::TooMany => 429,
            Reject::UnknownAction => 400,
            Reject::ActionOff => 403,
            Reject::Locked => 423,
            Reject::Cannot(_) => 409,
            Reject::NoSpace => 507,
        }
    }

    /// A short word for the Shortcut's result (shown on the iPhone).
    pub fn word(self) -> &'static str {
        match self {
            Reject::NotFound => "not found",
            Reject::Method => "use POST",
            Reject::Unauthorized => "wrong token",
            Reject::Forbidden => "home network only",
            Reject::TooLarge => "too large (64 KB at most)",
            Reject::BadRequest => "send {\"type\":\"text\"|\"link\"|\"clipboard\",\"value\":\"…\"}",
            Reject::TooMany => "too many requests, wait a minute",
            Reject::UnknownAction => "unknown action: ASTRA › Settings › iPhone › Shortcuts lists the ones it has",
            Reject::ActionOff => "this action is off: switch it on in ASTRA › Settings › iPhone › Shortcuts",
            Reject::Locked => "the PC is locked",
            Reject::Cannot(why) => why,
            Reject::NoSpace => "not enough free space on the PC",
        }
    }

    /// The word for a request to `endpoint`: a bad body says what that one takes.
    pub fn word_for(self, endpoint: Endpoint) -> &'static str {
        match (self, endpoint) {
            (Reject::BadRequest, Endpoint::Focus) => "send {\"focus\":\"Trabajo\",\"on\":true}",
            (Reject::BadRequest, Endpoint::Open) => "send {\"value\":\"https://… or text\"}",
            (Reject::BadRequest, Endpoint::Battery) => "send {\"level\":45,\"charging\":false}",
            (Reject::BadRequest, Endpoint::Upload) => "send a Form with a File field (or the file itself as the body)",
            (Reject::TooLarge, Endpoint::Upload) => "too large for the PC (Settings › iPhone › Mandar al PC)",
            (Reject::BadRequest, Endpoint::Do) => "send {\"action\":\"pause\"} (or {\"action\":\"volumeSet\",\"value\":40})",
            (Reject::BadRequest, Endpoint::Clipboard) => {
                "send {\"type\":\"text\",\"value\":\"…\"} or {\"type\":\"image\",\"value\":\"<a PNG in Base64>\"}"
            }
            (Reject::BadRequest, Endpoint::Reminders) => {
                "send {\"items\":\"title | due date | list\\n…\"} or {\"reminders\":[{\"title\":\"…\"}]}"
            }
            (Reject::BadRequest, Endpoint::NotesDone) => "send {\"upTo\":<the upTo /notes/pending gave>}",
            (Reject::TooLarge, Endpoint::Clipboard) => "too large (a PNG of 8 MB, or 100 000 characters, at most)",
            (Reject::TooLarge, Endpoint::Reminders) => "too large (256 KB at most)",
            (Reject::TooLarge, e) if e.max_body() <= crate::iphone::MAX_SMALL_BODY => "too large",
            _ => self.word(),
        }
    }
}

/// An address of the home network: private IPv4 (10/8, 172.16/12,
/// 192.168/16) or IPv6 unique-local (fc00::/7) — never loopback, link-local
/// or public. IPv4 seen through IPv6 (`::ffff:a.b.c.d`) counts as itself.
pub fn is_home_network(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.is_private(),
            None => (v6.segments()[0] & 0xfe00) == 0xfc00,
        },
    }
}

/// Whether `a` and `b` are the same, in time that does not depend on where
/// they differ (the token is compared this way).
pub fn same_secret(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A token as ASTRA makes them: base64url of 32 random bytes.
pub fn token_from(bytes: &[u8; 32]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// A token ASTRA could have made (what is read back from the keyring).
pub fn valid_token(t: &str) -> bool {
    t.len() == TOKEN_LEN && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The token in an `Authorization` header (`Bearer <token>`, any case of
/// "Bearer", spaces around).
pub fn bearer(header: Option<&str>) -> Option<&str> {
    let h = header?.trim();
    let (scheme, rest) = h.split_once(char::is_whitespace)?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| rest.trim())
        .filter(|t| !t.is_empty())
}

/// What arrives before the body: checked first, so a body is only read for
/// a request that may be taken.
#[derive(Debug, Clone, Copy)]
pub struct Head<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub authorization: Option<&'a str>,
    /// The announced length, if any.
    pub content_length: Option<u64>,
}

/// What a Shortcut may post to, each with its own switch: `/push` (a note,
/// a link or the clipboard), and the iPhone's own (`crate::iphone`): its
/// Focus, «Abrir en el PC» and its battery; «Oye Siri» (`crate::siri`);
/// the clipboard both ways, its Reminders and the notes waiting for it
/// (`crate::iphone_sync`); «Mandar al PC» (`crate::upload`): files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endpoint {
    Push,
    Focus,
    Open,
    Battery,
    Do,
    Clipboard,
    ClipboardGet,
    Reminders,
    NotesPending,
    NotesDone,
    Upload,
}

impl Endpoint {
    pub const ALL: [Endpoint; 11] = [
        Endpoint::Push,
        Endpoint::Focus,
        Endpoint::Open,
        Endpoint::Battery,
        Endpoint::Do,
        Endpoint::Clipboard,
        Endpoint::ClipboardGet,
        Endpoint::Reminders,
        Endpoint::NotesPending,
        Endpoint::NotesDone,
        Endpoint::Upload,
    ];

    pub fn path(self) -> &'static str {
        use crate::iphone_sync as sync;
        match self {
            Endpoint::Push => PATH,
            Endpoint::Focus => crate::iphone::PATH_FOCUS,
            Endpoint::Open => crate::iphone::PATH_OPEN,
            Endpoint::Battery => crate::iphone::PATH_BATTERY,
            Endpoint::Do => crate::siri::PATH_DO,
            Endpoint::Clipboard => sync::PATH_CLIPBOARD,
            Endpoint::ClipboardGet => sync::PATH_CLIPBOARD_GET,
            Endpoint::Reminders => sync::PATH_REMINDERS,
            Endpoint::NotesPending => sync::PATH_NOTES_PENDING,
            Endpoint::NotesDone => sync::PATH_NOTES_DONE,
            Endpoint::Upload => crate::upload::PATH_UPLOAD,
        }
    }

    /// The endpoint a request's path names (no query string; a trailing
    /// slash is the same), if any.
    pub fn of_path(path: &str) -> Option<Endpoint> {
        let path = path.split('?').next().unwrap_or("").trim_end_matches('/');
        Endpoint::ALL.into_iter().find(|e| e.path() == path)
    }

    /// The longest body taken: a Focus, a battery level, an action or a
    /// request for what waits are a few words; a picture for the clipboard
    /// more; a file at most the hard ceiling (the app checks the size set in
    /// Settings, and streams it to disk: never read whole).
    pub fn max_body(self) -> usize {
        match self {
            Endpoint::Push | Endpoint::Open => MAX_BODY,
            Endpoint::Focus
            | Endpoint::Battery
            | Endpoint::Do
            | Endpoint::ClipboardGet
            | Endpoint::NotesPending
            | Endpoint::NotesDone => crate::iphone::MAX_SMALL_BODY,
            Endpoint::Clipboard => crate::iphone_sync::MAX_CLIP_BODY,
            Endpoint::Reminders => crate::iphone_sync::MAX_REMINDERS_BODY,
            Endpoint::Upload => crate::upload::MAX_BODY_HARD,
        }
    }
}

/// The checks that need no body: the path, the method, the token, the size.
/// Only `/push` (the iPhone's own: `check_head_for`).
pub fn check_head(head: &Head, token: &str) -> Result<(), Reject> {
    match check_head_for(head, token)? {
        Endpoint::Push => Ok(()),
        _ => Err(Reject::NotFound),
    }
}

/// The checks that need no body for any endpoint: which one, the method, the
/// token, the size (each endpoint's own).
pub fn check_head_for(head: &Head, token: &str) -> Result<Endpoint, Reject> {
    let endpoint = Endpoint::of_path(head.path).ok_or(Reject::NotFound)?;
    if !head.method.eq_ignore_ascii_case("POST") {
        return Err(Reject::Method);
    }
    match bearer(head.authorization) {
        Some(t) if valid_token(token) && same_secret(t, token) => {}
        _ => return Err(Reject::Unauthorized),
    }
    if head.content_length.is_some_and(|n| n > endpoint.max_body() as u64) {
        return Err(Reject::TooLarge);
    }
    Ok(endpoint)
}

#[derive(Deserialize)]
struct Body {
    #[serde(rename = "type")]
    kind: String,
    value: serde_json::Value,
}

/// Text as it may be shown: no control characters but line breaks and tabs,
/// trimmed, `\r\n` as `\n`.
pub fn clean(s: &str) -> String {
    s.replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect::<String>()
        .trim()
        .to_string()
}

/// A link that may be offered: `http` or `https`, a host, no spaces or
/// control characters, at most `MAX_LINK`.
pub fn safe_link(s: &str) -> Option<String> {
    let s = s.trim();
    // Browsers read "\\" as "/": no backslashes (nor quotes, for the
    // command line that hands the link to the browser).
    if s.is_empty()
        || s.len() > MAX_LINK
        || s.chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\'))
    {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    // No credentials in the link ("https://bank.com@evil.example").
    if host.is_empty() || host.contains('@') {
        return None;
    }
    Some(s.to_string())
}

/// The body: the JSON asked for, at most `MAX_BODY`. A Shortcut's "Text"
/// field may come as a number or a list when it holds one: a number is taken
/// as its text, anything else is refused.
pub fn parse_body(bytes: &[u8]) -> Result<Push, Reject> {
    if bytes.len() > MAX_BODY {
        return Err(Reject::TooLarge);
    }
    let body: Body = serde_json::from_slice(bytes).map_err(|_| Reject::BadRequest)?;
    let raw = match body.value {
        serde_json::Value::String(s) => s,
        serde_json::Value::Number(n) => n.to_string(),
        _ => return Err(Reject::BadRequest),
    };
    let value = clean(&raw);
    if value.is_empty() {
        return Err(Reject::BadRequest);
    }
    match body.kind.trim().to_ascii_lowercase().as_str() {
        "text" | "note" => Ok(Push::Text(value)),
        "link" | "url" => safe_link(&value).map(Push::Link).ok_or(Reject::BadRequest),
        "clipboard" | "copy" => Ok(Push::Clipboard(value)),
        _ => Err(Reject::BadRequest),
    }
}

/// How many requests an address may make in `PERIOD_MS`, and how many wrong
/// tokens before it must wait `LOCKOUT_MS`.
const PERIOD_MS: u64 = 60_000;
const MAX_PER_PERIOD: u32 = 20;
const MAX_FAILS: u32 = 5;
const LOCKOUT_MS: u64 = 5 * 60_000;
/// All addresses together, per period (the home network is small).
const MAX_ALL_PER_PERIOD: u32 = 60;
/// Addresses remembered at most.
const MAX_ADDRESSES: usize = 256;

#[derive(Debug, Clone, Copy, Default)]
struct Count {
    since_ms: u64,
    requests: u32,
    fails: u32,
    locked_until_ms: u64,
}

/// Requests and wrong tokens per address over the last minute.
#[derive(Debug)]
pub struct Limiter {
    by_address: HashMap<IpAddr, Count>,
    all_since_ms: u64,
    all: u32,
    per_address: u32,
    per_all: u32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self::new()
    }
}

impl Limiter {
    /// The Shortcut's limits: a few requests a minute.
    pub fn new() -> Self {
        Self::with_limits(MAX_PER_PERIOD, MAX_ALL_PER_PERIOD)
    }

    /// Other limits per minute (the phone's page asks every few seconds);
    /// wrong tokens lock an address out the same way.
    pub fn with_limits(per_address: u32, per_all: u32) -> Self {
        Self {
            by_address: HashMap::new(),
            all_since_ms: 0,
            all: 0,
            per_address,
            per_all,
        }
    }

    /// A request from `ip` at `now_ms`: whether it may go on.
    pub fn allow(&mut self, ip: IpAddr, now_ms: u64) -> bool {
        if now_ms.saturating_sub(self.all_since_ms) >= PERIOD_MS {
            self.all_since_ms = now_ms;
            self.all = 0;
        }
        if self.by_address.len() >= MAX_ADDRESSES && !self.by_address.contains_key(&ip) {
            self.by_address
                .retain(|_, c| now_ms.saturating_sub(c.since_ms) < PERIOD_MS || c.locked_until_ms > now_ms);
            if self.by_address.len() >= MAX_ADDRESSES {
                return false;
            }
        }
        let c = self.by_address.entry(ip).or_insert(Count {
            since_ms: now_ms,
            ..Count::default()
        });
        if c.locked_until_ms > now_ms {
            return false;
        }
        if now_ms.saturating_sub(c.since_ms) >= PERIOD_MS {
            *c = Count {
                since_ms: now_ms,
                ..Count::default()
            };
        }
        if c.requests >= self.per_address || self.all >= self.per_all {
            return false;
        }
        c.requests += 1;
        self.all += 1;
        true
    }

    /// `ip` is waiting after too many wrong tokens (another limiter, with
    /// other limits, asks this one first).
    pub fn locked(&self, ip: IpAddr, now_ms: u64) -> bool {
        self.by_address.get(&ip).is_some_and(|c| c.locked_until_ms > now_ms)
    }

    /// `ip` gave a wrong token: after `MAX_FAILS` in a period it waits.
    pub fn failed(&mut self, ip: IpAddr, now_ms: u64) {
        let c = self.by_address.entry(ip).or_insert(Count {
            since_ms: now_ms,
            ..Count::default()
        });
        c.fails += 1;
        if c.fails >= MAX_FAILS {
            c.locked_until_ms = now_ms + LOCKOUT_MS;
        }
    }
}

/// The URL the Shortcut posts to, for one of the PC's addresses.
pub fn url(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V4(v4) => format!("http://{v4}:{port}{PATH}"),
        IpAddr::V6(v6) => format!("http://[{v6}]:{port}{PATH}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    const TOKEN: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";

    fn head<'a>(method: &'a str, path: &'a str, auth: Option<&'a str>, len: Option<u64>) -> Head<'a> {
        Head {
            method,
            path,
            authorization: auth,
            content_length: len,
        }
    }

    #[test]
    fn tokens_are_long_and_url_safe() {
        let t = token_from(&[0xFB; 32]);
        assert_eq!(t.len(), TOKEN_LEN);
        assert!(valid_token(&t));
        assert!(valid_token(TOKEN));
        assert!(!valid_token("short"));
        assert!(!valid_token(&format!("{}=", &TOKEN[..42])));
    }

    #[test]
    fn the_head_needs_the_path_post_and_the_token() {
        let auth = format!("Bearer {TOKEN}");
        let ok = head("POST", "/push", Some(&auth), Some(30));
        assert_eq!(check_head(&ok, TOKEN), Ok(()));
        assert_eq!(check_head(&head("post", "/push/?x=1", Some(&auth), None), TOKEN), Ok(()));
        assert_eq!(
            check_head(&head("POST", "/", Some(&auth), None), TOKEN),
            Err(Reject::NotFound)
        );
        assert_eq!(
            check_head(&head("POST", "/push2", Some(&auth), None), TOKEN),
            Err(Reject::NotFound)
        );
        assert_eq!(
            check_head(&head("GET", "/push", Some(&auth), None), TOKEN),
            Err(Reject::Method)
        );
        assert_eq!(
            check_head(&head("POST", "/push", None, None), TOKEN),
            Err(Reject::Unauthorized)
        );
        let lower = format!("bearer   {TOKEN} ");
        assert_eq!(check_head(&head("POST", "/push", Some(&lower), None), TOKEN), Ok(()));
        let wrong = format!("Bearer {}x", &TOKEN[..42]);
        assert_eq!(
            check_head(&head("POST", "/push", Some(&wrong), None), TOKEN),
            Err(Reject::Unauthorized)
        );
        let basic = format!("Basic {TOKEN}");
        assert_eq!(
            check_head(&head("POST", "/push", Some(&basic), None), TOKEN),
            Err(Reject::Unauthorized)
        );
        assert_eq!(
            check_head(&head("POST", "/push", Some("Bearer"), None), TOKEN),
            Err(Reject::Unauthorized)
        );
        // No token set (or a broken one): nothing passes, not even an empty one.
        assert_eq!(
            check_head(&head("POST", "/push", Some("Bearer x"), None), "x"),
            Err(Reject::Unauthorized)
        );
        assert_eq!(
            check_head(&head("POST", "/push", Some(&auth), Some(MAX_BODY as u64 + 1)), TOKEN),
            Err(Reject::TooLarge)
        );
    }

    #[test]
    fn each_endpoint_by_its_path_with_its_own_size() {
        let auth = format!("Bearer {TOKEN}");
        for (path, e) in [
            ("/push", Endpoint::Push),
            ("/focus", Endpoint::Focus),
            ("/open/", Endpoint::Open),
            ("/battery?x=1", Endpoint::Battery),
            ("/upload", Endpoint::Upload),
        ] {
            assert_eq!(
                check_head_for(&head("POST", path, Some(&auth), Some(10)), TOKEN),
                Ok(e),
                "{path}"
            );
        }
        assert_eq!(
            check_head_for(&head("POST", "/focus", Some(&auth), Some(2_000)), TOKEN),
            Err(Reject::TooLarge)
        );
        assert_eq!(
            check_head_for(&head("POST", "/open", Some(&auth), Some(2_000)), TOKEN),
            Ok(Endpoint::Open)
        );
        assert_eq!(
            check_head_for(&head("POST", "/battery", Some("Bearer nope"), None), TOKEN),
            Err(Reject::Unauthorized)
        );
        assert_eq!(
            check_head_for(&head("GET", "/battery", Some(&auth), None), TOKEN),
            Err(Reject::Method)
        );
        assert_eq!(
            check_head_for(&head("POST", "/focuss", Some(&auth), None), TOKEN),
            Err(Reject::NotFound)
        );
        // `check_head` is still `/push` alone.
        assert_eq!(
            check_head(&head("POST", "/focus", Some(&auth), None), TOKEN),
            Err(Reject::NotFound)
        );
        // A file may be large (the app checks the size set in Settings).
        assert_eq!(
            check_head_for(&head("POST", "/upload", Some(&auth), Some(150_000_000)), TOKEN),
            Ok(Endpoint::Upload)
        );
        assert_eq!(
            check_head_for(&head("POST", "/upload", Some(&auth), Some(3_000_000_000)), TOKEN),
            Err(Reject::TooLarge)
        );
        assert_eq!(Reject::NoSpace.status(), 507);
        assert!(Reject::BadRequest.word_for(Endpoint::Upload).contains("File"));
        assert!(Reject::BadRequest.word_for(Endpoint::Focus).contains("focus"));
        assert_eq!(Reject::TooMany.word_for(Endpoint::Open), Reject::TooMany.word());
    }

    #[test]
    fn siri_the_clipboard_reminders_and_notes_have_their_own_paths_and_sizes() {
        let auth = format!("Bearer {TOKEN}");
        for (path, e) in [
            ("/do", Endpoint::Do),
            ("/clipboard", Endpoint::Clipboard),
            ("/clipboard/get", Endpoint::ClipboardGet),
            ("/clipboard/get/", Endpoint::ClipboardGet),
            ("/reminders", Endpoint::Reminders),
            ("/notes/pending", Endpoint::NotesPending),
            ("/notes/done?x", Endpoint::NotesDone),
        ] {
            assert_eq!(
                check_head_for(&head("POST", path, Some(&auth), Some(10)), TOKEN),
                Ok(e),
                "{path}"
            );
        }
        // Every path once.
        for e in Endpoint::ALL {
            assert_eq!(Endpoint::of_path(e.path()), Some(e));
        }
        // An action is a few words; a picture for the clipboard megabytes.
        assert_eq!(
            check_head_for(&head("POST", "/do", Some(&auth), Some(5_000)), TOKEN),
            Err(Reject::TooLarge)
        );
        assert_eq!(
            check_head_for(&head("POST", "/clipboard", Some(&auth), Some(5_000_000)), TOKEN),
            Ok(Endpoint::Clipboard)
        );
        assert_eq!(
            check_head_for(&head("POST", "/clipboard", Some(&auth), Some(50_000_000)), TOKEN),
            Err(Reject::TooLarge)
        );
        assert_eq!(
            check_head_for(&head("GET", "/clipboard/get", Some(&auth), None), TOKEN),
            Err(Reject::Method)
        );
        assert_eq!(
            check_head_for(&head("POST", "/notes", Some(&auth), None), TOKEN),
            Err(Reject::NotFound)
        );
        // The words say what each takes, and why an action was refused.
        assert!(Reject::BadRequest.word_for(Endpoint::Do).contains("action"));
        assert!(Reject::BadRequest.word_for(Endpoint::Clipboard).contains("PNG"));
        assert!(Reject::BadRequest.word_for(Endpoint::NotesDone).contains("upTo"));
        assert_eq!(Reject::TooLarge.word_for(Endpoint::Do), "too large");
        assert_eq!(Reject::ActionOff.word_for(Endpoint::Do), Reject::ActionOff.word());
        assert_eq!(Reject::Cannot("nothing is playing").word(), "nothing is playing");
        assert_eq!(Reject::Cannot("x").status(), 409);
    }

    #[test]
    fn bodies_are_text_links_or_clipboard() {
        assert_eq!(
            parse_body(br#"{"type":"text","value":"Hola\r\nqu\u0007e tal "}"#),
            Ok(Push::Text("Hola\nque tal".into()))
        );
        assert_eq!(
            parse_body(br#"{"type":"link","value":" https://example.com/a?b=1 "}"#),
            Ok(Push::Link("https://example.com/a?b=1".into()))
        );
        assert_eq!(
            parse_body(br#"{"type":"URL","value":"http://192.168.1.5:8080"}"#),
            Ok(Push::Link("http://192.168.1.5:8080".into()))
        );
        assert_eq!(
            parse_body(br#"{"type":"clipboard","value":"1234"}"#),
            Ok(Push::Clipboard("1234".into()))
        );
        assert_eq!(parse_body(br#"{"type":"text","value":42}"#), Ok(Push::Text("42".into())));
        for bad in [
            &br#"{"type":"text","value":"   "}"#[..],
            br#"{"type":"text"}"#,
            br#"{"type":"file","value":"x"}"#,
            br#"{"type":"text","value":["a"]}"#,
            br#"{"type":"link","value":"javascript:alert(1)"}"#,
            br#"{"type":"link","value":"file:///C:/Windows/System32/calc.exe"}"#,
            br#"{"type":"link","value":"ms-settings:display"}"#,
            br#"{"type":"link","value":"https://bank.com@evil.example/"}"#,
            br#"{"type":"link","value":"https://exa mple.com"}"#,
            br#"{"type":"link","value":"https://"}"#,
            br#"{"type":"link","value":"https://good.es\\@evil.example"}"#,
            b"hola",
            b"",
        ] {
            assert_eq!(parse_body(bad), Err(Reject::BadRequest), "{}", String::from_utf8_lossy(bad));
        }
        let big = format!(r#"{{"type":"text","value":"{}"}}"#, "a".repeat(MAX_BODY));
        assert_eq!(parse_body(big.as_bytes()), Err(Reject::TooLarge));
        let long_link = format!(r#"{{"type":"link","value":"https://a.es/{}"}}"#, "a".repeat(MAX_LINK));
        assert_eq!(parse_body(long_link.as_bytes()), Err(Reject::BadRequest));
    }

    #[test]
    fn only_the_home_network() {
        for ok in ["192.168.1.40", "10.0.0.7", "172.20.3.4", "::ffff:192.168.0.2", "fd12:3456::1"] {
            assert!(is_home_network(ok.parse().unwrap()), "{ok}");
        }
        for no in [
            "8.8.8.8",
            "127.0.0.1",
            "169.254.3.3",
            "172.32.0.1",
            "::1",
            "fe80::1",
            "2a00:1450::1",
            "0.0.0.0",
        ] {
            assert!(!is_home_network(no.parse().unwrap()), "{no}");
        }
    }

    #[test]
    fn secrets_compare_in_full() {
        assert!(same_secret(TOKEN, TOKEN));
        assert!(!same_secret(TOKEN, &TOKEN[..42]));
        assert!(!same_secret("", "a"));
    }

    #[test]
    fn too_many_requests_or_wrong_tokens_wait() {
        let ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 30));
        let mut l = Limiter::new();
        for _ in 0..MAX_PER_PERIOD {
            assert!(l.allow(ip, 1_000));
        }
        assert!(!l.allow(ip, 1_500));
        // A minute later: again.
        assert!(l.allow(ip, 61_000));
        // Wrong tokens: locked out for five minutes.
        let other = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 31));
        for _ in 0..MAX_FAILS {
            assert!(l.allow(other, 70_000));
            l.failed(other, 70_000);
        }
        assert!(!l.allow(other, 71_000));
        assert!(l.locked(other, 71_000) && !l.locked(ip, 71_000));
        assert!(!l.allow(other, 70_000 + LOCKOUT_MS - 1));
        assert!(l.allow(other, 70_000 + LOCKOUT_MS));
        // Every address together has a ceiling too.
        let mut l = Limiter::new();
        let mut taken = 0;
        for i in 0..100u8 {
            if l.allow(IpAddr::V4(Ipv4Addr::new(10, 0, 0, i)), 0) {
                taken += 1;
            }
        }
        assert_eq!(taken, MAX_ALL_PER_PERIOD);
    }

    #[test]
    fn urls_for_each_address() {
        assert_eq!(
            url(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)), 50123),
            "http://192.168.1.20:50123/push"
        );
        assert_eq!(
            url(IpAddr::V6("fd00::2".parse::<Ipv6Addr>().unwrap()), 50123),
            "http://[fd00::2]:50123/push"
        );
    }

    #[test]
    fn pushes_serialize_for_the_page() {
        assert_eq!(
            serde_json::to_value(Push::Link("https://a.es".into())).unwrap(),
            serde_json::json!({ "kind": "link", "value": "https://a.es" })
        );
    }
}
