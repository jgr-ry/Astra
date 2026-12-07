//! «Olvidaste los AirPods»: the user walked away (the PC locked — by hand,
//! by Windows, or by «Bloquear al alejarte» when the iPhone left) and their
//! AirPods are still heard here, next to the PC, out of the ears: back at
//! the PC, ASTRA says they were left behind (an alert, and a line in «Mientras
//! no estabas»).
//!
//! What can be known, and only that: the user's paired model is heard over
//! Bluetooth LE (`crate::airpods`, its Proximity Pairing advertisement,
//! stronger than `crate::airpods::MIN_RSSI`, about a metre or two) at least
//! `GRACE_MS` after the PC locked, with no bud in an ear. ASTRA cannot know
//! where the user is (it only knows the PC locked), and AirPods in their
//! closed case barely advertise, so a case shut on the desk may go unheard.
//! Nothing is sent anywhere: it is said on this PC when the user is back.
//! (The iPhone's own "Notify When Left Behind" is Find My's; nothing on a PC
//! can push to the iPhone today.)

/// Heard this long after the lock: not the user's own walking away with them.
pub const GRACE_MS: u64 = 60_000;
/// A lock this close to the away card's start is the same absence.
const SLACK_MS: u64 = 5 * 60_000;

/// What was left behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forgot {
    /// When the PC locked, Unix ms.
    pub left_at: u64,
    /// When they were last heard while away.
    pub heard_at: u64,
    /// When the user came back (unlocked).
    pub back_at: u64,
    /// The model, as Apple names it ("AirPods Pro 2").
    pub model: &'static str,
}

/// The state machine. Times in Unix ms (the away card's clock).
#[derive(Debug, Clone, Default)]
pub struct LeftBehind {
    away_at: Option<u64>,
    heard: Option<(u64, &'static str)>,
    last: Option<Forgot>,
}

impl LeftBehind {
    pub fn new() -> Self {
        Self::default()
    }

    /// The PC locked.
    pub fn away(&mut self, now: u64) {
        self.away_at = Some(now);
        self.heard = None;
    }

    /// The user's own AirPods heard near the PC now.
    pub fn heard(&mut self, now: u64, r: &crate::airpods::Reading) {
        let Some(at) = self.away_at else { return };
        if now < at.saturating_add(GRACE_MS) {
            return;
        }
        // Worn: someone has them on (and they are not lying by the PC).
        let worn = r.left.is_some_and(|b| b.in_ear) || r.right.is_some_and(|b| b.in_ear);
        if worn {
            return;
        }
        self.heard = Some((now, r.model.name));
    }

    /// The PC unlocked: what was left behind, if anything.
    pub fn back(&mut self, now: u64) -> Option<Forgot> {
        let left_at = self.away_at.take()?;
        let (heard_at, model) = self.heard.take()?;
        let f = Forgot {
            left_at,
            heard_at,
            back_at: now,
            model,
        };
        self.last = Some(f);
        Some(f)
    }

    /// For «Mientras no estabas» (away from `since` to `until`, Unix ms):
    /// the AirPods left behind in that absence.
    pub fn during(&self, since: u64, until: u64) -> Option<Forgot> {
        self.last.filter(|f| {
            f.left_at.saturating_add(SLACK_MS) >= since && f.left_at <= until && f.back_at.saturating_add(SLACK_MS) >= until
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airpods::decode;

    /// A real-looking AirPods Pro message (left bud primary, both out of the
    /// case; in the ears or not), connected (suffix 0x04): as
    /// `crate::airpods`'s own tests build them.
    fn reading(in_ear: bool) -> crate::airpods::Reading {
        let status = if in_ear { 0x22 | 0x08 } else { 0x20 };
        let mut v = vec![0x07, 0x19, 0x01, 0x0E, 0x20, status, 0x98, 0x05, 0x09, 0x00, 0x04];
        v.extend([0xAA; 16]);
        decode(&v).unwrap()
    }

    const LOCK: u64 = 1_765_000_000_000;

    #[test]
    fn heard_out_of_the_ears_after_the_lock_were_left_behind() {
        let mut l = LeftBehind::new();
        l.away(LOCK);
        l.heard(LOCK + 90_000, &reading(false));
        l.heard(LOCK + 600_000, &reading(false));
        let f = l.back(LOCK + 1_200_000).unwrap();
        assert_eq!(f.left_at, LOCK);
        assert_eq!(f.heard_at, LOCK + 600_000);
        assert_eq!(f.model, "AirPods Pro");
        // Said once.
        assert!(l.back(LOCK + 1_300_000).is_none());
    }

    #[test]
    fn heard_only_in_the_first_minute_is_the_user_walking_off_with_them() {
        let mut l = LeftBehind::new();
        l.away(LOCK);
        l.heard(LOCK + 20_000, &reading(false));
        assert!(l.back(LOCK + 600_000).is_none());
    }

    #[test]
    fn worn_ones_are_not_left_behind() {
        let mut l = LeftBehind::new();
        assert!(reading(true).both_in_ears() && !reading(false).both_in_ears());
        l.away(LOCK);
        l.heard(LOCK + 90_000, &reading(true));
        assert!(l.back(LOCK + 600_000).is_none());
    }

    #[test]
    fn nothing_is_said_without_a_lock() {
        let mut l = LeftBehind::new();
        l.heard(LOCK, &reading(false));
        assert!(l.back(LOCK + 600_000).is_none());
        // Unlocked without having locked (ASTRA started on the lock screen).
        assert!(l.during(LOCK - 60_000, LOCK + 600_000).is_none());
    }

    #[test]
    fn the_away_card_finds_the_same_absence() {
        let mut l = LeftBehind::new();
        l.away(LOCK);
        l.heard(LOCK + 120_000, &reading(false));
        l.back(LOCK + 1_800_000).unwrap();
        // Idle from a little before the lock, back at the unlock.
        assert!(l.during(LOCK - 30_000, LOCK + 1_799_000).is_some());
        // Another absence, hours later: not this one.
        assert!(l.during(LOCK + 7_200_000, LOCK + 9_000_000).is_none());
    }

    #[test]
    fn a_new_lock_starts_over() {
        let mut l = LeftBehind::new();
        l.away(LOCK);
        l.heard(LOCK + 90_000, &reading(false));
        l.away(LOCK + 100_000);
        assert!(l.back(LOCK + 120_000).is_none());
    }
}
