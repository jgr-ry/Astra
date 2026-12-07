//! Automatic ear detection, as on the iPhone: the user's AirPods taken out of
//! an ear pause what plays, and put back within a few minutes it plays on —
//! only if ASTRA was the one that paused it.
//!
//! Pure: the app hands over which buds are in an ear (from the Proximity
//! Pairing advertisement, `crate::airpods::decode`, or from AAP's ear
//! detection notification, `crate::aap`), says when it paused something and
//! when media starts playing by other means; this says when to pause and
//! when to play again.
//!
//! The in-ear bits flicker (a bud adjusted in the ear, one message from the
//! other bud a moment late): a change counts once it holds — two messages
//! saying it at least `DEBOUNCE_MS` apart, or one not contradicted for
//! `LONE_MS` (the advertisements can stop: buds put away in a closed case).
//!
//! Reverse-engineered sources: the in-ear bits are those of the Proximity
//! Pairing message (furiousMAC/continuity, AirPodsDesktop `AppleCP.h`, CAPod
//! `DualApplePods.kt`); CAPod's "auto play/pause" (`reaction/core/playpause/
//! PlayPause.kt`) and the iPhone's behaviour (Apple: "AirPods — Automatic
//! Ear Detection": one AirPod out pauses, back in resumes) are the model.

use serde::{Deserialize, Serialize};

/// Which buds are in an ear now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Worn {
    pub left: bool,
    pub right: bool,
}

impl Worn {
    fn mask(self) -> u8 {
        u8::from(self.left) | (u8::from(self.right) << 1)
    }
}

/// When taking buds out pauses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PauseWhen {
    /// One bud out of an ear (as the iPhone does).
    #[default]
    OneOut,
    /// Only with both out.
    BothOut,
}

/// What to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EarEvent {
    /// Pause what plays (if anything does: then say `paused`).
    Pause,
    /// Play again what ASTRA paused.
    Resume,
}

/// A change counts after it held this long, seen at least twice.
pub const DEBOUNCE_MS: u64 = 800;
/// Or seen once and not contradicted for this long.
pub const LONE_MS: u64 = 2_500;
/// Put back within this long, what ASTRA paused plays again.
pub const RESUME_WITHIN_MS: u64 = 3 * 60_000;
/// Nothing heard of the buds for this long: where they were is forgotten
/// (the next message sets it again, without an event).
pub const FORGET_MS: u64 = 30_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pending {
    mask: u8,
    since: u64,
    count: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Paused {
    at: u64,
    /// The buds in the ears before: those must be back.
    before: u8,
}

/// The state machine: buds in ears → pause and resume.
#[derive(Debug, Clone, Default)]
pub struct EarDetector {
    when: PauseWhen,
    /// Where the buds are, as last settled.
    stable: Option<u8>,
    pending: Option<Pending>,
    /// The last time anything was heard.
    heard_at: Option<u64>,
    /// What ASTRA paused, and when.
    paused: Option<Paused>,
    /// A pause asked for and not yet answered (`paused` or not).
    asked: Option<Paused>,
}

impl EarDetector {
    pub fn new(when: PauseWhen) -> Self {
        Self { when, ..Self::default() }
    }

    pub fn set_when(&mut self, when: PauseWhen) {
        self.when = when;
    }

    /// The buds as one message says, at `now` (ms, monotonic).
    pub fn observe(&mut self, now: u64, worn: Worn) -> Option<EarEvent> {
        if self.heard_at.is_some_and(|t| now.saturating_sub(t) > FORGET_MS) {
            self.stable = None;
            self.pending = None;
        }
        self.heard_at = Some(now);
        let mask = worn.mask();
        let Some(stable) = self.stable else {
            // The first message: where things are, nothing to do.
            self.stable = Some(mask);
            return None;
        };
        if mask == stable {
            self.pending = None;
            return None;
        }
        let p = match self.pending {
            Some(p) if p.mask == mask => Pending {
                count: p.count.saturating_add(1),
                ..p
            },
            _ => Pending {
                mask,
                since: now,
                count: 1,
            },
        };
        self.pending = Some(p);
        self.settle(now)
    }

    /// Time passes (called every half second or so): a change seen once and
    /// not contradicted settles after `LONE_MS`.
    pub fn tick(&mut self, now: u64) -> Option<EarEvent> {
        if self.paused.is_some_and(|p| now.saturating_sub(p.at) > RESUME_WITHIN_MS) {
            self.paused = None;
        }
        self.settle(now)
    }

    fn settle(&mut self, now: u64) -> Option<EarEvent> {
        let p = self.pending?;
        let held = now.saturating_sub(p.since);
        if !((p.count >= 2 && held >= DEBOUNCE_MS) || held >= LONE_MS) {
            return None;
        }
        self.pending = None;
        let before = self.stable.replace(p.mask).unwrap_or(0);
        self.changed(now, before, p.mask)
    }

    fn changed(&mut self, now: u64, before: u8, after: u8) -> Option<EarEvent> {
        // Back in: what ASTRA paused plays again, if soon enough.
        if let Some(paused) = self.paused {
            let back = match self.when {
                PauseWhen::OneOut => after & paused.before == paused.before,
                PauseWhen::BothOut => after != 0,
            };
            if back {
                self.paused = None;
                return (now.saturating_sub(paused.at) <= RESUME_WITHIN_MS).then_some(EarEvent::Resume);
            }
            // Still out (or more out): nothing more to pause.
            return None;
        }
        let out = match self.when {
            // A bud that was in an ear is out.
            PauseWhen::OneOut => before & !after != 0,
            PauseWhen::BothOut => before != 0 && after == 0,
        };
        if out {
            self.asked = Some(Paused { at: now, before });
            return Some(EarEvent::Pause);
        }
        None
    }

    /// The app paused what was playing, as asked: put back soon, it plays on.
    pub fn paused(&mut self) {
        self.paused = self.asked.take();
    }

    /// Media started playing by other means (the user, another app) while
    /// ASTRA remembers a pause: that pause is forgotten, nothing resumes.
    pub fn media_playing(&mut self) {
        self.asked = None;
        self.paused = None;
    }

    /// The AirPods went (disconnected, the feature off): all forgotten.
    pub fn forget(&mut self) {
        *self = Self::new(self.when);
    }

    /// Whether ASTRA remembers pausing something.
    pub fn remembers_pause(&self) -> bool {
        self.paused.is_some()
    }

    /// Which buds are in an ear, as last settled (the flicker left out);
    /// None until heard, or once forgotten (`FORGET_MS` without a word).
    pub fn settled(&self, now: u64) -> Option<Worn> {
        if self.heard_at.is_some_and(|t| now.saturating_sub(t) > FORGET_MS) {
            return None;
        }
        self.stable.map(|m| Worn {
            left: m & 1 != 0,
            right: m & 2 != 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Worn = Worn { left: true, right: true };
    const LEFT: Worn = Worn {
        left: true,
        right: false,
    };
    const NONE: Worn = Worn {
        left: false,
        right: false,
    };

    /// Messages every `step` ms from `from` to `to` (inclusive of `from`),
    /// all saying `w`; the events they bring.
    fn hear(d: &mut EarDetector, from: u64, to: u64, step: u64, w: Worn) -> Vec<EarEvent> {
        let mut out = Vec::new();
        let mut t = from;
        while t <= to {
            out.extend(d.observe(t, w));
            out.extend(d.tick(t));
            t += step;
        }
        out
    }

    #[test]
    fn one_bud_out_pauses_and_back_in_resumes() {
        let mut d = EarDetector::new(PauseWhen::OneOut);
        assert!(hear(&mut d, 0, 2_000, 250, BOTH).is_empty(), "where things are: nothing");
        let ev = hear(&mut d, 2_250, 4_000, 250, LEFT);
        assert_eq!(ev, vec![EarEvent::Pause]);
        d.paused();
        assert!(d.remembers_pause());
        // Out for a bit, then back in.
        let ev = hear(&mut d, 4_250, 30_000, 250, LEFT);
        assert!(ev.is_empty());
        let ev = hear(&mut d, 30_250, 32_000, 250, BOTH);
        assert_eq!(ev, vec![EarEvent::Resume]);
        assert!(!d.remembers_pause());
    }

    #[test]
    fn flicker_is_ignored() {
        let mut d = EarDetector::new(PauseWhen::OneOut);
        hear(&mut d, 0, 1_000, 250, BOTH);
        // One message says a bud is out, the next says it is in again.
        assert_eq!(d.observe(1_100, LEFT), None);
        assert_eq!(d.observe(1_300, BOTH), None);
        // Two quick ones (less than the debounce apart), then in again.
        assert_eq!(d.observe(1_400, LEFT), None);
        assert_eq!(d.observe(1_600, LEFT), None);
        assert_eq!(d.observe(1_700, BOTH), None);
        assert!(hear(&mut d, 1_800, 6_000, 250, BOTH).is_empty());
    }

    #[test]
    fn a_lone_message_then_silence_settles() {
        // The buds put in the case and the lid closed: one message, then none.
        let mut d = EarDetector::new(PauseWhen::OneOut);
        hear(&mut d, 0, 1_000, 250, BOTH);
        assert_eq!(d.observe(1_100, NONE), None);
        assert_eq!(d.tick(2_000), None);
        assert_eq!(d.tick(1_100 + LONE_MS), Some(EarEvent::Pause));
    }

    #[test]
    fn nothing_resumes_unless_astra_paused() {
        let mut d = EarDetector::new(PauseWhen::OneOut);
        hear(&mut d, 0, 1_000, 250, BOTH);
        assert_eq!(hear(&mut d, 1_250, 3_000, 250, LEFT), vec![EarEvent::Pause]);
        // Nothing was playing: the app did not pause anything.
        assert!(hear(&mut d, 3_250, 6_000, 250, BOTH).is_empty());
    }

    #[test]
    fn too_late_or_played_meanwhile_does_not_resume() {
        let mut d = EarDetector::new(PauseWhen::OneOut);
        hear(&mut d, 0, 1_000, 250, BOTH);
        hear(&mut d, 1_250, 3_000, 250, LEFT);
        d.paused();
        // Back after more than the window (heard all along).
        let late = 3_000 + RESUME_WITHIN_MS + 1_000;
        assert!(hear(&mut d, 3_250, late, 1_000, LEFT).is_empty());
        assert!(hear(&mut d, late + 250, late + 3_000, 250, BOTH).is_empty());

        let mut d = EarDetector::new(PauseWhen::OneOut);
        hear(&mut d, 0, 1_000, 250, BOTH);
        hear(&mut d, 1_250, 3_000, 250, LEFT);
        d.paused();
        // The user pressed play themselves meanwhile.
        d.media_playing();
        assert!(hear(&mut d, 3_250, 6_000, 250, BOTH).is_empty());
    }

    #[test]
    fn both_out_mode_waits_for_both() {
        let mut d = EarDetector::new(PauseWhen::BothOut);
        hear(&mut d, 0, 1_000, 250, BOTH);
        assert!(hear(&mut d, 1_250, 4_000, 250, LEFT).is_empty(), "one is still in");
        assert_eq!(hear(&mut d, 4_250, 7_000, 250, NONE), vec![EarEvent::Pause]);
        d.paused();
        // One back is enough.
        assert_eq!(hear(&mut d, 7_250, 10_000, 250, LEFT), vec![EarEvent::Resume]);
    }

    #[test]
    fn one_out_then_the_other_needs_both_back() {
        let mut d = EarDetector::new(PauseWhen::OneOut);
        hear(&mut d, 0, 1_000, 250, BOTH);
        assert_eq!(hear(&mut d, 1_250, 3_000, 250, LEFT), vec![EarEvent::Pause]);
        d.paused();
        assert!(hear(&mut d, 3_250, 6_000, 250, NONE).is_empty(), "already paused");
        assert!(hear(&mut d, 6_250, 9_000, 250, LEFT).is_empty(), "one back is not enough");
        assert_eq!(hear(&mut d, 9_250, 12_000, 250, BOTH), vec![EarEvent::Resume]);
    }

    #[test]
    fn a_long_silence_forgets_where_they_were() {
        let mut d = EarDetector::new(PauseWhen::OneOut);
        hear(&mut d, 0, 1_000, 250, BOTH);
        // Out of reach for a minute, then heard with none worn: no event.
        assert!(hear(&mut d, 1_000 + FORGET_MS + 30_000, 1_000 + FORGET_MS + 35_000, 250, NONE).is_empty());
        let mut d = EarDetector::new(PauseWhen::OneOut);
        hear(&mut d, 0, 1_000, 250, BOTH);
        d.forget();
        assert!(hear(&mut d, 1_250, 5_000, 250, NONE).is_empty());
    }

    #[test]
    fn putting_them_on_from_nothing_does_not_resume_or_pause() {
        let mut d = EarDetector::new(PauseWhen::OneOut);
        hear(&mut d, 0, 1_000, 250, NONE);
        assert!(hear(&mut d, 1_250, 4_000, 250, BOTH).is_empty());
    }
}
