//! The timer page (ADR 0015): a plain countdown or a pomodoro (focus, short
//! breaks, a long break every few rounds). Pure: the time comes in as Unix
//! milliseconds, so every rule is tested here; the app keeps one, persists it
//! (a timer survives restarting ASTRA) and wakes up when it ends.

use serde::{Deserialize, Serialize};

/// What is being timed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// A plain countdown.
    Countdown,
    /// Pomodoro: working.
    Focus,
    /// Pomodoro: a short break.
    Break,
    /// Pomodoro: the long break after the last round.
    LongBreak,
}

/// The pomodoro's lengths (Settings › Timer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Pomodoro {
    /// Minutes of focus.
    pub focus: u32,
    /// Minutes of a short break.
    pub short_break: u32,
    /// Minutes of the long break.
    pub long_break: u32,
    /// Focus rounds before the long break.
    pub rounds: u32,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self {
            focus: 25,
            short_break: 5,
            long_break: 15,
            rounds: 4,
        }
    }
}

impl Pomodoro {
    pub const MINUTES: std::ops::RangeInclusive<u32> = 1..=180;
    pub const ROUNDS: std::ops::RangeInclusive<u32> = 1..=12;

    pub fn sanitized(mut self) -> Self {
        let m = |v: u32| v.clamp(*Self::MINUTES.start(), *Self::MINUTES.end());
        self.focus = m(self.focus);
        self.short_break = m(self.short_break);
        self.long_break = m(self.long_break);
        self.rounds = self.rounds.clamp(*Self::ROUNDS.start(), *Self::ROUNDS.end());
        self
    }

    fn minutes(&self, phase: Phase) -> u32 {
        match phase {
            Phase::Focus => self.focus,
            Phase::Break => self.short_break,
            Phase::LongBreak => self.long_break,
            Phase::Countdown => 0,
        }
    }
}

/// The longest countdown (a day): a mistyped number is not a week-long timer.
pub const MAX_MS: u64 = 24 * 3_600_000;

/// Where the timer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "state")]
pub enum Timer {
    Idle,
    Running {
        phase: Phase,
        /// When it ends (Unix ms).
        ends_at: u64,
        /// Its whole length, for the ring.
        total: u64,
        /// Pomodoro: the focus round (1-based); 0 for a countdown.
        round: u32,
    },
    Paused {
        phase: Phase,
        left: u64,
        total: u64,
        round: u32,
    },
    /// A pomodoro's break is over: the next round waits for the user.
    Ready {
        round: u32,
    },
}

/// What the page and the notch show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// "idle", "running", "paused" or "ready".
    pub state: &'static str,
    pub phase: Option<Phase>,
    /// Left now (ms).
    pub left: u64,
    pub total: u64,
    /// When it ends while running (Unix ms), for the page to count down by itself.
    pub ends_at: Option<u64>,
    pub round: u32,
    pub rounds: u32,
}

/// Something that just ended, for the notice and the sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ended {
    pub phase: Phase,
    /// What follows by itself (a break after focus), if anything.
    pub next: Option<Phase>,
    pub round: u32,
}

impl Timer {
    pub fn countdown(ms: u64, now: u64) -> Timer {
        let total = ms.clamp(1_000, MAX_MS);
        Timer::Running {
            phase: Phase::Countdown,
            ends_at: now + total,
            total,
            round: 0,
        }
    }

    fn phase(p: &Pomodoro, phase: Phase, round: u32, now: u64) -> Timer {
        let total = u64::from(p.minutes(phase)) * 60_000;
        Timer::Running {
            phase,
            ends_at: now + total,
            total,
            round,
        }
    }

    /// A pomodoro from its first round (or the round that was waiting).
    pub fn pomodoro(&self, p: &Pomodoro, now: u64) -> Timer {
        let round = match *self {
            Timer::Ready { round } => round,
            _ => 1,
        };
        Timer::phase(p, Phase::Focus, round, now)
    }

    pub fn pause(&self, now: u64) -> Timer {
        match *self {
            Timer::Running {
                phase,
                ends_at,
                total,
                round,
            } => Timer::Paused {
                phase,
                left: ends_at.saturating_sub(now),
                total,
                round,
            },
            other => other,
        }
    }

    pub fn resume(&self, now: u64) -> Timer {
        match *self {
            Timer::Paused {
                phase,
                left,
                total,
                round,
            } => Timer::Running {
                phase,
                ends_at: now + left,
                total,
                round,
            },
            other => other,
        }
    }

    /// A minute more (or `ms`), running or paused.
    pub fn add(&self, ms: u64) -> Timer {
        match *self {
            Timer::Running {
                phase,
                ends_at,
                total,
                round,
            } => Timer::Running {
                phase,
                ends_at: ends_at + ms,
                total: (total + ms).min(MAX_MS),
                round,
            },
            Timer::Paused {
                phase,
                left,
                total,
                round,
            } => Timer::Paused {
                phase,
                left: (left + ms).min(MAX_MS),
                total: (total + ms).min(MAX_MS),
                round,
            },
            other => other,
        }
    }

    /// What comes after `phase` in a pomodoro of `p` (None: wait for the user).
    fn after(p: &Pomodoro, phase: Phase, round: u32) -> (Option<Phase>, u32) {
        match phase {
            Phase::Focus if round >= p.rounds => (Some(Phase::LongBreak), round),
            Phase::Focus => (Some(Phase::Break), round),
            // After a break the next round waits to be started.
            Phase::Break => (None, round + 1),
            Phase::LongBreak => (None, 1),
            Phase::Countdown => (None, 0),
        }
    }

    /// Ends the current phase now (the user skipped it, or its time came):
    /// the new state and what ended.
    pub fn finish(&self, p: &Pomodoro, now: u64) -> (Timer, Option<Ended>) {
        let (phase, round) = match *self {
            Timer::Running { phase, round, .. } | Timer::Paused { phase, round, .. } => (phase, round),
            other => return (other, None),
        };
        let (next, next_round) = Timer::after(p, phase, round);
        let state = match (phase, next) {
            (Phase::Countdown, _) => Timer::Idle,
            (_, Some(n)) => Timer::phase(p, n, next_round, now),
            (_, None) => Timer::Ready { round: next_round },
        };
        (state, Some(Ended { phase, next, round }))
    }

    /// Its time has come (`now` past its end): the same as [`Timer::finish`].
    pub fn tick(&self, p: &Pomodoro, now: u64) -> (Timer, Option<Ended>) {
        match *self {
            Timer::Running { ends_at, .. } if now >= ends_at => self.finish(p, now),
            other => (other, None),
        }
    }

    /// When the app has to wake up for it (Unix ms), if running.
    pub fn due(&self) -> Option<u64> {
        match *self {
            Timer::Running { ends_at, .. } => Some(ends_at),
            _ => None,
        }
    }

    pub fn view(&self, p: &Pomodoro, now: u64) -> View {
        let rounds = p.rounds;
        match *self {
            Timer::Idle => View {
                state: "idle",
                phase: None,
                left: 0,
                total: 0,
                ends_at: None,
                round: 0,
                rounds,
            },
            Timer::Running {
                phase,
                ends_at,
                total,
                round,
            } => View {
                state: "running",
                phase: Some(phase),
                left: ends_at.saturating_sub(now),
                total,
                ends_at: Some(ends_at),
                round,
                rounds,
            },
            Timer::Paused {
                phase,
                left,
                total,
                round,
            } => View {
                state: "paused",
                phase: Some(phase),
                left,
                total,
                ends_at: None,
                round,
                rounds,
            },
            Timer::Ready { round } => View {
                state: "ready",
                phase: Some(Phase::Focus),
                left: u64::from(p.focus) * 60_000,
                total: u64::from(p.focus) * 60_000,
                ends_at: None,
                round,
                rounds,
            },
        }
    }

    /// A pomodoro's focus is running (Do not disturb may follow it).
    pub fn focusing(&self) -> bool {
        matches!(
            self,
            Timer::Running { phase: Phase::Focus, .. } | Timer::Paused { phase: Phase::Focus, .. }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    #[test]
    fn a_countdown_runs_pauses_and_ends() {
        let p = Pomodoro::default();
        let t = Timer::countdown(5 * MIN, 1_000);
        assert_eq!(t.due(), Some(1_000 + 5 * MIN));
        assert_eq!(t.view(&p, 1_000 + MIN).left, 4 * MIN);
        let paused = t.pause(1_000 + MIN);
        assert_eq!(paused.view(&p, 999_999_999).left, 4 * MIN);
        assert_eq!(paused.due(), None);
        let resumed = paused.resume(10 * MIN);
        assert_eq!(resumed.due(), Some(14 * MIN));
        assert_eq!(resumed.add(MIN).due(), Some(15 * MIN));
        assert_eq!(resumed.tick(&p, 13 * MIN), (resumed, None));
        let (after, ended) = resumed.tick(&p, 14 * MIN);
        assert_eq!(after, Timer::Idle);
        assert_eq!(
            ended,
            Some(Ended {
                phase: Phase::Countdown,
                next: None,
                round: 0
            })
        );
    }

    #[test]
    fn lengths_stay_sane() {
        assert_eq!(Timer::countdown(0, 0).view(&Pomodoro::default(), 0).total, 1_000);
        assert_eq!(Timer::countdown(u64::MAX / 2, 0).view(&Pomodoro::default(), 0).total, MAX_MS);
        let p = Pomodoro {
            focus: 0,
            short_break: 999,
            long_break: 15,
            rounds: 0,
        }
        .sanitized();
        assert_eq!((p.focus, p.short_break, p.rounds), (1, 180, 1));
    }

    #[test]
    fn a_pomodoro_goes_focus_break_and_waits_then_a_long_break_after_the_last_round() {
        let p = Pomodoro {
            focus: 25,
            short_break: 5,
            long_break: 15,
            rounds: 2,
        };
        let t = Timer::Idle.pomodoro(&p, 0);
        assert!(t.focusing());
        let (t, e) = t.tick(&p, 25 * MIN);
        assert_eq!(e.unwrap().next, Some(Phase::Break));
        assert_eq!(t.view(&p, 25 * MIN).phase, Some(Phase::Break));
        assert!(!t.focusing());
        let (t, e) = t.tick(&p, 30 * MIN);
        assert_eq!(e.unwrap().next, None);
        assert_eq!(t, Timer::Ready { round: 2 });
        // The second (last) round, then the long break, then back to round 1.
        let t = t.pomodoro(&p, 40 * MIN);
        assert_eq!(t.view(&p, 40 * MIN).round, 2);
        let (t, e) = t.finish(&p, 41 * MIN);
        assert_eq!(e.unwrap().next, Some(Phase::LongBreak));
        assert_eq!(t.view(&p, 41 * MIN).total, 15 * MIN);
        let (t, _) = t.tick(&p, 56 * MIN);
        assert_eq!(t, Timer::Ready { round: 1 });
    }

    #[test]
    fn idle_ignores_what_needs_a_timer() {
        let p = Pomodoro::default();
        assert_eq!(Timer::Idle.pause(5), Timer::Idle);
        assert_eq!(Timer::Idle.add(MIN), Timer::Idle);
        assert_eq!(Timer::Idle.finish(&p, 5), (Timer::Idle, None));
        let json = serde_json::to_string(&Timer::countdown(MIN, 0)).unwrap();
        assert!(json.contains("\"state\":\"running\""));
        assert_eq!(serde_json::from_str::<Timer>(&json).unwrap(), Timer::countdown(MIN, 0));
    }
}
