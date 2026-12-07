//! The iPhone and the PC through Shortcuts, beyond a note (`crate::shortcuts`)
//! and the iPhone's own (`crate::iphone`): the clipboard both ways, the
//! iPhone's Reminders and notes waiting to go to its Notes app. Pure; the app
//! runs them (crates/astra-app/src/iphone_sync.rs) on the same listener,
//! token, limits and home-network rule. Each off until switched on in
//! Settings › iPhone › Atajos; off, its paths answer 404.
//!
//! - `POST /clipboard` `{"type": "text"|"image", "value": "…"}`: onto the
//!   PC's clipboard («Copiar al PC» from the share sheet). A picture comes as
//!   a PNG in Base64 («Convertir imagen» to PNG, then «Codificar en Base64»),
//!   at most `MAX_CLIP_IMAGE`.
//! - `POST /clipboard/get`: the PC's clipboard text, for «Copiar al
//!   portapapeles» on the iPhone («Pegar del PC»). Nothing while the PC is
//!   locked, nothing marked private (a password manager's copy, the codes
//!   ASTRA copies: the platform reads them as nothing).
//! - `POST /reminders`: the iPhone's Reminders as an automation finds them
//!   («Buscar recordatorios»), one per line `título | vencimiento | lista |
//!   completado`, or as JSON. Apple has no public API for iCloud Reminders
//!   (nor for Notes) since they moved to CloudKit: this is the way that works.
//!   Only the latest set is kept, at most `MAX_REMINDERS`.
//! - `POST /notes/pending` and `POST /notes/done`: notes ASTRA keeps for
//!   the iPhone (from the palette's «nota»); a Shortcut fetches them, runs
//!   «Crear nota» for each, then says up to which one it made.

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};

use crate::iphone::fold;
use crate::shortcuts::{clean, Reject};

pub const PATH_CLIPBOARD: &str = "/clipboard";
pub const PATH_CLIPBOARD_GET: &str = "/clipboard/get";
pub const PATH_REMINDERS: &str = "/reminders";
pub const PATH_NOTES_PENDING: &str = "/notes/pending";
pub const PATH_NOTES_DONE: &str = "/notes/done";

/// The most characters of text for either clipboard.
pub const MAX_CLIP_TEXT: usize = 100_000;
/// The biggest PNG taken for the clipboard (bytes, decoded).
pub const MAX_CLIP_IMAGE: usize = 8 * 1024 * 1024;
/// The most pixels of that picture (a 48 MP photo is too much for a
/// clipboard: the steps resize it first).
pub const MAX_CLIP_PIXELS: u64 = 24_000_000;
/// The longest body for `/clipboard`: the PNG in Base64 (4 bytes for 3, a
/// line break every 76) and a little JSON.
pub const MAX_CLIP_BODY: usize = MAX_CLIP_IMAGE / 3 * 4 + MAX_CLIP_IMAGE / 50 + 4096;
/// The longest body for `/reminders`.
pub const MAX_REMINDERS_BODY: usize = 256 * 1024;
/// The most reminders kept (the rest of a long list is left out).
pub const MAX_REMINDERS: usize = 200;
pub const MAX_TITLE: usize = 200;
pub const MAX_LIST: usize = 60;
/// Notes waiting for the iPhone, at most, and each one's length (the quick
/// note's, crates/astra-app/src/note.rs).
pub const MAX_QUEUE: usize = 20;
pub const MAX_NOTE: usize = 20_000;

fn object(bytes: &[u8], max: usize) -> Result<serde_json::Map<String, serde_json::Value>, Reject> {
    if bytes.len() > max {
        return Err(Reject::TooLarge);
    }
    match serde_json::from_slice(bytes).map_err(|_| Reject::BadRequest)? {
        serde_json::Value::Object(map) => Ok(map),
        _ => Err(Reject::BadRequest),
    }
}

fn field<'a>(map: &'a serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<&'a serde_json::Value> {
    keys.iter().find_map(|k| map.get(*k))
}

// ── The clipboard ─────────────────────────────────────────────────────────────

/// What `/clipboard` brings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipIn {
    Text(String),
    /// A PNG file's bytes (checked to start as one; decoded by the app).
    Png(Vec<u8>),
}

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Base64 as «Codificar en Base64» writes it: line breaks every 76
/// characters (its default) or none, maybe a `data:image/png;base64,` before
/// it, standard or URL-safe alphabet, padded or not.
pub fn decode_base64(s: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let s = s.trim();
    let s = match s.split_once(',') {
        Some((head, rest)) if head.starts_with("data:") && head.ends_with(";base64") => rest,
        _ => s,
    };
    let compact: String = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    let compact = compact.trim_end_matches('=');
    base64::engine::general_purpose::STANDARD_NO_PAD.decode(compact).ok()
}

/// The body of `/clipboard`: `{"type": "text", "value": "…"}` or
/// `{"type": "image", "value": "<PNG in Base64>"}` (also `{"text": …}` or
/// `{"image": …}`); without a type, text. A picture that is not a PNG (a
/// HEIC or JPEG photo straight from Photos) is refused: the steps convert it.
pub fn parse_clip(bytes: &[u8]) -> Result<ClipIn, Reject> {
    let map = object(bytes, MAX_CLIP_BODY)?;
    let kind = match field(&map, &["type", "kind"]) {
        Some(serde_json::Value::String(s)) => fold(s),
        Some(_) => return Err(Reject::BadRequest),
        None if map.contains_key("image") => "image".into(),
        None => "text".into(),
    };
    let value = match field(&map, &["value", "text", "image", "input"]) {
        Some(serde_json::Value::String(s)) => s.as_str(),
        Some(serde_json::Value::Number(n)) if kind != "image" => return Ok(ClipIn::Text(n.to_string())),
        _ => return Err(Reject::BadRequest),
    };
    match kind.as_str() {
        "text" | "texto" | "text plain" => {
            let text = clean(value);
            if text.is_empty() {
                return Err(Reject::BadRequest);
            }
            if text.chars().count() > MAX_CLIP_TEXT {
                return Err(Reject::TooLarge);
            }
            Ok(ClipIn::Text(text))
        }
        "image" | "imagen" | "imatge" | "png" | "photo" | "foto" => {
            let png = decode_base64(value).ok_or(Reject::BadRequest)?;
            if png.len() > MAX_CLIP_IMAGE {
                return Err(Reject::TooLarge);
            }
            if !png.starts_with(PNG_MAGIC) {
                return Err(Reject::BadRequest);
            }
            Ok(ClipIn::Png(png))
        }
        _ => Err(Reject::BadRequest),
    }
}

/// A picture's size from its PNG header (IHDR), to refuse a huge one before
/// decoding it.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    if !png.starts_with(PNG_MAGIC) || png.len() < 24 || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((w, h))
}

/// Whether a picture of this size may go on the clipboard.
pub fn picture_fits(w: u32, h: u32) -> bool {
    w > 0 && h > 0 && u64::from(w) * u64::from(h) <= MAX_CLIP_PIXELS
}

/// What `/clipboard/get` answers: the PC's clipboard text as read (`None`:
/// nothing, a picture, or a private copy), never anything while locked.
pub fn pc_clipboard(text: Option<String>, locked: bool) -> Result<String, Reject> {
    if locked {
        return Err(Reject::Locked);
    }
    Ok(text
        .map(|t| t.replace("\r\n", "\n"))
        .filter(|t| !t.trim().is_empty())
        .map(|t| t.chars().take(MAX_CLIP_TEXT).collect())
        .unwrap_or_default())
}

// ── Dates as Shortcuts writes them ────────────────────────────────────────────
//
// A date reaches a Shortcut's text field in one of these forms (Apple's
// Shortcuts User Guide, «Technical standards» and «Date and time formats»,
// support.apple.com/guide/shortcuts/apdfd459e13d and apdfbad418ca):
// - ISO 8601, from «Formatear fecha» › ISO 8601 (what the steps ask for):
//   "2017-06-01", or with the time "2016-06-01T14:41:36-08:00";
// - RFC 2822: "01 Jun 2016 14:31:46 -0700";
// - the variable as it is, in the phone's language and its Short or Medium
//   style: "6/1/17, 2:41 PM" or "Jun 1, 2017 at 2:41 PM" in English, "1/6/17,
//   14:41" or "1 jun 2017, 14:41" in Spanish, "1 de juny 2017, 14:41" in
//   Catalan. Without AM/PM a d/m/y date is day first (Spain); with it, month
//   first (the US);
// - a number: Unix seconds (or milliseconds), from «Obtener hora UNIX».

/// A due date as told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// A day, no time (an all-day reminder).
    Day(NaiveDate),
    /// A moment with its offset (ISO 8601 with a zone, RFC 2822, Unix time).
    At(DateTime<FixedOffset>),
    /// A day and time on the PC's clock (no zone written).
    Local(NaiveDateTime),
}

impl Due {
    /// Unix ms at the zone `tz` (the PC's), and whether it is all day (then
    /// the day's start).
    pub fn to_ms<Tz: TimeZone>(self, tz: &Tz) -> Option<(i64, bool)> {
        match self {
            Due::At(d) => Some((d.timestamp_millis(), false)),
            Due::Local(n) => tz.from_local_datetime(&n).earliest().map(|d| (d.timestamp_millis(), false)),
            Due::Day(d) => tz
                .from_local_datetime(&d.and_time(NaiveTime::MIN))
                .earliest()
                .map(|x| (x.timestamp_millis(), true)),
        }
    }
}

const MONTHS: &[(&[&str], u32)] = &[
    (&["jan", "january", "ene", "enero", "gen", "gener"], 1),
    (&["feb", "february", "febrero", "febr", "febrer"], 2),
    (&["mar", "march", "marzo", "marc"], 3),
    (&["apr", "april", "abr", "abril"], 4),
    (&["may", "mayo", "maig"], 5),
    (&["jun", "june", "junio", "juny"], 6),
    (&["jul", "july", "julio", "juliol"], 7),
    (&["aug", "august", "ago", "agosto", "ag", "agost"], 8),
    (&["sep", "sept", "september", "septiembre", "set", "setembre"], 9),
    (&["oct", "october", "octubre"], 10),
    (&["nov", "november", "noviembre", "novembre"], 11),
    (&["dec", "december", "dic", "diciembre", "des", "desembre"], 12),
];

fn month_named(w: &str) -> Option<u32> {
    let w = w.trim_end_matches('.');
    MONTHS.iter().find(|(names, _)| names.contains(&w)).map(|(_, m)| *m)
}

fn year_of(s: &str) -> Option<i32> {
    let y: i32 = s.parse().ok()?;
    match s.len() {
        2 => Some(2000 + y),
        4 => Some(y),
        _ => None,
    }
}

/// Whether a clock says AM or PM ("2:41 PM", "2:41 p. m."): `Some(true)` PM.
fn half_of(clock: &str) -> Option<bool> {
    let c = clock.replace([' ', '.'], "");
    if c.ends_with("pm") {
        Some(true)
    } else if c.ends_with("am") {
        Some(false)
    } else {
        None
    }
}

/// "14:41", "14:41:36", "2:41 pm", "2:41 p. m." → the time.
fn time_of(clock: &str) -> Option<NaiveTime> {
    let half = half_of(clock);
    let digits = clock.trim().trim_end_matches(|c: char| !c.is_ascii_digit());
    let parts: Vec<u32> = digits.split(':').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let (mut h, m, s) = match parts[..] {
        [h, m] => (h, m, 0),
        [h, m, s] => (h, m, s),
        _ => return None,
    };
    match half {
        Some(_) if h == 0 || h > 12 => return None,
        Some(true) if h < 12 => h += 12,
        Some(false) if h == 12 => h = 0,
        _ => {}
    }
    NaiveTime::from_hms_opt(h, m, s)
}

/// A due date in any of the forms above (empty or unreadable: none).
pub fn parse_due(s: &str) -> Option<Due> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(Due::At(d));
    }
    // ISO 8601 with "+0100" or without seconds, or with no zone.
    for f in ["%Y-%m-%dT%H:%M:%S%.f%z", "%Y-%m-%dT%H:%M%z"] {
        if let Ok(d) = DateTime::parse_from_str(s, f) {
            return Some(Due::At(d));
        }
    }
    for f in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(n) = NaiveDateTime::parse_from_str(s, f) {
            return Some(Due::Local(n));
        }
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(Due::Day(d));
    }
    if let Ok(d) = DateTime::parse_from_rfc2822(s) {
        return Some(Due::At(d));
    }
    // RFC 2822 as Apple shows it, without the weekday.
    for f in ["%d %b %Y %H:%M:%S %z", "%d %b %Y %H:%M %z"] {
        if let Ok(d) = DateTime::parse_from_str(s, f) {
            return Some(Due::At(d));
        }
    }
    // Unix seconds (or ms), from 2001 on (a bare year is not one).
    if let Ok(n) = s.parse::<f64>() {
        if !(1e9..1e14).contains(&n) {
            return None;
        }
        let ms = if n > 1e11 { n } else { n * 1000.0 };
        return DateTime::from_timestamp_millis(ms as i64).map(|d| Due::At(d.fixed_offset()));
    }
    locale_date(s)
}

/// The phone's own style, Short or Medium, in Spanish, Catalan or English:
/// the date's words come first, the clock (the first word with «:») after.
fn locale_date(s: &str) -> Option<Due> {
    let f = fold(s)
        .replace(" at ", " ")
        .replace(" a las ", " ")
        .replace(" a les ", " ")
        .replace(',', " ");
    let words: Vec<&str> = f.split_whitespace().collect();
    let cut = words.iter().position(|w| w.contains(':')).unwrap_or(words.len());
    let (date, clock) = (&words[..cut], words[cut..].join(" "));
    let clock = (!clock.is_empty()).then_some(clock);
    let day = match date {
        // Short: "1/6/17" — day first unless the clock says AM/PM (the US).
        [one] if one.contains('/') => {
            let parts: Vec<&str> = one.split('/').collect();
            let [a, b, y] = parts[..] else { return None };
            let (a, b): (u32, u32) = (a.parse().ok()?, b.parse().ok()?);
            let us = clock.as_deref().and_then(half_of).is_some();
            let (d, m) = if us { (b, a) } else { (a, b) };
            NaiveDate::from_ymd_opt(year_of(y)?, m, d)?
        }
        _ => {
            // Medium or Long: "1 jun 2017", "1 de juny de 2017", "jun 1 2017".
            let words: Vec<&str> = date
                .iter()
                .filter(|w| **w != "de")
                .map(|w| w.strip_prefix("d'").unwrap_or(w))
                .collect();
            match words[..] {
                [d, m, y] if d.chars().all(|c| c.is_ascii_digit()) => {
                    NaiveDate::from_ymd_opt(year_of(y)?, month_named(m)?, d.parse().ok()?)?
                }
                [m, d, y] => NaiveDate::from_ymd_opt(year_of(y)?, month_named(m)?, d.parse().ok()?)?,
                _ => return None,
            }
        }
    };
    match clock {
        None => Some(Due::Day(day)),
        Some(c) => Some(Due::Local(day.and_time(time_of(&c)?))),
    }
}

// ── Reminders ─────────────────────────────────────────────────────────────────

/// One of the iPhone's reminders, as kept and shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub title: String,
    /// Unix ms (the day's start when `all_day`).
    pub due: Option<i64>,
    #[serde(default)]
    pub all_day: bool,
    pub list: Option<String>,
    #[serde(default)]
    pub done: bool,
}

/// A yes or no as a Shortcut writes «Está completado»: a Boolean, 1/0, or
/// the word in Spanish, Catalan or English.
fn yes(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        serde_json::Value::String(s) => yes_word(s),
        _ => false,
    }
}

fn yes_word(s: &str) -> bool {
    matches!(
        fold(s).as_str(),
        "true" | "yes" | "si" | "1" | "completado" | "completada" | "completat" | "done" | "completed" | "verdadero"
    )
}

fn short(s: &str, max: usize) -> String {
    let one = clean(s).replace(['\n', '\t'], " ");
    let one: String = one.chars().take(max).collect();
    one.trim().to_string()
}

fn reminder_of<Tz: TimeZone>(title: &str, due: Option<&str>, list: Option<&str>, done: bool, tz: &Tz) -> Option<Reminder> {
    let title = short(title, MAX_TITLE);
    if title.is_empty() {
        return None;
    }
    let (due, all_day) = match due.and_then(parse_due).and_then(|d| d.to_ms(tz)) {
        Some((ms, all_day)) => (Some(ms), all_day),
        None => (None, false),
    };
    let list = list.map(|l| short(l, MAX_LIST)).filter(|l| !l.is_empty());
    Some(Reminder {
        title,
        due,
        all_day,
        list,
        done,
    })
}

fn text_value(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn reminder_from_json<Tz: TimeZone>(v: &serde_json::Value, tz: &Tz) -> Option<Reminder> {
    match v {
        serde_json::Value::String(line) => reminder_from_line(line, tz),
        serde_json::Value::Object(m) => {
            let title = field(m, &["title", "titulo", "títol", "titol", "name", "nombre"]).and_then(text_value)?;
            let due = field(m, &["due", "dueDate", "fecha", "vencimiento", "venciment", "date"]).and_then(text_value);
            let list = field(m, &["list", "lista", "llista"]).and_then(text_value);
            let done = field(m, &["done", "completed", "isCompleted", "completado", "completat"]).is_some_and(yes);
            reminder_of(&title, due.as_deref(), list.as_deref(), done, tz)
        }
        _ => None,
    }
}

/// A line `título | vencimiento | lista | completado` (only the title is
/// needed; «|» may come with or without spaces).
fn reminder_from_line<Tz: TimeZone>(line: &str, tz: &Tz) -> Option<Reminder> {
    let mut parts = line.split('|').map(str::trim);
    let title = parts.next()?;
    let due = parts.next().filter(|s| !s.is_empty());
    let list = parts.next().filter(|s| !s.is_empty());
    let done = parts.next().is_some_and(yes_word);
    reminder_of(title, due, list, done, tz)
}

/// The order they are shown in: with a date first, soonest first; then
/// those without, as they came.
fn sort(list: &mut [Reminder]) {
    list.sort_by_key(|r| (r.due.is_none(), r.due.unwrap_or(0)));
}

/// The body of `/reminders`, read at the zone `tz` (the PC's): lines in a
/// text field (`{"items": "…"}`, the steps' way), a list of them, of
/// dictionaries, or the list as JSON text; also a bare array. At most
/// `MAX_REMINDERS` kept; an empty set is fine (all done).
pub fn parse_reminders<Tz: TimeZone>(bytes: &[u8], tz: &Tz) -> Result<Vec<Reminder>, Reject> {
    if bytes.len() > MAX_REMINDERS_BODY {
        return Err(Reject::TooLarge);
    }
    let v: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Reject::BadRequest)?;
    let items = match &v {
        serde_json::Value::Array(a) => a.clone(),
        serde_json::Value::Object(m) => match field(m, &["items", "reminders", "recordatorios", "recordatoris"]) {
            Some(serde_json::Value::Array(a)) => a.clone(),
            Some(serde_json::Value::String(s)) => match serde_json::from_str::<serde_json::Value>(s.trim()) {
                Ok(serde_json::Value::Array(a)) => a,
                _ => s
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| serde_json::Value::String(l.to_string()))
                    .collect(),
            },
            Some(serde_json::Value::Null) | None if m.contains_key("title") => vec![v.clone()],
            Some(serde_json::Value::Null) => Vec::new(),
            _ => return Err(Reject::BadRequest),
        },
        _ => return Err(Reject::BadRequest),
    };
    let mut out: Vec<Reminder> = items
        .iter()
        .filter_map(|i| reminder_from_json(i, tz))
        .take(MAX_REMINDERS)
        .collect();
    sort(&mut out);
    Ok(out)
}

// ── Notes for the iPhone ──────────────────────────────────────────────────────

/// A note waiting for the iPhone's Notes app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuedNote {
    pub id: u64,
    pub text: String,
    /// When it was queued (Unix ms).
    pub at: u64,
}

/// Why a note cannot wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueError {
    Empty,
    TooLong,
    Full,
}

/// The notes waiting, oldest first; ids only grow (a `/notes/done` for
/// earlier ones never clears a later one).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NoteQueue {
    pub next: u64,
    pub items: Vec<QueuedNote>,
}

impl NoteQueue {
    /// Adds a note (the same text as the last one waiting is not added twice).
    pub fn push(&mut self, text: &str, at: u64) -> Result<u64, QueueError> {
        let text = clean(text);
        if text.is_empty() {
            return Err(QueueError::Empty);
        }
        if text.chars().count() > MAX_NOTE {
            return Err(QueueError::TooLong);
        }
        if let Some(last) = self.items.last().filter(|n| n.text == text) {
            return Ok(last.id);
        }
        if self.items.len() >= MAX_QUEUE {
            return Err(QueueError::Full);
        }
        self.next = self.next.max(self.items.iter().map(|n| n.id).max().unwrap_or(0)) + 1;
        self.items.push(QueuedNote { id: self.next, text, at });
        Ok(self.next)
    }

    /// The Shortcut made the notes up to `up_to`: they go. How many went.
    pub fn done(&mut self, up_to: u64) -> usize {
        let before = self.items.len();
        self.items.retain(|n| n.id > up_to);
        before - self.items.len()
    }

    /// What `/notes/pending` answers.
    pub fn pending(&self) -> serde_json::Value {
        let notes: Vec<serde_json::Value> = self
            .items
            .iter()
            .map(|n| serde_json::json!({ "id": n.id, "text": n.text }))
            .collect();
        serde_json::json!({
            "ok": true,
            "count": self.items.len(),
            "upTo": self.items.last().map_or(0, |n| n.id),
            "notes": notes,
        })
    }

    /// The queue as read back from its file: no empty or overlong note, at
    /// most `MAX_QUEUE`, ids in order.
    pub fn sanitized(mut self) -> Self {
        self.items
            .retain(|n| !n.text.trim().is_empty() && n.text.chars().count() <= MAX_NOTE);
        self.items.sort_by_key(|n| n.id);
        self.items.dedup_by_key(|n| n.id);
        self.items.truncate(MAX_QUEUE);
        self.next = self.next.max(self.items.last().map_or(0, |n| n.id));
        self
    }
}

/// The body of `/notes/done`: `{"upTo": 7}` (a Number, or Text from a
/// dictionary value), or `{"ids": [5, 6, 7]}` (the highest counts). An empty
/// body is refused: it could clear a note queued after the fetch.
pub fn parse_done(bytes: &[u8]) -> Result<u64, Reject> {
    let map = object(bytes, crate::iphone::MAX_SMALL_BODY)?;
    let num = |v: &serde_json::Value| match v {
        serde_json::Value::Number(n) => n.as_u64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    };
    if let Some(v) = field(&map, &["upTo", "up_to", "upto", "last"]) {
        return num(v).ok_or(Reject::BadRequest);
    }
    match field(&map, &["ids", "id"]) {
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .map(num)
            .collect::<Option<Vec<u64>>>()
            .and_then(|v| v.into_iter().max())
            .ok_or(Reject::BadRequest),
        // A Text field holding a list shows it one per line.
        Some(serde_json::Value::String(s)) => s
            .split(['\n', ','])
            .map(|p| p.trim().parse::<u64>().ok())
            .collect::<Option<Vec<u64>>>()
            .and_then(|v| v.into_iter().max())
            .ok_or(Reject::BadRequest),
        Some(v) => num(v).ok_or(Reject::BadRequest),
        None => Err(Reject::BadRequest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use chrono::{Datelike, Timelike};

    /// Spain in winter (CET).
    fn cet() -> FixedOffset {
        FixedOffset::east_opt(3600).unwrap()
    }

    fn tiny_png() -> Vec<u8> {
        crate::screenshot::png_rgba(1, 1, &[1, 2, 3, 4]).unwrap()
    }

    #[test]
    fn clipboard_text_and_pictures_as_shortcuts_send_them() {
        assert_eq!(
            parse_clip(br#"{"type":"text","value":" Hola\r\nPC "}"#),
            Ok(ClipIn::Text("Hola\nPC".into()))
        );
        assert_eq!(parse_clip(br#"{"value":"sin tipo"}"#), Ok(ClipIn::Text("sin tipo".into())));
        assert_eq!(parse_clip(br#"{"text":12345}"#), Ok(ClipIn::Text("12345".into())));
        let png = tiny_png();
        // «Codificar en Base64» breaks lines every 76 characters by default.
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let wrapped: String = b64
            .as_bytes()
            .chunks(76)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        let body = serde_json::json!({ "type": "image", "value": wrapped }).to_string();
        assert_eq!(parse_clip(body.as_bytes()), Ok(ClipIn::Png(png.clone())));
        let data_url = serde_json::json!({ "image": format!("data:image/png;base64,{b64}") }).to_string();
        assert_eq!(parse_clip(data_url.as_bytes()), Ok(ClipIn::Png(png.clone())));
        assert_eq!(png_size(&png), Some((1, 1)));
        assert!(picture_fits(4032, 3024));
        assert!(!picture_fits(8064, 6048), "a 48 MP photo is resized first");
        assert!(!picture_fits(0, 10));
    }

    #[test]
    fn clipboard_refuses_what_is_not_text_or_a_png() {
        // A JPEG straight from Photos (FF D8 FF): not a PNG.
        let jpeg = base64::engine::general_purpose::STANDARD.encode([0xff, 0xd8, 0xff, 0xe0, 0, 0x10, b'J', b'F', b'I', b'F']);
        let body = serde_json::json!({ "type": "image", "value": jpeg }).to_string();
        assert_eq!(parse_clip(body.as_bytes()), Err(Reject::BadRequest));
        for bad in [
            &b""[..],
            b"hola",
            br#"{"type":"text","value":"   "}"#,
            br#"{"type":"text"}"#,
            br#"{"type":"file","value":"C:\\Windows"}"#,
            br#"{"type":"image","value":"%%% not base64 %%%"}"#,
            br#"{"type":["text"],"value":"x"}"#,
            br#"{"value":["a","b"]}"#,
        ] {
            assert_eq!(parse_clip(bad), Err(Reject::BadRequest), "{}", String::from_utf8_lossy(bad));
        }
        let long = serde_json::json!({ "value": "a".repeat(MAX_CLIP_TEXT + 1) }).to_string();
        assert_eq!(parse_clip(long.as_bytes()), Err(Reject::TooLarge));
        let huge = vec![b' '; MAX_CLIP_BODY + 1];
        assert_eq!(parse_clip(&huge), Err(Reject::TooLarge));
        // A PNG bigger than the cap (its Base64 still under the body's).
        let mut big = PNG_MAGIC.to_vec();
        big.resize(MAX_CLIP_IMAGE + 10, 0);
        let body =
            serde_json::json!({ "type": "image", "value": base64::engine::general_purpose::STANDARD.encode(&big) }).to_string();
        assert!(body.len() < MAX_CLIP_BODY);
        assert_eq!(parse_clip(body.as_bytes()), Err(Reject::TooLarge));
    }

    #[test]
    fn the_pc_clipboard_never_while_locked() {
        assert_eq!(pc_clipboard(Some("hola\r\nmundo".into()), false), Ok("hola\nmundo".into()));
        assert_eq!(pc_clipboard(Some("secreto".into()), true), Err(Reject::Locked));
        assert_eq!(pc_clipboard(None, true), Err(Reject::Locked));
        // A private copy (a password manager's, a code ASTRA copied) reads as None.
        assert_eq!(pc_clipboard(None, false), Ok(String::new()));
        assert_eq!(pc_clipboard(Some("   ".into()), false), Ok(String::new()));
        assert_eq!(
            pc_clipboard(Some("x".repeat(MAX_CLIP_TEXT + 5)), false).map(|t| t.len()),
            Ok(MAX_CLIP_TEXT)
        );
    }

    #[test]
    fn dates_in_apples_own_examples() {
        // support.apple.com/guide/shortcuts/apdfd459e13d (Technical standards).
        assert_eq!(
            parse_due("2017-06-01"),
            Some(Due::Day(NaiveDate::from_ymd_opt(2017, 6, 1).unwrap()))
        );
        let Some(Due::At(d)) = parse_due("2016-06-01T14:41:36-08:00") else {
            panic!()
        };
        assert_eq!((d.hour(), d.minute(), d.offset().local_minus_utc()), (14, 41, -8 * 3600));
        let Some(Due::At(d)) = parse_due("01 Jun 2016 14:31:46 -0700") else {
            panic!()
        };
        assert_eq!(
            (d.day(), d.month(), d.hour(), d.offset().local_minus_utc()),
            (1, 6, 14, -7 * 3600)
        );
        assert!(matches!(parse_due("Wed, 01 Jun 2016 14:31:46 -0700"), Some(Due::At(_))));
        // support.apple.com/guide/shortcuts/apdfbad418ca (Date and time formats), English.
        let local = |y, m, d, h, mi| {
            Some(Due::Local(
                NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, mi, 0).unwrap(),
            ))
        };
        assert_eq!(parse_due("6/1/17, 2:41 PM"), local(2017, 6, 1, 14, 41));
        assert_eq!(parse_due("Jun 1, 2017 at 2:41 PM"), local(2017, 6, 1, 14, 41));
        assert_eq!(
            parse_due("June 1, 2017"),
            Some(Due::Day(NaiveDate::from_ymd_opt(2017, 6, 1).unwrap()))
        );
    }

    #[test]
    fn dates_as_a_spanish_or_catalan_iphone_writes_them() {
        let local = |y, m, d, h, mi| {
            Some(Due::Local(
                NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, mi, 0).unwrap(),
            ))
        };
        let day = |y, m, d| Some(Due::Day(NaiveDate::from_ymd_opt(y, m, d).unwrap()));
        // Short: day first.
        assert_eq!(parse_due("1/6/17, 14:41"), local(2017, 6, 1, 14, 41));
        assert_eq!(parse_due("7/12/2026 9:30"), local(2026, 12, 7, 9, 30));
        assert_eq!(parse_due("25/12/26"), day(2026, 12, 25));
        // Medium.
        assert_eq!(parse_due("7 dic 2026, 9:30"), local(2026, 12, 7, 9, 30));
        assert_eq!(parse_due("7 dic. 2026"), day(2026, 12, 7));
        assert_eq!(parse_due("1 de juny de 2017, 14:41"), local(2017, 6, 1, 14, 41));
        assert_eq!(parse_due("3 de setembre 2026"), day(2026, 9, 3));
        assert_eq!(parse_due("8 d’ag. 2026"), day(2026, 8, 8));
        assert_eq!(
            parse_due("1/6/17, 2:41 p. m."),
            local(2017, 1, 6, 14, 41),
            "with AM/PM: month first"
        );
        // ISO without a zone and with fractions; Unix seconds and ms.
        assert_eq!(parse_due("2026-12-07T09:30"), local(2026, 12, 7, 9, 30));
        assert!(matches!(parse_due("2026-12-07T09:30:00.123Z"), Some(Due::At(_))));
        assert!(matches!(parse_due("2026-12-07T09:30:00+0100"), Some(Due::At(_))));
        let Some(Due::At(d)) = parse_due("1765100000") else { panic!() };
        assert_eq!(d.timestamp(), 1_765_100_000);
        let Some(Due::At(d)) = parse_due("1765100000000") else {
            panic!()
        };
        assert_eq!(d.timestamp(), 1_765_100_000);
        for bad in [
            "",
            "   ",
            "mañana",
            "32/13/2026",
            "2026-02-30",
            "Jun 41, 2017",
            "1/6/17 25:00",
            "1/6/17 0:30 pm",
        ] {
            assert_eq!(parse_due(bad), None, "{bad}");
        }
    }

    #[test]
    fn due_dates_land_on_the_pcs_clock() {
        let tz = cet();
        let (ms, all) = parse_due("2026-12-07").unwrap().to_ms(&tz).unwrap();
        assert!(all);
        assert_eq!(ms, tz.with_ymd_and_hms(2026, 12, 7, 0, 0, 0).unwrap().timestamp_millis());
        let (ms, all) = parse_due("7/12/2026 9:30").unwrap().to_ms(&tz).unwrap();
        assert!(!all);
        assert_eq!(ms, tz.with_ymd_and_hms(2026, 12, 7, 9, 30, 0).unwrap().timestamp_millis());
        // With its own zone: that moment, whatever the PC's zone.
        let (ms, _) = parse_due("2026-12-07T09:30:00Z").unwrap().to_ms(&tz).unwrap();
        assert_eq!(
            ms,
            chrono::Utc
                .with_ymd_and_hms(2026, 12, 7, 9, 30, 0)
                .unwrap()
                .timestamp_millis()
        );
    }

    #[test]
    fn reminders_as_lines_in_a_text_field() {
        let tz = cet();
        let body = serde_json::json!({
            "items": "Comprar pan | 2026-12-07 | Casa | No\nLlamar a Ana | 2026-12-06T18:00:00+01:00 | Personal\nRegar plantas\n\n   | 2026-12-07\nPagar luz|7 dic 2026, 9:30|Casa|Sí"
        })
        .to_string();
        let list = parse_reminders(body.as_bytes(), &tz).unwrap();
        let titles: Vec<&str> = list.iter().map(|r| r.title.as_str()).collect();
        // Soonest first; without a date last; a line without a title left out.
        assert_eq!(titles, ["Llamar a Ana", "Comprar pan", "Pagar luz", "Regar plantas"]);
        assert_eq!(list[1].list.as_deref(), Some("Casa"));
        assert!(list[1].all_day && !list[1].done);
        assert!(list[2].done);
        assert_eq!(list[3].due, None);
    }

    #[test]
    fn reminders_as_json_lists() {
        let tz = cet();
        let dicts = br#"{"reminders":[{"title":"A","dueDate":"2026-12-08","list":"Trabajo","isCompleted":"0"},{"title":"B","done":true},{"name":7}]}"#;
        let list = parse_reminders(dicts, &tz).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].title, "A");
        assert!(!list[0].done && list[1].done);
        assert_eq!(list[2].title, "7");
        let bare = br#"[{"titulo":"Uno"},"Dos | 2026-12-09"]"#;
        assert_eq!(parse_reminders(bare, &tz).unwrap().len(), 2);
        // The list as JSON text inside a Text field.
        let text = serde_json::json!({ "items": r#"[{"title":"Tres"}]"# }).to_string();
        assert_eq!(parse_reminders(text.as_bytes(), &tz).unwrap()[0].title, "Tres");
        // Nothing to do today: an empty set is fine.
        assert_eq!(parse_reminders(br#"{"items":""}"#, &tz), Ok(vec![]));
        assert_eq!(parse_reminders(br#"{"items":[]}"#, &tz), Ok(vec![]));
        for bad in [&b"nope"[..], br#""text""#, br#"{"items":5}"#, br#"{"other":1}"#] {
            assert_eq!(
                parse_reminders(bad, &tz),
                Err(Reject::BadRequest),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn reminders_are_capped() {
        let tz = cet();
        let lines: Vec<String> = (0..500).map(|i| format!("R{i}")).collect();
        let body = serde_json::json!({ "items": lines.join("\n") }).to_string();
        assert_eq!(parse_reminders(body.as_bytes(), &tz).unwrap().len(), MAX_REMINDERS);
        let long = serde_json::json!({ "items": format!("{} | | {}", "t".repeat(900), "l".repeat(900)) }).to_string();
        let r = &parse_reminders(long.as_bytes(), &tz).unwrap()[0];
        assert_eq!(
            (r.title.chars().count(), r.list.as_ref().unwrap().chars().count()),
            (MAX_TITLE, MAX_LIST)
        );
        let huge = vec![b'['; MAX_REMINDERS_BODY + 1];
        assert_eq!(parse_reminders(&huge, &tz), Err(Reject::TooLarge));
    }

    #[test]
    fn notes_wait_and_go_once_made() {
        let mut q = NoteQueue::default();
        assert_eq!(q.push("Lista de la compra\nLeche", 10), Ok(1));
        assert_eq!(
            q.push("Lista de la compra\nLeche", 11),
            Ok(1),
            "the same note twice in a row waits once"
        );
        assert_eq!(q.push("Otra", 12), Ok(2));
        assert_eq!(q.push("  ", 13), Err(QueueError::Empty));
        assert_eq!(q.push(&"x".repeat(MAX_NOTE + 1), 13), Err(QueueError::TooLong));
        let p = q.pending();
        assert_eq!((p["count"].as_u64(), p["upTo"].as_u64()), (Some(2), Some(2)));
        assert_eq!(p["notes"][0]["text"], "Lista de la compra\nLeche");
        // One queued after the Shortcut fetched: it stays.
        assert_eq!(q.push("Tercera", 14), Ok(3));
        assert_eq!(q.done(2), 2);
        assert_eq!(q.items.len(), 1);
        assert_eq!(q.done(2), 0, "twice: nothing more");
        // Ids keep growing once emptied.
        q.done(3);
        assert_eq!(q.push("Cuarta", 15), Ok(4));
        for i in 0..MAX_QUEUE {
            let _ = q.push(&format!("n{i}"), 20);
        }
        assert_eq!(q.push("una más", 30), Err(QueueError::Full));
        let back: NoteQueue = serde_json::from_str(&serde_json::to_string(&q).unwrap()).unwrap();
        assert_eq!(back.sanitized(), q);
        let odd: NoteQueue =
            serde_json::from_str(r#"{"next":1,"items":[{"id":9,"text":"","at":0},{"id":5,"text":"a","at":0}]}"#).unwrap();
        let odd = odd.sanitized();
        assert_eq!((odd.items.len(), odd.next), (1, 5));
    }

    #[test]
    fn done_bodies() {
        assert_eq!(parse_done(br#"{"upTo":7}"#), Ok(7));
        assert_eq!(parse_done(br#"{"upTo":"7"}"#), Ok(7));
        assert_eq!(parse_done(br#"{"ids":[5,6,7]}"#), Ok(7));
        assert_eq!(parse_done(br#"{"ids":"5\n6\n7"}"#), Ok(7));
        assert_eq!(parse_done(br#"{"id":3}"#), Ok(3));
        for bad in [
            &b""[..],
            b"{}",
            br#"{"upTo":"all"}"#,
            br#"{"ids":[]}"#,
            br#"{"upTo":-1}"#,
            b"7",
        ] {
            assert_eq!(parse_done(bad), Err(Reject::BadRequest), "{}", String::from_utf8_lossy(bad));
        }
    }
}
