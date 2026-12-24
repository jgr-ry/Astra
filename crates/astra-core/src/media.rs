//! What is playing: the system's current media session (Windows' SMTC), as the
//! core and the UI see it. The platform layer fills it in; nothing here touches
//! Windows, so all of it is testable.

use serde::Serialize;

/// The current media session.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    /// The player's AppUserModelID (`Spotify.exe`, `Microsoft.ZuneMusic_…!Microsoft.ZuneMusic`).
    pub app_id: String,
    /// A short, human name for the player.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub can_toggle: bool,
    pub can_next: bool,
    pub can_previous: bool,
    /// The player lets ASTRA move to another point of the track.
    pub can_seek: bool,
    /// Position when the player last reported it, and the track's length.
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    /// When the player reported `position_ms` (Unix ms). Lets the UI run the
    /// progress bar on its own instead of polling.
    pub updated_at_ms: Option<i64>,
    /// Identifies the artwork: changes when the picture does. 0 = none.
    pub artwork_id: u64,
}

/// The cover art, kept apart from [`MediaInfo`]: it is large and only crosses to
/// the UI when it changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Artwork {
    pub mime: String,
    pub bytes: Vec<u8>,
}

impl Artwork {
    /// A stable id for these bytes (FNV-1a), never 0.
    pub fn id(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in &self.bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h.max(1)
    }
}

/// Commands the UI can send to the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    TogglePlayPause,
    /// Pause (nothing if already paused): AirPods out of the ears.
    Pause,
    /// Play (nothing if already playing): AirPods back in.
    Play,
    Next,
    Previous,
    /// Go to this point of the track (ms from its start).
    Seek(u64),
}

impl MediaCommand {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "toggle" => Some(Self::TogglePlayPause),
            "next" => Some(Self::Next),
            "previous" => Some(Self::Previous),
            _ => None,
        }
    }
}

/// Where to seek for a request from the progress bar: inside the track (a
/// player ignores a point past the end), or nothing when its length is unknown.
pub fn seek_target(requested_ms: u64, duration_ms: Option<u64>) -> Option<u64> {
    let d = duration_ms.filter(|d| *d > 0)?;
    Some(requested_ms.min(d.saturating_sub(1)))
}

/// Windows FILETIME-style ticks (100 ns since 1601) → Unix milliseconds.
/// Players that never set the time report 0 or garbage: `None` then.
pub fn ticks_to_unix_ms(ticks: i64) -> Option<i64> {
    const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
    Some(ticks)
        .filter(|t| *t > UNIX_EPOCH_TICKS)
        .map(|t| (t - UNIX_EPOCH_TICKS) / 10_000)
}

/// 100 ns units → milliseconds; negative or zero durations are "unknown".
pub fn span_to_ms(span: i64) -> Option<u64> {
    (span > 0).then_some((span / 10_000) as u64)
}

/// A short name for the player, from its AppUserModelID (empty when there is none).
pub fn app_name(app_id: &str) -> String {
    let known: &[(&str, &str)] = &[
        ("spotify", "Spotify"),
        ("zunemusic", "Media Player"),
        ("zunevideo", "Movies & TV"),
        ("msedge", "Edge"),
        ("chrome", "Chrome"),
        ("firefox", "Firefox"),
        ("zen", "Zen"),
        ("brave", "Brave"),
        ("opera", "Opera"),
        ("vlc", "VLC"),
        ("itunes", "iTunes"),
        ("applemusic", "Apple Music"),
        ("tidal", "TIDAL"),
        ("deezer", "Deezer"),
        ("foobar2000", "foobar2000"),
        ("musicbee", "MusicBee"),
    ];
    // Firefox-family browsers register under a hash of their install path
    // (`308046B0AF4A39CB`): no name worth showing.
    if app_id.len() >= 12 && app_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return String::new();
    }
    let lower = app_id.to_ascii_lowercase();
    if let Some((_, name)) = known.iter().find(|(k, _)| lower.contains(k)) {
        return (*name).to_string();
    }
    // `Vendor.App_hash!App` → `App`; `C:\…\player.exe` → `player`.
    let tail = app_id.rsplit(['!', '\\', '/']).next().unwrap_or(app_id);
    let tail = tail
        .strip_suffix(".exe")
        .or_else(|| tail.strip_suffix(".EXE"))
        .unwrap_or(tail);
    let tail = tail.rsplit('.').next().unwrap_or(tail);
    if tail.is_empty() {
        app_id.to_string()
    } else {
        tail.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_get_short_names() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(
            app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "Media Player"
        );
        assert_eq!(app_name("MSEdge"), "Edge");
        assert_eq!(app_name("Contoso.Player_abc!Player"), "Player");
        assert_eq!(app_name(r"C:\Tools\tuner.exe"), "tuner");
        assert_eq!(app_name("F0DC299D809B9700"), "");
    }

    #[test]
    fn times_convert_and_reject_nonsense() {
        // 2026-10-05T00:00:00Z
        assert_eq!(ticks_to_unix_ms(134_356_320_000_000_000), Some(1_791_158_400_000));
        assert_eq!(ticks_to_unix_ms(0), None);
        assert_eq!(span_to_ms(2_000_000_000), Some(200_000));
        assert_eq!(span_to_ms(0), None);
    }

    #[test]
    fn artwork_ids_follow_the_bytes() {
        let a = Artwork {
            mime: "image/jpeg".into(),
            bytes: vec![1, 2, 3],
        };
        let b = Artwork {
            mime: "image/jpeg".into(),
            bytes: vec![1, 2, 4],
        };
        assert_ne!(a.id(), b.id());
        assert_eq!(a.id(), a.clone().id());
        assert_ne!(a.id(), 0);
    }

    #[test]
    fn commands_parse() {
        assert_eq!(MediaCommand::parse("toggle"), Some(MediaCommand::TogglePlayPause));
        assert_eq!(MediaCommand::parse("stop"), None);
    }

    #[test]
    fn seeking_stays_inside_the_track() {
        assert_eq!(seek_target(65_000, Some(200_000)), Some(65_000));
        assert_eq!(seek_target(250_000, Some(200_000)), Some(199_999));
        assert_eq!(seek_target(0, Some(200_000)), Some(0));
        assert_eq!(seek_target(5_000, None), None);
        assert_eq!(seek_target(5_000, Some(0)), None);
    }
}
