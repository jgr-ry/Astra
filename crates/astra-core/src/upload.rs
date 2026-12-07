//! «Mandar al PC»: photos, videos and files from the iPhone's share sheet to
//! the PC (AirDrop the other way), through a Shortcut that posts them to
//! `POST /upload` on the Shortcuts listener — the same token, limits and
//! home-network rule as the rest (`crate::shortcuts`). Pure: how the body is
//! read and how a file is named; the app streams it to disk
//! (crates/astra-app/src/upload.rs). Off until switched on in Settings ›
//! iPhone (`config::IphoneSettings::send_to_pc`); off, the path answers 404.
//!
//! How iOS sends a file with «Obtener contenido de URL» (Get Contents of
//! URL), and so what is read here:
//!
//! - **Form** (recommended): `multipart/form-data`. The action's own notes:
//!   "To make a multipart HTTP request, choose "Form" as the request body
//!   type and add files as field values"
//!   (<https://matthewcassinelli.com/actions/get-contents-of-url/>);
//!   Shortcuts sets the `multipart/form-data` type and its boundary itself
//!   for a Form with a File field
//!   (<https://github.com/nadikaprabhath/file-upload-server-python>, «iOS
//!   Shortcuts»). Each file is a part with `Content-Disposition: form-data;
//!   name="<key>"; filename="<its name>"` and its `Content-Type` (RFC 7578
//!   §4.2, §4.4). Several files in one field arrive as several parts, so
//!   every file part is taken, whatever its key; text parts are skipped.
//! - **File**: the file alone as the body, its type as `Content-Type`, with
//!   no name (one may come in an `X-Filename` header). Reported as less
//!   reliable than Form (<https://www.bryanwhiting.com/ai/2026-01-11-can-ios-send-payloads/>),
//!   so it is the fallback.
//! - Many files at once: a «Repetir con cada» loop around the request sends
//!   them one by one — the way suggested to send a share's files separately
//!   (<https://community.zapier.com/featured-articles-65/how-to-send-photos-from-ios-to-zap-workflows-using-shortcuts-webhooks-by-zapier-12951>).
//!   Files that land close together are one card in the island
//!   (`joins_batch`).
//!
//! Names: only the last part of what was offered, nothing Windows refuses
//! or keeps for devices (`phone::safe_name`), an extension from the type
//! when it has none, never over another file ("foto (2).jpg", as Explorer
//! numbers a second one). HEIC stays HEIC: nothing is converted. Programs
//! and scripts are kept (you sent them) but flagged: never opened from
//! ASTRA, only shown in their folder.

use crate::phone;
use crate::shortcuts::Reject;

pub const PATH_UPLOAD: &str = "/upload";
/// The folder inside Downloads, when none was chosen.
pub const FOLDER: &str = "ASTRA del iPhone";
/// The size cap (MB) when none was chosen, its range and Settings' choices.
pub const MAX_MB_DEFAULT: u32 = 200;
pub const MAX_MB_RANGE: std::ops::RangeInclusive<u32> = 10..=2000;
pub const MAX_MB_CHOICES: [u32; 6] = [50, 100, 200, 500, 1000, 2000];
/// The most any request may announce, whatever the setting.
pub const MAX_BODY_HARD: usize = 2000 * 1024 * 1024;
/// Files in one request at most.
pub const MAX_FILES: usize = 50;
/// What is left free on the disk, at least, after a file lands.
pub const SPACE_MARGIN: u64 = 512 * 1024 * 1024;
/// Files that land within this long of the last one are one card.
pub const BATCH_MS: u64 = 20_000;
/// How many files one card keeps (each with its name and thumbnail).
pub const CARD_FILES: usize = 12;

/// The longest preamble before the first boundary, and part headers.
const MAX_PREAMBLE: usize = 4 * 1024;
const MAX_PART_HEAD: usize = 8 * 1024;

/// The size cap from Settings: within the range (0 or unreadable: the default).
pub fn sanitize_max_mb(mb: u32) -> u32 {
    if mb == 0 {
        MAX_MB_DEFAULT
    } else {
        mb.clamp(*MAX_MB_RANGE.start(), *MAX_MB_RANGE.end())
    }
}

pub fn cap_bytes(mb: u32) -> u64 {
    sanitize_max_mb(mb) as u64 * 1024 * 1024
}

/// Whether `need` more bytes fit and leave `SPACE_MARGIN` free. Unknown free
/// space (the system would not say) does not stop it: writing does, if full.
pub fn space_ok(free: Option<u64>, need: u64) -> bool {
    free.is_none_or(|f| f >= need.saturating_add(SPACE_MARGIN))
}

/// A file landing at `now_ms` belongs to the card of the last one (at
/// `last_ms`) when it came within `BATCH_MS`.
pub fn joins_batch(last_ms: Option<u64>, now_ms: u64) -> bool {
    last_ms.is_some_and(|l| now_ms >= l && now_ms - l <= BATCH_MS)
}

// ── Headers ───────────────────────────────────────────────────────────────────

/// The media type without its parameters, lower case ("image/heic").
pub fn essence(content_type: &str) -> String {
    content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase()
}

/// `key=value; key="quoted value"` parameters after the first `;`, keys in
/// lower case. In a quoted value only `\"` and `\\` are escapes: a bare
/// backslash stays (old browsers sent Windows paths, `C:\fotos\a.jpg`).
fn params(header: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = match header.split_once(';') {
        Some((_, r)) => r,
        None => return out,
    };
    loop {
        rest = rest.trim_start_matches([' ', '\t', ';']);
        if rest.is_empty() {
            break;
        }
        let Some(eq) = rest.find('=') else { break };
        let key = rest[..eq].trim().to_ascii_lowercase();
        let after = rest[eq + 1..].trim_start();
        let (value, next) = if let Some(q) = after.strip_prefix('"') {
            let mut v = String::new();
            let mut chars = q.char_indices().peekable();
            let mut end = q.len();
            while let Some((i, c)) = chars.next() {
                match c {
                    '\\' if matches!(chars.peek(), Some((_, '"' | '\\'))) => {
                        if let Some((_, n)) = chars.next() {
                            v.push(n);
                        }
                    }
                    '"' => {
                        end = i + 1;
                        break;
                    }
                    c => v.push(c),
                }
            }
            (v, &q[end..])
        } else {
            let end = after.find(';').unwrap_or(after.len());
            (after[..end].trim().to_string(), &after[end..])
        };
        if !key.is_empty() {
            out.push((key, value));
        }
        rest = next;
    }
    out
}

/// The boundary of a `multipart/*` type (RFC 2046 §5.1.1: 1 to 70
/// characters, maybe quoted).
pub fn boundary(content_type: &str) -> Option<String> {
    if !essence(content_type).starts_with("multipart/") {
        return None;
    }
    params(content_type)
        .into_iter()
        .find(|(k, _)| k == "boundary")
        .map(|(_, v)| v)
        .filter(|b| (1..=70).contains(&b.len()) && !b.contains(['\r', '\n']))
}

/// RFC 8187 `UTF-8''caf%C3%A9.jpg` (a `filename*`), decoded.
fn ext_value(v: &str) -> Option<String> {
    let mut it = v.splitn(3, '\'');
    let charset = it.next()?.to_ascii_lowercase();
    let _lang = it.next()?;
    let encoded = it.next()?;
    if charset != "utf-8" {
        return None;
    }
    percent_decode(encoded)
}

/// `%XX` decoded as UTF-8; None when it is not valid.
pub fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = b.get(i + 1..i + 3)?;
            if !hex.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            out.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// What a `Content-Disposition` names: the form field and the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Disposition {
    pub field: Option<String>,
    /// Present (maybe empty) when the part is a file.
    pub filename: Option<String>,
}

/// A `Content-Disposition` header (RFC 7578 §4.2, RFC 6266): `filename*`
/// before `filename`; the `%22`, `%0D` and `%0A` the HTML standard has
/// browsers write for `"`, CR and LF are read back.
pub fn disposition(header: &str) -> Disposition {
    let ps = params(header);
    let get = |k: &str| ps.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    let filename = get("filename*")
        .and_then(|v| ext_value(&v))
        .or_else(|| get("filename").map(|f| f.replace("%22", "\"").replace("%0D", "\r").replace("%0A", "\n")));
    Disposition {
        field: get("name"),
        filename,
    }
}

/// A part's headers: what it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartHead {
    pub field: Option<String>,
    pub filename: Option<String>,
    /// Its type's essence ("image/heic"), if it said one.
    pub mime: Option<String>,
}

impl PartHead {
    /// A file (it has a file name, or a type that is not plain text); a
    /// Form's text fields are not.
    pub fn is_file(&self) -> bool {
        self.filename.is_some() || self.mime.as_deref().is_some_and(|m| m != "text/plain")
    }
}

/// The header block of a part (CRLF lines, folded lines joined; the bytes
/// as UTF-8, RFC 7578 §5.1).
fn part_head(bytes: &[u8]) -> PartHead {
    let text = String::from_utf8_lossy(bytes);
    let mut lines: Vec<String> = Vec::new();
    for line in text.split("\r\n") {
        if line.starts_with([' ', '\t']) {
            if let Some(last) = lines.last_mut() {
                last.push(' ');
                last.push_str(line.trim());
                continue;
            }
        }
        lines.push(line.to_string());
    }
    let mut head = PartHead::default();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        match name.trim().to_ascii_lowercase().as_str() {
            "content-disposition" => {
                let d = disposition(value.trim());
                head.field = d.field;
                head.filename = d.filename;
            }
            "content-type" => {
                let m = essence(value);
                head.mime = (!m.is_empty()).then_some(m);
            }
            _ => {}
        }
    }
    head
}

/// What the request's body is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyKind {
    /// A Form: parts, between this boundary.
    Multipart(String),
    /// The file itself, maybe with a name and a type.
    Raw { name: Option<String>, mime: Option<String> },
}

/// How to read the body, from its headers: `Content-Type`, and for a body
/// that is the file itself `Content-Disposition` or `X-Filename` (as bytes:
/// a Shortcut may put UTF-8 there, or a name passed through «Codificar URL»).
/// A JSON body or a Form without a file is not a file.
pub fn body_kind(
    content_type: Option<&str>,
    content_disposition: Option<&str>,
    x_filename: Option<&[u8]>,
) -> Result<BodyKind, Reject> {
    let ct = content_type.unwrap_or("");
    let mime = essence(ct);
    if mime.starts_with("multipart/") {
        return boundary(ct).map(BodyKind::Multipart).ok_or(Reject::BadRequest);
    }
    if matches!(mime.as_str(), "application/json" | "application/x-www-form-urlencoded") {
        return Err(Reject::BadRequest);
    }
    let from_header = x_filename.map(|b| {
        let s = String::from_utf8_lossy(b).trim().to_string();
        if s.contains('%') {
            percent_decode(&s).unwrap_or(s)
        } else {
            s
        }
    });
    let name = content_disposition
        .and_then(|d| disposition(d).filename)
        .or(from_header)
        .filter(|n| !n.trim().is_empty());
    let mime = (!mime.is_empty() && mime != "application/octet-stream").then_some(mime);
    Ok(BodyKind::Raw { name, mime })
}

// ── Names ─────────────────────────────────────────────────────────────────────

/// The usual extension of a type an iPhone sends.
pub fn ext_for_mime(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "image/heic" | "image/heic-sequence" => "heic",
        "image/heif" | "image/heif-sequence" => "heif",
        "image/jpeg" | "image/jpg" | "image/pjpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/tiff" => "tiff",
        "image/x-adobe-dng" | "image/dng" => "dng",
        "video/quicktime" => "mov",
        "video/mp4" => "mp4",
        "video/x-m4v" => "m4v",
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" => "m4a",
        "audio/mpeg" => "mp3",
        "audio/wav" | "audio/x-wav" => "wav",
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.apple.pages" => "pages",
        "application/vnd.apple.numbers" => "numbers",
        "application/vnd.apple.keynote" => "key",
        _ => return None,
    })
}

fn ext_of(name: &str) -> Option<&str> {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => Some(&name[i + 1..]),
        _ => None,
    }
}

/// The name a file is saved as: the offered one made safe, with the
/// extension its type has when it came without one ("IMG_1234" sent as
/// image/heic: "IMG_1234.heic"); no name at all: "iPhone.<ext>".
pub fn file_name(offered: Option<&str>, mime: Option<&str>) -> String {
    let ext = mime.and_then(ext_for_mime);
    let offered = offered.map(str::trim).filter(|n| !n.is_empty());
    let raw = match (offered, ext) {
        (Some(n), Some(e)) if ext_of(&phone::safe_name(n)).is_none() => format!("{}.{e}", phone::safe_name(n)),
        (Some(n), _) => n.to_string(),
        (None, Some(e)) => format!("iPhone.{e}"),
        (None, None) => "iPhone".to_string(),
    };
    phone::safe_name(&raw)
}

/// `name`, or "name (2).ext", "name (3).ext"… whichever is free (as
/// Explorer numbers a second one).
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (2..10_000)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|c| !taken(c))
        .unwrap_or_else(|| format!("{stem} ({}){ext}", u32::MAX))
}

/// A program or a script: kept, never opened from ASTRA.
pub fn risky(name: &str) -> bool {
    ext_of(name).is_some_and(|e| crate::actions::runs_something(&e.to_ascii_lowercase()))
}

/// What a file is, for its icon on the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Image,
    Video,
    Pdf,
    Program,
    File,
}

pub fn kind_of(name: &str) -> Kind {
    if risky(name) {
        return Kind::Program;
    }
    match ext_of(name).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("heic" | "heif" | "jpg" | "jpeg" | "png" | "gif" | "webp" | "tiff" | "dng" | "bmp") => Kind::Image,
        Some("mov" | "mp4" | "m4v" | "avi" | "mkv") => Kind::Video,
        Some("pdf") => Kind::Pdf,
        _ => Kind::File,
    }
}

// ── The multipart body, as it streams ─────────────────────────────────────────

/// What the body holds, in order: a part starts (its headers), its bytes in
/// pieces, it ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Start(PartHead),
    Data(Vec<u8>),
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Preamble,
    AfterBoundary,
    Headers,
    Body,
    Done,
}

/// A `multipart/form-data` body (RFC 2046 §5.1.1, RFC 7578) read as it
/// arrives, in pieces of any size: only the tail that could still be the
/// start of a boundary is held back, so a 1 GB video never sits in memory.
#[derive(Debug)]
pub struct Multipart {
    /// `CRLF--boundary`: what ends a part (and starts the next).
    delimiter: Vec<u8>,
    buf: Vec<u8>,
    state: State,
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    let first = needle[0];
    let last_start = hay.len() - needle.len();
    let mut i = 0;
    while i <= last_start {
        let at = i + hay[i..=last_start].iter().position(|b| *b == first)?;
        if &hay[at..at + needle.len()] == needle {
            return Some(at);
        }
        i = at + 1;
    }
    None
}

impl Multipart {
    pub fn new(boundary: &str) -> Self {
        let mut delimiter = b"\r\n--".to_vec();
        delimiter.extend_from_slice(boundary.as_bytes());
        Multipart {
            delimiter,
            // The first boundary may start the body: as if after a line break.
            buf: b"\r\n".to_vec(),
            state: State::Preamble,
        }
    }

    /// The next piece of the body: what it completes goes to `out`.
    pub fn feed(&mut self, chunk: &[u8], out: &mut Vec<Event>) -> Result<(), Reject> {
        if self.state == State::Done {
            // The epilogue: ignored.
            return Ok(());
        }
        self.buf.extend_from_slice(chunk);
        let d = self.delimiter.len();
        loop {
            match self.state {
                State::Preamble => match find(&self.buf, &self.delimiter) {
                    Some(i) => {
                        self.buf.drain(..i + d);
                        self.state = State::AfterBoundary;
                    }
                    None => {
                        if self.buf.len() > MAX_PREAMBLE + d {
                            return Err(Reject::BadRequest);
                        }
                        return Ok(());
                    }
                },
                State::AfterBoundary => {
                    // Transport padding (spaces, tabs) may follow a boundary.
                    let pad = self.buf.iter().take_while(|b| matches!(b, b' ' | b'\t')).count();
                    if pad > 64 {
                        return Err(Reject::BadRequest);
                    }
                    if self.buf.len() < pad + 2 {
                        return Ok(());
                    }
                    match &self.buf[pad..pad + 2] {
                        b"--" => {
                            self.state = State::Done;
                            self.buf = Vec::new();
                            return Ok(());
                        }
                        b"\r\n" => {
                            self.buf.drain(..pad + 2);
                            self.state = State::Headers;
                        }
                        _ => return Err(Reject::BadRequest),
                    }
                }
                State::Headers => {
                    let end = if self.buf.starts_with(b"\r\n") {
                        Some((0, 2))
                    } else {
                        find(&self.buf, b"\r\n\r\n").map(|i| (i, i + 4))
                    };
                    match end {
                        Some((i, skip)) => {
                            if i > MAX_PART_HEAD {
                                return Err(Reject::BadRequest);
                            }
                            let head = part_head(&self.buf[..i]);
                            self.buf.drain(..skip);
                            out.push(Event::Start(head));
                            self.state = State::Body;
                        }
                        None => {
                            if self.buf.len() > MAX_PART_HEAD {
                                return Err(Reject::BadRequest);
                            }
                            return Ok(());
                        }
                    }
                }
                State::Body => match find(&self.buf, &self.delimiter) {
                    Some(i) => {
                        if i > 0 {
                            out.push(Event::Data(self.buf[..i].to_vec()));
                        }
                        out.push(Event::End);
                        self.buf.drain(..i + d);
                        self.state = State::AfterBoundary;
                    }
                    None => {
                        // All but what could be the start of the delimiter.
                        let keep = d - 1;
                        if self.buf.len() > keep {
                            let n = self.buf.len() - keep;
                            out.push(Event::Data(self.buf[..n].to_vec()));
                            self.buf.drain(..n);
                        }
                        return Ok(());
                    }
                },
                State::Done => return Ok(()),
            }
        }
    }

    /// The body ended: it must have reached its closing boundary.
    pub fn finish(&self) -> Result<(), Reject> {
        if self.state == State::Done {
            Ok(())
        } else {
            Err(Reject::BadRequest)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body as Shortcuts' Form sends it: a File field «file» with a photo
    /// and a Text field, CRLF throughout (the shape of RFC 7578 §4's
    /// examples; Apple's boundaries look like "Boundary-<UUID>").
    fn sample() -> (String, Vec<u8>) {
        let b = "Boundary-8C1F2E6A-0D7B-4E1A-9F51-3C3B1A9A7E21".to_string();
        let mut body = Vec::new();
        body.extend_from_slice(format!("--{b}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Disposition: form-data; name=\"file\"; filename=\"IMG_1234.HEIC\"\r\n");
        body.extend_from_slice(b"Content-Type: image/heic\r\n\r\n");
        // Bytes that look like a boundary's start but are not one.
        body.extend_from_slice(b"\x00\x01ftypheic\r\n--Bound\r\n--\r\n\xff\xfe");
        body.extend_from_slice(format!("\r\n--{b}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Disposition: form-data; name=\"note\"\r\n\r\nhola");
        body.extend_from_slice(format!("\r\n--{b}--\r\n").as_bytes());
        (b, body)
    }

    fn run(boundary: &str, body: &[u8], piece: usize) -> Result<Vec<Event>, Reject> {
        let mut m = Multipart::new(boundary);
        let mut out = Vec::new();
        for c in body.chunks(piece.max(1)) {
            m.feed(c, &mut out)?;
        }
        m.finish()?;
        Ok(out)
    }

    /// The events with each part's data joined.
    fn parts(events: &[Event]) -> Vec<(PartHead, Vec<u8>)> {
        let mut out: Vec<(PartHead, Vec<u8>)> = Vec::new();
        for e in events {
            match e {
                Event::Start(h) => out.push((h.clone(), Vec::new())),
                Event::Data(d) => out.last_mut().unwrap().1.extend_from_slice(d),
                Event::End => {}
            }
        }
        out
    }

    #[test]
    fn a_form_reads_the_same_in_pieces_of_any_size() {
        let (b, body) = sample();
        let whole = parts(&run(&b, &body, body.len()).unwrap());
        assert_eq!(whole.len(), 2);
        assert_eq!(whole[0].0.filename.as_deref(), Some("IMG_1234.HEIC"));
        assert_eq!(whole[0].0.field.as_deref(), Some("file"));
        assert_eq!(whole[0].0.mime.as_deref(), Some("image/heic"));
        assert!(whole[0].0.is_file());
        assert_eq!(whole[0].1, b"\x00\x01ftypheic\r\n--Bound\r\n--\r\n\xff\xfe");
        assert!(!whole[1].0.is_file());
        assert_eq!(whole[1].1, b"hola");
        // Split anywhere (a boundary across two reads): the same.
        for piece in [1, 2, 3, 5, 7, 13, 47, 48, 49, 64, 1000] {
            assert_eq!(parts(&run(&b, &body, piece).unwrap()), whole, "piece {piece}");
        }
    }

    #[test]
    fn only_the_tail_is_held_back() {
        let mut m = Multipart::new("xyz");
        let mut out = Vec::new();
        m.feed(
            b"--xyz\r\nContent-Disposition: form-data; name=\"f\"; filename=\"v.mov\"\r\n\r\n",
            &mut out,
        )
        .unwrap();
        for _ in 0..100 {
            m.feed(&[7u8; 10_000], &mut out).unwrap();
            assert!(m.buf.len() < 10, "held {}", m.buf.len());
        }
        m.feed(b"\r\n--xyz--", &mut out).unwrap();
        m.finish().unwrap();
        assert_eq!(parts(&out)[0].1.len(), 1_000_000);
    }

    #[test]
    fn several_files_preamble_padding_and_epilogue() {
        let body = b"ignored preamble\r\n--b1  \r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.jpg\"\r\nContent-Type: image/jpeg\r\n\r\nAAA\r\n--b1\r\nContent-Disposition: form-data; name=\"file\"; filename=\"b.mov\"\r\nContent-Type: video/quicktime\r\n\r\nBB\r\n--b1--\r\nepilogue --b1 junk";
        let p = parts(&run("b1", body, 4).unwrap());
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].0.filename.as_deref(), &p[0].1[..]), (Some("a.jpg"), &b"AAA"[..]));
        assert_eq!((p[1].0.filename.as_deref(), &p[1].1[..]), (Some("b.mov"), &b"BB"[..]));
        // An empty file is a file.
        let p = parts(
            &run(
                "q",
                b"--q\r\nContent-Disposition: form-data; name=\"file\"; filename=\"vacio.txt\"\r\n\r\n\r\n--q--",
                3,
            )
            .unwrap(),
        );
        assert_eq!(p[0].1, b"");
        assert!(p[0].0.is_file());
        // A part with no headers at all.
        let p = parts(&run("q", b"--q\r\n\r\nxx\r\n--q--", 2).unwrap());
        assert_eq!(p[0], (PartHead::default(), b"xx".to_vec()));
    }

    #[test]
    fn broken_bodies_are_refused() {
        // Cut before its closing boundary (the connection dropped).
        assert!(run(
            "b",
            b"--b\r\nContent-Disposition: form-data; name=\"f\"; filename=\"a\"\r\n\r\nabc",
            5
        )
        .is_err());
        // No boundary at all.
        assert!(run("b", &[b'x'; 10_000], 100).is_err());
        // Headers that never end.
        let mut long = b"--b\r\nX: ".to_vec();
        long.extend(std::iter::repeat_n(b'a', 20_000));
        assert!(run("b", &long, 512).is_err());
        // Something else right after a boundary.
        assert!(run("b", b"--bX\r\n\r\n", 2).is_err());
    }

    #[test]
    fn dispositions_and_their_names() {
        let d = disposition("form-data; name=\"file\"; filename=\"Foto de \\\"Sylvia\\\".jpg\"");
        assert_eq!(d.filename.as_deref(), Some("Foto de \"Sylvia\".jpg"));
        assert_eq!(d.field.as_deref(), Some("file"));
        // RFC 8187's filename* comes first.
        let d = disposition("attachment; filename=\"a.jpg\"; filename*=UTF-8''A%C3%B1o%20nuevo.jpg");
        assert_eq!(d.filename.as_deref(), Some("Año nuevo.jpg"));
        // UTF-8 straight in the header (RFC 7578 §5.1) and a Windows path.
        let d = disposition("form-data; name=file; filename=\"C:\\fotos\\Ñu.heic\"");
        assert_eq!(d.filename.as_deref(), Some("C:\\fotos\\Ñu.heic"));
        assert_eq!(file_name(d.filename.as_deref(), None), "Ñu.heic");
        // The HTML standard's escapes.
        let d = disposition("form-data; name=\"f\"; filename=\"a%22b.txt\"");
        assert_eq!(d.filename.as_deref(), Some("a\"b.txt"));
        // A text field has no filename.
        assert_eq!(disposition("form-data; name=\"count\"").filename, None);
    }

    #[test]
    fn what_the_body_is() {
        assert_eq!(
            body_kind(Some("multipart/form-data; boundary=\"Boundary-ABC\""), None, None),
            Ok(BodyKind::Multipart("Boundary-ABC".into()))
        );
        assert_eq!(body_kind(Some("multipart/form-data"), None, None), Err(Reject::BadRequest));
        assert_eq!(body_kind(Some("application/json"), None, None), Err(Reject::BadRequest));
        assert_eq!(
            body_kind(Some("application/x-www-form-urlencoded"), None, None),
            Err(Reject::BadRequest)
        );
        assert_eq!(
            body_kind(Some("image/heic"), None, Some("IMG_0007.HEIC".as_bytes())),
            Ok(BodyKind::Raw {
                name: Some("IMG_0007.HEIC".into()),
                mime: Some("image/heic".into())
            })
        );
        // A name through «Codificar URL», or UTF-8 bytes as they are.
        assert_eq!(
            body_kind(Some("application/pdf"), None, Some(b"Factura%20a%C3%B1o.pdf")),
            Ok(BodyKind::Raw {
                name: Some("Factura año.pdf".into()),
                mime: Some("application/pdf".into())
            })
        );
        assert_eq!(
            body_kind(None, Some("attachment; filename=\"v.mov\""), Some("Año.pdf".as_bytes())),
            Ok(BodyKind::Raw {
                name: Some("v.mov".into()),
                mime: None
            })
        );
        assert_eq!(
            body_kind(Some("application/octet-stream"), None, None),
            Ok(BodyKind::Raw { name: None, mime: None })
        );
        assert_eq!(boundary("multipart/form-data; boundary=").as_deref(), None);
        assert_eq!(boundary(&format!("multipart/form-data; boundary={}", "a".repeat(71))), None);
        assert_eq!(boundary("text/plain; boundary=x"), None);
    }

    #[test]
    fn names_are_safe_and_get_their_extension() {
        assert_eq!(file_name(Some("IMG_1234.HEIC"), Some("image/heic")), "IMG_1234.HEIC");
        assert_eq!(file_name(Some("IMG_1234"), Some("image/heic")), "IMG_1234.heic");
        assert_eq!(file_name(Some("IMG_1234"), None), "IMG_1234");
        assert_eq!(file_name(None, Some("video/quicktime")), "iPhone.mov");
        assert_eq!(file_name(None, None), "iPhone");
        assert_eq!(file_name(Some("   "), Some("application/pdf")), "iPhone.pdf");
        // Out of the folder, devices, invisible marks.
        assert_eq!(file_name(Some("../../AppData/Roaming/evil.lnk"), None), "evil.lnk");
        assert_eq!(file_name(Some("..\\..\\Windows\\System32\\x.dll"), None), "x.dll");
        assert_eq!(file_name(Some("CON.jpg"), None), "_CON.jpg");
        assert_eq!(file_name(Some("aux"), Some("text/plain")), "_aux.txt");
        assert_eq!(file_name(Some("foto\u{202E}gpj.exe"), None), "foto_gpj.exe");
        assert_eq!(file_name(Some(".."), Some("image/png")), "archivo.png");
        assert_eq!(file_name(Some("a:b*c?.pdf"), None), "a_b_c_.pdf");
    }

    #[test]
    fn a_name_in_use_is_numbered_as_explorer_does() {
        let taken = ["foto.jpg", "foto (2).jpg", "LEEME"];
        assert_eq!(free_name("nueva.jpg", |n| taken.contains(&n)), "nueva.jpg");
        assert_eq!(free_name("foto.jpg", |n| taken.contains(&n)), "foto (3).jpg");
        assert_eq!(free_name("LEEME", |n| taken.contains(&n)), "LEEME (2)");
        assert_eq!(
            free_name("informe.final.pdf", |n| n == "informe.final.pdf"),
            "informe.final (2).pdf"
        );
    }

    #[test]
    fn programs_are_flagged_and_kinds_known() {
        for p in ["setup.exe", "x.BAT", "a.ps1", "acceso.lnk", "s.msi", "w.js"] {
            assert!(risky(p), "{p}");
            assert_eq!(kind_of(p), Kind::Program);
        }
        for ok in ["IMG_1.HEIC", "v.MOV", "doc.pdf", "notas.txt", "exe"] {
            assert!(!risky(ok), "{ok}");
        }
        assert_eq!(kind_of("IMG_1.HEIC"), Kind::Image);
        assert_eq!(kind_of("IMG_1.MOV"), Kind::Video);
        assert_eq!(kind_of("Factura.PDF"), Kind::Pdf);
        assert_eq!(kind_of("datos.xlsx"), Kind::File);
    }

    #[test]
    fn sizes_space_and_batches() {
        assert_eq!(sanitize_max_mb(0), MAX_MB_DEFAULT);
        assert_eq!(sanitize_max_mb(1), 10);
        assert_eq!(sanitize_max_mb(99_999), 2000);
        assert_eq!(cap_bytes(200), 200 * 1024 * 1024);
        assert!(MAX_MB_CHOICES.iter().all(|m| MAX_MB_RANGE.contains(m)));
        assert!(cap_bytes(u32::MAX) as usize <= MAX_BODY_HARD);
        let gb = 1024 * 1024 * 1024;
        assert!(space_ok(Some(10 * gb), 200 * 1024 * 1024));
        assert!(!space_ok(Some(600 * 1024 * 1024), 200 * 1024 * 1024));
        assert!(space_ok(None, u64::MAX));
        assert!(!space_ok(Some(u64::MAX - 1), u64::MAX));
        assert!(!joins_batch(None, 5_000));
        assert!(joins_batch(Some(1_000), 1_000 + BATCH_MS));
        assert!(!joins_batch(Some(1_000), 1_001 + BATCH_MS));
        assert!(!joins_batch(Some(9_000), 1_000), "a clock that went back starts a new card");
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("a%20b").as_deref(), Some("a b"));
        assert_eq!(percent_decode("%C3%B1").as_deref(), Some("ñ"));
        assert_eq!(percent_decode("100%"), None);
        assert_eq!(percent_decode("%zz"), None);
        assert_eq!(percent_decode("%+1"), None);
        assert_eq!(percent_decode("%FF"), None);
    }
}
