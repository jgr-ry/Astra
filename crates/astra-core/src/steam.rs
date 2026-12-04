//! Steam, from its own files: what it is downloading or updating (each game's
//! `steamapps/appmanifest_<id>.acf`, in every library of
//! `steamapps/libraryfolders.vdf`), how fast, when it is ready to play, and
//! for how long a game was played (Steam's `RunningAppID`, read by the
//! platform). No account, no web: all on disk.
//!
//! Steam writes those files in its own "KeyValues" text: quoted keys and
//! values, `{ … }` for groups, `//` comments.

use std::collections::{BTreeMap, VecDeque};

/// A KeyValues value: a string, or a group of named values (in order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kv {
    Str(String),
    Group(Vec<(String, Kv)>),
}

impl Kv {
    /// The value under `key` (case aside, as Steam does), in a group.
    pub fn get(&self, key: &str) -> Option<&Kv> {
        match self {
            Kv::Group(items) => items.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            Kv::Str(_) => None,
        }
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Kv::Str(s) => Some(s),
            Kv::Group(_) => None,
        }
    }

    pub fn num(&self, key: &str) -> Option<u64> {
        self.str(key)?.trim().parse().ok()
    }

    pub fn items(&self) -> &[(String, Kv)] {
        match self {
            Kv::Group(items) => items,
            Kv::Str(_) => &[],
        }
    }
}

/// Reads KeyValues text: the whole file as one group. None when it is not
/// well formed (a quote or a brace left open, a key without value).
pub fn parse(text: &str) -> Option<Kv> {
    let tokens = tokenize(text)?;
    let mut at = 0;
    let group = group(&tokens, &mut at, 0)?;
    (at == tokens.len()).then_some(Kv::Group(group))
}

#[derive(Debug, PartialEq)]
enum Token {
    Text(String),
    Open,
    Close,
}

fn tokenize(text: &str) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => out.push(Token::Open),
            '}' => out.push(Token::Close),
            '"' => {
                let mut s = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            other => s.push(other),
                        },
                        other => s.push(other),
                    }
                }
                out.push(Token::Text(s));
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            c if c.is_whitespace() => {}
            // An unquoted word (old files): up to a space or a brace.
            c => {
                let mut s = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || n == '{' || n == '}' || n == '"' {
                        break;
                    }
                    s.push(n);
                    chars.next();
                }
                out.push(Token::Text(s));
            }
        }
    }
    Some(out)
}

fn group(tokens: &[Token], at: &mut usize, depth: usize) -> Option<Vec<(String, Kv)>> {
    if depth > 32 {
        return None;
    }
    let mut items = Vec::new();
    while *at < tokens.len() {
        match &tokens[*at] {
            Token::Close => return (depth > 0).then_some(items),
            Token::Open => return None,
            Token::Text(key) => {
                *at += 1;
                match tokens.get(*at)? {
                    Token::Text(value) => {
                        items.push((key.clone(), Kv::Str(value.clone())));
                        *at += 1;
                    }
                    Token::Open => {
                        *at += 1;
                        let inner = group(tokens, at, depth + 1)?;
                        // The closing brace.
                        if tokens.get(*at) != Some(&Token::Close) {
                            return None;
                        }
                        *at += 1;
                        items.push((key.clone(), Kv::Group(inner)));
                    }
                    Token::Close => return None,
                }
            }
        }
    }
    (depth == 0).then_some(items)
}

/// The libraries listed in `libraryfolders.vdf` (both its formats: groups
/// with a `path`, or the older numbered paths).
pub fn library_paths(libraryfolders: &str) -> Vec<String> {
    let Some(root) = parse(libraryfolders) else {
        return Vec::new();
    };
    let Some(list) = root.get("libraryfolders").or_else(|| root.get("LibraryFolders")) else {
        return Vec::new();
    };
    list.items()
        .iter()
        .filter(|(k, _)| k.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|(_, v)| match v {
            Kv::Str(path) => Some(path.clone()),
            Kv::Group(_) => v.str("path").map(str::to_string),
        })
        .map(|p| p.replace("\\\\", "\\"))
        .collect()
}

/// StateFlags bits Steam writes in a manifest.
pub mod flags {
    pub const UPDATE_REQUIRED: u32 = 2;
    pub const FULLY_INSTALLED: u32 = 4;
    pub const UPDATE_RUNNING: u32 = 256;
    pub const UPDATE_PAUSED: u32 = 512;
    pub const UPDATE_STARTED: u32 = 1024;
    pub const PREALLOCATING: u32 = 524_288;
    pub const DOWNLOADING: u32 = 1_048_576;
    pub const STAGING: u32 = 2_097_152;
    pub const COMMITTING: u32 = 4_194_304;
}

/// One game's manifest (`appmanifest_<id>.acf`): the part that matters here.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Manifest {
    pub app_id: u32,
    pub name: String,
    pub state_flags: u32,
    pub bytes_to_download: u64,
    pub bytes_downloaded: u64,
    pub bytes_to_stage: u64,
    pub bytes_staged: u64,
}

impl Manifest {
    pub fn parse(text: &str) -> Option<Manifest> {
        let root = parse(text)?;
        let s = root.get("AppState")?;
        Some(Manifest {
            app_id: u32::try_from(s.num("appid")?).ok()?,
            name: s.str("name").unwrap_or_default().to_string(),
            state_flags: u32::try_from(s.num("StateFlags").unwrap_or(0)).unwrap_or(0),
            bytes_to_download: s.num("BytesToDownload").unwrap_or(0),
            bytes_downloaded: s.num("BytesDownloaded").unwrap_or(0),
            bytes_to_stage: s.num("BytesToStage").unwrap_or(0),
            bytes_staged: s.num("BytesStaged").unwrap_or(0),
        })
    }

    /// Steam is bringing it in (or up to date) right now; `updating`: Steam
    /// says so elsewhere (the registry's `Updating`).
    pub fn busy(&self, updating: bool) -> bool {
        use flags::*;
        let f = self.state_flags;
        if f & UPDATE_PAUSED != 0 {
            return false;
        }
        updating
            || f & (UPDATE_RUNNING | UPDATE_STARTED | PREALLOCATING | DOWNLOADING | STAGING | COMMITTING) != 0
            || (f & UPDATE_REQUIRED != 0
                && self.bytes_to_download > 0
                && self.bytes_downloaded > 0
                && self.bytes_downloaded < self.bytes_to_download)
    }

    /// Ready to play: fully installed, nothing left to bring in.
    pub fn ready(&self) -> bool {
        self.state_flags & flags::FULLY_INSTALLED != 0 && self.state_flags & flags::UPDATE_REQUIRED == 0
    }

    /// How far along, 0–1: the download, then its staging (the files put in
    /// place), each its half when both are to be done.
    pub fn progress(&self) -> f64 {
        let part = |done: u64, all: u64| {
            if all == 0 {
                1.0
            } else {
                (done as f64 / all as f64).clamp(0.0, 1.0)
            }
        };
        let down = part(self.bytes_downloaded, self.bytes_to_download);
        if self.bytes_to_stage == 0 || self.bytes_to_download == 0 {
            return if self.bytes_to_download == 0 {
                part(self.bytes_staged, self.bytes_to_stage)
            } else {
                down
            };
        }
        down * 0.5 + part(self.bytes_staged, self.bytes_to_stage) * 0.5
    }
}

/// What the island shows of Steam right now.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamDownload {
    pub app_id: u32,
    pub name: String,
    /// 0–1.
    pub progress: f64,
    /// Bytes a second (0 until it can be told).
    pub speed: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// An update (it was installed before), else a new game.
    pub update: bool,
    /// More games in the queue, beyond this one.
    pub more: usize,
}

/// Something worth telling once.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum SteamNews {
    /// A game Steam was bringing in is ready to play.
    Ready { app_id: u32, name: String, update: bool },
    /// A game was played for `minutes` (at least one).
    Played { app_id: u32, name: String, minutes: u64 },
}

/// How long the speed is measured over.
const SPEED_WINDOW_MS: u64 = 8_000;

/// Follows the manifests reading after reading: downloads with their speed,
/// the moment one is ready, and play sessions.
#[derive(Debug, Default)]
pub struct Tracker {
    /// Games seen busy, and whether they were installed before (an update).
    busy: BTreeMap<u32, (String, bool)>,
    /// Games known installed (ready) at the last reading.
    ready: BTreeMap<u32, bool>,
    /// Bytes downloaded per game, by time (ms).
    samples: BTreeMap<u32, VecDeque<(u64, u64)>>,
    /// The game running and since when (ms).
    playing: Option<(u32, u64)>,
    first: bool,
}

impl Tracker {
    pub fn new() -> Self {
        Self {
            first: true,
            ..Self::default()
        }
    }

    /// One reading: every manifest, which ones Steam says are updating, the
    /// game running (0: none) and the time (ms). What is going on now, and
    /// what to tell.
    pub fn read(
        &mut self,
        manifests: &[Manifest],
        updating: &[u32],
        running: u32,
        now_ms: u64,
    ) -> (Option<SteamDownload>, Vec<SteamNews>) {
        let mut news = Vec::new();
        let name_of = |id: u32| {
            manifests
                .iter()
                .find(|m| m.app_id == id)
                .map(|m| m.name.clone())
                .unwrap_or_default()
        };

        // Play sessions.
        match self.playing {
            Some((id, _)) if id == running => {}
            prev => {
                if let Some((id, since)) = prev {
                    let minutes = now_ms.saturating_sub(since) / 60_000;
                    if minutes >= 1 && !self.first {
                        news.push(SteamNews::Played {
                            app_id: id,
                            name: name_of(id),
                            minutes,
                        });
                    }
                }
                self.playing = (running != 0).then_some((running, now_ms));
            }
        }

        // Downloads.
        let mut now_busy: Vec<&Manifest> = manifests.iter().filter(|m| m.busy(updating.contains(&m.app_id))).collect();
        for m in &now_busy {
            let was_ready = self.ready.get(&m.app_id).copied().unwrap_or(false);
            self.busy
                .entry(m.app_id)
                .or_insert_with(|| (m.name.clone(), was_ready || m.state_flags & flags::FULLY_INSTALLED != 0));
            let s = self.samples.entry(m.app_id).or_default();
            if s.back().is_none_or(|&(_, b)| b != m.bytes_downloaded) {
                s.push_back((now_ms, m.bytes_downloaded));
            }
            while s.len() > 2 && s.front().is_some_and(|&(t, _)| now_ms.saturating_sub(t) > SPEED_WINDOW_MS) {
                s.pop_front();
            }
        }
        // Those that stopped being busy: ready (told once), or gone/paused.
        let stopped: Vec<u32> = self
            .busy
            .keys()
            .copied()
            .filter(|id| !now_busy.iter().any(|m| m.app_id == *id))
            .collect();
        for id in stopped {
            let (name, update) = self.busy.remove(&id).unwrap_or_default();
            self.samples.remove(&id);
            if manifests.iter().any(|m| m.app_id == id && m.ready()) {
                news.push(SteamNews::Ready {
                    app_id: id,
                    name,
                    update,
                });
            }
        }
        for m in manifests {
            self.ready.insert(m.app_id, m.ready());
        }
        self.first = false;

        // The one shown: the furthest along of those moving (the one Steam
        // is on), else the first.
        now_busy.sort_by(|a, b| b.bytes_downloaded.cmp(&a.bytes_downloaded).then(a.app_id.cmp(&b.app_id)));
        let more = now_busy.len().saturating_sub(1);
        let shown = now_busy
            .iter()
            .max_by_key(|m| self.speed(m.app_id))
            .copied()
            .or(now_busy.first().copied());
        let download = shown.map(|m| SteamDownload {
            app_id: m.app_id,
            name: m.name.clone(),
            progress: m.progress(),
            speed: self.speed(m.app_id),
            bytes_done: m.bytes_downloaded,
            bytes_total: m.bytes_to_download,
            update: self.busy.get(&m.app_id).is_some_and(|(_, u)| *u),
            more,
        });
        (download, news)
    }

    /// Bytes a second over the last few seconds (0 until two readings differ).
    fn speed(&self, id: u32) -> u64 {
        let Some(s) = self.samples.get(&id) else { return 0 };
        match (s.front(), s.back()) {
            (Some(&(t0, b0)), Some(&(t1, b1))) if t1 > t0 && b1 > b0 => (b1 - b0) * 1000 / (t1 - t0),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDERS: &str = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"228980"		"401363245"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}
"#;

    fn acf(id: u32, name: &str, flags: u32, down: (u64, u64)) -> String {
        format!(
            "\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"{flags}\"\n\t// a comment\n\t\"BytesToDownload\"\t\t\"{}\"\n\t\"BytesDownloaded\"\t\t\"{}\"\n\t\"UserConfig\"\n\t{{\n\t\t\"language\"\t\t\"spanish\"\n\t}}\n}}\n",
            down.1, down.0
        )
    }

    #[test]
    fn reads_steams_files() {
        assert_eq!(
            library_paths(FOLDERS),
            vec!["C:\\Program Files (x86)\\Steam", "D:\\SteamLibrary"]
        );
        // The old format: numbered paths.
        assert_eq!(
            library_paths("\"LibraryFolders\" { \"TimeNextStatsReport\" \"1\" \"1\" \"E:\\\\Games\" }"),
            vec!["E:\\Games"]
        );
        let m = Manifest::parse(&acf(1245620, "ELDEN RING", 1026, (5, 10))).unwrap();
        assert_eq!((m.app_id, m.name.as_str(), m.state_flags), (1245620, "ELDEN RING", 1026));
        assert!((m.progress() - 0.5).abs() < 1e-9);
        assert!(m.busy(false) && !m.ready());
        // Broken text reads as nothing, not as half a game.
        assert_eq!(parse("\"AppState\" { \"appid\" "), None);
        assert_eq!(parse("\"a\" }"), None);
        assert_eq!(Manifest::parse("\"AppState\" { \"name\" \"x\" }"), None);
    }

    #[test]
    fn follows_a_download_to_ready_with_its_speed() {
        let mut t = Tracker::new();
        let installed = Manifest::parse(&acf(10, "Hades", 4, (0, 0))).unwrap();
        let (d, news) = t.read(std::slice::from_ref(&installed), &[], 0, 0);
        assert!(d.is_none() && news.is_empty());
        // An update starts: 100 MB to bring in.
        let mb = 1_048_576;
        let at = |done: u64, f: u32| Manifest {
            state_flags: f,
            bytes_to_download: 100 * mb,
            bytes_downloaded: done * mb,
            ..installed.clone()
        };
        let (d, _) = t.read(&[at(0, 1026)], &[], 0, 1_000);
        let d = d.unwrap();
        assert!(d.update && d.speed == 0 && d.progress == 0.0);
        let (d, _) = t.read(&[at(20, 1026)], &[], 0, 3_000);
        let d = d.unwrap();
        assert_eq!(d.speed, 10 * mb);
        assert!((d.progress - 0.2).abs() < 1e-9);
        // Done: told once.
        let (d, news) = t.read(&[at(100, 4)], &[], 0, 20_000);
        assert!(d.is_none());
        assert_eq!(
            news,
            vec![SteamNews::Ready {
                app_id: 10,
                name: "Hades".into(),
                update: true
            }]
        );
        let (_, news) = t.read(&[at(100, 4)], &[], 0, 22_000);
        assert!(news.is_empty());
    }

    #[test]
    fn a_paused_download_is_not_ready_and_says_nothing() {
        let mut t = Tracker::new();
        let new = Manifest::parse(&acf(20, "Celeste", 1026, (1, 9))).unwrap();
        let (d, _) = t.read(std::slice::from_ref(&new), &[], 0, 0);
        assert!(!d.unwrap().update);
        let paused = Manifest {
            state_flags: 2 | flags::UPDATE_PAUSED,
            ..new
        };
        let (d, news) = t.read(&[paused], &[], 0, 1_000);
        assert!(d.is_none() && news.is_empty());
    }

    #[test]
    fn tells_how_long_a_game_was_played() {
        let mut t = Tracker::new();
        let g = Manifest::parse(&acf(30, "Hollow Knight", 4, (0, 0))).unwrap();
        t.read(std::slice::from_ref(&g), &[], 0, 0);
        t.read(std::slice::from_ref(&g), &[], 30, 1_000);
        let (_, news) = t.read(std::slice::from_ref(&g), &[], 0, 1_000 + 83 * 60_000 + 5_000);
        assert_eq!(
            news,
            vec![SteamNews::Played {
                app_id: 30,
                name: "Hollow Knight".into(),
                minutes: 83
            }]
        );
        // Under a minute: nothing to say.
        t.read(std::slice::from_ref(&g), &[], 30, 10_000_000);
        let (_, news) = t.read(&[g], &[], 0, 10_030_000);
        assert!(news.is_empty());
    }

    #[test]
    fn a_game_already_running_when_astra_starts_is_timed_from_then() {
        let mut t = Tracker::new();
        t.read(&[], &[], 30, 0);
        let (_, news) = t.read(&[], &[], 0, 5 * 60_000);
        assert_eq!(news.len(), 1);
    }
}
