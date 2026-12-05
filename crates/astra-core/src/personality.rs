//! ASTRA's personality: the modes (Trabajo, Juego, Noche) that change several
//! settings with one touch and put them back exactly with "Normal", and the
//! achievements earned from real use. Pure: the app reads and writes the
//! configuration and the state file.
//!
//! A mode is a set of knobs, each with a fixed effect on an existing setting
//! ("Do not disturb on", "sounds off"…). Switching to a mode first puts back
//! whatever the previous one changed, then remembers the values the new one
//! is about to change and applies it; "Normal" only puts them back.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::{AppearanceConfig, Arrival, FeaturesConfig, GeneralConfig, NotificationsConfig, Theme};

/// The mode on now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// The user's own settings, untouched.
    #[default]
    Normal,
    Work,
    Game,
    Night,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Normal, Mode::Work, Mode::Game, Mode::Night];

    pub fn id(self) -> &'static str {
        match self {
            Mode::Normal => "normal",
            Mode::Work => "work",
            Mode::Game => "game",
            Mode::Night => "night",
        }
    }

    pub fn from_id(id: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.id() == id)
    }
}

/// One thing a mode can change, always the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModeKnob {
    /// Do not disturb on.
    DoNotDisturb,
    /// Hide the drop while a full-screen app is in front.
    HideInFullscreen,
    /// Game mode on (quiet while a game plays full screen).
    GameMode,
    /// No sounds at all.
    Mute,
    /// Sounds low (at most `SOFT_VOLUME`).
    SoftSounds,
    /// Open the panel when an agent finishes.
    AnnounceAgents,
    /// No song lyrics in the island.
    NoLyrics,
    /// A notification opens the drop on it.
    NotificationsOpen,
    /// ASTRA's dark theme.
    DarkTheme,
}

impl ModeKnob {
    pub const ALL: [ModeKnob; 9] = [
        ModeKnob::DoNotDisturb,
        ModeKnob::HideInFullscreen,
        ModeKnob::GameMode,
        ModeKnob::Mute,
        ModeKnob::SoftSounds,
        ModeKnob::AnnounceAgents,
        ModeKnob::NoLyrics,
        ModeKnob::NotificationsOpen,
        ModeKnob::DarkTheme,
    ];
}

/// "Sounds low": the volume goes down to this (never up).
pub const SOFT_VOLUME: u8 = 15;

/// Every setting a mode can touch, read out of the configuration domains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeValues {
    pub do_not_disturb: bool,
    pub hide_in_fullscreen: bool,
    pub game_mode: bool,
    pub sounds: bool,
    pub sound_volume: u8,
    pub announce_agent_finished: bool,
    pub lyrics: bool,
    pub arrival: Arrival,
    pub theme: Theme,
}

impl ModeValues {
    pub fn read(g: &GeneralConfig, f: &FeaturesConfig, n: &NotificationsConfig, a: &AppearanceConfig) -> Self {
        Self {
            do_not_disturb: g.do_not_disturb,
            hide_in_fullscreen: g.hide_in_fullscreen,
            game_mode: g.game_mode,
            sounds: g.sounds,
            sound_volume: g.sound_volume,
            announce_agent_finished: g.announce_agent_finished,
            lyrics: f.lyrics,
            arrival: n.arrival,
            theme: a.theme,
        }
    }

    pub fn write(&self, g: &mut GeneralConfig, f: &mut FeaturesConfig, n: &mut NotificationsConfig, a: &mut AppearanceConfig) {
        self.write_general(g);
        self.write_features(f);
        self.write_notifications(n);
        self.write_appearance(a);
    }

    pub fn write_general(&self, g: &mut GeneralConfig) {
        g.do_not_disturb = self.do_not_disturb;
        g.hide_in_fullscreen = self.hide_in_fullscreen;
        g.game_mode = self.game_mode;
        g.sounds = self.sounds;
        g.sound_volume = self.sound_volume;
        g.announce_agent_finished = self.announce_agent_finished;
    }

    pub fn write_features(&self, f: &mut FeaturesConfig) {
        f.lyrics = self.lyrics;
    }

    pub fn write_notifications(&self, n: &mut NotificationsConfig) {
        n.arrival = self.arrival;
    }

    pub fn write_appearance(&self, a: &mut AppearanceConfig) {
        a.theme = self.theme;
    }
}

/// What a mode changed, as it was before: put back by the next switch. Only
/// the fields the mode touched are set.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ModeSaved {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub do_not_disturb: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_in_fullscreen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_mode: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sounds: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound_volume: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub announce_agent_finished: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lyrics: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrival: Option<Arrival>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
}

impl ModeSaved {
    pub fn is_empty(&self) -> bool {
        *self == ModeSaved::default()
    }
}

/// `knobs` applied to `base`: the new values, and what they replaced.
pub fn apply(knobs: &[ModeKnob], base: ModeValues) -> (ModeValues, ModeSaved) {
    let mut v = base;
    let mut saved = ModeSaved::default();
    for k in knobs {
        match k {
            ModeKnob::DoNotDisturb => {
                saved.do_not_disturb = Some(base.do_not_disturb);
                v.do_not_disturb = true;
            }
            ModeKnob::HideInFullscreen => {
                saved.hide_in_fullscreen = Some(base.hide_in_fullscreen);
                v.hide_in_fullscreen = true;
            }
            ModeKnob::GameMode => {
                saved.game_mode = Some(base.game_mode);
                v.game_mode = true;
            }
            ModeKnob::Mute => {
                saved.sounds = Some(base.sounds);
                v.sounds = false;
            }
            ModeKnob::SoftSounds => {
                saved.sound_volume = Some(base.sound_volume);
                v.sound_volume = base.sound_volume.min(SOFT_VOLUME);
            }
            ModeKnob::AnnounceAgents => {
                saved.announce_agent_finished = Some(base.announce_agent_finished);
                v.announce_agent_finished = true;
            }
            ModeKnob::NoLyrics => {
                saved.lyrics = Some(base.lyrics);
                v.lyrics = false;
            }
            ModeKnob::NotificationsOpen => {
                saved.arrival = Some(base.arrival);
                v.arrival = Arrival::One;
            }
            ModeKnob::DarkTheme => {
                saved.theme = Some(base.theme);
                v.theme = Theme::Dark;
            }
        }
    }
    (v, saved)
}

/// `current` with what `saved` remembers put back.
pub fn restore(current: ModeValues, saved: &ModeSaved) -> ModeValues {
    ModeValues {
        do_not_disturb: saved.do_not_disturb.unwrap_or(current.do_not_disturb),
        hide_in_fullscreen: saved.hide_in_fullscreen.unwrap_or(current.hide_in_fullscreen),
        game_mode: saved.game_mode.unwrap_or(current.game_mode),
        sounds: saved.sounds.unwrap_or(current.sounds),
        sound_volume: saved.sound_volume.unwrap_or(current.sound_volume),
        announce_agent_finished: saved.announce_agent_finished.unwrap_or(current.announce_agent_finished),
        lyrics: saved.lyrics.unwrap_or(current.lyrics),
        arrival: saved.arrival.unwrap_or(current.arrival),
        theme: saved.theme.unwrap_or(current.theme),
    }
}

/// Switches to `target` (`knobs`: what it changes) from wherever things are:
/// the previous mode's changes are put back first, so "Normal" (or any other
/// mode after it) leaves nothing of it behind. Returns the values to write
/// and what to remember for the next switch.
pub fn switch(current: ModeValues, saved: &ModeSaved, target: Mode, knobs: &[ModeKnob]) -> (ModeValues, ModeSaved) {
    let base = restore(current, saved);
    if target == Mode::Normal {
        return (base, ModeSaved::default());
    }
    apply(knobs, base)
}

/// How big the mascot is in the island.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MascotSize {
    Small,
    #[default]
    Normal,
}

// ── Achievements ─────────────────────────────────────────────────────────────

/// One achievement: earned when `counter` reaches `goal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Achievement {
    pub id: &'static str,
    pub counter: &'static str,
    pub goal: u32,
}

const fn a(id: &'static str, counter: &'static str, goal: u32) -> Achievement {
    Achievement { id, counter, goal }
}

/// Every achievement, in the order Settings shows them.
pub const ACHIEVEMENTS: &[Achievement] = &[
    a("firstQuestion", "chat", 1),
    a("chatty", "chat", 25),
    a("firstAgent", "agent", 1),
    a("agentSquad", "agent", 10),
    a("firstPalette", "palette", 1),
    a("palette50", "palette", 50),
    a("noticesTen", "notice", 10),
    a("firstCode", "code", 1),
    a("firstTimer", "timer", 1),
    a("firstNote", "note", 1),
    a("firstShot", "screenshot", 1),
    a("karaoke", "lyrics", 1),
    a("quiet", "dnd", 1),
    a("firstMode", "mode", 1),
    a("nightOwl", "night", 1),
    a("week", DAYS, 7),
];

/// Counted by ASTRA itself (days since the first one), never bumped from outside.
pub const DAYS: &str = "days";

const DAY_MS: i64 = 86_400_000;

/// What the state file keeps: when counting started, each counter (never
/// above the highest goal that uses it) and when each one was earned.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AchievementsState {
    /// The first time ASTRA counted (Unix ms).
    pub since: Option<i64>,
    pub counters: BTreeMap<String, u32>,
    /// Achievement id → when it was earned (Unix ms).
    pub unlocked: BTreeMap<String, i64>,
}

/// What a bump did: whether the file needs saving, and what was just earned.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bumped {
    pub changed: bool,
    pub unlocked: Vec<&'static str>,
}

/// The counters that can be bumped from the drop.
pub fn is_counter(name: &str) -> bool {
    name != DAYS && ACHIEVEMENTS.iter().any(|a| a.counter == name)
}

fn ceiling(counter: &str) -> u32 {
    ACHIEVEMENTS
        .iter()
        .filter(|a| a.counter == counter)
        .map(|a| a.goal)
        .max()
        .unwrap_or(0)
}

impl AchievementsState {
    /// Unknown entries (a newer version's, a hand edit) dropped, counters kept in range.
    pub fn sanitized(mut self) -> Self {
        self.counters.retain(|k, _| ACHIEVEMENTS.iter().any(|a| a.counter == k));
        for (k, v) in self.counters.iter_mut() {
            *v = (*v).min(ceiling(k));
        }
        self.unlocked.retain(|k, _| ACHIEVEMENTS.iter().any(|a| a.id == k));
        self
    }

    fn earn(&mut self, now_ms: i64, out: &mut Bumped) {
        for a in ACHIEVEMENTS {
            if self.unlocked.contains_key(a.id) {
                continue;
            }
            if self.counters.get(a.counter).copied().unwrap_or(0) >= a.goal {
                self.unlocked.insert(a.id.to_string(), now_ms);
                out.unlocked.push(a.id);
                out.changed = true;
            }
        }
    }

    /// One more of `counter`. Once every goal that counts it is reached it
    /// stops counting, so a bump then changes nothing (no write).
    pub fn bump(&mut self, counter: &str, now_ms: i64) -> Bumped {
        let mut out = self.tick(now_ms);
        if !is_counter(counter) {
            return out;
        }
        let top = ceiling(counter);
        let n = self.counters.entry(counter.to_string()).or_insert(0);
        if *n < top {
            *n += 1;
            out.changed = true;
        }
        self.earn(now_ms, &mut out);
        out
    }

    /// Time going by: the day counting started, and how many days since.
    pub fn tick(&mut self, now_ms: i64) -> Bumped {
        let mut out = Bumped::default();
        let since = *self.since.get_or_insert_with(|| {
            out.changed = true;
            now_ms
        });
        let days = u32::try_from(((now_ms - since).max(0)) / DAY_MS)
            .unwrap_or(u32::MAX)
            .min(ceiling(DAYS));
        let n = self.counters.entry(DAYS.to_string()).or_insert(0);
        if days > *n {
            *n = days;
            out.changed = true;
        }
        self.earn(now_ms, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> ModeValues {
        ModeValues::read(
            &GeneralConfig::default(),
            &FeaturesConfig::default(),
            &NotificationsConfig::default(),
            &AppearanceConfig::default(),
        )
    }

    #[test]
    fn a_mode_changes_only_its_knobs_and_normal_puts_everything_back() {
        let before = ModeValues {
            sound_volume: 70,
            theme: Theme::Light,
            arrival: Arrival::Closed,
            ..values()
        };
        let game = [
            ModeKnob::DoNotDisturb,
            ModeKnob::GameMode,
            ModeKnob::Mute,
            ModeKnob::HideInFullscreen,
        ];
        let (on, saved) = switch(before, &ModeSaved::default(), Mode::Game, &game);
        assert!(on.do_not_disturb && on.game_mode && !on.sounds && on.hide_in_fullscreen);
        assert_eq!(on.sound_volume, 70, "untouched");
        assert_eq!(on.theme, Theme::Light, "untouched");
        assert_eq!(saved.do_not_disturb, Some(false));
        assert_eq!(saved.theme, None);
        let (back, left) = switch(on, &saved, Mode::Normal, &[]);
        assert_eq!(back, before);
        assert!(left.is_empty());
    }

    #[test]
    fn switching_from_one_mode_to_another_does_not_keep_the_first() {
        let before = ModeValues {
            sound_volume: 60,
            lyrics: true,
            ..values()
        };
        let work = [ModeKnob::NoLyrics, ModeKnob::AnnounceAgents, ModeKnob::NotificationsOpen];
        let night = [ModeKnob::DarkTheme, ModeKnob::SoftSounds, ModeKnob::DoNotDisturb];
        let (w, saved) = switch(before, &ModeSaved::default(), Mode::Work, &work);
        assert!(!w.lyrics);
        let (n, saved) = switch(w, &saved, Mode::Night, &night);
        assert!(n.lyrics, "work's change is gone");
        assert_eq!(n.sound_volume, SOFT_VOLUME);
        assert_eq!(n.theme, Theme::Dark);
        assert!(n.do_not_disturb);
        let (back, _) = switch(n, &saved, Mode::Normal, &[]);
        assert_eq!(back, before);
    }

    #[test]
    fn soft_sounds_never_turn_the_volume_up_and_the_same_mode_twice_is_harmless() {
        let quiet = ModeValues {
            sound_volume: 5,
            ..values()
        };
        let (v, saved) = switch(quiet, &ModeSaved::default(), Mode::Night, &[ModeKnob::SoftSounds]);
        assert_eq!(v.sound_volume, 5);
        let (again, saved) = switch(v, &saved, Mode::Night, &[ModeKnob::SoftSounds]);
        assert_eq!(again.sound_volume, 5);
        assert_eq!(saved.sound_volume, Some(5), "remembers the user's value, not the mode's");
        let loud = ModeValues {
            sound_volume: 80,
            ..values()
        };
        let (v, saved) = switch(loud, &ModeSaved::default(), Mode::Night, &[ModeKnob::SoftSounds]);
        let (v, saved) = switch(v, &saved, Mode::Night, &[ModeKnob::SoftSounds]);
        assert_eq!(v.sound_volume, SOFT_VOLUME);
        assert_eq!(restore(v, &saved).sound_volume, 80);
    }

    #[test]
    fn values_go_in_and_out_of_the_domains() {
        let mut g = GeneralConfig::default();
        let mut f = FeaturesConfig::default();
        let mut n = NotificationsConfig::default();
        let mut a = AppearanceConfig::default();
        let (v, _) = apply(&ModeKnob::ALL, ModeValues::read(&g, &f, &n, &a));
        v.write(&mut g, &mut f, &mut n, &mut a);
        assert!(g.do_not_disturb && !g.sounds && !f.lyrics);
        assert_eq!(a.theme, Theme::Dark);
        assert_eq!(ModeValues::read(&g, &f, &n, &a), v);
        // What was saved reads back the way it was written (only what was touched).
        let (_, saved) = apply(&[ModeKnob::DarkTheme], values());
        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(json, serde_json::json!({ "theme": "system" }));
        assert_eq!(serde_json::from_value::<ModeSaved>(json).unwrap(), saved);
        assert_eq!(Mode::from_id("game"), Some(Mode::Game));
        assert_eq!(Mode::from_id("party"), None);
    }

    #[test]
    fn achievements_unlock_once_at_their_goal() {
        let mut s = AchievementsState::default();
        let first = s.bump("chat", 1_000);
        assert!(first.changed);
        assert_eq!(first.unlocked, vec!["firstQuestion"]);
        for _ in 0..23 {
            assert!(s.bump("chat", 2_000).unlocked.is_empty());
        }
        assert_eq!(s.bump("chat", 3_000).unlocked, vec!["chatty"]);
        // Every goal reached: nothing more is counted, nothing to save.
        assert_eq!(s.bump("chat", 4_000), Bumped::default());
        assert_eq!(s.counters["chat"], 25);
        assert_eq!(s.unlocked["firstQuestion"], 1_000);
        // Unknown counters and the days are not bumped from outside.
        assert!(!is_counter("days") && !is_counter("hack") && is_counter("palette"));
        assert!(s.bump("hack", 5_000).unlocked.is_empty());
        assert!(!s.counters.contains_key("hack"));
    }

    #[test]
    fn a_week_with_astra_is_counted_from_the_first_day() {
        let mut s = AchievementsState::default();
        assert!(s.tick(0).changed);
        assert!(!s.tick(DAY_MS).unlocked.contains(&"week"));
        assert!(!s.tick(DAY_MS).changed, "the same day again changes nothing");
        let later = s.tick(7 * DAY_MS + 5);
        assert_eq!(later.unlocked, vec!["week"]);
        assert!(!s.tick(30 * DAY_MS).changed, "capped at seven days");
        // A clock gone back does not count backwards.
        let mut t = AchievementsState {
            since: Some(10 * DAY_MS),
            ..Default::default()
        };
        assert!(t.tick(0).unlocked.is_empty());
    }

    #[test]
    fn a_hand_edited_file_is_cleaned() {
        let s: AchievementsState =
            serde_json::from_str(r#"{"since":5,"counters":{"chat":999,"weird":3},"unlocked":{"firstQuestion":7,"fake":1}}"#)
                .unwrap();
        let s = s.sanitized();
        assert_eq!(s.counters.get("chat"), Some(&25));
        assert!(!s.counters.contains_key("weird"));
        assert!(s.unlocked.contains_key("firstQuestion") && !s.unlocked.contains_key("fake"));
        // Ids are unique, and every counter has a goal above zero.
        let mut ids: Vec<_> = ACHIEVEMENTS.iter().map(|a| a.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ACHIEVEMENTS.len());
        assert!(ACHIEVEMENTS.iter().all(|a| a.goal > 0));
    }
}
