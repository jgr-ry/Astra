//! Phone ↔ PC with LocalSend (ADR 0015): the part of LocalSend's protocol v2.2
//! (https://github.com/localsend/protocol) that ASTRA speaks, as plain data,
//! and the rules for what arrives. Pure and tested here; the app runs the
//! network.
//!
//! ASTRA receives files with the upload API (the default one) and sends files
//! to a phone the same way. The download API ("receive via link") and the web
//! pages are not spoken.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// LocalSend's default port, TCP (HTTPS) and UDP (multicast).
pub const PORT: u16 = 53317;
/// LocalSend's multicast group.
pub const GROUP: [u8; 4] = [224, 0, 0, 167];
/// The protocol version ASTRA speaks (major.minor).
pub const VERSION: &str = "2.2";
/// The routes, under `/api/localsend/v2/`.
pub const API: &str = "/api/localsend/v2/";

/// How many files one offer may carry.
pub const MAX_FILES: usize = 500;
/// The biggest JSON body read (an offer with many files and previews).
pub const MAX_JSON: usize = 4 * 1024 * 1024;
/// The longest text message shown (a longer one is cut).
pub const MAX_TEXT: usize = 20_000;
/// Wrong PINs from one address before it waits.
pub const PIN_TRIES: u32 = 3;
/// How long an offer waits for Accept before it is declined (ms).
pub const OFFER_MS: u64 = 60_000;

/// A device, as it announces itself and registers (sections 3.1, 3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub alias: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_model: Option<String>,
    /// "mobile", "desktop", "web", "headless" or "server".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_type: Option<String>,
    pub fingerprint: String,
    /// Absent in a register response.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// "https" or "http". Absent in a register response.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    #[serde(default)]
    pub download: bool,
    /// Multicast only: true asks the others to answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub announce: Option<bool>,
}

impl DeviceInfo {
    /// The alias as it can be shown: no control characters, not too long.
    pub fn name(&self) -> String {
        let clean: String = self
            .alias
            .chars()
            .filter(|c| !c.is_control() && !invisible(*c))
            .take(60)
            .collect();
        let clean = clean.trim();
        if clean.is_empty() {
            "LocalSend".to_string()
        } else {
            clean.to_string()
        }
    }

    /// Speaks HTTPS (ASTRA sends to no device over plain HTTP).
    pub fn https(&self) -> bool {
        self.protocol.as_deref().is_none_or(|p| p == "https")
    }
}

/// A file in an offer (section 4.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMeta {
    pub id: String,
    pub file_name: String,
    pub size: u64,
    pub file_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// For a text message, the text itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<serde_json::Value>,
}

/// `POST prepare-upload`: who sends, and what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub info: DeviceInfo,
    pub files: BTreeMap<String, FileMeta>,
}

/// The answer to an accepted offer: a token for each file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accepted {
    pub session_id: String,
    pub files: BTreeMap<String, String>,
}

/// Why an offer is turned down, as the status codes of section 4.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// 400
    Invalid,
    /// 401
    Pin,
    /// 403
    Rejected,
    /// 409
    Busy,
    /// 429
    TooMany,
}

impl Refusal {
    pub fn status(self) -> u16 {
        match self {
            Self::Invalid => 400,
            Self::Pin => 401,
            Self::Rejected => 403,
            Self::Busy => 409,
            Self::TooMany => 429,
        }
    }
}

/// A text message rather than files: one "file" of type text whose preview
/// carries the text (how LocalSend sends a message).
pub fn text_message(offer: &Offer) -> Option<String> {
    if offer.files.len() != 1 {
        return None;
    }
    let f = offer.files.values().next()?;
    if !f.file_type.starts_with("text/") {
        return None;
    }
    let text = f.preview.as_ref()?;
    Some(text.chars().take(MAX_TEXT).collect())
}

/// An offer ASTRA can take: some files, not too many, each with an id that
/// matches its key.
pub fn check_offer(offer: &Offer) -> Result<(), Refusal> {
    if offer.files.is_empty() || offer.files.len() > MAX_FILES {
        return Err(Refusal::Invalid);
    }
    if offer
        .files
        .iter()
        .any(|(k, f)| *k != f.id || f.id.is_empty() || f.id.len() > 200)
    {
        return Err(Refusal::Invalid);
    }
    Ok(())
}

/// Names Windows keeps for devices.
pub(crate) const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3",
    "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Zero-width and bidirectional formatting characters: invisible, and able to
/// make a name read as another.
pub fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// A name that is safe to save in the receiving folder: its last part only
/// (a phone may send "folder/photo.jpg"), no character Windows refuses, no
/// device name, not hidden, not too long.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut out: String = last
        .chars()
        .map(|c| {
            // Control characters, what Windows refuses, and the invisible
            // direction and width marks a name can lie with ("photo\u{202E}gpj.exe"
            // reads as "photoexe.jpg").
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || invisible(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Windows drops trailing dots and spaces; a leading dot hides a file.
    out = out.trim_matches(|c: char| c == ' ' || c == '.').to_string();
    let stem = out.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        out = format!("_{out}");
    }
    if out.chars().count() > 180 {
        let (stem, ext) = split_ext(&out);
        let keep: String = stem.chars().take(180 - ext.chars().count().min(20)).collect();
        out = format!("{keep}{}", ext.chars().take(20).collect::<String>());
    }
    if out.is_empty() {
        "archivo".to_string()
    } else {
        out
    }
}

/// "photo.jpg" → ("photo", ".jpg"); "README" → ("README", "").
pub(crate) fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// `name`, or "name (1).ext", "name (2).ext"… whichever is free.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    let (stem, ext) = split_ext(name);
    (1..10_000)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|c| !taken(c))
        .unwrap_or_else(|| format!("{stem} ({}){ext}", u32::MAX))
}

/// A PIN as Settings keeps it: 4 to 12 digits.
pub fn valid_pin(pin: &str) -> bool {
    (4..=12).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// Compares in the same time whatever the input (a PIN is a secret).
pub fn same_secret(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A query parameter (`?sessionId=…&fileId=…`), percent-decoded.
pub fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(k) == key).then(|| decode(v))
    })
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                // Two hex digits exactly (`from_str_radix` would take "+1").
                let hex = |c: u8| (c as char).to_digit(16);
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(h), Some(l)) => {
                        out.push((h * 16 + l) as u8);
                        i += 3;
                    }
                    _ => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The sizes of an offer, for the card: how many files and how many bytes.
pub fn totals(offer: &Offer) -> (usize, u64) {
    (
        offer.files.len(),
        offer.files.values().map(|f| f.size).fold(0u64, u64::saturating_add),
    )
}

/// Which device around gets a file dropped on the island: the one files went
/// to last, while it is around; else the only phone around; else none (the
/// user picks one). `devices`: (fingerprint, device type) of those around.
pub fn drop_target<'a>(devices: &'a [(String, Option<String>)], last: Option<&str>) -> Option<&'a str> {
    if let Some(last) = last {
        if let Some((id, _)) = devices.iter().find(|(id, _)| id == last) {
            return Some(id);
        }
    }
    let mut phones = devices.iter().filter(|(_, kind)| kind.as_deref() == Some("mobile"));
    match (phones.next(), phones.next()) {
        (Some((id, _)), None) => Some(id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(files: &[(&str, &str, &str, Option<&str>)]) -> Offer {
        Offer {
            info: DeviceInfo {
                alias: "iPhone de Jose".into(),
                version: "2.2".into(),
                device_model: Some("iPhone".into()),
                device_type: Some("mobile".into()),
                fingerprint: "AB".into(),
                port: Some(PORT),
                protocol: Some("https".into()),
                download: false,
                announce: None,
            },
            files: files
                .iter()
                .map(|(id, name, kind, preview)| {
                    (
                        id.to_string(),
                        FileMeta {
                            id: id.to_string(),
                            file_name: name.to_string(),
                            size: 10,
                            file_type: kind.to_string(),
                            sha256: None,
                            preview: preview.map(str::to_string),
                            metadata: None,
                        },
                    )
                })
                .collect(),
        }
    }

    #[test]
    fn the_wire_format_is_localsends() {
        // As in the protocol's README (section 4.1), with a field ASTRA does not know.
        let json = r#"{"info":{"alias":"Nice Orange","version":"2.0","deviceModel":"Samsung","deviceType":"mobile",
            "fingerprint":"random string","port":53317,"protocol":"https","download":true},
            "files":{"some file id":{"id":"some file id","fileName":"my image.png","size":324242,"fileType":"image/jpeg",
            "sha256":"*sha256 hash*","preview":"*preview data*","metadata":{"modified":"2021-01-01T12:34:56Z"},"extra":1}}}"#;
        let o: Offer = serde_json::from_str(json).unwrap();
        assert_eq!(o.info.name(), "Nice Orange");
        assert!(o.info.https());
        assert_eq!(o.files["some file id"].size, 324242);
        assert_eq!(check_offer(&o), Ok(()));
        let accepted = serde_json::to_string(&Accepted {
            session_id: "s".into(),
            files: [("some file id".to_string(), "t".to_string())].into(),
        })
        .unwrap();
        assert_eq!(accepted, r#"{"sessionId":"s","files":{"some file id":"t"}}"#);
        // A register answer has no port or protocol; a multicast message has `announce`.
        let me = DeviceInfo {
            alias: "PC".into(),
            version: VERSION.into(),
            device_model: Some("Windows".into()),
            device_type: Some("desktop".into()),
            fingerprint: "F".into(),
            port: None,
            protocol: None,
            download: false,
            announce: None,
        };
        assert_eq!(
            serde_json::to_string(&me).unwrap(),
            r#"{"alias":"PC","version":"2.2","deviceModel":"Windows","deviceType":"desktop","fingerprint":"F","download":false}"#
        );
        let udp: DeviceInfo = serde_json::from_str(
            r#"{"alias":"A","version":"2.1","fingerprint":"x","port":53317,"protocol":"http","announce":true}"#,
        )
        .unwrap();
        assert_eq!(udp.announce, Some(true));
        assert!(!udp.https());
    }

    #[test]
    fn offers_are_checked() {
        assert_eq!(check_offer(&offer(&[])), Err(Refusal::Invalid));
        let mut bad = offer(&[("a", "x.txt", "text/plain", None)]);
        bad.files.get_mut("a").unwrap().id = "b".into();
        assert_eq!(check_offer(&bad), Err(Refusal::Invalid));
        assert_eq!(Refusal::Busy.status(), 409);
        let many: Vec<(String, String)> = (0..=MAX_FILES).map(|i| (i.to_string(), format!("{i}.jpg"))).collect();
        let refs: Vec<(&str, &str, &str, Option<&str>)> = many
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str(), "image/jpeg", None))
            .collect();
        assert_eq!(check_offer(&offer(&refs)), Err(Refusal::Invalid));
        assert_eq!(totals(&offer(&[("a", "1", "x", None), ("b", "2", "x", None)])), (2, 20));
    }

    #[test]
    fn a_text_message_is_told_apart() {
        assert_eq!(
            text_message(&offer(&[("a", "a.txt", "text/plain", Some("hola"))])).as_deref(),
            Some("hola")
        );
        assert_eq!(text_message(&offer(&[("a", "a.txt", "text/plain", None)])), None);
        assert_eq!(text_message(&offer(&[("a", "a.jpg", "image/jpeg", Some("x"))])), None);
        assert_eq!(
            text_message(&offer(&[
                ("a", "a.txt", "text/plain", Some("x")),
                ("b", "b.txt", "text/plain", Some("y"))
            ])),
            None
        );
    }

    #[test]
    fn names_are_made_safe() {
        assert_eq!(safe_name("IMG_0001.HEIC"), "IMG_0001.HEIC");
        assert_eq!(safe_name("carpeta/sub/foto.jpg"), "foto.jpg");
        assert_eq!(safe_name("..\\..\\Windows\\win.ini"), "win.ini");
        assert_eq!(safe_name("../../.bashrc"), "bashrc");
        assert_eq!(safe_name("a<b>c:d\"e|f?g*h.txt"), "a_b_c_d_e_f_g_h.txt");
        assert_eq!(safe_name("CON.txt"), "_CON.txt");
        assert_eq!(safe_name("nul"), "_nul");
        assert_eq!(safe_name("informe. . ."), "informe");
        assert_eq!(safe_name(""), "archivo");
        assert_eq!(safe_name("///"), "archivo");
        assert_eq!(safe_name("a\u{0}b\nc.txt"), "a_b_c.txt");
        // A right-to-left mark would show "photo\u{202E}gpj.exe" as "photoexe.jpg".
        assert_eq!(safe_name("photo\u{202E}gpj.exe"), "photo_gpj.exe");
        assert_eq!(safe_name("a\u{200B}b\u{FEFF}.txt"), "a_b_.txt");
        let long = format!("{}.jpeg", "x".repeat(400));
        let s = safe_name(&long);
        assert!(s.chars().count() <= 180 && s.ends_with(".jpeg"), "{s}");
    }

    #[test]
    fn a_name_in_use_gets_a_number() {
        let taken = ["foto.jpg", "foto (1).jpg", "README"];
        assert_eq!(free_name("nuevo.jpg", |n| taken.contains(&n)), "nuevo.jpg");
        assert_eq!(free_name("foto.jpg", |n| taken.contains(&n)), "foto (2).jpg");
        assert_eq!(free_name("README", |n| taken.contains(&n)), "README (1)");
    }

    #[test]
    fn pins_and_queries() {
        assert!(valid_pin("1234") && valid_pin("123456789012"));
        assert!(!valid_pin("123") && !valid_pin("12a4") && !valid_pin("1234567890123"));
        assert!(same_secret("1234", "1234") && !same_secret("1234", "1235") && !same_secret("1234", "12345"));
        let q = "sessionId=abc&fileId=some%20file%20id&token=t%2B1&pin=0042";
        assert_eq!(query_param(q, "fileId").as_deref(), Some("some file id"));
        assert_eq!(query_param(q, "token").as_deref(), Some("t+1"));
        assert_eq!(query_param(q, "pin").as_deref(), Some("0042"));
        assert_eq!(query_param(q, "nope"), None);
        assert_eq!(query_param("a=%zz&b=%4", "a").as_deref(), Some("%zz"));
        assert_eq!(query_param("a=%zz&b=%4", "b").as_deref(), Some("%4"));
        // "%+1" is not a byte (from_str_radix would have read it as 1); the
        // "+" is a space, as anywhere else in a query.
        assert_eq!(query_param("a=%+1x", "a").as_deref(), Some("% 1x"));
        assert_eq!(query_param("a=%-1", "a").as_deref(), Some("%-1"));
    }

    #[test]
    fn a_dropped_file_goes_to_the_last_device_or_the_only_phone() {
        let d = |id: &str, kind: Option<&str>| (id.to_string(), kind.map(str::to_string));
        let around = vec![d("A", Some("mobile")), d("B", Some("desktop"))];
        assert_eq!(drop_target(&around, None), Some("A"));
        assert_eq!(drop_target(&around, Some("B")), Some("B"));
        // The last one is gone: the only phone.
        assert_eq!(drop_target(&around, Some("Z")), Some("A"));
        // Two phones and none sent to before: the user picks.
        let two = vec![d("A", Some("mobile")), d("C", Some("mobile"))];
        assert_eq!(drop_target(&two, None), None);
        assert_eq!(drop_target(&two, Some("C")), Some("C"));
        assert_eq!(drop_target(&[], None), None);
        assert_eq!(drop_target(&[d("B", None)], None), None);
    }
}
