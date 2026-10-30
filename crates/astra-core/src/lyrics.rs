//! The words of the song that is playing (ADR 0021), from LRCLIB
//! (lrclib.net): a free, keyless catalogue of synced lyrics in LRC
//! (`[mm:ss.xx] a line`). Nothing here touches the network: the app layer
//! asks with the URLs built here and hands the replies back to be read.
//!
//! What leaves the PC is only what names the track: title, artist, album and
//! length. Never where it plays, never the user.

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

/// What names a track to the catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: Option<u64>,
}

impl Track {
    /// The same track reported twice (a pause, a seek) must not be looked
    /// up twice: this is the cache key.
    pub fn key(&self) -> String {
        format!(
            "{}\u{1}{}\u{1}{}\u{1}{}",
            self.title.trim().to_lowercase(),
            self.artist.trim().to_lowercase(),
            self.album.trim().to_lowercase(),
            self.duration_ms.map_or(0, |d| d / 1000)
        )
    }

    /// Something to look up at all: a title.
    pub fn worth_asking(&self) -> bool {
        !self.title.trim().is_empty()
    }
}

/// How far a result's length may be from the track's and still be it.
const DURATION_SLACK_S: i64 = 8;

/// The exact lookup: all four fields, a hit only when they all match.
/// `None` when the track lacks what it needs (an artist).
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
    if let Some(d) = t.duration_ms.filter(|d| *d > 0) {
        url.push_str(&format!("&duration={}", d.div_ceil(1000)));
    }
    Some(url)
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
            .map(|l| Line {
                t: 0,
                text: l.to_string(),
            })
            .collect();
        (!lines.is_empty()).then_some(Lyrics { synced: false, lines })
    }
}

/// The `/api/get` reply: the lyrics, or nothing worth showing.
pub fn parse_get(json: &str) -> Option<Lyrics> {
    serde_json::from_str::<Record>(json).ok()?.lyrics()
}

/// The `/api/search` reply: the result that is this track — the closest
/// length (within a few seconds, when the length is known), synced before
/// plain. Nothing when no result is close enough.
pub fn pick(json: &str, duration_ms: Option<u64>) -> Option<Lyrics> {
    let records: Vec<Record> = serde_json::from_str(json).ok()?;
    let want = duration_ms.filter(|d| *d > 0).map(|d| (d / 1000) as i64);
    let mut best: Option<(i64, bool, Lyrics)> = None;
    for r in &records {
        let Some(l) = r.lyrics() else { continue };
        let gap = match (want, r.duration) {
            (Some(w), Some(d)) => (d.round() as i64 - w).abs(),
            // The track's length is unknown: any result may be it.
            (None, _) => 0,
            // The result's is: it may be a different cut; last resort.
            (Some(_), None) => DURATION_SLACK_S,
        };
        if gap > DURATION_SLACK_S {
            continue;
        }
        let better = match &best {
            None => true,
            Some((g, synced, _)) => (l.synced && !synced) || (l.synced == *synced && gap < *g),
        };
        if better {
            best = Some((gap, l.synced, l));
        }
    }
    best.map(|(_, _, l)| l)
}

/// LRC → lines in time order. A line may carry several times (a chorus);
/// tags like `[ar: …]` and `[offset:…]` are skipped (the offset is applied).
/// Empty timed lines are kept (one per silence): they say "nothing is sung now".
pub fn parse_lrc(src: &str) -> Vec<Line> {
    let mut offset_ms: i64 = 0;
    let mut out: Vec<Line> = Vec::new();
    for raw in src.lines() {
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
                times.push(t);
            } else if let Some(v) = tag.strip_prefix("offset:") {
                offset_ms = v.trim().parse().unwrap_or(0);
            }
        }
        if times.is_empty() {
            continue;
        }
        // Word-level times inside the line (`<00:12.34>`) are dropped.
        let text = strip_word_times(rest);
        for t in times {
            out.push(Line { t, text: text.clone() });
        }
    }
    if offset_ms != 0 {
        for l in &mut out {
            // A positive offset in LRC means the lyrics are ahead: shift them back.
            l.t = (l.t as i64 - offset_ms).max(0) as u64;
        }
    }
    out.sort_by_key(|l| l.t);
    out.dedup();
    // A run of silent lines is one silence.
    out.dedup_by(|b, a| a.text.is_empty() && b.text.is_empty());
    out
}

/// `mm:ss`, `mm:ss.xx`, `mm:ss.xxx`, `h:mm:ss.xx` → ms.
fn parse_time(tag: &str) -> Option<u64> {
    let tag = tag.trim();
    if tag.is_empty() || !tag.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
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
        Some((w, f)) => (w, f),
        None => (sec, ""),
    };
    let s: u64 = whole.trim().parse().ok()?;
    if s >= 60 {
        return None;
    }
    let ms: u64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<u64>().ok()? * 100,
        2 => frac.parse::<u64>().ok()? * 10,
        _ => frac[..3].parse::<u64>().ok()?,
    };
    Some(((hour * 60 + min) * 60 + s) * 1000 + ms)
}

fn strip_word_times(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        let Some(len) = rest[start..].find('>') else { break };
        let inner = &rest[start + 1..start + len];
        if parse_time(inner).is_some() {
            out.push_str(&rest[..start]);
            rest = &rest[start + len + 1..];
        } else {
            out.push_str(&rest[..start + 1]);
            rest = &rest[start + 1..];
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
            artist: String::new(),
            album: String::new(),
            duration_ms: None,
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
          {"id":1,"duration":200.0,"syncedLyrics":"[00:01.00] other cut","plainLyrics":"other cut"},
          {"id":2,"duration":267.0,"syncedLyrics":null,"plainLyrics":"plain close"},
          {"id":3,"duration":265.0,"syncedLyrics":"[00:01.00] synced close","plainLyrics":"synced close"},
          {"id":4,"duration":266.0,"instrumental":true}
        ]"#;
        let l = pick(json, Some(266_000)).unwrap();
        assert!(l.synced);
        assert_eq!(l.lines[0].text, "synced close");
        // Unknown length: the first synced result.
        assert_eq!(pick(json, None).unwrap().lines[0].text, "other cut");
        // Nothing near this length.
        assert_eq!(pick(json, Some(500_000)), None);
        // Only a plain one close enough.
        let plain_only = r#"[{"id":2,"duration":267.0,"syncedLyrics":null,"plainLyrics":"plain close"}]"#;
        assert!(!pick(plain_only, Some(266_000)).unwrap().synced);
        assert_eq!(pick("[]", Some(266_000)), None);
        assert_eq!(pick("{}", Some(266_000)), None);
    }
}
