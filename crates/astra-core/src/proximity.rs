//! «Bloquear al alejarte»: when ASTRA locks the PC because the user's paired
//! iPhone is no longer in range. Pure: the app (astra-app `proximity`) asks
//! Windows every `CHECK_EVERY_MS` whether the phone answers (astra-platform
//! `phone_presence`), and feeds the answer here with how long the keyboard and
//! mouse have been idle.
//!
//! The rules, as Windows' own Dynamic Lock but stricter about false alarms:
//! - Lock only after `AWAY_CHECKS` answers "away" in a row (about 45 s) and
//!   with no key or mouse movement for `IDLE_MS`: someone typing is there.
//! - One "near" starts the count again; an answer that says nothing (the PC's
//!   Bluetooth off) too, and never counts as away.
//! - Only once per absence: after a lock the phone must be seen again first.
//! - Only once the phone has been seen near since the last start, wake or
//!   unlock: a phone that never answers (its Bluetooth off, paired badly) or
//!   a user who unlocks without it is not locked out again and again.
//! - Never during the first `QUIET_MS` after a start, a wake or an unlock.

use serde::Serialize;

/// How often the phone is looked for.
pub const CHECK_EVERY_MS: u64 = 15_000;
/// This many "away" in a row before locking (≈ 45 s with `CHECK_EVERY_MS`).
pub const AWAY_CHECKS: u32 = 3;
/// No key or mouse movement for this long: the user is not at the PC.
pub const IDLE_MS: u64 = 30_000;
/// No lock this soon after a start, a wake or an unlock.
pub const QUIET_MS: u64 = 60_000;

/// What one look for the phone found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// It answered (or is connected).
    Near,
    /// It did not answer in time.
    Away,
    /// Nothing to tell: the PC's Bluetooth is off or busy, Windows refused.
    Unknown,
}

/// How it stands, for Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Not looked yet.
    Checking,
    Near,
    Away,
    /// Not seen once since it was switched on (or ASTRA started): its
    /// Bluetooth may be off, or it is not paired properly. No lock.
    NotSeen,
    /// The PC's Bluetooth says nothing (off, or Windows refused).
    Unavailable,
}

/// What to do after a look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Wait,
    Lock,
}

#[derive(Debug, Clone)]
pub struct Tracker {
    /// "Away" answers in a row.
    away: u32,
    /// Seen near at least once since it was switched on.
    seen_ever: bool,
    /// Seen near since the last start, wake, unlock or lock of ours: only
    /// then may it lock (once).
    armed: bool,
    /// No lock before this time (ms).
    quiet_until: u64,
    last: Option<Seen>,
}

impl Tracker {
    /// Switched on (or ASTRA started) at `now` (ms).
    pub fn new(now: u64) -> Self {
        Self {
            away: 0,
            seen_ever: false,
            armed: false,
            quiet_until: now.saturating_add(QUIET_MS),
            last: None,
        }
    }

    /// The PC woke up or the session was unlocked at `now`: no lock for a
    /// while, the count starts again, and the phone must be seen first (the
    /// user may have unlocked without it).
    pub fn rest(&mut self, now: u64) {
        self.away = 0;
        self.armed = false;
        self.quiet_until = now.saturating_add(QUIET_MS);
    }

    /// One look's answer at `now` (ms), with the time since the last key or
    /// mouse movement (`None`: the system does not say — then no lock).
    pub fn check(&mut self, seen: Seen, idle_ms: Option<u64>, now: u64) -> Verdict {
        self.last = Some(seen);
        match seen {
            Seen::Near => {
                self.away = 0;
                self.seen_ever = true;
                self.armed = true;
                Verdict::Wait
            }
            Seen::Unknown => {
                self.away = 0;
                Verdict::Wait
            }
            Seen::Away => {
                self.away = self.away.saturating_add(1);
                let idle = idle_ms.is_some_and(|i| i >= IDLE_MS);
                if self.armed && self.away >= AWAY_CHECKS && idle && now >= self.quiet_until {
                    self.armed = false;
                    Verdict::Lock
                } else {
                    Verdict::Wait
                }
            }
        }
    }

    pub fn state(&self) -> State {
        match self.last {
            None => State::Checking,
            Some(Seen::Unknown) => State::Unavailable,
            Some(Seen::Near) => State::Near,
            Some(Seen::Away) if !self.seen_ever => State::NotSeen,
            Some(Seen::Away) => State::Away,
        }
    }
}

/// A Bluetooth address as kept in the settings: 12 hexadecimal digits
/// (`D0D2B0123456`); anything else is no address.
pub fn parse_address(text: &str) -> Option<u64> {
    let t = text.trim();
    if t.len() != 12 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(t, 16).ok().filter(|&a| a != 0)
}

/// The address written as kept in the settings.
pub fn format_address(address: u64) -> String {
    format!("{:012X}", address & 0xFFFF_FFFF_FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000;
    const IDLE: Option<u64> = Some(IDLE_MS);

    /// Started at 0, past the quiet minute, phone seen near once.
    fn ready() -> (Tracker, u64) {
        let mut t = Tracker::new(0);
        let mut now = QUIET_MS;
        assert_eq!(t.check(Seen::Near, IDLE, now), Verdict::Wait);
        now += CHECK_EVERY_MS;
        (t, now)
    }

    fn aways(t: &mut Tracker, now: &mut u64, n: u32, idle: Option<u64>) -> Vec<Verdict> {
        (0..n)
            .map(|_| {
                let v = t.check(Seen::Away, idle, *now);
                *now += CHECK_EVERY_MS;
                v
            })
            .collect()
    }

    #[test]
    fn locks_after_three_aways_in_a_row_and_only_once() {
        let (mut t, mut now) = ready();
        assert_eq!(
            aways(&mut t, &mut now, 3, IDLE),
            [Verdict::Wait, Verdict::Wait, Verdict::Lock]
        );
        assert_eq!(t.state(), State::Away);
        // Still away: not again for the same absence.
        assert_eq!(aways(&mut t, &mut now, 10, IDLE), [Verdict::Wait; 10]);
        // Back, then away again: a new absence.
        t.check(Seen::Near, IDLE, now);
        now += CHECK_EVERY_MS;
        assert_eq!(aways(&mut t, &mut now, 3, IDLE)[2], Verdict::Lock);
    }

    #[test]
    fn one_near_starts_the_count_again() {
        let (mut t, mut now) = ready();
        aways(&mut t, &mut now, 2, IDLE);
        t.check(Seen::Near, IDLE, now);
        now += CHECK_EVERY_MS;
        assert_eq!(aways(&mut t, &mut now, 2, IDLE), [Verdict::Wait; 2]);
        assert_eq!(aways(&mut t, &mut now, 1, IDLE), [Verdict::Lock]);
    }

    #[test]
    fn an_answer_that_says_nothing_is_not_away() {
        let (mut t, mut now) = ready();
        aways(&mut t, &mut now, 2, IDLE);
        assert_eq!(t.check(Seen::Unknown, IDLE, now), Verdict::Wait);
        assert_eq!(t.state(), State::Unavailable);
        now += CHECK_EVERY_MS;
        // The count started again: two more are not enough.
        assert_eq!(aways(&mut t, &mut now, 2, IDLE), [Verdict::Wait; 2]);
        // Only Unknown, ever: never a lock.
        let mut u = Tracker::new(0);
        for k in 0..20 {
            assert_eq!(u.check(Seen::Unknown, IDLE, QUIET_MS + k * CHECK_EVERY_MS), Verdict::Wait);
        }
    }

    #[test]
    fn not_while_someone_is_typing() {
        let (mut t, mut now) = ready();
        assert_eq!(aways(&mut t, &mut now, 5, Some(IDLE_MS - 1)), [Verdict::Wait; 5]);
        // The system does not say how long: no lock either.
        assert_eq!(aways(&mut t, &mut now, 2, None), [Verdict::Wait; 2]);
        // They stop: it locks at the next look (the phone is still away).
        assert_eq!(aways(&mut t, &mut now, 1, IDLE), [Verdict::Lock]);
    }

    #[test]
    fn never_without_having_seen_the_phone() {
        let mut t = Tracker::new(0);
        let mut now = QUIET_MS;
        assert_eq!(aways(&mut t, &mut now, 20, IDLE), [Verdict::Wait; 20]);
        assert_eq!(t.state(), State::NotSeen);
        t.check(Seen::Near, IDLE, now);
        assert_eq!(t.state(), State::Near);
    }

    #[test]
    fn not_in_the_first_minute_after_start() {
        let mut t = Tracker::new(0);
        let mut now = 0;
        t.check(Seen::Near, IDLE, now);
        now += CHECK_EVERY_MS;
        // At 15, 30 and 45 s: away three times, but too soon.
        assert_eq!(aways(&mut t, &mut now, 3, IDLE), [Verdict::Wait; 3]);
        // At 60 s: it may now.
        assert_eq!(aways(&mut t, &mut now, 1, IDLE), [Verdict::Lock]);
    }

    #[test]
    fn after_an_unlock_or_a_wake_the_phone_must_be_seen_again() {
        let (mut t, mut now) = ready();
        aways(&mut t, &mut now, 3, IDLE);
        // The user unlocks without the phone: no lock again while it stays away.
        t.rest(now);
        now += QUIET_MS;
        assert_eq!(aways(&mut t, &mut now, 10, IDLE), [Verdict::Wait; 10]);
        // Unlocked with the phone there, then away: after the quiet minute.
        t.rest(now);
        t.check(Seen::Near, IDLE, now);
        now += CHECK_EVERY_MS;
        assert_eq!(aways(&mut t, &mut now, 3, IDLE), [Verdict::Wait; 3]);
        assert_eq!(aways(&mut t, &mut now, 1, IDLE), [Verdict::Lock]);
    }

    #[test]
    fn states() {
        let mut t = Tracker::new(0);
        assert_eq!(t.state(), State::Checking);
        t.check(Seen::Near, IDLE, S);
        assert_eq!(t.state(), State::Near);
        t.check(Seen::Away, IDLE, 2 * S);
        assert_eq!(t.state(), State::Away);
        assert_eq!(serde_json::to_value(State::NotSeen).unwrap(), "notSeen");
    }

    #[test]
    fn addresses() {
        assert_eq!(parse_address("D0D2B0123456"), Some(0xD0D2_B012_3456));
        assert_eq!(parse_address(" d0d2b0123456 "), Some(0xD0D2_B012_3456));
        assert_eq!(format_address(0xD0D2_B012_3456), "D0D2B0123456");
        assert_eq!(format_address(0x12), "000000000012");
        for bad in [
            "",
            "D0D2B012345",
            "D0D2B01234567",
            "D0:D2:B0:12:34",
            "XXXXXXXXXXXX",
            "000000000000",
        ] {
            assert_eq!(parse_address(bad), None, "{bad}");
        }
    }
}
