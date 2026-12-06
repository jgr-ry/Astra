//! The words of the song that is playing (ADR 0021), from LRCLIB
//! (lrclib.net): a free, keyless catalogue of synced lyrics in LRC
//! (`[mm:ss.xx] a line`). Nothing here touches the network: the app layer
//! asks with the URLs built here and hands the replies back to be read.
//!
//! Players name tracks in their own ways, and the catalogue only answers to
//! the song's own name: Spotify adds " - Remastered 2011", YouTube in a
//! browser puts "Artist - Title (Official Video)" in the title and the
//! channel in the artist, songs carry "(feat. …)". So a track is asked for
//! as the player names it first, then cleaned ([`clean`]) by its exact
//! signature, then searched for, the results scored by title, artist and
//! length ([`pick`]): see [`lookups`]. What was found, or that nothing was,
//! is remembered ([`Cache`]); a failure (no network, the service busy) is
//! not "no lyrics": it is tried again a little later.
//!
//! What leaves the PC is only what names the track: title, artist, album and
//! length. Never where it plays, never the user.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One line of the song, and when it is sung (ms from the start of the track).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub t: u64,
    pub text: String,
}

/// The lyrics of one track as the UI gets them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    /// Timed (`t` means something) or plain (every `t` is 0, in order).
    pub synced: bool,
    pub lines: Vec<Line>,
}

impl Lyrics {
    /// The same words without their times (a cut of another length: its
    /// times would be off).
    fn unsynced(mut self) -> Lyrics {
        self.synced = false;
        self.lines.retain(|l| !l.text.trim().is_empty());
        for l in &mut self.lines {
            l.t = 0;
        }
        self
    }
}

/// What names a track to the catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: Option<u64>,
    /// It plays in a web browser (YouTube and the like): its title is often
    /// "Artist - Title" and its artist the channel.
    pub browser: bool,
}

impl Track {
    /// The same track reported twice (a pause, a seek, its length known a
    /// moment later) must not be looked up twice: this is the cache key —
    /// the cleaned title and artist and the album, without case, accents
    /// or punctuation.
    pub fn key(&self) -> String {
        let c = clean(self);
        format!("{}\u{1}{}\u{1}{}", fold(&c.title), fold(&c.artist), fold(&self.album))
    }

    /// Something to look up at all: a title.
    pub fn worth_asking(&self) -> bool {
        !self.title.trim().is_empty()
    }
}

/// Whether a player (its AppUserModelID or executable) is a web browser.
pub fn is_browser(app_id: &str) -> bool {
    let id = app_id.to_lowercase();
    [
        "chrome",
        "msedge",
        "firefox",
        "brave",
        "opera",
        "vivaldi",
        "zen",
        "arc",
        "librewolf",
        "waterfox",
        "chromium",
        "floorp",
    ]
    .iter()
    .any(|b| id.contains(b))
}

/// How far a result's length may be from the track's and still be it, timed.
const DURATION_SLACK_S: i64 = 8;
/// Further than that but within this, the same song in another cut (a video
/// with an intro): its words shown without times.
const DURATION_LOOSE_S: i64 = 30;
/// LRCLIB takes lengths from 1 s to an hour; anything else is not sent.
const MAX_DURATION_S: u64 = 3_600;
/// A reply is read up to here and no further, whatever it holds: a song has a
/// few hundred lines of a few words, a chorus a handful of times.
pub const MAX_LINES: usize = 2_000;
const MAX_LINE_CHARS: usize = 300;
const MAX_TIMES_PER_LINE: usize = 32;
/// Nothing is sung after a day (and no sum below can overflow).
const MAX_T_MS: u64 = 24 * 3_600_000;

// ── Names ────────────────────────────────────────────────────────────────────

/// Lower case, accents off, only letters and digits, single spaces: how two
/// spellings of a name are compared ("Beyoncé" = "beyonce", "AC/DC" = "ac dc").
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = true;
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            '\'' | '’' => continue,
            c => c,
        };
        if c.is_alphanumeric() {
            out.push(c);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Words that mark a part of a title as not the song's name: "(Official
/// Video)", "[Lyrics]", "- Remastered 2011", "(feat. Someone)".
const NOISE: &[&str] = &[
    "official",
    "oficial",
    "officiel",
    "video",
    "videoclip",
    "audio",
    "lyric",
    "lyrics",
    "letra",
    "letras",
    "visualizer",
    "visualiser",
    "hd",
    "hq",
    "4k",
    "remaster",
    "remastered",
    "remasterizado",
    "remasterizada",
    "feat",
    "ft",
    "featuring",
    "with",
    "prod",
    "explicit",
    "mv",
    "clip",
    "version",
    "edit",
    "mono",
    "stereo",
    "bonus",
    "subtitulado",
    "sub",
];

fn noisy(part: &str) -> bool {
    fold(part).split(' ').any(|w| NOISE.contains(&w))
}

/// The title without its bracketed noise: "(Official Video)", "[HD]",
/// "(feat. X)". Brackets about the song itself ("(Live)", "(Acoustic)")
/// stay.
fn strip_brackets(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    loop {
        let open = rest.char_indices().find(|(_, c)| matches!(c, '(' | '[' | '{' | '【'));
        let Some((i, o)) = open else {
            out.push_str(rest);
            break;
        };
        let close = match o {
            '(' => ')',
            '[' => ']',
            '{' => '}',
            _ => '】',
        };
        let after = &rest[i + o.len_utf8()..];
        match after.find(close) {
            Some(j) if noisy(&after[..j]) => {
                out.push_str(&rest[..i]);
                rest = &after[j + close.len_utf8()..];
            }
            _ => {
                out.push_str(&rest[..i + o.len_utf8()]);
                rest = after;
            }
        }
    }
    out
}

/// " - ", " – " or " — ": where a player joins an artist and a title, or a
/// title and its "Remastered 2011".
fn split_dashes(s: &str) -> Vec<String> {
    let mut parts = vec![s.to_string()];
    for sep in [" - ", " – ", " — ", " ‐ "] {
        parts = parts
            .iter()
            .flat_map(|p| p.split(sep).map(str::to_string).collect::<Vec<_>>())
            .collect();
    }
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Cuts at the first of `marks` (ASCII, case-insensitive).
fn cut_at(s: &str, marks: &[&str]) -> String {
    // ASCII lower case keeps every byte where it was.
    let lower = s.to_ascii_lowercase();
    let at = marks.iter().filter_map(|m| lower.find(m)).min().unwrap_or(s.len());
    s[..at].to_string()
}

fn tidy(s: &str) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—' | '|' | '/' | '·' | ',' | ':'))
        .to_string()
}

/// A channel's name as a person's: "QueenVEVO", "Queen - Topic", "Queen Official".
fn clean_artist(a: &str) -> String {
    let mut a = a.trim().to_string();
    for suffix in [" - Topic", "VEVO", " Official", " Oficial", " (Official)"] {
        if a.len() > suffix.len() && a.to_lowercase().ends_with(&suffix.to_lowercase()) {
            a.truncate(a.len() - suffix.len());
        }
    }
    tidy(&a)
}

/// Two names for the same artist: equal, or one within the other ("Queen"
/// and "Queen Official"), once folded.
fn same_artist(a: &str, b: &str) -> bool {
    let (a, b) = (fold(&clean_artist(a)), fold(&clean_artist(b)));
    !a.is_empty() && !b.is_empty() && (a == b || contains_words(&a, &b) || contains_words(&b, &a))
}

fn contains_words(hay: &str, needle: &str) -> bool {
    format!(" {hay} ").contains(&format!(" {needle} "))
}

/// The first of several artists ("A, B", "A & B", "A feat. B", "A x B").
pub fn primary_artist(a: &str) -> String {
    tidy(&cut_at(
        a,
        &[", ", " & ", " feat", " ft.", " featuring ", " x ", "; ", " / ", " y "],
    ))
}

/// The track as the catalogue names it: the title without "(Official
/// Video)", "(feat. …)" or "- Remastered 2011"; from a browser (or with no
/// artist, or the artist before the dash), "Artist - Title" split into the
/// two; the artist without "VEVO" or "- Topic". The album is dropped (players
/// name albums their own way); the length is kept.
pub fn clean(t: &Track) -> Track {
    let mut parts = split_dashes(&strip_brackets(&t.title));
    // Trailing noise: " - Remastered 2011", " - Radio Edit".
    while parts.len() > 1 && parts.last().is_some_and(|p| noisy(p)) {
        parts.pop();
    }
    let mut artist = clean_artist(&t.artist);
    if parts.len() > 1 && (t.browser || artist.is_empty() || same_artist(&parts[0], &artist)) {
        artist = clean_artist(&parts.remove(0));
    }
    let title = tidy(&cut_at(&parts.join(" - "), &[" feat. ", " feat ", " ft. ", " featuring "]));
    Track {
        title: if title.is_empty() { tidy(&t.title) } else { title },
        artist,
        album: String::new(),
        duration_ms: t.duration_ms,
        browser: t.browser,
    }
}

// ── Asking ───────────────────────────────────────────────────────────────────

/// One request to LRCLIB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// `/api/get`: one record ([`parse_get`]), or 404.
    Get(String),
    /// `/api/search`: a list to choose from ([`pick`]).
    Search(String),
}

/// What to ask, in order, until something is found: the exact signature as
/// the player gives it, the same cleaned (when that changes it), a search by
/// title and artist, and a free-text search ("artist title"). Four at most.
pub fn lookups(t: &Track) -> Vec<Lookup> {
    let c = clean(t);
    let mut out: Vec<Lookup> = Vec::new();
    let mut add = |l: Option<Lookup>| {
        if let Some(l) = l {
            if !out.contains(&l) {
                out.push(l);
            }
        }
    };
    add(get_url(t).map(Lookup::Get));
    add(get_url(&c).map(Lookup::Get));
    let primary = primary_artist(&c.artist);
    add(search_url(&Track {
        artist: primary.clone(),
        ..c.clone()
    })
    .map(Lookup::Search));
    if !primary.is_empty() {
        let q = format!("{primary} {}", c.title);
        add(Some(Lookup::Search(format!(
            "https://lrclib.net/api/search?q={}",
            crate::weather::encode(q.trim())
        ))));
    }
    out
}

/// The exact lookup: title and artist (album and length when known), a hit
/// only when they match. `None` when the track lacks what it needs (an artist).
pub fn get_url(t: &Track) -> Option<String> {
    let title = t.title.trim();
    let artist = t.artist.trim();
    if title.is_empty() || artist.is_empty() {
        return None;
    }
    let mut url = format!(
        "https://lrclib.net/api/get?track_name={}&artist_name={}",
        crate::weather::encode(title),
        crate::weather::encode(artist)
    );
    let album = t.album.trim();
    if !album.is_empty() {
        url.push_str("&album_name=");
        url.push_str(&crate::weather::encode(album));
    }
    if let Some(d) = duration_s(t) {
        url.push_str(&format!("&duration={d}"));
    }
    Some(url)
}

/// The length LRCLIB takes (1 s to an hour); a stream or a mix hours long is
/// not sent (it would be refused).
fn duration_s(t: &Track) -> Option<u64> {
    t.duration_ms
        .filter(|d| *d > 0)
        .map(|d| d.div_ceil(1000))
        .filter(|d| (1..=MAX_DURATION_S).contains(d))
}

/// The loose lookup: by title (and artist when known); the reply is a list
/// to choose from with [`pick`].
pub fn search_url(t: &Track) -> Option<String> {
    let title = t.title.trim();
    if title.is_empty() {
        return None;
    }
    let mut url = format!("https://lrclib.net/api/search?track_name={}", crate::weather::encode(title));
    let artist = t.artist.trim();
    if !artist.is_empty() {
        url.push_str("&artist_name=");
        url.push_str(&crate::weather::encode(artist));
    }
    Some(url)
}

/// One record as LRCLIB returns it (both endpoints use the same shape).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Record {
    track_name: Option<String>,
    artist_name: Option<String>,
    duration: Option<f64>,
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl Record {
    fn lyrics(&self) -> Option<Lyrics> {
        if self.instrumental {
            return None;
        }
        if let Some(lrc) = self.synced_lyrics.as_deref().filter(|s| !s.trim().is_empty()) {
            let lines = parse_lrc(lrc);
            if lines.iter().any(|l| !l.text.is_empty()) {
                return Some(Lyrics { synced: true, lines });
            }
        }
        let plain = self.plain_lyrics.as_deref()?;
        let lines: Vec<Line> = plain
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(MAX_LINES)
            .map(|l| Line { t: 0, text: clip(l) })
            .collect();
        (!lines.is_empty()).then_some(Lyrics { synced: false, lines })
    }
}

/// The `/api/get` reply: the lyrics, or nothing worth showing.
pub fn parse_get(json: &str) -> Option<Lyrics> {
    serde_json::from_str::<Record>(json).ok()?.lyrics()
}

/// How alike two names are, 0 to 1: the same once folded (1), one within
/// the other (0.8), else the share of words they have in common.
pub fn similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (fold(a), fold(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    if contains_words(&a, &b) || contains_words(&b, &a) {
        return 0.8;
    }
    let wa: std::collections::BTreeSet<&str> = a.split(' ').collect();
    let wb: std::collections::BTreeSet<&str> = b.split(' ').collect();
    let common = wa.intersection(&wb).count() as f32;
    common / wa.union(&wb).count() as f32
}

/// The `/api/search` reply: the result that is this track. A result counts
/// when its title is this one's (cleaned on both sides) and its artist too
/// (when the track has one); of those, one of this length (within a few
/// seconds) before one of another cut, whose words are then shown without
/// times; synced before plain; the closest names, then the closest length.
/// Nothing when no result is this song.
pub fn pick(json: &str, track: &Track) -> Option<Lyrics> {
    let records: Vec<Record> = serde_json::from_str(json).ok()?;
    let c = clean(track);
    let want = duration_s(track).map(|d| d as i64);
    let primary = primary_artist(&c.artist);
    // (tier, synced, how alike, −gap): the bigger, the better.
    let mut best: Option<((u8, bool, u32, i64), Lyrics)> = None;
    for r in &records {
        let title = match &r.track_name {
            Some(name) => similarity(
                &clean(&Track {
                    title: name.clone(),
                    ..Track::default()
                })
                .title,
                &c.title,
            ),
            // A record without a name (never from LRCLIB itself): taken on its length alone.
            None => 0.6,
        };
        if title < 0.5 {
            continue;
        }
        let artist = match (&r.artist_name, c.artist.is_empty()) {
            (_, true) => 0.5,
            (Some(name), false) => similarity(name, &c.artist).max(similarity(name, &primary)),
            (None, false) => 0.5,
        };
        if artist < 0.5 {
            continue;
        }
        let gap = match (want, r.duration.filter(|d| d.is_finite())) {
            (Some(w), Some(d)) => (d.round().clamp(-1e12, 1e12) as i64 - w).abs(),
            // The track's length is unknown: any result may be it.
            (None, _) => 0,
            // The result's is: it may be a different cut; last resort.
            (Some(_), None) => DURATION_SLACK_S,
        };
        let tier = if gap <= DURATION_SLACK_S {
            2
        } else if gap <= DURATION_LOOSE_S {
            1
        } else {
            continue;
        };
        let Some(mut l) = r.lyrics() else { continue };
        if tier == 1 {
            l = l.unsynced();
            if l.lines.is_empty() {
                continue;
            }
        }
        let rank = (tier, l.synced, ((title + artist) * 1000.0) as u32, -gap);
        if best.as_ref().is_none_or(|(b, _)| rank > *b) {
            best = Some((rank, l));
        }
    }
    best.map(|(_, l)| l)
}

// ── Remembering ──────────────────────────────────────────────────────────────

/// "No lyrics" is asked again after this long: LRCLIB fetches missing songs
/// in the background, and they may be there later.
pub const MISSING_TTL_MS: u64 = 60 * 60 * 1000;
/// A failed lookup is tried again after each of these waits but the last;
/// after that it rests the last one (the track playing again then asks anew).
pub const RETRY_MS: [u64; 4] = [5_000, 20_000, 60_000, 5 * 60_000];
/// Tracks remembered; past it, the oldest goes.
pub const MAX_CACHE: usize = 80;

#[derive(Debug, Clone, PartialEq)]
enum Known {
    Found(Lyrics),
    Missing,
    /// It failed this many times in a row (the network, the service busy).
    Failed(u32),
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    known: Known,
    /// When it was learnt (ms).
    at: u64,
    /// A failure: not before this (ms).
    retry_at: u64,
}

/// The lookups' results by track key. Found lyrics stay; "none" for an
/// hour; a failure is never taken for "none": it only says how long to
/// wait before asking again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cache {
    entries: BTreeMap<String, Entry>,
}

impl Cache {
    pub const fn new() -> Self {
        Cache {
            entries: BTreeMap::new(),
        }
    }

    /// What is known of `key` at `now`: `Some(Some(_))` its lyrics,
    /// `Some(None)` none (recently), `None` to be looked up.
    pub fn get(&self, key: &str, now: u64) -> Option<Option<Lyrics>> {
        match &self.entries.get(key)?.known {
            Known::Found(l) => Some(Some(l.clone())),
            Known::Missing if now.saturating_sub(self.entries[key].at) < MISSING_TTL_MS => Some(None),
            _ => None,
        }
    }

    /// How long to wait before `key` may be asked for again (0: now).
    pub fn wait(&self, key: &str, now: u64) -> u64 {
        match self.entries.get(key) {
            Some(e) if matches!(e.known, Known::Failed(_)) => e.retry_at.saturating_sub(now),
            _ => 0,
        }
    }

    /// Failures of `key` in a row so far.
    pub fn failures(&self, key: &str) -> u32 {
        match self.entries.get(key).map(|e| &e.known) {
            Some(Known::Failed(n)) => *n,
            _ => 0,
        }
    }

    /// The lookup answered: these lyrics, or none.
    pub fn found(&mut self, key: &str, lyrics: Option<Lyrics>, now: u64) {
        let known = lyrics.map_or(Known::Missing, Known::Found);
        self.put(
            key,
            Entry {
                known,
                at: now,
                retry_at: 0,
            },
        );
    }

    /// The lookup failed; `retry_after_ms` is the service's own "wait"
    /// (429). Returns how long to wait before the next try, or `None` when
    /// it has failed too often in a row to keep trying now.
    pub fn failed(&mut self, key: &str, now: u64, retry_after_ms: Option<u64>) -> Option<u64> {
        let n = self.failures(key) + 1;
        let step = RETRY_MS[(n as usize - 1).min(RETRY_MS.len() - 1)];
        let wait = step.max(retry_after_ms.unwrap_or(0));
        // A failure never replaces lyrics already found.
        if matches!(self.entries.get(key).map(|e| &e.known), Some(Known::Found(_))) {
            return None;
        }
        self.put(
            key,
            Entry {
                known: Known::Failed(n),
                at: now,
                retry_at: now + wait,
            },
        );
        ((n as usize) < RETRY_MS.len()).then_some(wait)
    }

    fn put(&mut self, key: &str, entry: Entry) {
        if !self.entries.contains_key(key) && self.entries.len() >= MAX_CACHE {
            let oldest = self.entries.iter().min_by_key(|(_, e)| e.at).map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.entries.remove(&k);
            }
        }
        self.entries.insert(key.to_string(), entry);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// LRC → lines in time order. A line may carry several times (a chorus);
/// tags like `[ar: …]` and `[offset:…]` are skipped (the offset is applied).
/// Empty timed lines are kept (one per silence): they say "nothing is sung now".
/// Read up to [`MAX_LINES`] lines, each of a few hundred characters: whatever
/// the reply holds, the words take a bounded room.
pub fn parse_lrc(src: &str) -> Vec<Line> {
    let mut offset_ms: i64 = 0;
    let mut out: Vec<Line> = Vec::new();
    for raw in src.lines() {
        if out.len() >= MAX_LINES {
            break;
        }
        let line = raw.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        let mut rest = line;
        let mut times: Vec<u64> = Vec::new();
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            let tag = &stripped[..end];
            rest = stripped[end + 1..].trim_start();
            if let Some(t) = parse_time(tag) {
                if times.len() < MAX_TIMES_PER_LINE {
                    times.push(t);
                }
            } else if let Some(v) = tag.strip_prefix("offset:") {
                offset_ms = v
                    .trim()
                    .parse::<i64>()
                    .unwrap_or(0)
                    .clamp(-(MAX_T_MS as i64), MAX_T_MS as i64);
            }
        }
        if times.is_empty() {
            continue;
        }
        // Word-level times inside the line (`<00:12.34>`) are dropped.
        let text = clip(&strip_word_times(rest));
        let room = MAX_LINES - out.len();
        for t in times.into_iter().take(room) {
            out.push(Line { t, text: text.clone() });
        }
    }
    if offset_ms != 0 {
        for l in &mut out {
            // A positive offset in LRC means the lyrics are ahead: shift them back.
            l.t = (l.t as i64).saturating_sub(offset_ms).max(0) as u64;
        }
    }
    out.sort_by_key(|l| l.t);
    out.dedup();
    // A run of silent lines is one silence.
    out.dedup_by(|b, a| a.text.is_empty() && b.text.is_empty());
    out
}

/// `mm:ss`, `mm:ss.xx`, `mm:ss.xxx`, `h:mm:ss.xx` → ms. Digits only (a tag
/// is whatever the reply put between brackets), and never past a day.
fn parse_time(tag: &str) -> Option<u64> {
    let tag = tag.trim();
    if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_digit() || matches!(b, b':' | b'.' | b' ')) {
        return None;
    }
    let mut parts = tag.rsplitn(3, ':');
    let sec = parts.next()?;
    let min: u64 = parts.next()?.trim().parse().ok()?;
    let hour: u64 = match parts.next() {
        Some(h) => h.trim().parse().ok()?,
        None => 0,
    };
    let (whole, frac) = match sec.split_once(['.', ':']) {
        Some((w, f)) => (w, f.trim()),
        None => (sec, ""),
    };
    let s: u64 = whole.trim().parse().ok()?;
    if s >= 60 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // ASCII digits from here: the first three bytes are the first three digits.
    let ms: u64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<u64>().ok()? * 100,
        2 => frac.parse::<u64>().ok()? * 10,
        _ => frac[..3].parse::<u64>().ok()?,
    };
    let t = hour
        .checked_mul(60)?
        .checked_add(min)?
        .checked_mul(60)?
        .checked_add(s)?
        .checked_mul(1000)?
        .checked_add(ms)?;
    (t <= MAX_T_MS).then_some(t)
}

/// A line of a few hundred characters at most.
fn clip(s: &str) -> String {
    match s.char_indices().nth(MAX_LINE_CHARS) {
        Some((i, _)) => s[..i].trim_end().to_string(),
        None => s.to_string(),
    }
}

fn strip_word_times(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        // A word's time is a dozen characters: its `>` is only looked for that
        // near (a line full of `<` is read once, not once per `<`).
        let near = &rest.as_bytes()[start..rest.len().min(start + 16)];
        let close = near.iter().position(|&b| b == b'>');
        // `<` and `>` are single bytes: both ends are on character boundaries.
        match close.map(|len| (len, &rest[start + 1..start + len])) {
            Some((len, inner)) if parse_time(inner).is_some() => {
                out.push_str(&rest[..start]);
                rest = &rest[start + len + 1..];
            }
            _ => {
                out.push_str(&rest[..start + 1]);
                rest = &rest[start + 1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Track {
        Track {
            title: "Yellow".into(),
            artist: "Coldplay".into(),
            album: "Parachutes".into(),
            duration_ms: Some(266_000),
            browser: false,
        }
    }

    fn named(title: &str, artist: &str) -> Track {
        Track {
            title: title.into(),
            artist: artist.into(),
            ..Track::default()
        }
    }

    #[test]
    fn urls_name_the_track_and_nothing_else() {
        assert_eq!(
            get_url(&track()).as_deref(),
            Some("https://lrclib.net/api/get?track_name=Yellow&artist_name=Coldplay&album_name=Parachutes&duration=266")
        );
        assert_eq!(
            search_url(&track()).as_deref(),
            Some("https://lrclib.net/api/search?track_name=Yellow&artist_name=Coldplay")
        );
        let loose = Track {
            title: "Clair de lune (Suite bergamasque)".into(),
            ..Track::default()
        };
        assert_eq!(get_url(&loose), None);
        assert_eq!(
            search_url(&loose).as_deref(),
            Some("https://lrclib.net/api/search?track_name=Clair%20de%20lune%20%28Suite%20bergamasque%29")
        );
        assert!(!Track {
            title: "  ".into(),
            ..track()
        }
        .worth_asking());
        assert_eq!(
            get_url(&Track {
                title: String::new(),
                ..track()
            }),
            None
        );
    }

    #[test]
    fn the_key_ignores_case_spaces_and_the_odd_millisecond() {
        let a = track();
        let b = Track {
            title: " yellow ".into(),
            artist: "COLDPLAY".into(),
            duration_ms: Some(266_400),
            ..track()
        };
        assert_eq!(a.key(), b.key());
        assert_ne!(
            a.key(),
            Track {
                title: "Fix You".into(),
                ..track()
            }
            .key()
        );
    }

    #[test]
    fn lrc_becomes_lines_in_time_order() {
        let lrc = "[ar: Coldplay]\n[offset:+500]\n\u{feff}[00:17.50]Look at the stars\n[00:21.03] Look how they shine for you\n[00:30.1]\n[00:33.0] \n[01:02.000][02:10.5]And everything you do\n[00:40.123]<00:40.123>Yeah <00:41.00>they were all yellow\n";
        let lines = parse_lrc(lrc);
        assert_eq!(
            lines,
            vec![
                Line {
                    t: 17_000,
                    text: "Look at the stars".into()
                },
                Line {
                    t: 20_530,
                    text: "Look how they shine for you".into()
                },
                Line {
                    t: 29_600,
                    text: String::new()
                },
                Line {
                    t: 39_623,
                    text: "Yeah they were all yellow".into()
                },
                Line {
                    t: 61_500,
                    text: "And everything you do".into()
                },
                Line {
                    t: 130_000,
                    text: "And everything you do".into()
                },
            ]
        );
        assert_eq!(parse_time("1:02:03.5"), Some(3_723_500));
        assert_eq!(parse_time("00:75.00"), None);
        assert_eq!(parse_time("ti:Yellow"), None);
    }

    #[test]
    fn whatever_the_reply_holds_the_words_take_a_bounded_room() {
        // Not digits after the dot (a multibyte character where the third
        // byte of the fraction would be): not a time, and no panic.
        assert_eq!(parse_time("00:12.12é"), None);
        assert_eq!(parse_time("00:12.é"), None);
        assert_eq!(parse_time("０0:12.00"), None);
        assert_eq!(
            parse_lrc("[00:12.12é] line\n[00:13.00] <00:13.1é>word"),
            vec![Line {
                t: 13_000,
                text: "<00:13.1é>word".into()
            }]
        );
        // Numbers too big for a song: dropped, never an overflow.
        assert_eq!(parse_time("99999999999999999:00:00"), None);
        assert_eq!(parse_time("25:00:00.00"), None);
        assert_eq!(
            parse_lrc("[offset:-9223372036854775808]\n[00:01.00] a")[0].t,
            1_000 + 86_400_000
        );
        assert_eq!(parse_lrc("[offset:9223372036854775807]\n[00:01.00] a")[0].t, 0);
        // One line with thousands of times, and a long text: a few copies, clipped.
        let many = format!("{} {}", "[00:01.00]".repeat(10_000), "la ".repeat(5_000));
        let lines = parse_lrc(&many);
        assert_eq!(lines.len(), 1, "the same time repeated is one line");
        assert!(lines[0].text.chars().count() <= 300);
        let spread: String = (0..10_000)
            .map(|i| format!("[{:02}:{:02}.00]", i / 60 % 60, i % 60))
            .collect::<String>()
            + " chorus";
        assert!(parse_lrc(&spread).len() <= 32);
        let long: String = (0..5_000)
            .map(|i| format!("[{:02}:{:02}.{:02}] line {i}\n", i / 6000, i / 100 % 60, i % 100))
            .collect();
        assert_eq!(parse_lrc(&long).len(), MAX_LINES);
        // A line full of `<` (no word times) is read in one go.
        let lt = format!("[00:01.00] {}", "<".repeat(200_000));
        assert_eq!(parse_lrc(&lt)[0].text.chars().count(), 300);
        let plain = format!(r#"{{"plainLyrics":"{}"}}"#, "x\\n".repeat(10_000));
        assert_eq!(parse_get(&plain).unwrap().lines.len(), MAX_LINES);
    }

    #[test]
    fn a_get_reply_is_read_synced_first_then_plain() {
        let synced = r#"{"id":1,"trackName":"Yellow","duration":266.0,"instrumental":false,"plainLyrics":"Look at the stars","syncedLyrics":"[00:17.50] Look at the stars\n[00:21.03] Look how they shine"}"#;
        let l = parse_get(synced).unwrap();
        assert!(l.synced);
        assert_eq!(l.lines.len(), 2);
        let plain = r#"{"id":2,"duration":266.0,"instrumental":false,"plainLyrics":"Look at the stars\n\nLook how they shine","syncedLyrics":null}"#;
        let l = parse_get(plain).unwrap();
        assert!(!l.synced);
        assert_eq!(
            l.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            ["Look at the stars", "Look how they shine"]
        );
        assert_eq!(
            parse_get(r#"{"id":3,"instrumental":true,"plainLyrics":"","syncedLyrics":""}"#),
            None
        );
        assert_eq!(parse_get(r#"{"statusCode":404,"message":"not found"}"#), None);
        assert_eq!(parse_get("not json"), None);
    }

    #[test]
    fn the_search_picks_the_cut_of_this_length_synced_before_plain() {
        let json = r#"[
          {"id":1,"trackName":"Yellow","artistName":"Coldplay","duration":200.0,"syncedLyrics":"[00:01.00] other cut","plainLyrics":"other cut"},
          {"id":2,"trackName":"Yellow","artistName":"Coldplay","duration":267.0,"syncedLyrics":null,"plainLyrics":"plain close"},
          {"id":3,"trackName":"Yellow (Remastered)","artistName":"Coldplay","duration":265.0,"syncedLyrics":"[00:01.00] synced close","plainLyrics":"synced close"},
          {"id":4,"trackName":"Yellow","artistName":"Coldplay","duration":266.0,"instrumental":true}
        ]"#;
        let l = pick(json, &track()).unwrap();
        assert!(l.synced);
        assert_eq!(l.lines[0].text, "synced close");
        // Unknown length: a synced result.
        let unknown = Track {
            duration_ms: None,
            ..track()
        };
        assert!(pick(json, &unknown).unwrap().synced);
        // Nothing near this length.
        let long = Track {
            duration_ms: Some(500_000),
            ..track()
        };
        assert_eq!(pick(json, &long), None);
        // Only a plain one close enough.
        let plain_only = r#"[{"id":2,"trackName":"Yellow","artistName":"Coldplay","duration":267.0,"syncedLyrics":null,"plainLyrics":"plain close"}]"#;
        assert!(!pick(plain_only, &track()).unwrap().synced);
        assert_eq!(pick("[]", &track()), None);
        assert_eq!(pick("{}", &track()), None);
    }

    #[test]
    fn the_search_never_takes_another_song_or_another_artist() {
        let json = r#"[
          {"trackName":"Yellow Submarine","artistName":"The Beatles","duration":266.0,"syncedLyrics":"[00:01.00] we all live","plainLyrics":"x"},
          {"trackName":"Mellow Yellow","artistName":"Donovan","duration":266.0,"syncedLyrics":"[00:01.00] mellow","plainLyrics":"x"},
          {"trackName":"Yellow","artistName":"Someone Else","duration":266.0,"syncedLyrics":"[00:01.00] wrong","plainLyrics":"x"}
        ]"#;
        assert_eq!(pick(json, &track()), None);
        // Several artists on either side: the first one is enough.
        let duet = r#"[{"trackName":"Under Pressure","artistName":"Queen & David Bowie","duration":248.0,"syncedLyrics":"[00:01.00] pressure","plainLyrics":"x"}]"#;
        let t = Track {
            duration_ms: Some(248_000),
            ..named("Under Pressure", "Queen, David Bowie")
        };
        assert!(pick(duet, &t).is_some());
    }

    #[test]
    fn a_video_with_an_intro_gets_the_words_without_times() {
        // The official video is 20 s longer than the song: its times would be off.
        let json = r#"[{"trackName":"Bohemian Rhapsody","artistName":"Queen","duration":354.0,"syncedLyrics":"[00:01.00] Is this the real life?\n[00:05.00]\n[00:06.00] Is this just fantasy?","plainLyrics":"x"}]"#;
        let video = Track {
            title: "Queen – Bohemian Rhapsody (Official Video Remastered)".into(),
            artist: "Queen Official".into(),
            duration_ms: Some(374_000),
            browser: true,
            ..Track::default()
        };
        let l = pick(json, &video).unwrap();
        assert!(!l.synced);
        assert_eq!(
            l.lines.iter().map(|l| (l.t, l.text.as_str())).collect::<Vec<_>>(),
            [(0, "Is this the real life?"), (0, "Is this just fantasy?")]
        );
        // A minute off: not this song's cut at all.
        let far = Track {
            duration_ms: Some(420_000),
            ..video
        };
        assert_eq!(pick(json, &far), None);
    }

    #[test]
    fn titles_are_cleaned_the_way_the_catalogue_names_songs() {
        let c = |title: &str, artist: &str, browser: bool| {
            let t = clean(&Track {
                browser,
                ..named(title, artist)
            });
            (t.title, t.artist)
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        // Spotify.
        assert_eq!(
            c("Bohemian Rhapsody - Remastered 2011", "Queen", false),
            pair("Bohemian Rhapsody", "Queen")
        );
        assert_eq!(
            c("Under Pressure - 2011 Remaster", "Queen", false),
            pair("Under Pressure", "Queen")
        );
        assert_eq!(
            c("Señorita (feat. Camila Cabello)", "Shawn Mendes", false),
            pair("Señorita", "Shawn Mendes")
        );
        assert_eq!(
            c("Stay [feat. Justin Bieber]", "The Kid LAROI", false),
            pair("Stay", "The Kid LAROI")
        );
        assert_eq!(
            c("Peaches feat. Daniel Caesar", "Justin Bieber", false),
            pair("Peaches", "Justin Bieber")
        );
        // What is the song itself stays.
        assert_eq!(
            c("Hotel California (Live)", "Eagles", false),
            pair("Hotel California (Live)", "Eagles")
        );
        assert_eq!(c("Pt. 2 - Interlude", "Someone", false), pair("Pt. 2 - Interlude", "Someone"));
        // YouTube in a browser: "Artist - Title (Official Video)", the channel as artist.
        assert_eq!(
            c("Rosalía - DESPECHÁ (Official Video)", "RosaliaVEVO", true),
            pair("DESPECHÁ", "Rosalía")
        );
        assert_eq!(
            c("Daft Punk – Get Lucky [Official Audio] [HD]", "Some Channel", true),
            pair("Get Lucky", "Daft Punk")
        );
        assert_eq!(c("Yellow", "Coldplay - Topic", true), pair("Yellow", "Coldplay"));
        assert_eq!(
            c("Bad Bunny - Tití Me Preguntó (Letra/Lyrics)", "", false),
            pair("Tití Me Preguntó", "Bad Bunny")
        );
        // Not a browser, but the artist before the dash.
        assert_eq!(c("Coldplay - Yellow", "Coldplay", false), pair("Yellow", "Coldplay"));
        // Nothing left after cleaning: the title as it was.
        assert_eq!(c("(Official Video)", "X", false), pair("(Official Video)", "X"));
        assert_eq!(primary_artist("Queen & David Bowie"), "Queen");
        assert_eq!(primary_artist("Bad Bunny, Chencho Corleone"), "Bad Bunny");
        assert_eq!(primary_artist("Calvin Harris feat. Rihanna"), "Calvin Harris");
        assert_eq!(fold("Beyoncé — AC/DC’s  Hit!"), "beyonce ac dcs hit");
        assert!(is_browser("Chrome") && is_browser("MSEdge") && is_browser("app.zen-browser.zen"));
        assert!(!is_browser("Spotify.exe") && !is_browser("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"));
    }

    #[test]
    fn a_track_is_asked_for_as_named_then_cleaned_then_searched() {
        let spotify = Track {
            title: "Bohemian Rhapsody - Remastered 2011".into(),
            artist: "Queen".into(),
            album: "A Night at the Opera (2011 Remaster)".into(),
            duration_ms: Some(354_320),
            browser: false,
        };
        let urls: Vec<String> = lookups(&spotify)
            .into_iter()
            .map(|l| match l {
                Lookup::Get(u) => format!("get {u}"),
                Lookup::Search(u) => format!("search {u}"),
            })
            .collect();
        assert_eq!(
            urls,
            [
                "get https://lrclib.net/api/get?track_name=Bohemian%20Rhapsody%20-%20Remastered%202011&artist_name=Queen&album_name=A%20Night%20at%20the%20Opera%20%282011%20Remaster%29&duration=355",
                "get https://lrclib.net/api/get?track_name=Bohemian%20Rhapsody&artist_name=Queen&duration=355",
                "search https://lrclib.net/api/search?track_name=Bohemian%20Rhapsody&artist_name=Queen",
                "search https://lrclib.net/api/search?q=Queen%20Bohemian%20Rhapsody",
            ]
        );
        // A clean track is not asked for twice the same way.
        let plain = named("Yellow", "Coldplay");
        assert_eq!(lookups(&plain).len(), 3);
        // A live stream or an hour-long mix: no length sent (LRCLIB refuses it).
        let long = Track {
            duration_ms: Some(4 * 3_600_000),
            ..track()
        };
        assert!(!get_url(&long).unwrap().contains("duration"));
        // No artist at all: only the search by title.
        assert_eq!(
            lookups(&named("Clair de lune", "")),
            [Lookup::Search(
                "https://lrclib.net/api/search?track_name=Clair%20de%20lune".into()
            )]
        );
    }

    #[test]
    fn the_key_is_the_song_however_the_player_spells_it() {
        let a = named("Bohemian Rhapsody - Remastered 2011", "Queen");
        let b = Track {
            duration_ms: Some(354_000),
            ..named("bohemian  rhapsody", "QUEEN")
        };
        assert_eq!(a.key(), b.key(), "case, spaces, noise and a length known later");
        let video = Track {
            browser: true,
            ..named("Queen - Bohemian Rhapsody (Official Video)", "Queen Official")
        };
        assert_eq!(a.key(), video.key());
        assert_ne!(a.key(), named("Under Pressure", "Queen").key());
    }

    #[test]
    fn a_failure_is_tried_again_later_and_never_taken_for_no_lyrics() {
        let mut cache = Cache::new();
        let found = Lyrics {
            synced: true,
            lines: vec![Line { t: 1, text: "a".into() }],
        };
        assert_eq!(cache.get("k", 0), None, "unknown: to be looked up");
        // Failures: waits that grow, then a rest.
        assert_eq!(cache.failed("k", 1_000, None), Some(RETRY_MS[0]));
        assert_eq!(cache.get("k", 1_000), None, "a failure is not 'none'");
        assert_eq!(cache.wait("k", 1_000), RETRY_MS[0]);
        assert_eq!(cache.wait("k", 1_000 + RETRY_MS[0]), 0);
        assert_eq!(
            cache.failed("k", 10_000, Some(90_000)),
            Some(90_000),
            "the service's own wait wins"
        );
        assert_eq!(cache.failed("k", 20_000, None), Some(RETRY_MS[2]));
        assert_eq!(cache.failures("k"), 3);
        assert_eq!(cache.failed("k", 30_000, None), None, "too many in a row: it rests");
        assert_eq!(cache.wait("k", 30_000), RETRY_MS[3]);
        // Then it answers.
        cache.found("k", Some(found.clone()), 400_000);
        assert_eq!(cache.get("k", 10_000_000), Some(Some(found.clone())), "lyrics found stay");
        assert_eq!(cache.failures("k"), 0);
        assert_eq!(cache.failed("k", 400_001, None), None, "a failure never hides lyrics found");
        assert_eq!(cache.get("k", 400_002), Some(Some(found)));
        // "None" is believed for an hour, then asked again.
        cache.found("m", None, 0);
        assert_eq!(cache.get("m", MISSING_TTL_MS - 1), Some(None));
        assert_eq!(cache.get("m", MISSING_TTL_MS), None);
        assert_eq!(cache.wait("m", 0), 0);
    }

    #[test]
    fn the_cache_forgets_the_oldest_past_its_size() {
        let mut cache = Cache::new();
        for i in 0..MAX_CACHE as u64 + 5 {
            cache.found(&format!("k{i}"), None, i);
        }
        assert_eq!(cache.len(), MAX_CACHE);
        assert_eq!(cache.get("k0", 100), None);
        assert_eq!(cache.get(&format!("k{}", MAX_CACHE + 4), 100), Some(None));
        assert!(!cache.is_empty());
    }
}
