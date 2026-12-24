//! «Fotos de los contactos» (Settings › iPhone › iCloud, off unless switched
//! on): the user's iCloud contacts, read over CardDAV with the same Apple ID
//! and app-specific password as the iCloud calendar (`crate::icloud`), kept
//! on the PC as a small directory — names, phone numbers and a 96 px photo —
//! so a call or an iPhone message shows the person's photo and the name the
//! iPhone gives them. Nothing is ever written to iCloud.
//!
//! **Reading them** (RFC 6352, CardDAV; RFC 6578, collection sync), over
//! HTTPS with Basic authentication, from `https://contacts.icloud.com/` (the
//! CardDAV root clients are given for iCloud, e.g. vdirsyncer's iCloud
//! tutorial, <https://vdirsyncer.readthedocs.io/en/stable/tutorials/icloud.html>):
//!
//! 1. `PROPFIND /` (Depth 0) for `DAV:current-user-principal` (RFC 5397),
//!    as for the calendar.
//! 2. `PROPFIND` the principal (Depth 0) for `CARDDAV:addressbook-home-set`
//!    (RFC 6352 §7.1.1): on iCloud an absolute URL on the user's shard,
//!    `https://pNN-contacts.icloud.com:443/<id>/carddavhome/`.
//! 3. `PROPFIND` the home (Depth 1): the collections whose `DAV:resourcetype`
//!    has `CARDDAV:addressbook` (RFC 6352 §5.2). iCloud has one, `card/`.
//! 4. `REPORT DAV:sync-collection` on each address book with an empty
//!    `sync-token` and `sync-level` 1 (RFC 6578 §3.2, §3.8): every card's
//!    href and `getetag`, a few hundred bytes each. "This report is only
//!    defined when the Depth header has value 0"; a member gone is a lone
//!    `404` status. A server without it gets `PROPFIND` (Depth 1) for
//!    `getetag` instead.
//! 5. `REPORT CARDDAV:addressbook-multiget` (RFC 6352 §8.7) for the cards
//!    that are new or whose ETag changed, [`MULTIGET_BATCH`] at a time, with
//!    `getetag` and `CARDDAV:address-data`. Unchanged cards are not asked
//!    again: a daily refresh costs one listing.
//!
//! **The cards** are vCard 3.0 (RFC 2426) on iCloud, 4.0 (RFC 6350)
//! elsewhere: lines folded with a leading space (RFC 2426 §2.6; RFC 6350
//! §3.2), Apple's `itemN.` groups before `TEL`, escaped `\,` `\;` `\n`. The
//! photo is `PHOTO;ENCODING=b;TYPE=JPEG:<base64>` (RFC 2426 §3.1.4), a
//! `data:` URI (RFC 6350 §6.2.4; some servers write `VALUE=URI:DATA:…\,`),
//! or a URI to fetch. A URI is fetched only when it is `https` under
//! `icloud.com` (`icloud::allowed`, the same credentials); any other host is
//! never asked (it would learn the user's contacts).
//!
//! **Kept**: [`Cache`], in ASTRA's data folder (never in a backup): per
//! card its href, ETag, the name, the other names it goes by, the numbers in
//! E.164 and the photo shrunk to a square [`THUMB`] px picture (shrunk by the
//! platform; [`cover`] says how).
//!
//! **Matching** ([`Directory::find`]): a call or a message names its sender
//! as the phone shows it — the contact's name, its short name, or the
//! number. A number is read in E.164 ([`e164`], with the user's region for
//! national numbers: `600 11 22 33` in Spain is `+34600112233`) and also
//! matched on its last nine digits; a name by the full name, the nickname,
//! the company, then the first name alone when only one contact has it.
//! Two contacts answering to the same name: neither (better the initial
//! than someone else's face).
//!
//! Pure: no network, no clock; tested here with replies shaped as iCloud's
//! (`fixtures/icloud/contacts_*.xml`).

use std::collections::HashMap;

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::actions::normalize;
use crate::dav_xml::{Element, CARDDAV, DAV};
use crate::icloud::{self, Failure, Reply, Request};

/// Where discovery starts.
pub const ROOT: &str = "https://contacts.icloud.com/";
/// Cards asked for in one `addressbook-multiget`.
pub const MULTIGET_BATCH: usize = 25;
/// Address books read (iCloud has one).
pub const MAX_BOOKS: usize = 8;
/// Cards kept (a big address book has a few thousand).
pub const MAX_CARDS: usize = 5000;
/// The photo's side, in px.
pub const THUMB: u32 = 96;
/// A photo bigger than this (decoded) is not read.
pub const MAX_PHOTO_BYTES: usize = 4 * 1024 * 1024;
/// Numbers kept per card.
const MAX_NUMBERS: usize = 12;
/// Names kept per card.
const MAX_NAMES: usize = 8;
/// The cache's shape.
pub const CACHE_VERSION: u32 = 1;

// ---------------------------------------------------------------------------
// Requests
// ---------------------------------------------------------------------------

const CARD_NS: &str = " xmlns:card=\"urn:ietf:params:xml:ns:carddav\"";

/// Step 2 (RFC 6352 §7.1.1): where the address books are.
pub fn home_request(url: &str) -> Request {
    icloud::propfind(url, "0", "<card:addressbook-home-set/>", CARD_NS)
}

/// Step 3: the collections in the home.
pub fn books_request(home: &str) -> Request {
    icloud::propfind(home, "1", "<d:resourcetype/><d:displayname/>", "")
}

/// Step 4 (RFC 6578 §3.2): every card's href and ETag, from scratch.
pub fn sync_request(book: &str) -> Request {
    Request {
        method: "REPORT",
        url: book.to_string(),
        depth: "0",
        body: format!(
            "{}<d:sync-collection xmlns:d=\"DAV:\"><d:sync-token/><d:sync-level>1</d:sync-level>\
             <d:prop><d:getetag/></d:prop></d:sync-collection>",
            icloud::XML_HEAD
        ),
    }
}

/// Step 4 without RFC 6578: the same listing by PROPFIND.
pub fn listing_request(book: &str) -> Request {
    icloud::propfind(book, "1", "<d:getetag/>", "")
}

/// `&`, `<`, `>` and quotes, for an href in a request body.
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// A URL's path (`https://host/a/b` → `/a/b`).
fn path_of(url: &str) -> &str {
    url.strip_prefix("https://")
        .and_then(|r| r.find('/').map(|n| &r[n..]))
        .unwrap_or("/")
}

/// Step 5 (RFC 6352 §8.7): these cards whole (`urls` on the book's host).
pub fn multiget_request(book: &str, urls: &[String]) -> Request {
    let hrefs: String = urls
        .iter()
        .map(|u| format!("<d:href>{}</d:href>", xml_escape(path_of(u))))
        .collect();
    Request {
        method: "REPORT",
        url: book.to_string(),
        depth: "1",
        body: format!(
            "{}<card:addressbook-multiget xmlns:d=\"DAV:\"{CARD_NS}>\
             <d:prop><d:getetag/><card:address-data/></d:prop>{hrefs}</card:addressbook-multiget>",
            icloud::XML_HEAD
        ),
    }
}

// ---------------------------------------------------------------------------
// Replies
// ---------------------------------------------------------------------------

/// Step 2's answer: the address book home.
pub fn parse_home(body: &str, asked: &str) -> Result<String, Failure> {
    icloud::href_prop(body, asked, CARDDAV, "addressbook-home-set")
}

/// Step 3's answer: the address books, in the order given.
pub fn parse_books(body: &str, home: &str) -> Result<Vec<String>, Failure> {
    let root = icloud::parsed(body)?;
    let mut out: Vec<String> = Vec::new();
    for f in icloud::multistatus(&root)? {
        let is_book = icloud::prop(&f, DAV, "resourcetype").is_some_and(|t| t.child(CARDDAV, "addressbook").is_some());
        let Some(url) = icloud::resolve(home, f.href) else { continue };
        if is_book && !out.contains(&url) {
            out.push(url);
        }
        if out.len() >= MAX_BOOKS {
            break;
        }
    }
    Ok(out)
}

/// A card as listed: where it is and its ETag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub url: String,
    pub etag: String,
}

/// Step 4's answer (either request): the cards there now. The book itself,
/// members gone (a lone 404) and anything without an ETag are left out.
pub fn parse_listing(body: &str, book: &str) -> Result<Vec<Listed>, Failure> {
    let root = icloud::parsed(body)?;
    let mut out: Vec<Listed> = Vec::new();
    for f in icloud::multistatus(&root)? {
        if f.status.is_some_and(|s| !(200..300).contains(&s)) {
            continue;
        }
        let Some(url) = icloud::resolve(book, f.href) else { continue };
        let Some(etag) = icloud::prop(&f, DAV, "getetag").map(Element::trimmed) else {
            continue;
        };
        if url == book || url.ends_with('/') || etag.is_empty() || out.iter().any(|l| l.url == url) {
            continue;
        }
        out.push(Listed {
            url,
            etag: etag.to_string(),
        });
        if out.len() >= MAX_CARDS {
            break;
        }
    }
    Ok(out)
}

/// One card from step 5: where, its ETag and its vCard text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub url: String,
    pub etag: String,
    pub vcard: String,
}

/// Step 5's answer: the cards that came (a 404 one is skipped).
pub fn parse_cards(body: &str, book: &str) -> Result<Vec<Fetched>, Failure> {
    let root = icloud::parsed(body)?;
    Ok(icloud::multistatus(&root)?
        .iter()
        .filter_map(|f| {
            let data = icloud::prop(f, CARDDAV, "address-data")?;
            if !data.text.contains("BEGIN:VCARD") {
                return None;
            }
            Some(Fetched {
                url: icloud::resolve(book, f.href)?,
                etag: icloud::prop(f, DAV, "getetag")
                    .map(Element::trimmed)
                    .unwrap_or_default()
                    .to_string(),
                vcard: data.text.clone(),
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Principal,
    Home,
    Books,
}

/// Steps 1–3, one request at a time, as `icloud::Discovery` for calendars.
#[derive(Debug, Clone)]
pub struct Discovery {
    step: Step,
    url: String,
    redirects: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Next(Request),
    /// The address books found.
    Done(Vec<String>),
}

impl Default for Discovery {
    fn default() -> Self {
        Self::new()
    }
}

impl Discovery {
    pub fn new() -> Self {
        Self {
            step: Step::Principal,
            url: ROOT.to_string(),
            redirects: 0,
        }
    }

    pub fn request(&self) -> Request {
        match self.step {
            Step::Principal => icloud::principal_request(&self.url),
            Step::Home => home_request(&self.url),
            Step::Books => books_request(&self.url),
        }
    }

    /// The reply to [`Self::request`]: the next request, or the books.
    pub fn feed(&mut self, status: u16, location: Option<&str>, body: &str) -> Result<Progress, Failure> {
        if let Reply::Redirect(to) = icloud::classify(status, location, &self.url)? {
            self.redirects += 1;
            if self.redirects > icloud::MAX_REDIRECTS {
                return Err(Failure::BadRedirect);
            }
            self.url = to;
            return Ok(Progress::Next(self.request()));
        }
        self.redirects = 0;
        match self.step {
            Step::Principal => {
                self.url = icloud::parse_principal(body, &self.url)?;
                self.step = Step::Home;
            }
            Step::Home => {
                self.url = parse_home(body, &self.url)?;
                self.step = Step::Books;
            }
            Step::Books => return parse_books(body, &self.url).map(Progress::Done),
        }
        Ok(Progress::Next(self.request()))
    }
}

// ---------------------------------------------------------------------------
// vCard
// ---------------------------------------------------------------------------

/// A card's photo, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Photo {
    /// The picture's bytes (JPEG, PNG…), decoded.
    Data(Vec<u8>),
    /// To fetch: an `https` URL under `icloud.com` (others are dropped).
    Url(String),
}

/// What ASTRA takes from a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// The name shown: FN, else the name's parts, else the company.
    pub name: String,
    /// Every name it may be called by (the shown one first), as written.
    pub names: Vec<String>,
    /// The phone numbers, as written.
    pub numbers: Vec<String>,
    pub photo: Option<Photo>,
}

/// Content lines: unfolded (CRLF or LF followed by a space or a tab goes).
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        match line.chars().next() {
            Some(' ' | '\t') if !out.is_empty() => out.last_mut().unwrap().push_str(&line[1..]),
            _ => out.push(line.to_string()),
        }
    }
    out
}

/// A content line's parameters (upper-case name, value).
type Params = Vec<(String, String)>;

/// A content line's name (upper case, group dropped), its parameters and
/// its value: `item1.TEL;type=CELL:+34…` → ("TEL", [("TYPE","CELL")], "+34…").
fn split_line(line: &str) -> Option<(String, Params, &str)> {
    // The value starts at the first ':' outside a quoted parameter value.
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(i, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        (c == ':' && !quoted).then_some(i)
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?;
    let name = name.rsplit('.').next().unwrap_or(name).trim().to_ascii_uppercase();
    let params = parts
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (k.trim().to_ascii_uppercase(), v.trim().trim_matches('"').to_string()),
            // vCard 2.1's bare parameters (`;BASE64`).
            None => ("TYPE".to_string(), p.trim().to_string()),
        })
        .collect();
    Some((name, params, value))
}

/// A text value unescaped (`\,` `\;` `\n` `\\`).
fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push(' '),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

/// A structured value's components (split at `;` not escaped), unescaped.
fn components(v: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut escaped = false;
    for c in v.chars() {
        if escaped {
            out.last_mut().unwrap().push('\\');
            out.last_mut().unwrap().push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == ';' {
            out.push(String::new());
        } else {
            out.last_mut().unwrap().push(c);
        }
    }
    out.iter().map(|s| clean(&unescape(s))).collect()
}

/// White space folded, control characters out, trimmed.
fn clean(s: &str) -> String {
    s.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn b64(data: &str) -> Option<Vec<u8>> {
    let compact: String = data.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() > MAX_PHOTO_BYTES / 3 * 4 + 4 {
        return None;
    }
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(compact.trim_end_matches('='))
        .ok()
        .filter(|b| !b.is_empty())
}

/// A `PHOTO` line's picture: inline base64, a `data:` URI, or an iCloud URL.
fn photo(params: &[(String, String)], value: &str) -> Option<Photo> {
    let param = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.to_ascii_lowercase());
    let inline = param("ENCODING").is_some_and(|e| e == "b" || e == "base64")
        || params.iter().any(|(k, v)| k == "TYPE" && v.eq_ignore_ascii_case("base64"));
    if inline {
        return b64(value).map(Photo::Data);
    }
    let v = value.trim().replace("\\,", ",");
    if v.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:")) {
        let comma = v.find(',')?;
        let meta = v[5..comma].to_ascii_lowercase();
        return meta
            .ends_with(";base64")
            .then(|| b64(&v[comma + 1..]))
            .flatten()
            .map(Photo::Data);
    }
    icloud::normalize(&v).filter(|n| icloud::allowed(n)).map(Photo::Url)
}

/// The part of a card ASTRA keeps, or `None` when it names no one.
pub fn parse_vcard(text: &str) -> Option<Card> {
    let lines = unfold(text);
    if !lines.iter().any(|l| l.trim().eq_ignore_ascii_case("BEGIN:VCARD")) {
        return None;
    }
    let (mut fn_name, mut given_family, mut family_given) = (String::new(), String::new(), String::new());
    let (mut org, mut company) = (String::new(), false);
    let mut nicknames: Vec<String> = Vec::new();
    let mut numbers: Vec<String> = Vec::new();
    let mut pic: Option<Photo> = None;
    for line in &lines {
        let Some((name, params, value)) = split_line(line) else {
            continue;
        };
        match name.as_str() {
            "FN" => fn_name = clean(&unescape(value)),
            "N" => {
                let c = components(value);
                let family = c.first().cloned().unwrap_or_default();
                let given = c.get(1).cloned().unwrap_or_default();
                given_family = clean(&format!("{given} {family}"));
                family_given = clean(&format!("{family} {given}"));
            }
            "NICKNAME" => nicknames.extend(value.split(',').map(|n| clean(&unescape(n))).filter(|n| !n.is_empty())),
            "ORG" => org = components(value).into_iter().next().unwrap_or_default(),
            "X-ABSHOWAS" => company = value.trim().eq_ignore_ascii_case("COMPANY"),
            "TEL" => {
                let v = value.trim();
                let v = v.get(..4).filter(|p| p.eq_ignore_ascii_case("tel:")).map_or(v, |_| &v[4..]);
                let v = clean(&unescape(v));
                if !v.is_empty() && numbers.len() < MAX_NUMBERS && !numbers.contains(&v) {
                    numbers.push(v);
                }
            }
            "PHOTO" if pic.is_none() => pic = photo(&params, value),
            _ => {}
        }
    }
    let shown = [
        if company { org.clone() } else { String::new() },
        fn_name.clone(),
        given_family.clone(),
        org.clone(),
    ]
    .into_iter()
    .find(|n| !n.is_empty())?;
    let mut names: Vec<String> = Vec::new();
    for n in [shown.clone(), fn_name, given_family, family_given, org]
        .into_iter()
        .chain(nicknames)
    {
        let n: String = n.chars().take(80).collect();
        if !n.is_empty() && !names.iter().any(|m| normalize(m) == normalize(&n)) && names.len() < MAX_NAMES {
            names.push(n);
        }
    }
    Some(Card {
        name: shown.chars().take(80).collect(),
        names,
        numbers,
        photo: pic,
    })
}

/// The short names iOS may show for a contact (Settings › Contacts › Short
/// Name: "first name only" or "first name and last initial"): "marta" and
/// "marta g" for Marta García López, from the name shown.
fn short_names(card_names: &[String]) -> Vec<String> {
    let Some(shown) = card_names.first().map(|n| normalize(n)) else {
        return Vec::new();
    };
    let words: Vec<&str> = shown.split(' ').filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [first, second, ..] => vec![
            (*first).to_string(),
            format!("{first} {}", second.chars().next().unwrap_or_default()),
        ],
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Phone numbers
// ---------------------------------------------------------------------------

/// A region's country calling code and whether national numbers start with
/// a trunk `0` that the international form drops (ITU-T E.164; Italy keeps
/// its 0, NANP's trunk is 1). The regions ASTRA's users are likely in.
fn region_code(region: &str) -> Option<(&'static str, Option<char>)> {
    let table: &[(&str, &str, Option<char>)] = &[
        ("ES", "34", None),
        ("AD", "376", None),
        ("PT", "351", None),
        ("FR", "33", Some('0')),
        ("IT", "39", None),
        ("DE", "49", Some('0')),
        ("AT", "43", Some('0')),
        ("CH", "41", Some('0')),
        ("BE", "32", Some('0')),
        ("NL", "31", Some('0')),
        ("GB", "44", Some('0')),
        ("IE", "353", Some('0')),
        ("US", "1", Some('1')),
        ("CA", "1", Some('1')),
        ("MX", "52", None),
        ("AR", "54", Some('0')),
        ("CO", "57", None),
        ("CL", "56", None),
        ("PE", "51", Some('0')),
        ("BR", "55", Some('0')),
        ("MA", "212", Some('0')),
        ("RO", "40", Some('0')),
    ];
    table
        .iter()
        .find(|(r, _, _)| r.eq_ignore_ascii_case(region))
        .map(|(_, cc, trunk)| (*cc, *trunk))
}

/// The region of a language tag (`es-ES` → `ES`, `ca-ES` → `ES`, `en-US`
/// → `US`); a bare language gets its most likely one (`es` → `ES`, `ca` →
/// `ES`); else empty.
pub fn region_of(tag: &str) -> String {
    let mut parts = tag.split(['-', '_']);
    let lang = parts.next().unwrap_or_default().to_ascii_lowercase();
    if let Some(r) = parts.find(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic())) {
        return r.to_ascii_uppercase();
    }
    match lang.as_str() {
        "es" | "ca" | "eu" | "gl" => "ES",
        "pt" => "PT",
        "fr" => "FR",
        "it" => "IT",
        "de" => "DE",
        "nl" => "NL",
        "en" => "US",
        _ => "",
    }
    .to_string()
}

/// A phone number in E.164 (`+34600112233`), reading a national one by the
/// user's `region` (ISO 3166 alpha-2). `None` for what is not a number a
/// person calls from: too short (an SMS short code like `22000`), letters.
pub fn e164(raw: &str, region: &str) -> Option<String> {
    let s = raw.trim();
    let s = s.get(..4).filter(|p| p.eq_ignore_ascii_case("tel:")).map_or(s, |_| &s[4..]);
    // An extension or a URI parameter is not the number.
    let s = s.split([';', ',']).next().unwrap_or_default();
    let s = s.split(" ext").next().unwrap_or(s);
    let plus = s.trim_start().starts_with('+');
    let mut digits = String::new();
    for c in s.chars() {
        match c {
            '0'..='9' => digits.push(c),
            // Fullwidth and Arabic-Indic digits are rare in a card; spaces,
            // dots, dashes, slashes, parentheses are layout.
            ' ' | '\u{a0}' | '.' | '-' | '/' | '(' | ')' | '+' | '\u{2011}' | '\u{2012}' | '\u{2013}' => {}
            _ => return None,
        }
    }
    if plus {
        return (8..=15).contains(&digits.len()).then(|| format!("+{digits}"));
    }
    let (cc, trunk) = region_code(region).unwrap_or(("", None));
    let international = if cc == "1" { "011" } else { "00" };
    if let Some(rest) = digits.strip_prefix(international) {
        return (8..=15).contains(&rest.len()).then(|| format!("+{rest}"));
    }
    if cc.is_empty() || digits.len() < 6 {
        return None;
    }
    let mut national = digits.as_str();
    if let Some(t) = trunk {
        // NANP: `1 415 555 0100` (eleven digits) drops its 1; elsewhere the trunk 0.
        if cc != "1" || national.len() == 11 {
            national = national.strip_prefix(t).unwrap_or(national);
        }
    }
    // A Spanish number written with its country code and no `+` (`34 600…`).
    if cc == "34" && national.len() == 11 && national.starts_with("34") {
        national = &national[2..];
    }
    let full = format!("{cc}{national}");
    (8..=15).contains(&full.len()).then(|| format!("+{full}"))
}

/// The last nine digits, the national number in most of Europe: what two
/// ways of writing one number share when the region is not known.
fn tail(number: &str) -> Option<String> {
    let d: String = number.chars().filter(char::is_ascii_digit).collect();
    (d.len() >= 9).then(|| d[d.len() - 9..].to_string())
}

/// Whether a sender is a phone number rather than a name.
fn looks_like_number(who: &str) -> bool {
    let digits = who.chars().filter(char::is_ascii_digit).count();
    digits >= 6
        && who
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '\u{a0}' | '.' | '-' | '(' | ')' | '+' | '/'))
}

// ---------------------------------------------------------------------------
// The cache
// ---------------------------------------------------------------------------

/// One contact as kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    /// Where the card is on iCloud, and its ETag: a card read again only
    /// when its ETag changes.
    pub url: String,
    pub etag: String,
    pub name: String,
    pub names: Vec<String>,
    /// E.164.
    pub numbers: Vec<String>,
    /// The square picture as a `data:` URL, when the card has a photo.
    #[serde(default)]
    pub photo: Option<String>,
}

/// What is kept on the PC.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Cache {
    pub version: u32,
    /// The Apple ID it was read with (another account starts over).
    pub account: String,
    /// When it was last read whole (Unix ms).
    pub read_at: i64,
    pub contacts: Vec<Contact>,
}

impl Cache {
    /// A file of another version or account reads as empty.
    pub fn usable(self, account: &str) -> Self {
        if self.version == CACHE_VERSION && self.account.eq_ignore_ascii_case(account) {
            self
        } else {
            Self::default()
        }
    }
}

/// A card read into what is kept (its photo already shrunk, or none).
pub fn contact(url: &str, etag: &str, card: &Card, region: &str, photo: Option<String>) -> Contact {
    let mut numbers: Vec<String> = Vec::new();
    for n in &card.numbers {
        if let Some(e) = e164(n, region) {
            if !numbers.contains(&e) {
                numbers.push(e);
            }
        }
    }
    Contact {
        url: url.to_string(),
        etag: etag.to_string(),
        name: card.name.clone(),
        names: card.names.clone(),
        numbers,
        photo,
    }
}

/// What a refresh does with the listing: the cards kept as they are (same
/// ETag), and those to fetch (new, or changed). Cards no longer listed go.
pub fn plan(cached: &[Contact], listed: &[Listed]) -> (Vec<Contact>, Vec<String>) {
    let by_url: HashMap<&str, &Contact> = cached.iter().map(|c| (c.url.as_str(), c)).collect();
    let mut keep = Vec::new();
    let mut fetch = Vec::new();
    for l in listed {
        match by_url.get(l.url.as_str()) {
            Some(c) if c.etag == l.etag => keep.push((*c).clone()),
            _ => fetch.push(l.url.clone()),
        }
    }
    (keep, fetch)
}

/// The cards of `urls` as they were kept, for a batch that could not be read
/// now: with their old ETag, so the next refresh asks for them again.
pub fn kept_of(cached: &[Contact], urls: &[String]) -> Vec<Contact> {
    cached.iter().filter(|c| urls.contains(&c.url)).cloned().collect()
}

/// How a picture `w` × `h` becomes a `side` px square: scaled so its
/// shorter side is `side` (never grown past it), then the middle cut out.
/// (scaled width, scaled height, left, top, square side).
pub fn cover(w: u32, h: u32, side: u32) -> (u32, u32, u32, u32, u32) {
    let short = w.min(h).max(1);
    let target = side.min(short).max(1);
    let k = f64::from(target) / f64::from(short);
    let sw = ((f64::from(w) * k).round() as u32).max(target);
    let sh = ((f64::from(h) * k).round() as u32).max(target);
    (sw, sh, (sw - target) / 2, (sh - target) / 2, target)
}

// ---------------------------------------------------------------------------
// Matching
// ---------------------------------------------------------------------------

/// Who a call or a message is from, as the directory found them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Face {
    /// The contact's name.
    pub name: String,
    /// Its photo (`data:` URL), if it has one.
    pub photo: Option<String>,
}

/// The cache, indexed for finding a sender.
#[derive(Debug, Default)]
pub struct Directory {
    contacts: Vec<Contact>,
    names: HashMap<String, Vec<usize>>,
    first: HashMap<String, Vec<usize>>,
    numbers: HashMap<String, Vec<usize>>,
    tails: HashMap<String, Vec<usize>>,
}

fn add(map: &mut HashMap<String, Vec<usize>>, key: String, i: usize) {
    if key.is_empty() {
        return;
    }
    let v = map.entry(key).or_default();
    if !v.contains(&i) {
        v.push(i);
    }
}

/// The one contact a key names; none for none or several.
fn only(map: &HashMap<String, Vec<usize>>, key: &str) -> Option<usize> {
    match map.get(key).map(Vec::as_slice) {
        Some([i]) => Some(*i),
        _ => None,
    }
}

impl Directory {
    pub fn new(contacts: Vec<Contact>) -> Self {
        let mut d = Directory::default();
        for (i, c) in contacts.iter().enumerate() {
            for n in &c.names {
                add(&mut d.names, normalize(n), i);
            }
            for f in short_names(&c.names) {
                add(&mut d.first, f, i);
            }
            for n in &c.numbers {
                add(&mut d.numbers, n.clone(), i);
                if let Some(t) = tail(n) {
                    add(&mut d.tails, t, i);
                }
            }
        }
        d.contacts = contacts;
        d
    }

    pub fn len(&self) -> usize {
        self.contacts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.contacts.is_empty()
    }

    /// How many have a photo.
    pub fn with_photo(&self) -> usize {
        self.contacts.iter().filter(|c| c.photo.is_some()).count()
    }

    /// The contact a sender (`who`, as a notification gives it) is, if one
    /// clearly is. `region`: the user's, for a national number.
    pub fn find(&self, who: &str, region: &str) -> Option<&Contact> {
        let who = who.trim();
        if who.is_empty() || who.chars().count() > 120 {
            return None;
        }
        if looks_like_number(who) {
            let i = e164(who, region)
                .and_then(|n| only(&self.numbers, &n))
                .or_else(|| tail(who).and_then(|t| only(&self.tails, &t)))?;
            return self.contacts.get(i);
        }
        let key = normalize(who);
        if key.is_empty() {
            return None;
        }
        let i = match self.names.get(&key).map(Vec::as_slice) {
            Some([i]) => *i,
            // Two contacts with this very name: neither.
            Some(_) => return None,
            // iOS's short names ("Marta", "Marta G." for Marta García López).
            None => only(&self.first, &key)?,
        };
        self.contacts.get(i)
    }

    /// [`Self::find`] as a face for the UI.
    pub fn face(&self, who: &str, region: &str) -> Option<Face> {
        self.find(who, region).map(|c| Face {
            name: c.name.clone(),
            photo: c.photo.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dav_xml;

    const HOME: &str = include_str!("../fixtures/icloud/contacts_home.xml");
    const BOOKS: &str = include_str!("../fixtures/icloud/contacts_books.xml");
    const SYNC: &str = include_str!("../fixtures/icloud/contacts_sync.xml");
    const CARDS: &str = include_str!("../fixtures/icloud/contacts_cards.xml");
    const PRINCIPAL: &str = include_str!("../fixtures/icloud/principal.xml");
    const BOOK: &str = "https://p42-contacts.icloud.com/1234567890/carddavhome/card/";

    #[test]
    fn discovery_walks_principal_home_and_books() {
        let mut d = Discovery::new();
        let r = d.request();
        assert_eq!((r.method, r.url.as_str(), r.depth), ("PROPFIND", ROOT, "0"));
        let Progress::Next(r) = d.feed(207, None, PRINCIPAL).unwrap() else {
            panic!()
        };
        assert_eq!(r.url, "https://contacts.icloud.com/1234567890/principal/");
        assert!(r.body.contains("<card:addressbook-home-set/>"));
        let Progress::Next(r) = d.feed(207, None, HOME).unwrap() else {
            panic!()
        };
        assert_eq!(
            (r.url.as_str(), r.depth),
            ("https://p42-contacts.icloud.com/1234567890/carddavhome/", "1")
        );
        let Progress::Done(books) = d.feed(207, None, BOOKS).unwrap() else {
            panic!()
        };
        assert_eq!(books, vec![BOOK.to_string()], "the home itself is no address book");
        // Same failures and redirect rules as the calendar.
        let mut d = Discovery::new();
        assert_eq!(d.feed(401, None, ""), Err(Failure::Auth));
        assert_eq!(d.feed(302, Some("https://evil.example/"), ""), Err(Failure::BadRedirect));
        let evil = HOME.replace("https://p42-contacts.icloud.com:443", "https://attacker.example");
        assert_eq!(parse_home(&evil, ROOT), Err(Failure::BadReply));
    }

    #[test]
    fn requests_are_what_the_rfcs_ask_and_well_formed() {
        let r = sync_request(BOOK);
        assert_eq!((r.method, r.depth), ("REPORT", "0"), "RFC 6578 §3.2: Depth 0");
        assert!(r.body.contains("<d:sync-token/><d:sync-level>1</d:sync-level>"));
        let r2 = multiget_request(BOOK, &[format!("{BOOK}a&b.vcf"), format!("{BOOK}c.vcf")]);
        assert_eq!((r2.method, r2.depth), ("REPORT", "1"));
        assert!(r2.body.contains("<d:href>/1234567890/carddavhome/card/a&amp;b.vcf</d:href>"));
        assert!(r2.body.contains("<card:address-data/>"));
        for body in [
            r.body,
            r2.body,
            home_request(ROOT).body,
            books_request(BOOK).body,
            listing_request(BOOK).body,
        ] {
            assert!(dav_xml::parse(&body).is_some(), "{body}");
        }
    }

    #[test]
    fn the_listing_leaves_out_what_is_gone() {
        let l = parse_listing(SYNC, BOOK).unwrap();
        assert_eq!(l.len(), 3, "the 404 member is gone");
        assert_eq!(l[0].url, format!("{BOOK}9B2F0E1C-0001.vcf"));
        assert_eq!(l[0].etag, "\"C=101@U=a1\"");
        // The PROPFIND form lists the book itself too: left out.
        let propfind = SYNC.replace(
            "<response>",
            "<response><href>/1234567890/carddavhome/card/</href><propstat><prop><getetag>\"x\"</getetag></prop><status>HTTP/1.1 200 OK</status></propstat></response><response>",
        );
        assert_eq!(parse_listing(&propfind, BOOK).unwrap().len(), 3);
        assert_eq!(parse_listing("<html/>", BOOK), Err(Failure::BadReply));
    }

    #[test]
    fn only_new_or_changed_cards_are_fetched() {
        let listed = parse_listing(SYNC, BOOK).unwrap();
        let kept = |n: &str, etag: &str| Contact {
            url: format!("{BOOK}9B2F0E1C-000{n}.vcf"),
            etag: etag.into(),
            name: "x".into(),
            names: vec![],
            numbers: vec![],
            photo: None,
        };
        let cached = vec![
            kept("1", "\"C=101@U=a1\""),
            kept("2", "\"C=99@U=a1\""),
            kept("9", "\"C=1@U=a1\""),
        ];
        let (keep, fetch) = plan(&cached, &listed);
        // A batch that cannot be read leaves its cards as they were.
        let old = kept_of(&cached, &fetch);
        assert_eq!(old.iter().map(|c| c.etag.as_str()).collect::<Vec<_>>(), ["\"C=99@U=a1\""]);
        assert_eq!(keep.len(), 1, "the same ETag: kept; one gone from iCloud: dropped");
        assert_eq!(
            fetch,
            vec![format!("{BOOK}9B2F0E1C-0002.vcf"), format!("{BOOK}9B2F0E1C-0003.vcf")]
        );
    }

    fn cards() -> Vec<(Fetched, Card)> {
        parse_cards(CARDS, BOOK)
            .unwrap()
            .into_iter()
            .map(|f| {
                let c = parse_vcard(&f.vcard).unwrap();
                (f, c)
            })
            .collect()
    }

    #[test]
    fn icloud_vcards_read_with_groups_folding_and_photos() {
        let all = cards();
        assert_eq!(all.len(), 3, "the 404 one has no card");
        let (f, marta) = &all[0];
        assert_eq!(f.etag, "\"C=101@U=a1\"");
        assert_eq!(marta.name, "Marta García López");
        assert_eq!(marta.names, vec!["Marta García López", "García López Marta", "Martita"]);
        assert_eq!(marta.numbers, vec!["+34 600 11 22 33", "93 123 45 67"], "item1.TEL is a TEL");
        let Some(Photo::Data(bytes)) = &marta.photo else {
            panic!("{:?}", marta.photo)
        };
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF], "a JPEG, unfolded and decoded whole");
        assert_eq!(&bytes[bytes.len() - 2..], &[0xFF, 0xD9]);

        let (_, lucia) = &all[1];
        assert_eq!(lucia.name, "Lucía Martín");
        assert_eq!(
            lucia.photo,
            Some(Photo::Url("https://p42-contacts.icloud.com/1234567890/wcs/0b1c2d3e4f".into())),
            "an iCloud URL, its port dropped, fetched with the same credentials"
        );

        let (_, bar) = &all[2];
        assert_eq!(bar.name, "Cal Pep, Bar", "a company shows as its name");
        assert_eq!(bar.photo, None, "a URL elsewhere than iCloud is never fetched");
    }

    #[test]
    fn vcard_4_and_odd_writings() {
        let v4 = "BEGIN:VCARD\nVERSION:4.0\nFN:Jordi Puig\nN:Puig;Jordi;;;\nTEL;VALUE=uri;TYPE=cell:tel:+34-699-000-111\n\
                  PHOTO:data:image/png;base64,iVBORw0KGgo=\nEND:VCARD\n";
        let c = parse_vcard(v4).unwrap();
        assert_eq!(c.numbers, vec!["+34-699-000-111"]);
        assert_eq!(
            c.photo,
            Some(Photo::Data(vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]))
        );
        // Nextcloud's upper-case URI with an escaped comma.
        let nc = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ana\r\nPHOTO;VALUE=URI:DATA:IMAGE/JPEG;BASE64\\,/9j/4A==\r\nEND:VCARD\r\n";
        assert_eq!(
            parse_vcard(nc).unwrap().photo,
            Some(Photo::Data(vec![0xFF, 0xD8, 0xFF, 0xE0]))
        );
        // vCard 2.1's bare BASE64; a quoted parameter with a colon in it.
        let old = "BEGIN:VCARD\nVERSION:2.1\nN:;Pau\nPHOTO;JPEG;BASE64:/9j/4A==\nTEL;X-LABEL=\"a:b\":600 000 111\nEND:VCARD";
        let c = parse_vcard(old).unwrap();
        assert_eq!(c.name, "Pau");
        assert_eq!(c.numbers, vec!["600 000 111"]);
        assert!(matches!(c.photo, Some(Photo::Data(_))));
        // Nobody named: nothing kept. Not a card: none.
        assert_eq!(parse_vcard("BEGIN:VCARD\nTEL:600000111\nEND:VCARD"), None);
        assert_eq!(parse_vcard("hello"), None);
    }

    #[test]
    fn numbers_become_e164_with_the_users_region() {
        for (raw, region, want) in [
            ("+34 600 11 22 33", "ES", Some("+34600112233")),
            ("600 11 22 33", "ES", Some("+34600112233")),
            ("93 123 45 67", "ES", Some("+34931234567")),
            ("0034 938 765 432", "ES", Some("+34938765432")),
            ("34600112233", "ES", Some("+34600112233")),
            ("(415) 555-0100", "US", Some("+14155550100")),
            ("1 415 555 0100", "US", Some("+14155550100")),
            ("011 34 600 11 22 33", "US", Some("+34600112233")),
            ("07700 900123", "GB", Some("+447700900123")),
            ("06 12 34 56 78", "FR", Some("+33612345678")),
            ("06 1234 5678", "IT", Some("+390612345678")),
            ("tel:+34-699-000-111", "ES", Some("+34699000111")),
            ("+34 600 11 22 33 ext. 5", "ES", Some("+34600112233")),
            ("22000", "ES", None),
            ("600 11 22 33", "", None),
            ("Marta", "ES", None),
            ("+12", "ES", None),
        ] {
            assert_eq!(e164(raw, region).as_deref(), want, "{raw} in {region}");
        }
        assert_eq!(region_of("es-ES"), "ES");
        assert_eq!(region_of("ca-ES"), "ES");
        assert_eq!(region_of("en-US"), "US");
        assert_eq!(region_of("es-419"), "ES");
        assert_eq!(region_of("es_MX"), "MX");
        assert_eq!(region_of("ca"), "ES");
        assert_eq!(region_of("ja"), "");
    }

    fn directory() -> Directory {
        let contacts = cards()
            .iter()
            .map(|(f, c)| {
                contact(
                    &f.url,
                    &f.etag,
                    c,
                    "ES",
                    Some(format!("data:image/jpeg;base64,{}", c.name.len())),
                )
            })
            .chain([Contact {
                url: format!("{BOOK}x.vcf"),
                etag: "1".into(),
                name: "Marta Soler".into(),
                names: vec!["Marta Soler".into(), "Soler Marta".into()],
                numbers: vec!["+34611223344".into()],
                photo: None,
            }])
            .collect();
        Directory::new(contacts)
    }

    #[test]
    fn senders_are_found_by_number_and_by_name() {
        let d = directory();
        assert_eq!(d.len(), 4);
        assert_eq!(d.with_photo(), 3);
        let name = |who: &str| d.find(who, "ES").map(|c| c.name.clone());
        // Phone Link's call toast: the number, written any way.
        assert_eq!(name("+34 600 11 22 33").as_deref(), Some("Marta García López"));
        assert_eq!(name("600112233").as_deref(), Some("Marta García López"));
        assert_eq!(name("654 32 10 98").as_deref(), Some("Lucía Martín"));
        // With the region unknown, the last nine digits still find it.
        assert_eq!(
            d.find("600 11 22 33", "").map(|c| c.name.as_str()),
            Some("Marta García López")
        );
        // The name as the iPhone shows it, accents and case aside.
        assert_eq!(name("Lucía Martín").as_deref(), Some("Lucía Martín"));
        assert_eq!(name("lucia martin").as_deref(), Some("Lucía Martín"));
        assert_eq!(name("Martita").as_deref(), Some("Marta García López"), "the nickname");
        assert_eq!(name("Cal Pep, Bar").as_deref(), Some("Cal Pep, Bar"));
        assert_eq!(name("Lucía").as_deref(), Some("Lucía Martín"), "iOS's short name");
        assert_eq!(name("Lucía M.").as_deref(), Some("Lucía Martín"), "and with the initial");
        assert_eq!(name("Marta G.").as_deref(), Some("Marta García López"));
        // Two Martas: a short name is no one in particular.
        assert_eq!(name("Marta"), None);
        assert_eq!(name("Pedro"), None);
        assert_eq!(name("699 999 999"), None);
        assert_eq!(name(""), None);
        let face = d.face("Lucía Martín", "ES").unwrap();
        assert_eq!(face.name, "Lucía Martín");
        assert!(face.photo.is_some());
    }

    #[test]
    fn the_same_name_twice_is_neither() {
        let twin = |url: &str| Contact {
            url: url.into(),
            etag: "1".into(),
            name: "Joan Vila".into(),
            names: vec!["Joan Vila".into()],
            numbers: vec![],
            photo: None,
        };
        let d = Directory::new(vec![twin("a"), twin("b")]);
        assert!(d.find("Joan Vila", "ES").is_none());
    }

    #[test]
    fn a_photo_value_with_accents_is_no_photo() {
        assert_eq!(photo(&[], "fotoñ de Ana"), None);
        assert_eq!(photo(&[], "ñññ"), None);
    }

    #[test]
    fn photos_are_cut_square_from_the_middle() {
        assert_eq!(cover(640, 480, 96), (128, 96, 16, 0, 96));
        assert_eq!(cover(480, 640, 96), (96, 128, 0, 16, 96));
        assert_eq!(cover(96, 96, 96), (96, 96, 0, 0, 96));
        // Never grown: a small photo stays its size.
        assert_eq!(cover(60, 40, 96), (60, 40, 10, 0, 40));
    }

    #[test]
    fn a_cache_of_another_account_or_shape_starts_over() {
        let c = Cache {
            version: CACHE_VERSION,
            account: "jose@icloud.com".into(),
            read_at: 1,
            contacts: vec![],
        };
        assert_eq!(c.clone().usable("Jose@iCloud.com"), c);
        assert_eq!(c.clone().usable("otra@icloud.com"), Cache::default());
        let old = Cache { version: 0, ..c };
        assert_eq!(old.usable("jose@icloud.com"), Cache::default());
        let read: Cache = serde_json::from_str(r#"{"version":1,"account":"a@b.c"}"#).unwrap();
        assert!(read.contacts.is_empty());
    }
}
