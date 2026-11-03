//! The timer page (ADR 0015): a countdown. Pure: the time comes in as Unix
//! milliseconds, so every rule is tested here; the app keeps one, persists it
//! (a timer survives restarting ASTRA) and wakes up when it ends.

use serde::{Deserialize, Serialize};

/// The longest countdown (a day): a mistyped number is not a week-long timer.
pub const MAX_MS: u64 = 24 * 3_600_000;

/// Where the timer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "state")]
pub enum Timer {
    Idle,
    Running {
        /// When it ends (Unix ms).
        ends_at: u64,
        /// Its whole length, for the ring.
        total: u64,
    },
    Paused {
        left: u64,
        total: u64,
    },
}

/// What the page and the notch show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// "idle", "running" or "paused".
    pub state: &'static str,
    /// Left now (ms).
    pub left: u64,
    pub total: u64,
    /// When it ends while running (Unix ms), for the page to count down by itself.
    pub ends_at: Option<u64>,
}

/// A countdown that just ended, for the notice, the sound and "Again".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ended {
    /// Its whole length (ms).
    pub total: u64,
}

impl Timer {
    pub fn countdown(ms: u64, now: u64) -> Timer {
        let total = ms.clamp(1_000, MAX_MS);
        Timer::Running {
            ends_at: now + total,
            total,
        }
    }

    pub fn pause(&self, now: u64) -> Timer {
        match *self {
            Timer::Running { ends_at, total } => Timer::Paused {
                left: ends_at.saturating_sub(now),
                total,
            },
            other => other,
        }
    }

    pub fn resume(&self, now: u64) -> Timer {
        match *self {
            Timer::Paused { left, total } => Timer::Running {
                ends_at: now + left,
                total,
            },
            other => other,
        }
    }

    /// A minute more (or `ms`), running or paused; never more than `MAX_MS` left.
    pub fn add(&self, ms: u64, now: u64) -> Timer {
        match *self {
            Timer::Running { ends_at, total } => Timer::Running {
                ends_at: (ends_at + ms).min(now + MAX_MS),
                total: (total + ms).min(MAX_MS),
            },
            Timer::Paused { left, total } => Timer::Paused {
                left: (left + ms).min(MAX_MS),
                total: (total + ms).min(MAX_MS),
            },
            other => other,
        }
    }

    /// Its time has come (`now` past its end): idle, and what ended.
    pub fn tick(&self, now: u64) -> (Timer, Option<Ended>) {
        match *self {
            Timer::Running { ends_at, total } if now >= ends_at => (Timer::Idle, Some(Ended { total })),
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

    pub fn view(&self, now: u64) -> View {
        match *self {
            Timer::Idle => View {
                state: "idle",
                left: 0,
                total: 0,
                ends_at: None,
            },
            Timer::Running { ends_at, total } => View {
                state: "running",
                left: ends_at.saturating_sub(now),
                total,
                ends_at: Some(ends_at),
            },
            Timer::Paused { left, total } => View {
                state: "paused",
                left,
                total,
                ends_at: None,
            },
        }
    }
}

/// The stopwatch beside the timer (M-5): counts up from zero, pauses and
/// resets. Kept as the moment it (re)started plus what it had counted before,
/// so it goes on with the drop closed and across a restart; the page and the
/// pill tick it on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "state")]
pub enum Stopwatch {
    #[default]
    Idle,
    Running {
        /// When it last started or resumed (Unix ms).
        since: u64,
        /// What it had counted before that (ms).
        before: u64,
    },
    Paused {
        elapsed: u64,
    },
}

/// What the page and the pill show of the stopwatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopwatchView {
    /// "idle", "running" or "paused".
    pub state: &'static str,
    /// Counted until now (ms).
    pub elapsed: u64,
    /// While running: when it would have started had it never paused (Unix
    /// ms), so the page counts `now - startedAt` by itself.
    pub started_at: Option<u64>,
}

impl Stopwatch {
    /// The longest it counts (99 hours): then it stays there.
    pub const MAX_MS: u64 = 99 * 3_600_000;

    /// Counted until `now` (ms). A clock set back never makes it count down.
    pub fn elapsed(&self, now: u64) -> u64 {
        match *self {
            Stopwatch::Idle => 0,
            Stopwatch::Running { since, before } => before.saturating_add(now.saturating_sub(since)).min(Self::MAX_MS),
            Stopwatch::Paused { elapsed } => elapsed.min(Self::MAX_MS),
        }
    }

    /// Starts from zero, or resumes a paused one; a running one goes on.
    pub fn start(&self, now: u64) -> Stopwatch {
        match *self {
            Stopwatch::Idle => Stopwatch::Running { since: now, before: 0 },
            Stopwatch::Paused { elapsed } => Stopwatch::Running {
                since: now,
                before: elapsed.min(Self::MAX_MS),
            },
            running => running,
        }
    }

    pub fn pause(&self, now: u64) -> Stopwatch {
        match *self {
            Stopwatch::Running { .. } => Stopwatch::Paused {
                elapsed: self.elapsed(now),
            },
            other => other,
        }
    }

    pub fn view(&self, now: u64) -> StopwatchView {
        let elapsed = self.elapsed(now);
        match *self {
            Stopwatch::Idle => StopwatchView {
                state: "idle",
                elapsed: 0,
                started_at: None,
            },
            Stopwatch::Running { .. } => StopwatchView {
                state: "running",
                elapsed,
                started_at: Some(now.saturating_sub(elapsed)),
            },
            Stopwatch::Paused { .. } => StopwatchView {
                state: "paused",
                elapsed,
                started_at: None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    #[test]
    fn the_stopwatch_counts_pauses_resumes_and_resets() {
        let w = Stopwatch::Idle.start(1_000);
        assert_eq!(w.elapsed(1_000 + 2 * MIN), 2 * MIN);
        assert_eq!(w.view(1_000 + 2 * MIN).started_at, Some(1_000));
        // Started again while running: nothing changes.
        assert_eq!(w.start(5 * MIN), w);
        let paused = w.pause(1_000 + 3 * MIN);
        assert_eq!(paused, Stopwatch::Paused { elapsed: 3 * MIN });
        assert_eq!(paused.view(99 * MIN).elapsed, 3 * MIN);
        assert_eq!(paused.view(99 * MIN).started_at, None);
        // Resumed later: it goes on from where it was.
        let resumed = paused.start(100 * MIN);
        assert_eq!(resumed.elapsed(101 * MIN), 4 * MIN);
        assert_eq!(resumed.view(101 * MIN).started_at, Some(97 * MIN));
        assert_eq!(Stopwatch::default().view(5).state, "idle");
        assert_eq!(Stopwatch::Idle.pause(5), Stopwatch::Idle);
    }

    #[test]
    fn the_stopwatch_never_counts_down_or_past_its_limit() {
        let w = Stopwatch::Idle.start(10 * MIN);
        // The clock set back: zero, not a wrap-around.
        assert_eq!(w.elapsed(MIN), 0);
        assert_eq!(w.elapsed(u64::MAX), Stopwatch::MAX_MS);
        let json = serde_json::to_string(&w).unwrap();
        assert!(json.contains("\"state\":\"running\""));
        assert!(json.contains("\"since\""));
        assert_eq!(serde_json::from_str::<Stopwatch>(&json).unwrap(), w);
    }

    #[test]
    fn a_countdown_runs_pauses_and_ends() {
        let t = Timer::countdown(5 * MIN, 1_000);
        assert_eq!(t.due(), Some(1_000 + 5 * MIN));
        assert_eq!(t.view(1_000 + MIN).left, 4 * MIN);
        let paused = t.pause(1_000 + MIN);
        assert_eq!(paused.view(999_999_999).left, 4 * MIN);
        assert_eq!(paused.due(), None);
        let resumed = paused.resume(10 * MIN);
        assert_eq!(resumed.due(), Some(14 * MIN));
        assert_eq!(resumed.add(MIN, 10 * MIN).due(), Some(15 * MIN));
        assert_eq!(resumed.tick(13 * MIN), (resumed, None));
        let (after, ended) = resumed.tick(14 * MIN);
        assert_eq!(after, Timer::Idle);
        assert_eq!(ended, Some(Ended { total: 5 * MIN }));
    }

    #[test]
    fn lengths_stay_sane() {
        assert_eq!(Timer::countdown(0, 0).view(0).total, 1_000);
        assert_eq!(Timer::countdown(u64::MAX / 2, 0).view(0).total, MAX_MS);
        // Minutes added to a running day-long timer: still a day left at most.
        let day = Timer::countdown(MAX_MS, 0).add(60 * MIN, 0);
        assert_eq!(day.view(0).left, MAX_MS);
        assert_eq!(day.view(0).total, MAX_MS);
    }

    #[test]
    fn idle_ignores_what_needs_a_timer() {
        assert_eq!(Timer::Idle.pause(5), Timer::Idle);
        assert_eq!(Timer::Idle.add(MIN, 0), Timer::Idle);
        assert_eq!(Timer::Idle.tick(5), (Timer::Idle, None));
        let json = serde_json::to_string(&Timer::countdown(MIN, 0)).unwrap();
        assert!(json.contains("\"state\":\"running\""));
        assert_eq!(serde_json::from_str::<Timer>(&json).unwrap(), Timer::countdown(MIN, 0));
    }

    #[test]
    fn what_builds_with_the_pomodoro_saved_still_loads_or_is_dropped() {
        // Their state/timer.json had a phase and a round: a timer that was
        // running goes on as a countdown with what it had left…
        let countdown = r#"{"state":"paused","phase":"countdown","left":3,"total":5,"round":0}"#;
        assert_eq!(
            serde_json::from_str::<Timer>(countdown).unwrap(),
            Timer::Paused { left: 3, total: 5 }
        );
        let focus = r#"{"state":"running","phase":"focus","endsAt":9,"total":5,"round":1}"#;
        assert_eq!(
            serde_json::from_str::<Timer>(focus).unwrap(),
            Timer::Running { ends_at: 9, total: 5 }
        );
        // …and a round waiting to start is no timer (the app deletes the file).
        assert!(serde_json::from_str::<Timer>(r#"{"state":"ready","round":2}"#).is_err());
    }
}
