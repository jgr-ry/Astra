//! «Te quedaste en…»: where the user left each series and film, from what
//! Windows' media sessions (SMTC) say is playing. Pure: which session is a
//! series, a film or a YouTube video, its name, season and episode, the
//! service it plays on, when an episode counts as seen, what comes next, how
//! one sighting merges into what is kept, and whether to say «Te quedaste en
//! T2E5 · 31:20» when the same show starts again. The app feeds it (crates/
//! astra-app/src/watching.rs) and keeps the list in `state/watching.json`.
//!
//! What a session can tell (researched 2026-12, see the README's table):
//! - **Chromium** (Chrome, Edge, Brave, Opera): a page that sets no
//!   `navigator.mediaSession.metadata` title gets the tab's title as the
//!   session's title, trimmed (`MediaSessionImpl::BuildMetadata`, content/
//!   browser/media/session/media_session_impl.cc); artist and album go to
//!   Windows only when the page sets them (`SystemMediaControlsNotifier`).
//!   In Incognito the title is a placeholder, «A site is playing media»
//!   (`ChromeMediaSessionClient::ShouldHideMetadata`,
//!   IDS_MEDIA_CONTROLS_TITLE_PLACEHOLDER_INCOGNITO).
//! - **Firefox** (and Zen, LibreWolf…): the same fallback to the tab's title;
//!   in a private window the title is Firefox's own fallback, never the page's
//!   (`MediaStatusManager::GetDefaultTitle`, dom/media/mediacontrol).
//! - **The sites**: YouTube sets the video's title and the channel as artist;
//!   Netflix's player page is titled just «Netflix», so the session says
//!   nothing about the show unless the site sets metadata; Disney+, Prime
//!   Video, Max and Crunchyroll title their tabs «<name> | Disney+», «Prime
//!   Video: <name>», «<name> - Crunchyroll»… (as Discord presences read them:
//!   PreMiD's Activities, websites/D/Disney+/presence.ts uses
//!   `document.title.split('|')[0]`). None of this is a contract: sites change.
//! - **Local players** publish the file's tags or, untagged, its file name
//!   (`Show.Name.S02E05.1080p.mkv`): VLC 3 only with a plug-in (spmn/
//!   vlc-win10smtc), mpv since 0.41 (osdep/win32/smtc.cpp), Windows' Media
//!   Player and Movies & TV.
//!
//! Nothing here reads the screen: the session's title, artist, album and
//! length, and for a browser the title of its windows (what Windows keeps for
//! the taskbar), are all it gets.

use serde::{Deserialize, Serialize};

/// Kept at most; the oldest go first.
pub const MAX_ENTRIES: usize = 50;
/// Seen past this share of its length: watched (the credits roll after).
pub const FINISHED_AT: f64 = 0.9;
/// Watched this long in one sitting before it is kept: a trailer that plays
/// by itself on a service's home page, or a minute's look, is not «watching».
pub const MIN_WATCH_MS: u64 = 2 * 60_000;
/// Written to the list at most this often while it plays.
pub const WRITE_EVERY_MS: u64 = 30_000;
/// The player is given this long to resume by itself before the hint is
/// decided (Netflix, Prime Video and VLC jump to where the user was).
pub const HINT_AFTER_MS: u64 = 6_000;
/// The hint is worth giving only when the player is this far behind.
pub const HINT_BEHIND_MS: u64 = 60_000;
/// A step between two looks longer than this (sleep, a stall) counts as this.
const MAX_STEP_MS: u64 = 30_000;
/// No episode and at least this long: a film.
const FILM_MS: u64 = 60 * 60_000;
/// Local videos shorter than this with no episode are clips, not films.
const CLIP_MS: u64 = 20 * 60_000;
/// Shorter than this is never kept (an intro, an advert, a short).
const SHORTEST_MS: u64 = 3 * 60_000;

/// Where it plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Service {
    Netflix,
    PrimeVideo,
    DisneyPlus,
    Max,
    AppleTv,
    Crunchyroll,
    MovistarPlus,
    Filmin,
    SkyShowtime,
    YouTube,
    /// Live streams: never kept.
    Twitch,
    /// A file in a player on this PC (VLC, mpv, Media Player…).
    Local,
}

impl Service {
    pub fn name(self) -> &'static str {
        match self {
            Service::Netflix => "Netflix",
            Service::PrimeVideo => "Prime Video",
            Service::DisneyPlus => "Disney+",
            Service::Max => "Max",
            Service::AppleTv => "Apple TV+",
            Service::Crunchyroll => "Crunchyroll",
            Service::MovistarPlus => "Movistar Plus+",
            Service::Filmin => "Filmin",
            Service::SkyShowtime => "SkyShowtime",
            Service::YouTube => "YouTube",
            Service::Twitch => "Twitch",
            Service::Local => "",
        }
    }

    /// The service's own home page (well-known domains only).
    pub fn home(self) -> Option<&'static str> {
        Some(match self {
            Service::Netflix => "https://www.netflix.com/",
            Service::PrimeVideo => "https://www.primevideo.com/",
            Service::DisneyPlus => "https://www.disneyplus.com/",
            Service::Max => "https://www.hbomax.com/",
            Service::AppleTv => "https://tv.apple.com/",
            Service::Crunchyroll => "https://www.crunchyroll.com/",
            Service::MovistarPlus => "https://www.movistarplus.es/",
            Service::Filmin => "https://www.filmin.es/",
            Service::SkyShowtime => "https://www.skyshowtime.com/",
            Service::YouTube => "https://www.youtube.com/",
            Service::Twitch | Service::Local => return None,
        })
    }

    /// The service's search for `q`, where its search page is a known,
    /// public address (checked 2026-12: Netflix's sends a signed-out user to
    /// sign in and then on to the search). The others open their home page:
    /// no address is made up.
    pub fn search(self, q: &str) -> Option<String> {
        let q = url_encode(q.trim());
        if q.is_empty() {
            return self.home().map(str::to_string);
        }
        Some(match self {
            Service::Netflix => format!("https://www.netflix.com/search?q={q}"),
            Service::PrimeVideo => format!("https://www.primevideo.com/search/ref=atv_nb_sug?ie=UTF8&phrase={q}"),
            Service::AppleTv => format!("https://tv.apple.com/search?term={q}"),
            Service::Crunchyroll => format!("https://www.crunchyroll.com/search?q={q}"),
            Service::YouTube => format!("https://www.youtube.com/results?search_query={q}"),
            other => return other.home().map(str::to_string),
        })
    }
}

/// Percent-encoding for a query value (RFC 3986 unreserved kept).
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// What it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A season or an episode is known.
    Series,
    /// No episode, an hour or more.
    Film,
    /// A YouTube video (only with «Vídeos de YouTube» on).
    Video,
    /// A name and nothing more (a service that says no episode, under an hour).
    Other,
}

// ---------------------------------------------------------------------------
// Text: folding, episode markers, file names.

/// One char for one char (so indices stay those of the original): lowercase,
/// accents off.
fn fold(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'Á' | 'À' | 'Â' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        c => c.to_lowercase().next().unwrap_or(c),
    }
}

/// A key for a name: folded, letters and digits only, single spaces
/// («Stranger Things», «stranger.things» and «STRANGER THINGS!» are one).
pub fn name_key(s: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in s.chars().map(fold) {
        if c.is_alphanumeric() {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        } else {
            space = true;
        }
    }
    out
}

/// A season and an episode found in a text, and where (char indices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marker {
    pub season: Option<u16>,
    pub episode: Option<u16>,
    pub start: usize,
    pub end: usize,
}

struct Scan {
    c: Vec<char>,
}

impl Scan {
    fn new(s: &str) -> Self {
        Self {
            c: s.chars().map(fold).collect(),
        }
    }

    fn boundary_before(&self, i: usize) -> bool {
        i == 0 || !self.c[i - 1].is_alphanumeric()
    }

    /// One of `words` at `i` (at a word's start); the index after it.
    fn word(&self, i: usize, words: &[&str]) -> Option<usize> {
        if !self.boundary_before(i) {
            return None;
        }
        // Longest first: «temporada» before «temp.», «episodio» before «ep».
        let mut best: Option<usize> = None;
        for w in words {
            let n = w.chars().count();
            if i + n <= self.c.len() && self.c[i..i + n].iter().copied().eq(w.chars()) {
                best = Some(best.map_or(i + n, |b| b.max(i + n)));
            }
        }
        best
    }

    /// A number of `min..=max` digits at `i`, not followed by another digit.
    fn number(&self, i: usize, min: usize, max: usize) -> Option<(u16, usize)> {
        let mut j = i;
        while j < self.c.len() && self.c[j].is_ascii_digit() {
            j += 1;
        }
        let n = j - i;
        if n < min || n > max {
            return None;
        }
        let v: u32 = self.c[i..j].iter().collect::<String>().parse().ok()?;
        u16::try_from(v).ok().map(|v| (v, j))
    }

    fn skip(&self, mut i: usize, seps: &str) -> usize {
        while i < self.c.len() && (self.c[i].is_whitespace() || seps.contains(self.c[i])) {
            i += 1;
        }
        i
    }

    /// The marker no letter or digit runs into.
    fn ends_clean(&self, j: usize) -> bool {
        j >= self.c.len() || !self.c[j].is_alphanumeric()
    }
}

const SEASON_WORDS: &[&str] = &["season", "temporada", "temp.", "temp", "saison", "staffel", "seizoen"];
const EPISODE_WORDS: &[&str] = &[
    "episode", "episodio", "episodi", "epis.", "ep.", "ep", "capitulo", "capitol", "cap.", "cap", "chapter",
];

/// The first season-and-episode marker in `s`: `S02E05`, `S2:E5`, `s2 ep5`,
/// `2x05`, «T2 E5», «T2:E5», «Temporada 2: Episodio 5», «Temp. 2 Ep. 5»,
/// «Temporada 2, Episodi 5», «Season 2 Episode 5»; an episode alone
/// («Episodio 5», «Capítol 5», «Ep. 5», «E5»); a season alone, only spelled
/// out («The Boys - Season 4», «Temporada 4»).
pub fn find_marker(s: &str) -> Option<Marker> {
    let sc = Scan::new(s);
    for i in 0..sc.c.len() {
        if let Some(m) = marker_at(&sc, i) {
            return Some(m);
        }
    }
    None
}

fn marker_at(sc: &Scan, i: usize) -> Option<Marker> {
    let c = sc.c[i];
    // «Season 2 …», «Temporada 2 …»: then an episode or not.
    if let Some(j) = sc.word(i, SEASON_WORDS) {
        let j = sc.skip(j, "");
        if let Some((season, j)) = sc.number(j, 1, 2) {
            let k = sc.skip(j, ",:·-–—|/.");
            if let Some(e) = episode_word_at(sc, k) {
                return Some(Marker {
                    season: Some(season),
                    episode: Some(e.0),
                    start: i,
                    end: e.1,
                });
            }
            if sc.ends_clean(j) {
                return Some(Marker {
                    season: Some(season),
                    episode: None,
                    start: i,
                    end: j,
                });
            }
        }
        return None;
    }
    // S02E05, S2 E5, S2:E5, s2.e5, s2 ep5; T2 E5, T2:E5, «T2 · E5», «T2 Cap. 5».
    if (c == 's' || c == 't') && sc.boundary_before(i) {
        if let Some((season, j)) = sc.number(i + 1, 1, 2) {
            let k = sc.skip(j, ".:·-–_");
            if let Some(e) = episode_short_at(sc, k).or_else(|| episode_word_at(sc, k)) {
                return Some(Marker {
                    season: Some(season),
                    episode: Some(e.0),
                    start: i,
                    end: e.1,
                });
            }
        }
    }
    // 2x05 (not 1920x1080: at most two digits, then two or three).
    if c.is_ascii_digit() && sc.boundary_before(i) {
        if let Some((season, j)) = sc.number(i, 1, 2) {
            if sc.c.get(j) == Some(&'x') {
                if let Some((episode, k)) = sc.number(j + 1, 2, 3) {
                    if sc.ends_clean(k) && season > 0 {
                        return Some(Marker {
                            season: Some(season),
                            episode: Some(episode),
                            start: i,
                            end: k,
                        });
                    }
                }
            }
        }
    }
    // An episode alone: «Episodio 5», «Ep. 5», «E5».
    if let Some((episode, j)) = episode_word_at(sc, i).or_else(|| episode_short_at(sc, i)) {
        return Some(Marker {
            season: None,
            episode: Some(episode),
            start: i,
            end: j,
        });
    }
    None
}

/// «Episodio 5», «Ep. 5», «Capítol 5» at `i`.
fn episode_word_at(sc: &Scan, i: usize) -> Option<(u16, usize)> {
    let j = sc.word(i, EPISODE_WORDS)?;
    let j = sc.skip(j, "");
    let (n, k) = sc.number(j, 1, 4)?;
    sc.ends_clean(k).then_some((n, k))
}

/// `E5`, `e05` at `i` (a letter, then digits, nothing glued after).
fn episode_short_at(sc: &Scan, i: usize) -> Option<(u16, usize)> {
    if sc.c.get(i) != Some(&'e') || !sc.boundary_before(i) && !sc.c[i - 1].is_ascii_digit() {
        return None;
    }
    let (n, k) = sc.number(i + 1, 1, 4)?;
    sc.ends_clean(k).then_some((n, k))
}

/// Separators trimmed off the ends of a name or an episode title.
const TRIM: &[char] = &[
    ' ', ':', '-', '–', '—', '|', '·', ',', '.', '•', '/', '"', '\'', '«', '»', '“', '”', '‘', '’', '(', ')', '[', ']',
];

fn trim_name(s: &str) -> String {
    s.trim_matches(|c: char| TRIM.contains(&c) || c.is_whitespace()).to_string()
}

/// Splits `s` at its marker: the name before, the marker, the episode's own
/// title after.
pub fn split_marker(s: &str) -> Option<(String, Marker, String)> {
    let m = find_marker(s)?;
    let chars: Vec<char> = s.chars().collect();
    let before: String = chars[..m.start].iter().collect();
    let after: String = chars[m.end..].iter().collect();
    Some((trim_name(&before), m, trim_name(&after)))
}

/// What a file name says: the show or film, the marker, the episode's
/// title, the year.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileName {
    pub name: String,
    pub season: Option<u16>,
    pub episode: Option<u16>,
    pub episode_title: Option<String>,
    pub year: Option<u16>,
}

const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "mov", "wmv", "webm", "ts", "m2ts", "mpg", "mpeg", "flv", "ogv",
];

/// Release tags: the name ends where one starts.
const TAGS: &[&str] = &[
    "2160p",
    "1080p",
    "1080i",
    "720p",
    "576p",
    "480p",
    "4k",
    "uhd",
    "hdr",
    "hdr10",
    "dv",
    "x264",
    "x265",
    "h264",
    "h265",
    "hevc",
    "avc",
    "av1",
    "xvid",
    "divx",
    "web",
    "webrip",
    "web-dl",
    "webdl",
    "bluray",
    "blu-ray",
    "brrip",
    "bdrip",
    "dvdrip",
    "hdtv",
    "hdrip",
    "remux",
    "aac",
    "ac3",
    "eac3",
    "ddp",
    "ddp5",
    "dd5",
    "dts",
    "atmos",
    "10bit",
    "8bit",
    "multi",
    "dual",
    "proper",
    "repack",
    "internal",
    "extended",
    "unrated",
    "castellano",
    "spanish",
    "español",
    "espanol",
    "latino",
    "catala",
    "catalan",
    "vose",
    "subs",
    "subbed",
    "dubbed",
    "nf",
    "amzn",
    "dsnp",
    "hmax",
    "atvp",
    "cr",
];

fn is_tag(word: &str) -> bool {
    let w: String = word.chars().map(fold).collect();
    TAGS.contains(&w.as_str())
}

fn is_year(word: &str) -> Option<u16> {
    let w = word.trim_matches(|c: char| c == '(' || c == ')' || c == '[' || c == ']');
    if w.len() == 4 && w.bytes().all(|b| b.is_ascii_digit()) {
        let y: u16 = w.parse().ok()?;
        return (1900..=2099).contains(&y).then_some(y);
    }
    None
}

/// Drops `[Group]`, `(1080p)`, `[ABCD1234]` and the like.
fn drop_brackets(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let mut kept_paren = String::new();
    let mut in_paren = false;
    for c in s.chars() {
        match c {
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            '(' if depth == 0 => {
                in_paren = true;
                kept_paren.clear();
            }
            ')' if in_paren => {
                in_paren = false;
                // A year in brackets stays: «Dune (2021)».
                if is_year(&kept_paren).is_some() {
                    out.push(' ');
                    out.push_str(&kept_paren);
                    out.push(' ');
                }
            }
            _ if depth > 0 => {}
            _ if in_paren => kept_paren.push(c),
            _ => out.push(c),
        }
    }
    out
}

/// Whether `path` ends in a video extension (`.mkv`, `.mp4`…).
pub fn is_video_path(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.')
        .is_some_and(|(_, e)| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Whether `s` looks like a file name (an extension, or dots for spaces).
pub fn looks_like_file(s: &str) -> bool {
    let has_ext = s
        .rsplit_once('.')
        .is_some_and(|(_, e)| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
    has_ext || (!s.contains(' ') && s.matches('.').count() >= 2)
}

/// Reads a video's file name: `Show.Name.S02E05.Episode.Title.1080p.WEB-DL.mkv`,
/// `Dune.Part.Two.2024.2160p.mkv`, `[SubsPlease] Frieren - 05 (1080p) [A1B2].mkv`.
pub fn parse_file_name(file: &str) -> Option<FileName> {
    let base = file.rsplit(['\\', '/']).next().unwrap_or(file);
    let stem = match base.rsplit_once('.') {
        Some((stem, ext)) if VIDEO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) => stem,
        _ => base,
    };
    let cleaned = drop_brackets(stem);
    // Dots and underscores for spaces (but keep «Mr. Robot» when there are spaces).
    let spaced: String = if cleaned.contains(' ') {
        cleaned.replace('_', " ")
    } else {
        cleaned.replace(['.', '_'], " ")
    };
    let spaced = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((before, m, after)) = split_marker(&spaced) {
        if before.is_empty() {
            return None;
        }
        let words: Vec<&str> = after.split(' ').take_while(|w| !is_tag(w) && is_year(w).is_none()).collect();
        let title = trim_name(&words.join(" "));
        let (name, year) = strip_year(&before);
        return Some(FileName {
            name,
            season: m.season,
            episode: m.episode,
            episode_title: (!title.is_empty()).then_some(title),
            year,
        });
    }
    // Anime: «Frieren - 05», «One Piece - 1071 v2».
    if let Some((show, ep)) = anime_episode(&spaced) {
        return Some(FileName {
            name: show,
            season: None,
            episode: Some(ep),
            episode_title: None,
            year: None,
        });
    }
    // A film: the words before its first release tag, up to its year (the
    // last one: «Blade Runner 2049 2017»).
    let words: Vec<&str> = spaced.split(' ').take_while(|w| !is_tag(w)).collect();
    let cut = words
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, w)| is_year(w).is_some())
        .map(|(i, _)| i)
        .next_back();
    let year = cut.and_then(|i| is_year(words[i]));
    let name = trim_name(&words[..cut.unwrap_or(words.len())].join(" "));
    (!name.is_empty()).then_some(FileName {
        name,
        season: None,
        episode: None,
        episode_title: None,
        year,
    })
}

fn strip_year(s: &str) -> (String, Option<u16>) {
    let words: Vec<&str> = s.split(' ').collect();
    if words.len() > 1 {
        if let Some(y) = words.last().and_then(|w| is_year(w)) {
            return (trim_name(&words[..words.len() - 1].join(" ")), Some(y));
        }
    }
    (s.to_string(), None)
}

fn anime_episode(s: &str) -> Option<(String, u16)> {
    let (show, rest) = s.rsplit_once(" - ")?;
    let first = rest.split(' ').next()?;
    let n = first.strip_suffix("v2").or_else(|| first.strip_suffix("v3")).unwrap_or(first);
    if !(2..=4).contains(&n.len()) || !n.bytes().all(|b| b.is_ascii_digit()) || is_year(n).is_some() {
        return None;
    }
    let show = trim_name(show);
    let episode: u16 = n.parse().ok()?;
    (!show.is_empty()).then_some((show, episode))
}

// ---------------------------------------------------------------------------
// Sessions: which ones are video, on which service.

/// What kind of program the session belongs to, from its AppUserModelID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A browser; the service comes from the titles.
    Browser,
    /// A service's own app (Netflix, Prime Video, Disney+… from the Store).
    App(Service),
    /// A video player on this PC.
    Player,
}

/// The program behind a session, or `None` for one that is not about video
/// (Spotify, Apple Music, a game…).
pub fn source(app_id: &str) -> Option<Source> {
    let a = app_id.to_ascii_lowercase();
    // Store apps by their package names (`4DF9E0F8.Netflix_…!Netflix.App`,
    // `AmazonVideo.PrimeVideo_…!App`, `Disney.37853FC22B2CE_…!App`,
    // `AppleInc.AppleTVWin_…!App`).
    let apps: &[(&str, Service)] = &[
        ("netflix", Service::Netflix),
        ("primevideo", Service::PrimeVideo),
        ("amazonvideo", Service::PrimeVideo),
        ("disney", Service::DisneyPlus),
        ("appletv", Service::AppleTv),
        ("crunchyroll", Service::Crunchyroll),
    ];
    if let Some((_, s)) = apps.iter().find(|(k, _)| a.contains(k)) {
        return Some(Source::App(*s));
    }
    if !browser_exes(app_id).is_empty() {
        return Some(Source::Browser);
    }
    let players = [
        "vlc",
        "mpv",
        "mpc-hc",
        "mpc-be",
        "mpc-qt",
        "mpcqt",
        "potplayer",
        "zunevideo",
        "zunemusic",
        "plex",
        "kodi",
        "smplayer",
        "gom",
        "kmplayer",
        "jellyfin",
        "stremio",
    ];
    players.iter().any(|p| a.contains(p)).then_some(Source::Player)
}

/// The program files of a browser's windows, by its AppUserModelID (Firefox
/// and its family register under a hash of their install folder).
pub fn browser_exes(app_id: &str) -> &'static [&'static str] {
    let a = app_id.to_ascii_lowercase();
    if a.contains("msedge") {
        &["msedge.exe"]
    } else if a.contains("chrome") {
        &["chrome.exe"]
    } else if a.contains("brave") {
        &["brave.exe"]
    } else if a.contains("opera") {
        &["opera.exe"]
    } else if a.contains("vivaldi") {
        &["vivaldi.exe"]
    } else if a.contains("firefox") || a.contains("zen") || (a.len() >= 12 && a.bytes().all(|b| b.is_ascii_hexdigit())) {
        &["firefox.exe", "zen.exe", "librewolf.exe", "floorp.exe", "waterfox.exe"]
    } else {
        &[]
    }
}

/// A browser window's title without the browser's name
/// («Andor | Disney+ - Google Chrome» → «Andor | Disney+»; Edge adds its
/// profile: «… - Personal: Microsoft Edge»).
pub fn strip_browser(title: &str) -> &str {
    let t = title.trim();
    let names = [
        "google chrome",
        "chromium",
        "microsoft edge",
        "mozilla firefox",
        "firefox",
        "zen browser",
        "zen",
        "brave",
        "opera",
        "vivaldi",
        "librewolf",
        "floorp",
        "waterfox",
    ];
    // The separator nearest the end: what follows it is the browser.
    let cut = [" - ", " — ", " – "]
        .iter()
        .filter_map(|sep| t.rfind(sep).map(|i| (i, i + sep.len())))
        .max_by_key(|(i, _)| *i);
    if let Some((i, j)) = cut {
        let tail_l = t[j..].to_ascii_lowercase();
        // A profile before the name («Trabajo: Microsoft Edge»).
        let tail_l = tail_l.rsplit(": ").next().unwrap_or(&tail_l);
        if names.contains(&tail_l) {
            return strip_tabs_note(t[..i].trim());
        }
    }
    t
}

/// Edge: «Title and 3 more pages» (and a profile after it) → «Title».
fn strip_tabs_note(s: &str) -> &str {
    let mut from = 0;
    while let Some(i) = s[from..].find(" and ").map(|i| i + from) {
        let tail = s[i + 5..].trim_start_matches(|c: char| c.is_ascii_digit());
        if tail.len() < s.len() - i - 5 && tail.starts_with(" more page") {
            return s[..i].trim();
        }
        from = i + 5;
    }
    s
}

/// Titles that name no show: the service itself, a browser's placeholder.
fn generic(s: &str) -> bool {
    let k = name_key(s);
    const GENERIC: &[&str] = &[
        "",
        "netflix",
        "prime video",
        "amazon prime video",
        "disney",
        "max",
        "hbo max",
        "apple tv",
        "crunchyroll",
        "youtube",
        "twitch",
        "movistar plus",
        "filmin",
        "skyshowtime",
        "home",
        "inicio",
        "inici",
        "a site is playing media",
        "un sitio esta reproduciendo contenido multimedia",
        "un sitio web esta reproduciendo contenido multimedia",
        "un lloc web esta reproduint contingut multimedia",
        "firefox is playing media",
        "firefox esta reproduciendo contenido multimedia",
    ];
    GENERIC.contains(&k.as_str())
}

/// A service's mark on a tab's title, and the rest: «Andor | Disney+»,
/// «Prime Video: The Boys - Season 4», «Watch The Boys - Season 4 | Prime
/// Video», «Frieren - Watch on Crunchyroll», «Dark | Netflix», «Video - YouTube».
pub fn split_service(title: &str) -> Option<(Service, String)> {
    let t = title.trim();
    let l: String = t.chars().map(fold).collect();
    // (mark as it ends the title, service), longest marks first.
    const SUFFIXES: &[(&str, Service)] = &[
        ("watch on crunchyroll", Service::Crunchyroll),
        ("crunchyroll", Service::Crunchyroll),
        ("prime video", Service::PrimeVideo),
        ("amazon.com", Service::PrimeVideo),
        ("disney+", Service::DisneyPlus),
        ("hbo max", Service::Max),
        ("max", Service::Max),
        ("apple tv+", Service::AppleTv),
        ("apple tv", Service::AppleTv),
        ("netflix", Service::Netflix),
        ("youtube", Service::YouTube),
        ("twitch", Service::Twitch),
        ("movistar plus+", Service::MovistarPlus),
        ("movistar+", Service::MovistarPlus),
        ("filmin", Service::Filmin),
        ("skyshowtime", Service::SkyShowtime),
    ];
    let chars: Vec<char> = t.chars().collect();
    for (mark, service) in SUFFIXES {
        let n = mark.chars().count();
        // The whole title is the mark («Netflix»).
        if l == *mark {
            return Some((*service, String::new()));
        }
        // «… | Mark», «… - Mark», «… • Mark».
        if l.ends_with(mark) && chars.len() > n {
            let before: String = chars[..chars.len() - n].iter().collect();
            let b = before.trim_end();
            if b.ends_with(['|', '-', '–', '—', '•', '·']) {
                return Some((*service, clean_show(b)));
            }
        }
        // «Mark: …» (Prime Video's own pages).
        if l.starts_with(&format!("{mark}:")) {
            let after: String = chars[n + 1..].iter().collect();
            return Some((*service, clean_show(&after)));
        }
    }
    None
}

/// «Watch The Boys», «Ver Andor», «Veure Andor», «Amazon.com: Watch X» → the name.
fn clean_show(s: &str) -> String {
    let mut t = trim_name(s);
    for prefix in ["Amazon.com:", "Prime Video:"] {
        if let Some(rest) = t.strip_prefix(prefix) {
            t = trim_name(rest);
        }
    }
    for prefix in ["Watch ", "Ver ", "Veure ", "Mira ", "Regarder ", "Assista "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            t = trim_name(rest);
        }
    }
    t
}

/// One session as the media service reads it.
#[derive(Debug, Clone, Default)]
pub struct Seen<'a> {
    pub app_id: &'a str,
    /// The player's short name («VLC», «Chrome»).
    pub app: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub duration_ms: Option<u64>,
    /// For a browser: its windows' titles (the active tab of each), the
    /// browser's name still on them.
    pub windows: &'a [String],
}

/// A series, film or video recognised in a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sighting {
    pub key: String,
    pub kind: Kind,
    pub show: String,
    pub season: Option<u16>,
    pub episode: Option<u16>,
    pub episode_title: Option<String>,
    /// YouTube: the channel.
    pub channel: Option<String>,
    pub service: Service,
    /// The player's short name.
    pub player: String,
    /// A local file's name, as the player said it.
    pub file: Option<String>,
    pub duration_ms: u64,
}

impl Sighting {
    /// The same episode (or the same film) as `other`.
    pub fn same_item(&self, other: &Sighting) -> bool {
        self.key == other.key && self.season == other.season && self.episode == other.episode
    }
}

/// What the session plays, when it is a series, a film or (with `youtube`)
/// a YouTube video on a service or player ASTRA knows. Live streams and
/// anything without a name worth keeping are `None`.
pub fn sight(seen: &Seen, youtube: bool) -> Option<Sighting> {
    let duration = seen.duration_ms.filter(|d| *d >= SHORTEST_MS)?;
    let src = source(seen.app_id)?;
    match src {
        Source::Player => sight_local(seen, duration),
        Source::App(service) => sight_named(seen, service, &[seen.title, seen.artist, seen.album], duration),
        Source::Browser => sight_browser(seen, youtube, duration),
    }
}

fn sight_local(seen: &Seen, duration: u64) -> Option<Sighting> {
    let title = seen.title.trim();
    if generic(title) {
        return None;
    }
    let file = looks_like_file(title).then(|| title.rsplit(['\\', '/']).next().unwrap_or(title).to_string());
    // Tagged: the tags, as a service's would be read.
    let parsed = parse_file_name(title)?;
    let (show, season, episode, episode_title) = if file.is_some() || find_marker(title).is_some() {
        (parsed.name, parsed.season, parsed.episode, parsed.episode_title)
    } else {
        // A song in Media Player has an artist; a video's tags rarely do.
        if !seen.artist.trim().is_empty() {
            return None;
        }
        (trim_name(title), None, None, None)
    };
    let kind = if season.is_some() || episode.is_some() {
        Kind::Series
    } else if duration >= CLIP_MS {
        if duration >= FILM_MS {
            Kind::Film
        } else {
            Kind::Other
        }
    } else {
        return None;
    };
    Some(Sighting {
        key: name_key(&show),
        kind,
        show,
        season,
        episode,
        episode_title,
        channel: None,
        service: Service::Local,
        player: seen.app.to_string(),
        file,
        duration_ms: duration,
    })
}

/// A service's session: the show from the first text with a marker, else
/// the first one that names something.
fn sight_named(seen: &Seen, service: Service, texts: &[&str], duration: u64) -> Option<Sighting> {
    if service == Service::Twitch {
        return None;
    }
    let texts: Vec<String> = texts
        .iter()
        .map(|t| match split_service(t) {
            Some((_, rest)) => rest,
            None => t.trim().to_string(),
        })
        .filter(|t| !generic(t))
        .collect();
    let mut show: Option<String> = None;
    let mut season = None;
    let mut episode = None;
    let mut episode_title: Option<String> = None;
    for (i, t) in texts.iter().enumerate() {
        if let Some((before, m, after)) = split_marker(t) {
            season = m.season;
            episode = m.episode;
            // «Stranger Things: T4:E1 "El Club Fuego Infernal"»: all in one;
            // «El Club…» + «Stranger Things T4:E1»: the name with the marker,
            // the episode's title the other text.
            let other = texts
                .iter()
                .enumerate()
                .find(|(j, o)| *j != i && find_marker(o).is_none())
                .map(|(_, o)| o.clone());
            if !before.is_empty() {
                show = Some(before);
                episode_title = if after.is_empty() { other } else { Some(after) };
            } else {
                show = other;
                episode_title = (!after.is_empty()).then_some(after);
            }
            break;
        }
    }
    let show = match show {
        Some(s) => s,
        None => texts.first()?.clone(),
    };
    let show = clean_show(&show);
    if generic(&show) {
        return None;
    }
    let kind = if season.is_some() || episode.is_some() {
        Kind::Series
    } else if duration >= FILM_MS {
        Kind::Film
    } else {
        Kind::Other
    };
    Some(Sighting {
        key: name_key(&show),
        kind,
        show,
        season,
        episode,
        episode_title: episode_title.filter(|t| !t.is_empty() && !generic(t)),
        channel: None,
        service,
        player: seen.app.to_string(),
        file: None,
        duration_ms: duration,
    })
}

fn sight_browser(seen: &Seen, youtube: bool, duration: u64) -> Option<Sighting> {
    let title = seen.title.trim();
    // Which window plays it: one whose tab names a service, and, when the
    // session has a title of its own, the one with that title in it.
    let tabs: Vec<(Service, String, &str)> = seen
        .windows
        .iter()
        .map(|w| strip_browser(w))
        .filter_map(|w| {
            // A profile's name may follow the tab's («Dark | Netflix - Trabajo»).
            split_service(w)
                .or_else(|| w.rsplit_once(" - ").and_then(|(head, _)| split_service(head)))
                .map(|(s, rest)| (s, rest, w))
        })
        .collect();
    let in_title = split_service(title);
    let tab = if generic(title) || in_title.is_some() {
        // The session's title is the tab's (Chromium, Firefox): it says the
        // service itself, or nothing and one window does.
        match &in_title {
            Some((s, _)) => tabs.iter().find(|(ts, _, _)| ts == s),
            None if tabs.len() == 1 => tabs.first(),
            None => None,
        }
    } else {
        // The session has a title of its own (the site set it): the window
        // showing it; else a window on a service's bare player page
        // («Netflix»), only when the session names an episode — a video
        // playing in a tab behind is not taken for that service.
        let marked = [title, seen.artist, seen.album].iter().any(|t| find_marker(t).is_some());
        tabs.iter()
            .find(|(_, _, w)| w.contains(title))
            .or_else(|| tabs.iter().find(|(_, rest, _)| marked && generic(rest)))
    };
    let service = in_title.as_ref().map(|(s, _)| *s).or(tab.map(|(s, _, _)| *s))?;
    if service == Service::Twitch {
        return None;
    }
    if service == Service::YouTube {
        if !youtube {
            return None;
        }
        let video = in_title
            .map(|(_, rest)| rest)
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| title.to_string());
        if generic(&video) {
            return None;
        }
        let channel = Some(seen.artist.trim().to_string()).filter(|c| !c.is_empty());
        return Some(Sighting {
            key: format!("yt:{}:{}", name_key(channel.as_deref().unwrap_or("")), name_key(&video)),
            kind: Kind::Video,
            show: video,
            season: None,
            episode: None,
            episode_title: None,
            channel,
            service,
            player: seen.app.to_string(),
            file: None,
            duration_ms: duration,
        });
    }
    let tab_rest = tab.map(|(_, rest, _)| rest.as_str()).unwrap_or("");
    sight_named(seen, service, &[title, seen.artist, seen.album, tab_rest], duration)
}

// ---------------------------------------------------------------------------
// What is kept.

/// One series, film or video and where the user left it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub key: String,
    pub kind: Kind,
    pub show: String,
    #[serde(default)]
    pub season: Option<u16>,
    #[serde(default)]
    pub episode: Option<u16>,
    #[serde(default)]
    pub episode_title: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    pub service: Service,
    #[serde(default)]
    pub player: String,
    #[serde(default)]
    pub file: Option<String>,
    /// The file's full path, when its player's own recent list says it (VLC).
    #[serde(default)]
    pub path: Option<String>,
    pub position_ms: u64,
    pub duration_ms: u64,
    /// When it was last watched (Unix ms).
    pub updated_ms: u64,
    /// Seen to the end (past 90 %): a series then shows what comes next.
    #[serde(default)]
    pub finished: bool,
}

impl Entry {
    /// The episode that probably comes next: the same season's following one
    /// (a guess: the season may have ended).
    pub fn next(&self) -> Option<(Option<u16>, u16)> {
        (self.finished && self.kind == Kind::Series)
            .then(|| self.episode.map(|e| (self.season, e.saturating_add(1))))
            .flatten()
    }
}

/// Where the session is at `now_ms`: its last report, plus the time since
/// while it plays (players report on a change, not every second), within
/// its length.
pub fn position_now(
    position_ms: Option<u64>,
    updated_at_ms: Option<i64>,
    playing: bool,
    duration_ms: Option<u64>,
    now_ms: i64,
) -> u64 {
    let base = position_ms.unwrap_or(0);
    let run = match (playing, updated_at_ms) {
        (true, Some(t)) if now_ms > t => (now_ms - t) as u64,
        _ => 0,
    };
    let p = base.saturating_add(run);
    duration_ms.map_or(p, |d| p.min(d))
}

/// Past 90 % of its length.
pub fn finished(position_ms: u64, duration_ms: u64) -> bool {
    duration_ms > 0 && position_ms as f64 >= duration_ms as f64 * FINISHED_AT
}

/// The list kept in `state/watching.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Watching {
    pub entries: Vec<Entry>,
}

impl Watching {
    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }

    /// A sighting watched long enough, at `position_ms`, at `now_ms`: added,
    /// or merged into what was kept. A film or a video seen to the end
    /// leaves the list; a series stays, with what comes next.
    pub fn record(&mut self, s: &Sighting, position_ms: u64, now_ms: u64) {
        let done = finished(position_ms, s.duration_ms);
        let i = self.entries.iter().position(|e| e.key == s.key);
        if done && s.kind != Kind::Series {
            if let Some(i) = i {
                self.entries.remove(i);
            }
            return;
        }
        let entry = match i {
            Some(i) => &mut self.entries[i],
            None => {
                self.entries.push(Entry {
                    key: s.key.clone(),
                    kind: s.kind,
                    show: s.show.clone(),
                    season: None,
                    episode: None,
                    episode_title: None,
                    channel: None,
                    service: s.service,
                    player: String::new(),
                    file: None,
                    path: None,
                    position_ms: 0,
                    duration_ms: 0,
                    updated_ms: 0,
                    finished: false,
                });
                self.entries.last_mut().expect("just pushed")
            }
        };
        // A sighting that says no episode (the service stopped saying it)
        // keeps the one known, if it is the same length (the same episode).
        let same_length = entry.duration_ms.abs_diff(s.duration_ms) <= s.duration_ms / 10;
        let keep_episode = s.season.is_none() && s.episode.is_none() && entry.kind == Kind::Series && same_length;
        if !keep_episode {
            if entry.season != s.season || entry.episode != s.episode {
                entry.episode_title = None;
                entry.path = None;
            }
            entry.season = s.season;
            entry.episode = s.episode;
            entry.kind = s.kind;
        }
        if s.episode_title.is_some() {
            entry.episode_title.clone_from(&s.episode_title);
        }
        if s.file.is_some() && entry.file != s.file {
            entry.path = None;
            entry.file.clone_from(&s.file);
        }
        entry.show.clone_from(&s.show);
        entry.channel.clone_from(&s.channel);
        entry.service = s.service;
        entry.player.clone_from(&s.player);
        entry.position_ms = position_ms.min(s.duration_ms);
        entry.duration_ms = s.duration_ms;
        entry.updated_ms = now_ms;
        entry.finished = done;
        self.trim();
    }

    /// Keeps the newest [`MAX_ENTRIES`].
    fn trim(&mut self) {
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.updated_ms));
        self.entries.truncate(MAX_ENTRIES);
    }

    pub fn remove(&mut self, key: &str) -> bool {
        let n = self.entries.len();
        self.entries.retain(|e| e.key != key);
        n != self.entries.len()
    }

    /// The list to show, newest first; YouTube's only when asked for.
    pub fn shown(&self, youtube: bool) -> Vec<Entry> {
        let mut v: Vec<Entry> = self
            .entries
            .iter()
            .filter(|e| youtube || e.kind != Kind::Video)
            .cloned()
            .collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.updated_ms));
        v
    }

    /// After loading: at most [`MAX_ENTRIES`], no nonsense.
    pub fn sanitized(mut self) -> Self {
        self.entries.retain(|e| !e.key.is_empty() && e.duration_ms > 0);
        for e in &mut self.entries {
            e.position_ms = e.position_ms.min(e.duration_ms);
        }
        let mut seen = std::collections::HashSet::new();
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.updated_ms));
        self.entries.retain(|e| seen.insert(e.key.clone()));
        self.entries.truncate(MAX_ENTRIES);
        self
    }
}

// ---------------------------------------------------------------------------
// One sitting: how long it was watched, when to write, whether to hint.

/// «Te quedaste en T2E5 · 31:20».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hint {
    pub show: String,
    pub season: Option<u16>,
    pub episode: Option<u16>,
    pub position_ms: u64,
}

/// Whether to remind the user where they were: the same show started again,
/// and the player is well behind where they left it (it did not resume by
/// itself) — the same episode from much earlier, or an earlier episode.
/// Nothing for a show seen to the end, nor one left in its first minute.
pub fn resume_hint(saved: &Entry, now: &Sighting, position_ms: u64) -> Option<Hint> {
    if saved.key != now.key || saved.finished || saved.position_ms < HINT_BEHIND_MS {
        return None;
    }
    let order = |s: Option<u16>, e: Option<u16>| (s.unwrap_or(0), e.unwrap_or(0));
    let behind = match (saved.episode, now.episode) {
        (Some(_), Some(_)) => {
            let (a, b) = (order(saved.season, saved.episode), order(now.season, now.episode));
            b < a || (b == a && position_ms + HINT_BEHIND_MS <= saved.position_ms)
        }
        // Not saying the episode on either side: the same thing if the length is.
        (None, None) => {
            saved.duration_ms.abs_diff(now.duration_ms) <= now.duration_ms / 20
                && position_ms + HINT_BEHIND_MS <= saved.position_ms
        }
        _ => false,
    };
    behind.then(|| Hint {
        show: saved.show.clone(),
        season: saved.season,
        episode: saved.episode,
        position_ms: saved.position_ms,
    })
}

/// What one look at the session asks of the app.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step {
    /// The list changed: write it (and tell the page).
    pub changed: bool,
    pub hint: Option<Hint>,
}

/// The sitting going on.
#[derive(Debug, Clone)]
struct Sitting {
    sighting: Sighting,
    /// What was kept for it when it started (for the hint).
    before: Option<Entry>,
    watched_ms: u64,
    last_ms: u64,
    playing_since: Option<u64>,
    hinted: bool,
    written_ms: Option<u64>,
    last_position: u64,
}

/// Follows the session from look to look (each media report and a tick
/// every few seconds while it plays).
#[derive(Debug, Clone, Default)]
pub struct Tracker {
    sitting: Option<Sitting>,
}

impl Tracker {
    pub const fn new() -> Self {
        Self { sitting: None }
    }

    /// One look: what plays (`None`: nothing worth following), where, whether
    /// it plays, at `now_ms`.
    pub fn look(&mut self, list: &mut Watching, seen: Option<Sighting>, position_ms: u64, playing: bool, now_ms: u64) -> Step {
        let mut step = Step::default();
        let same = match (&self.sitting, &seen) {
            (Some(s), Some(n)) => s.sighting.same_item(n),
            _ => false,
        };
        if same {
            // The same episode, maybe with more said about it (its title).
            if let (Some(sit), Some(n)) = (self.sitting.as_mut(), seen) {
                sit.sighting = n;
            }
        } else {
            // The sitting that ends is written where it was left.
            step.changed |= self.flush(list, now_ms);
            self.sitting = seen.map(|s| Sitting {
                before: list.get(&s.key).cloned(),
                sighting: s,
                watched_ms: 0,
                last_ms: now_ms,
                playing_since: None,
                hinted: false,
                written_ms: None,
                last_position: position_ms,
            });
        }
        let Some(sit) = self.sitting.as_mut() else {
            return step;
        };
        let elapsed = now_ms.saturating_sub(sit.last_ms).min(MAX_STEP_MS);
        if playing && sit.playing_since.is_some() {
            sit.watched_ms += elapsed;
        }
        sit.last_ms = now_ms;
        sit.last_position = position_ms;
        if playing {
            sit.playing_since.get_or_insert(now_ms);
        } else {
            sit.playing_since = None;
        }
        // The hint: once, after the player had its moment to resume.
        if !sit.hinted && sit.playing_since.is_some_and(|t| now_ms.saturating_sub(t) >= HINT_AFTER_MS) {
            sit.hinted = true;
            step.hint = sit.before.as_ref().and_then(|b| resume_hint(b, &sit.sighting, position_ms));
        }
        let due = sit.watched_ms >= MIN_WATCH_MS
            && (!playing || sit.written_ms.is_none_or(|t| now_ms.saturating_sub(t) >= WRITE_EVERY_MS));
        if due {
            list.record(&sit.sighting, position_ms, now_ms);
            sit.written_ms = Some(now_ms);
            step.changed = true;
        }
        step
    }

    /// The sitting ends (the session went, or another began): kept where it was.
    fn flush(&mut self, list: &mut Watching, now_ms: u64) -> bool {
        match self.sitting.take() {
            Some(sit) if sit.watched_ms >= MIN_WATCH_MS => {
                list.record(&sit.sighting, sit.last_position, now_ms);
                true
            }
            _ => false,
        }
    }

    /// The feature goes off or ASTRA quits: what is going on is kept.
    pub fn stop(&mut self, list: &mut Watching, now_ms: u64) -> bool {
        self.flush(list, now_ms)
    }

    /// The key of what is being watched now, if anything.
    pub fn current(&self) -> Option<&str> {
        self.sitting.as_ref().map(|s| s.sighting.key.as_str())
    }
}

// ---------------------------------------------------------------------------
// «Seguir»: where to go back to.

/// What «Seguir» opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resume {
    /// The service's page for it (its search, or its home page).
    Url(String),
    /// The file, from `start_secs` when its player takes a start time (VLC).
    File { path: String, start_secs: u64, vlc: bool },
    /// Nothing ASTRA can open (a local file whose folder it does not know).
    Nothing,
}

/// Where «Seguir» goes for `e`.
pub fn resume(e: &Entry) -> Resume {
    if e.service == Service::Local {
        return match &e.path {
            // Only a video file is opened again: never a program or a script,
            // whatever the list on disk says.
            Some(path) if is_video_path(path) => Resume::File {
                path: path.clone(),
                // A few seconds before, to pick the thread up again.
                start_secs: (e.position_ms / 1000).saturating_sub(5),
                vlc: e.player.to_ascii_lowercase().contains("vlc"),
            },
            _ => Resume::Nothing,
        };
    }
    match e.service.search(&e.show) {
        Some(url) => Resume::Url(url),
        None => Resume::Nothing,
    }
}

/// VLC's own recent list (`%APPDATA%\vlc\vlc-qt-interface.ini`, section
/// `[RecentsMRL]`, `list=` a comma-separated list of `file:///` addresses):
/// the full path of the file named `file`, if VLC opened it lately.
pub fn vlc_recent_path(ini: &str, file: &str) -> Option<String> {
    let want = name_key(file.rsplit(['\\', '/']).next().unwrap_or(file));
    let mut in_section = false;
    for line in ini.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case("[RecentsMRL]");
            continue;
        }
        if !in_section {
            continue;
        }
        let Some(list) = line.strip_prefix("list=") else { continue };
        for item in list.split(',') {
            let item = item.trim().trim_matches('"');
            let Some(path) = file_url_path(item) else { continue };
            let name = path.rsplit(['\\', '/']).next().unwrap_or(&path);
            let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
            if name_key(name) == want || name_key(stem) == want {
                return Some(path);
            }
        }
    }
    None
}

/// `file:///C:/V%C3%ADdeos/a.mkv` → `C:\Vídeos\a.mkv` (Windows paths only).
fn file_url_path(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file:///")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(if bytes[i] == b'/' { b'\\' } else { bytes[i] });
            i += 1;
        }
    }
    let path = String::from_utf8(out).ok()?;
    // A drive letter: `C:\…`.
    let b = path.as_bytes();
    (b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\').then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(s: &str) -> Option<(Option<u16>, Option<u16>)> {
        find_marker(s).map(|m| (m.season, m.episode))
    }

    #[test]
    fn markers_in_english_spanish_and_catalan() {
        let se = Some((Some(2), Some(5)));
        for s in [
            "S02E05",
            "s2e5",
            "Show S2 E5",
            "Show S2:E5 Title",
            "Show.S02.E05.mkv",
            "show s2 ep5",
            "Show 2x05",
            "Stranger Things T2 E5",
            "Stranger Things: T2:E5 «Dig Dug»",
            "T2 · E5",
            "T2E5",
            "Temporada 2: Episodio 5",
            "Temporada 2, episodio 5",
            "Temp. 2 Ep. 5",
            "Temporada 2, Episodi 5",
            "Season 2 Episode 5",
            "Season 2, Episode 5",
            "Season 2: Ep. 5",
            "T2 Cap. 5",
            "TEMPORADA 2 CAPÍTULO 5",
            "Temporada 2 · Capítol 5",
        ] {
            assert_eq!(m(s), se, "{s}");
        }
        assert_eq!(m("Episodio 7: La huida"), Some((None, Some(7))));
        assert_eq!(m("Capítol 12"), Some((None, Some(12))));
        assert_eq!(m("Frieren E5 - Phantoms of the Dead"), Some((None, Some(5))));
        assert_eq!(m("Episode 1071"), Some((None, Some(1071))));
        assert_eq!(m("The Boys - Season 4"), Some((Some(4), None)));
        assert_eq!(m("Ver The Boys - Temporada 4"), Some((Some(4), None)));
    }

    #[test]
    fn titles_that_only_look_like_markers() {
        for s in [
            "Movie.1920x1080.mkv",
            "Blade Runner 2049",
            "Apollo 13",
            "Ocean's 11",
            "Star Wars: Episode IV - A New Hope",
            "E.T. the Extra-Terrestrial",
            "Se7en",
            "S.W.A.T.",
            "x264",
            "Temporada alta",
            "Twister 1996 x265 10bit",
            "Ese 5 de mayo",
        ] {
            assert_eq!(m(s), None, "{s}");
        }
    }

    #[test]
    fn split_gives_the_name_and_the_episode_title() {
        let (show, m, title) = split_marker("Stranger Things: T4:E1 \"El Club Fuego Infernal\"").unwrap();
        assert_eq!(
            (show.as_str(), m.season, m.episode, title.as_str()),
            ("Stranger Things", Some(4), Some(1), "El Club Fuego Infernal")
        );
        let (show, _, title) = split_marker("La casa de papel · Temporada 3: Episodio 2 — Aikido").unwrap();
        assert_eq!((show.as_str(), title.as_str()), ("La casa de papel", "Aikido"));
    }

    #[test]
    fn file_names_of_episodes_films_and_anime() {
        let f = parse_file_name("The.Bear.S03E04.Violet.1080p.WEB-DL.DDP5.1.H.264-GRP.mkv").unwrap();
        assert_eq!(f.name, "The Bear");
        assert_eq!((f.season, f.episode), (Some(3), Some(4)));
        assert_eq!(f.episode_title.as_deref(), Some("Violet"));

        let f = parse_file_name(r"D:\Series\Dark\Dark.S01E01.1080p.NF.WEB-DL.mkv").unwrap();
        assert_eq!(
            (f.name.as_str(), f.season, f.episode, f.episode_title),
            ("Dark", Some(1), Some(1), None)
        );

        let f = parse_file_name("Mr. Robot - 2x05 - eps2.3_logic-b0mb.hc.mkv").unwrap();
        assert_eq!((f.name.as_str(), f.season, f.episode), ("Mr. Robot", Some(2), Some(5)));

        let f = parse_file_name("Breaking_Bad_S05E14_Ozymandias_720p.mp4").unwrap();
        assert_eq!(
            (f.name.as_str(), f.episode_title.as_deref()),
            ("Breaking Bad", Some("Ozymandias"))
        );

        let f = parse_file_name("Dune.Part.Two.2024.2160p.UHD.BluRay.x265-GRP.mkv").unwrap();
        assert_eq!((f.name.as_str(), f.year, f.episode), ("Dune Part Two", Some(2024), None));

        let f = parse_file_name("El laberinto del fauno (2006) [1080p] Castellano.mkv").unwrap();
        assert_eq!((f.name.as_str(), f.year), ("El laberinto del fauno", Some(2006)));

        let f = parse_file_name("[SubsPlease] Sousou no Frieren - 05 (1080p) [A1B2C3D4].mkv").unwrap();
        assert_eq!((f.name.as_str(), f.season, f.episode), ("Sousou no Frieren", None, Some(5)));

        let f = parse_file_name("La Casa de Papel 3x02 Castellano.avi").unwrap();
        assert_eq!((f.name.as_str(), f.season, f.episode), ("La Casa de Papel", Some(3), Some(2)));

        // 2049 is the film's name, not its year.
        let f = parse_file_name("Blade.Runner.2049.2017.1080p.mkv").unwrap();
        assert_eq!((f.name.as_str(), f.year), ("Blade Runner 2049", Some(2017)));
        assert!(parse_file_name(".mkv").is_none());
    }

    #[test]
    fn sources_from_app_ids() {
        assert_eq!(source("Chrome"), Some(Source::Browser));
        assert_eq!(source("MSEdge"), Some(Source::Browser));
        assert_eq!(source("308046B0AF4A39CB"), Some(Source::Browser));
        assert_eq!(
            source("4DF9E0F8.Netflix_mcm4njqhnhss8!Netflix.App"),
            Some(Source::App(Service::Netflix))
        );
        assert_eq!(
            source("AmazonVideo.PrimeVideo_pwbj9vvecjh7j!App"),
            Some(Source::App(Service::PrimeVideo))
        );
        assert_eq!(
            source("Disney.37853FC22B2CE_6rarf9sa4v8jt!App"),
            Some(Source::App(Service::DisneyPlus))
        );
        assert_eq!(source("VideoLAN.VLC"), Some(Source::Player));
        assert_eq!(source(r"C:\Program Files\mpv\mpv.exe"), Some(Source::Player));
        assert_eq!(
            source("Microsoft.ZuneVideo_8wekyb3d8bbwe!Microsoft.ZuneVideo"),
            Some(Source::Player)
        );
        assert_eq!(source("Spotify.exe"), None);
        assert_eq!(source("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"), None);
        assert_eq!(
            browser_exes("F0DC299D809B9700"),
            &["firefox.exe", "zen.exe", "librewolf.exe", "floorp.exe", "waterfox.exe"]
        );
        assert_eq!(browser_exes("Chrome"), &["chrome.exe"]);
    }

    #[test]
    fn browser_names_come_off_window_titles() {
        assert_eq!(strip_browser("Andor | Disney+ - Google Chrome"), "Andor | Disney+");
        assert_eq!(strip_browser("Netflix - Microsoft Edge"), "Netflix");
        assert_eq!(
            strip_browser("Dark | Netflix and 3 more pages - Work - Microsoft Edge"),
            "Dark | Netflix"
        );
        assert_eq!(
            strip_browser("Lo-fi beats - YouTube — Mozilla Firefox"),
            "Lo-fi beats - YouTube"
        );
        assert_eq!(
            strip_browser("Frieren - Watch on Crunchyroll — Zen Browser"),
            "Frieren - Watch on Crunchyroll"
        );
        assert_eq!(strip_browser("Nothing to strip"), "Nothing to strip");
    }

    #[test]
    fn services_from_tab_titles() {
        assert_eq!(split_service("Netflix"), Some((Service::Netflix, String::new())));
        assert_eq!(split_service("Dark | Netflix"), Some((Service::Netflix, "Dark".into())));
        assert_eq!(
            split_service("Ver Andor | Disney+"),
            Some((Service::DisneyPlus, "Andor".into()))
        );
        assert_eq!(
            split_service("Prime Video: The Boys - Season 4"),
            Some((Service::PrimeVideo, "The Boys - Season 4".into()))
        );
        assert_eq!(
            split_service("Watch The Boys - Season 4 | Prime Video"),
            Some((Service::PrimeVideo, "The Boys - Season 4".into()))
        );
        assert_eq!(
            split_service("The Last of Us • Max"),
            Some((Service::Max, "The Last of Us".into()))
        );
        assert_eq!(
            split_service("The Last of Us | HBO Max"),
            Some((Service::Max, "The Last of Us".into()))
        );
        assert_eq!(
            split_service("Frieren E5 - Watch on Crunchyroll"),
            Some((Service::Crunchyroll, "Frieren E5".into()))
        );
        assert_eq!(
            split_service("Severance — Apple TV+"),
            Some((Service::AppleTv, "Severance".into()))
        );
        assert_eq!(
            split_service("Cómo hacer pan - YouTube"),
            Some((Service::YouTube, "Cómo hacer pan".into()))
        );
        assert_eq!(split_service("ibai - Twitch"), Some((Service::Twitch, "ibai".into())));
        assert_eq!(
            split_service("Rapa | Movistar Plus+"),
            Some((Service::MovistarPlus, "Rapa".into()))
        );
        assert_eq!(split_service("Mad Max: Fury Road"), None);
        assert_eq!(split_service("Netflix y la industria"), None);
    }

    const MIN: u64 = 60_000;

    fn seen<'a>(app_id: &'a str, title: &'a str, artist: &'a str, dur: u64, windows: &'a [String]) -> Seen<'a> {
        Seen {
            app_id,
            app: "Chrome",
            title,
            artist,
            album: "",
            duration_ms: Some(dur),
            windows,
        }
    }

    #[test]
    fn netflix_player_page_says_nothing_alone() {
        // Chromium's fallback: the tab's title, «Netflix», and no window says more.
        let w = vec!["Netflix - Google Chrome".to_string()];
        assert_eq!(sight(&seen("Chrome", "Netflix", "", 50 * MIN, &w), false), None);
        // Incognito: the placeholder.
        assert_eq!(
            sight(&seen("Chrome", "A site is playing media", "", 50 * MIN, &[]), false),
            None
        );
    }

    #[test]
    fn netflix_with_metadata() {
        // Should Netflix set metadata: the show with the marker, the episode as title.
        let w = vec!["Netflix - Google Chrome".to_string()];
        let s = sight(
            &seen("Chrome", "El Club Fuego Infernal", "Stranger Things T4:E1", 78 * MIN, &w),
            false,
        )
        .unwrap();
        assert_eq!(
            (s.service, s.kind, s.show.as_str()),
            (Service::Netflix, Kind::Series, "Stranger Things")
        );
        assert_eq!(
            (s.season, s.episode, s.episode_title.as_deref()),
            (Some(4), Some(1), Some("El Club Fuego Infernal"))
        );
        // All in the title.
        let s = sight(&seen("MSEdge", "Dark: S1:E3 \"Past and Present\"", "", 45 * MIN, &w), false).unwrap();
        assert_eq!(
            (s.show.as_str(), s.episode_title.as_deref()),
            ("Dark", Some("Past and Present"))
        );
    }

    #[test]
    fn disney_prime_and_max_tab_titles() {
        let s = sight(&seen("Chrome", "Ver Andor | Disney+", "", 48 * MIN, &[]), false).unwrap();
        assert_eq!(
            (s.service, s.show.as_str(), s.kind),
            (Service::DisneyPlus, "Andor", Kind::Other)
        );
        let s = sight(
            &seen("MSEdge", "Prime Video: The Boys - Temporada 4", "", 62 * MIN, &[]),
            false,
        )
        .unwrap();
        assert_eq!(
            (s.service, s.show.as_str(), s.season, s.episode),
            (Service::PrimeVideo, "The Boys", Some(4), None)
        );
        assert_eq!(s.kind, Kind::Series);
        let s = sight(&seen("308046B0AF4A39CB", "Dune: Part Two • Max", "", 166 * MIN, &[]), false).unwrap();
        assert_eq!(
            (s.service, s.show.as_str(), s.kind),
            (Service::Max, "Dune: Part Two", Kind::Film)
        );
    }

    #[test]
    fn a_window_names_the_service_of_a_session_with_its_own_title() {
        let w = vec![
            "Bandeja de entrada - Gmail - Google Chrome".to_string(),
            "Andor: T2:E3 «Harvest» | Disney+ - Google Chrome".to_string(),
        ];
        let s = sight(&seen("Chrome", "Andor: T2:E3 «Harvest»", "", 50 * MIN, &w), false).unwrap();
        assert_eq!(
            (s.service, s.show.as_str(), s.season, s.episode),
            (Service::DisneyPlus, "Andor", Some(2), Some(3))
        );
        // A profile's name after the tab's.
        let p = vec!["Andor: T2:E3 «Harvest» | Disney+ - Trabajo - Microsoft Edge".to_string()];
        assert_eq!(
            sight(&seen("MSEdge", "Andor: T2:E3 «Harvest»", "", 50 * MIN, &p), false)
                .unwrap()
                .service,
            Service::DisneyPlus
        );
        // A Netflix player page in front and a plain video behind: not Netflix.
        let n = vec!["Netflix - Google Chrome".to_string()];
        assert_eq!(
            sight(&seen("Chrome", "Some video", "Some channel", 50 * MIN, &n), false),
            None
        );
        // No window has it: unknown site, nothing kept.
        assert_eq!(sight(&seen("Chrome", "Some video", "", 50 * MIN, &w[..1]), false), None);
    }

    #[test]
    fn youtube_only_when_asked_and_never_live() {
        let w = vec!["Cómo hacer pan de masa madre - YouTube - Google Chrome".to_string()];
        let s = seen("Chrome", "Cómo hacer pan de masa madre", "Recetas de Ana", 24 * MIN, &w);
        assert_eq!(sight(&s, false), None);
        let v = sight(&s, true).unwrap();
        assert_eq!(
            (v.kind, v.service, v.channel.as_deref()),
            (Kind::Video, Service::YouTube, Some("Recetas de Ana"))
        );
        assert!(v.key.starts_with("yt:"));
        // A live stream reports no length.
        let mut live = s.clone();
        live.duration_ms = None;
        assert_eq!(sight(&live, true), None);
        // Twitch: never.
        assert_eq!(sight(&seen("Chrome", "ibai - Twitch", "", 300 * MIN, &[]), true), None);
        // A short (under three minutes): never.
        assert_eq!(sight(&seen("Chrome", "Short - YouTube", "x", 50_000, &[]), true), None);
    }

    #[test]
    fn crunchyroll_and_apps() {
        let s = sight(
            &seen(
                "Chrome",
                "Frieren E5 - Phantoms of the Dead - Watch on Crunchyroll",
                "",
                24 * MIN,
                &[],
            ),
            false,
        )
        .unwrap();
        assert_eq!(
            (s.service, s.show.as_str(), s.episode, s.episode_title.as_deref()),
            (Service::Crunchyroll, "Frieren", Some(5), Some("Phantoms of the Dead"))
        );
        let mut app = seen(
            "4DF9E0F8.Netflix_mcm4njqhnhss8!Netflix.App",
            "Wednesday",
            "T1:E2",
            50 * MIN,
            &[],
        );
        app.app = "Netflix";
        let s = sight(&app, false).unwrap();
        assert_eq!(
            (s.service, s.show.as_str(), s.season, s.episode),
            (Service::Netflix, "Wednesday", Some(1), Some(2))
        );
    }

    #[test]
    fn local_files_and_not_songs() {
        let mut s = seen("VideoLAN.VLC", "The.Bear.S03E04.Violet.1080p.WEB-DL.mkv", "", 34 * MIN, &[]);
        s.app = "VLC";
        let v = sight(&s, false).unwrap();
        assert_eq!(
            (v.service, v.kind, v.show.as_str(), v.season, v.episode),
            (Service::Local, Kind::Series, "The Bear", Some(3), Some(4))
        );
        assert_eq!(v.file.as_deref(), Some("The.Bear.S03E04.Violet.1080p.WEB-DL.mkv"));
        // A film by its file.
        let f = sight(
            &seen("VideoLAN.VLC", "Dune.Part.Two.2024.2160p.mkv", "", 166 * MIN, &[]),
            false,
        )
        .unwrap();
        assert_eq!((f.kind, f.show.as_str()), (Kind::Film, "Dune Part Two"));
        // A phone clip: not kept.
        assert_eq!(
            sight(&seen("VideoLAN.VLC", "VID_20261201_181500.mp4", "", 4 * MIN, &[]), false),
            None
        );
        // A song in Media Player (tags, an artist): not video.
        assert_eq!(
            sight(
                &seen(
                    "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
                    "Bohemian Rhapsody",
                    "Queen",
                    6 * MIN,
                    &[]
                ),
                false
            ),
            None
        );
        // Spotify: never.
        assert_eq!(sight(&seen("Spotify.exe", "S02E05 podcast", "", 60 * MIN, &[]), false), None);
    }

    fn sighting(show: &str, s: Option<u16>, e: Option<u16>, dur: u64) -> Sighting {
        Sighting {
            key: name_key(show),
            kind: if e.is_some() { Kind::Series } else { Kind::Film },
            show: show.into(),
            season: s,
            episode: e,
            episode_title: None,
            channel: None,
            service: Service::Netflix,
            player: "Chrome".into(),
            file: None,
            duration_ms: dur,
        }
    }

    #[test]
    fn records_merge_finish_and_say_whats_next() {
        let mut w = Watching::default();
        let s = sighting("Dark", Some(1), Some(3), 50 * MIN);
        w.record(&s, 20 * MIN, 1_000);
        assert_eq!(w.entries.len(), 1);
        assert_eq!((w.entries[0].position_ms, w.entries[0].finished), (20 * MIN, false));
        assert_eq!(w.entries[0].next(), None);
        w.record(&s, 46 * MIN, 2_000);
        assert!(w.entries[0].finished);
        assert_eq!(w.entries[0].next(), Some((Some(1), 4)));
        // The next episode replaces it.
        w.record(&sighting("Dark", Some(1), Some(4), 52 * MIN), 3 * MIN, 3_000);
        assert_eq!(
            (w.entries.len(), w.entries[0].episode, w.entries[0].finished),
            (1, Some(4), false)
        );
        // A film seen to the end leaves the list.
        let film = sighting("Dune", None, None, 155 * MIN);
        w.record(&film, 30 * MIN, 4_000);
        assert_eq!(w.entries.len(), 2);
        w.record(&film, 150 * MIN, 5_000);
        assert_eq!(w.entries.len(), 1);
        // Newest first.
        w.record(&sighting("Andor", Some(2), Some(1), 50 * MIN), 5 * MIN, 6_000);
        assert_eq!(w.shown(false)[0].show, "Andor");
        assert!(w.remove("andor"));
        assert!(!w.remove("andor"));
    }

    #[test]
    fn a_sighting_without_episode_keeps_the_one_known() {
        let mut w = Watching::default();
        let mut s = sighting("Dark", Some(2), Some(5), 50 * MIN);
        s.episode_title = Some("Lost and Found".into());
        w.record(&s, 10 * MIN, 1);
        let mut plain = sighting("Dark", None, None, 50 * MIN);
        plain.kind = Kind::Other;
        w.record(&plain, 12 * MIN, 2);
        let e = &w.entries[0];
        assert_eq!(
            (e.season, e.episode, e.kind, e.episode_title.as_deref()),
            (Some(2), Some(5), Kind::Series, Some("Lost and Found"))
        );
        assert_eq!(e.position_ms, 12 * MIN);
    }

    #[test]
    fn the_list_keeps_fifty_newest() {
        let mut w = Watching::default();
        for i in 0..60u64 {
            w.record(&sighting(&format!("Show {i}"), Some(1), Some(1), 40 * MIN), MIN, i);
        }
        assert_eq!(w.entries.len(), MAX_ENTRIES);
        assert!(w.get("show 0").is_none());
        assert!(w.get("show 59").is_some());
    }

    #[test]
    fn youtube_hidden_unless_asked() {
        let mut w = Watching::default();
        let mut v = sighting("Pan", None, None, 20 * MIN);
        v.kind = Kind::Video;
        v.key = "yt:ana:pan".into();
        w.record(&v, 5 * MIN, 1);
        assert!(w.shown(false).is_empty());
        assert_eq!(w.shown(true).len(), 1);
    }

    fn entry(show: &str, s: Option<u16>, e: Option<u16>, pos: u64, dur: u64) -> Entry {
        let mut w = Watching::default();
        w.record(&sighting(show, s, e, dur), pos, 1);
        w.entries.remove(0)
    }

    #[test]
    fn hint_only_when_the_player_did_not_resume() {
        let saved = entry("Dark", Some(2), Some(5), 31 * MIN + 20_000, 50 * MIN);
        let now = sighting("Dark", Some(2), Some(5), 50 * MIN);
        // From the start: the hint.
        let h = resume_hint(&saved, &now, 6_000).unwrap();
        assert_eq!((h.season, h.episode, h.position_ms), (Some(2), Some(5), 31 * MIN + 20_000));
        // The player went back there by itself: none.
        assert_eq!(resume_hint(&saved, &now, 31 * MIN + 26_000), None);
        // An earlier episode: the hint; a later one: none.
        assert!(resume_hint(&saved, &sighting("Dark", Some(1), Some(8), 50 * MIN), 6_000).is_some());
        assert!(resume_hint(&saved, &sighting("Dark", Some(2), Some(6), 50 * MIN), 6_000).is_none());
        // Another show: none. Left in its first minute: none.
        assert!(resume_hint(&saved, &sighting("Andor", Some(2), Some(5), 50 * MIN), 6_000).is_none());
        let early = entry("Dark", Some(2), Some(5), 40_000, 50 * MIN);
        assert!(resume_hint(&early, &now, 6_000).is_none());
        // A film by its length.
        let film = entry("Dune", None, None, 80 * MIN, 155 * MIN);
        assert!(resume_hint(&film, &sighting("Dune", None, None, 155 * MIN), 10_000).is_some());
    }

    #[test]
    fn a_sitting_is_kept_after_two_minutes_and_hints_once() {
        let mut w = Watching::default();
        w.record(&sighting("Dark", Some(2), Some(5), 50 * MIN), 31 * MIN, 1);
        let mut t = Tracker::default();
        let s = sighting("Dark", Some(2), Some(5), 50 * MIN);
        let t0 = 1_000_000;
        // Starts from 0: nothing yet.
        assert_eq!(t.look(&mut w, Some(s.clone()), 0, true, t0), Step::default());
        // Six seconds in, still near 0: the hint, once.
        let step = t.look(&mut w, Some(s.clone()), 6_000, true, t0 + 6_000);
        assert!(step.hint.is_some());
        assert!(t.look(&mut w, Some(s.clone()), 9_000, true, t0 + 9_000).hint.is_none());
        // Not written before two minutes watched: the old place stays.
        assert_eq!(w.get("dark").unwrap().position_ms, 31 * MIN);
        let mut now = t0 + 9_000;
        let mut pos = 9_000;
        let mut changed = false;
        while now < t0 + 3 * MIN {
            now += 15_000;
            pos += 15_000;
            changed |= t.look(&mut w, Some(s.clone()), pos, true, now).changed;
        }
        assert!(changed);
        assert_eq!(w.get("dark").unwrap().position_ms, pos);
        // The session ends: written where it was.
        assert!(t.look(&mut w, None, 0, false, now + 1_000).changed);
        assert_eq!(t.current(), None);
    }

    #[test]
    fn a_trailer_or_a_pause_never_counts() {
        let mut w = Watching::default();
        let mut t = Tracker::default();
        let s = sighting("Trailer", None, None, 90 * MIN);
        let t0 = 5_000;
        // Paused all along: never watched.
        for i in 0..20 {
            t.look(&mut w, Some(s.clone()), 0, false, t0 + i * 15_000);
        }
        assert!(!t.look(&mut w, None, 0, false, t0 + 400_000).changed);
        // Thirty seconds played, then gone.
        t.look(&mut w, Some(s.clone()), 0, true, t0);
        t.look(&mut w, Some(s.clone()), 30_000, true, t0 + 30_000);
        assert!(!t.look(&mut w, None, 0, false, t0 + 31_000).changed);
        assert!(w.entries.is_empty());
        // A sleep between two looks counts as one step at most.
        t.look(&mut w, Some(s.clone()), 0, true, t0);
        t.look(&mut w, Some(s.clone()), 0, true, t0 + 1);
        t.look(&mut w, Some(s.clone()), 0, true, t0 + 3_600_000);
        assert!(w.entries.is_empty());
    }

    #[test]
    fn the_position_runs_while_it_plays() {
        assert_eq!(position_now(Some(60_000), Some(1_000), true, Some(100_000), 11_000), 70_000);
        assert_eq!(position_now(Some(60_000), Some(1_000), false, Some(100_000), 11_000), 60_000);
        assert_eq!(position_now(Some(95_000), Some(1_000), true, Some(100_000), 60_000), 100_000);
        assert_eq!(position_now(None, None, true, None, 5), 0);
        // A clock behind the report: no going back.
        assert_eq!(position_now(Some(5_000), Some(9_000), true, None, 1_000), 5_000);
    }

    #[test]
    fn resume_opens_the_service_or_the_file() {
        let e = entry("Stranger Things", Some(4), Some(1), 10 * MIN, 78 * MIN);
        assert_eq!(
            resume(&e),
            Resume::Url("https://www.netflix.com/search?q=Stranger%20Things".into())
        );
        let mut d = e.clone();
        d.service = Service::DisneyPlus;
        assert_eq!(resume(&d), Resume::Url("https://www.disneyplus.com/".into()));
        let mut local = e.clone();
        local.service = Service::Local;
        local.player = "VLC".into();
        assert_eq!(resume(&local), Resume::Nothing);
        local.path = Some(r"D:\Series\ST\ST.S04E01.mkv".into());
        assert_eq!(
            resume(&local),
            Resume::File {
                path: r"D:\Series\ST\ST.S04E01.mkv".into(),
                start_secs: 595,
                vlc: true
            }
        );
        // Never a program or a script, whatever the list on disk says.
        for bad in [r"C:\Windows\System32\calc.exe", r"D:\x.bat", r"D:\video.mkv.lnk", r"D:\noext"] {
            local.path = Some(bad.into());
            assert_eq!(resume(&local), Resume::Nothing, "{bad}");
        }
        assert_eq!(
            Service::YouTube.search("pan & vino").as_deref(),
            Some("https://www.youtube.com/results?search_query=pan%20%26%20vino")
        );
    }

    #[test]
    fn vlc_recent_list_gives_the_path() {
        let ini = "[General]\nfoo=1\n\n[RecentsMRL]\nlist=file:///D:/Series/The%20Bear/The.Bear.S03E04.Violet.1080p.mkv, file:///C:/Users/jose/V%C3%ADdeos/Dune.Part.Two.2024.mkv\ntimes=0, 125000\n";
        assert_eq!(
            vlc_recent_path(ini, "The.Bear.S03E04.Violet.1080p.mkv").as_deref(),
            Some(r"D:\Series\The Bear\The.Bear.S03E04.Violet.1080p.mkv")
        );
        assert_eq!(
            vlc_recent_path(ini, "Dune.Part.Two.2024").as_deref(),
            Some(r"C:\Users\jose\Vídeos\Dune.Part.Two.2024.mkv")
        );
        assert_eq!(vlc_recent_path(ini, "Other.mkv"), None);
        assert_eq!(
            vlc_recent_path("[RecentsMRL]\nlist=http://example.com/a.mkv\n", "a.mkv"),
            None
        );
    }

    #[test]
    fn loading_drops_nonsense_and_duplicates() {
        let mut a = entry("Dark", Some(1), Some(1), 5 * MIN, 50 * MIN);
        a.position_ms = 99 * MIN;
        let mut b = a.clone();
        b.updated_ms = 0;
        let mut zero = a.clone();
        zero.key = "x".into();
        zero.duration_ms = 0;
        let w = Watching {
            entries: vec![b, a, zero],
        }
        .sanitized();
        assert_eq!(w.entries.len(), 1);
        assert_eq!(w.entries[0].position_ms, 50 * MIN);
        let old: Watching = serde_json::from_str(r#"{"entries":[{"key":"k","kind":"film","show":"K","service":"netflix","positionMs":1,"durationMs":2,"updatedMs":3}]}"#).unwrap();
        assert_eq!(old.entries[0].episode, None);
    }
}
