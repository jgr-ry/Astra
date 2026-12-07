//! «Hola de nuevo» (Settings › iPhone › «Bloquear al alejarte»): the two
//! things that happen when the user comes back to the PC. Pure: the app
//! (astra-app `proximity` and `welcome`) feeds it what Bluetooth and Windows
//! said, and the clock.
//!
//! - **The screen wakes as the iPhone comes back** (`Return`): only after
//!   ASTRA itself locked the PC because that phone went away, and only once
//!   it has answered `NEAR_CHECKS` looks in a row spanning at least
//!   `NEAR_HOLD_MS` — someone walking past the door with the phone in a
//!   pocket gives one answer at most (classic Bluetooth reaches about 10 m,
//!   through a wall too). Once per return: it must be away `AWAY_CHECKS`
//!   looks in a row again before the screen is woken again, and never more
//!   often than `WAKE_GAP_MS`. Waking the screen never unlocks: Windows still
//!   asks for the PIN or the password (only a credential provider, a
//!   Windows sign-in component, could do otherwise, and ASTRA is none).
//! - **The greeting after unlocking** (`greet`): «Hola de nuevo, Jose» with
//!   how long the PC was locked and what arrived meanwhile (`summarize`),
//!   only after an absence of the minimum chosen (5 min by default), and by
//!   default only when ASTRA locked because the phone went away
//!   (`lock_cause`).
//!
//! The name (`first_name`): the one written in Settings, else the Windows
//! account's first name, else its sign-in name made to look like a name.

use serde::Serialize;

use crate::proximity::{Seen, AWAY_CHECKS};

/// How often the phone is looked for while the PC is locked by ASTRA (more
/// often than `proximity::CHECK_EVERY_MS`: the screen should come on as the
/// user sits down, not 15 s later).
pub const LOCKED_CHECK_MS: u64 = 5_000;
/// This many "near" answers in a row before waking the screen…
pub const NEAR_CHECKS: u32 = 2;
/// …spanning at least this long (the first to the last).
pub const NEAR_HOLD_MS: u64 = 4_000;
/// The screen is not woken again sooner than this.
pub const WAKE_GAP_MS: u64 = 120_000;

/// The greeting's minimum absence, in minutes: the default and the range Settings offers.
pub const DEFAULT_MIN_MINUTES: u16 = 5;
pub const MIN_MINUTES_RANGE: std::ops::RangeInclusive<u16> = 1..=240;
/// The lock Windows reports this soon after ASTRA asked for it is ASTRA's.
pub const OWN_LOCK_WITHIN_MS: i64 = 15_000;
/// A name written in Settings is kept to this many characters.
pub const MAX_NAME: usize = 40;

/// What to do after a look while the PC is locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    Wait,
    /// Turn the screen on (never unlock).
    Screen,
}

/// The phone coming back, from ASTRA's lock until the user unlocks.
#[derive(Debug, Clone)]
pub struct Return {
    /// "Near" answers in a row, and when the first of them came.
    near: u32,
    near_since: u64,
    /// "Away" answers in a row (after a wake: to arm it again).
    away: u32,
    /// May wake the screen at the next return (the phone is away).
    armed: bool,
    last_wake: Option<u64>,
}

impl Default for Return {
    fn default() -> Self {
        Self::new()
    }
}

impl Return {
    /// ASTRA has just locked the PC: the phone is away (that is why).
    pub fn new() -> Self {
        Self {
            near: 0,
            near_since: 0,
            away: AWAY_CHECKS,
            armed: true,
            last_wake: None,
        }
    }

    /// The PC woke from sleep (still locked): the count starts again.
    pub fn rest(&mut self) {
        self.near = 0;
    }

    /// One look's answer at `now` (ms).
    pub fn check(&mut self, seen: Seen, now: u64) -> Wake {
        match seen {
            Seen::Near => {
                self.away = 0;
                if self.near == 0 {
                    self.near_since = now;
                }
                self.near = self.near.saturating_add(1);
                let held = now.saturating_sub(self.near_since) >= NEAR_HOLD_MS;
                let rested = self.last_wake.is_none_or(|w| now.saturating_sub(w) >= WAKE_GAP_MS);
                if self.armed && self.near >= NEAR_CHECKS && held && rested {
                    self.armed = false;
                    self.last_wake = Some(now);
                    Wake::Screen
                } else {
                    Wake::Wait
                }
            }
            Seen::Away => {
                self.near = 0;
                self.away = self.away.saturating_add(1);
                if self.away >= AWAY_CHECKS {
                    self.armed = true;
                }
                Wake::Wait
            }
            // The PC's Bluetooth says nothing: neither near nor away.
            Seen::Unknown => {
                self.near = 0;
                Wake::Wait
            }
        }
    }
}

/// How the session was locked, as Windows reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lock {
    /// When (Unix ms).
    pub at: i64,
    /// ASTRA locked it because the phone went away («Bloquear al alejarte»).
    pub by_phone: bool,
}

/// The lock Windows reported at `locked_at`, knowing when ASTRA last asked
/// for one because the phone went away (`asked_at`): ASTRA's when it came
/// within `OWN_LOCK_WITHIN_MS` after, else the user's (Win+L, the lid, the
/// screen saver, Windows' own Dynamic Lock).
pub fn lock_cause(locked_at: i64, asked_at: Option<i64>) -> Lock {
    let by_phone = asked_at.is_some_and(|a| (0..=OWN_LOCK_WITHIN_MS).contains(&locked_at.saturating_sub(a)));
    Lock { at: locked_at, by_phone }
}

/// What Settings asks of the greeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    /// The greeting's switch.
    pub on: bool,
    /// At least this long locked.
    pub min_minutes: u16,
    /// «Solo si se bloqueó al alejarte».
    pub only_by_phone: bool,
}

/// Unlocked at `now` (Unix ms) after `lock`: how long it was locked (ms) if
/// the greeting is due. Nothing without a lock seen (ASTRA started on the
/// lock screen), with a clock that went back, or below the minimum.
pub fn greet(lock: Option<Lock>, now: i64, rules: Rules) -> Option<i64> {
    let lock = lock?;
    if !rules.on || (rules.only_by_phone && !lock.by_phone) {
        return None;
    }
    let away = now.checked_sub(lock.at).filter(|&a| a > 0)?;
    let min = i64::from(rules.min_minutes.clamp(*MIN_MINUTES_RANGE.start(), *MIN_MINUTES_RANGE.end())) * 60_000;
    (away >= min).then_some(away)
}

/// Something that happened, or is waiting, as the drop holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// A notification from this app (its name).
    Notification { app: String },
    /// A call that was not answered (a missed-call notification).
    MissedCall,
    /// An agent waiting for the user: a permission or a question. Counted
    /// whenever it began: it is waiting now.
    AgentWaiting,
    /// An agent that finished its turn.
    AgentFinished,
    /// A download that finished (it landed in Downloads).
    Download,
}

/// One of them, with when it came (Unix ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrival {
    pub at: i64,
    pub what: What,
}

/// What the greeting says arrived meanwhile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Notifications (not counting the missed calls, said apart).
    pub notifications: u32,
    /// The first three apps they came from, newest first, each once.
    pub apps: Vec<String>,
    pub missed_calls: u32,
    pub agents_waiting: u32,
    pub agents_finished: u32,
    pub downloads: u32,
}

impl Summary {
    /// Nothing new: «Hola de nuevo · todo tranquilo».
    pub fn quiet(&self) -> bool {
        self.notifications + self.missed_calls + self.agents_waiting + self.agents_finished + self.downloads == 0
    }
}

/// What arrived between `since` and `until` (Unix ms, both included), from
/// `items` in any order.
pub fn summarize(items: &[Arrival], since: i64, until: i64) -> Summary {
    let mut s = Summary::default();
    let mut notes: Vec<(i64, &str)> = Vec::new();
    for a in items {
        let within = (since..=until).contains(&a.at);
        match &a.what {
            What::AgentWaiting => s.agents_waiting += 1,
            _ if !within => {}
            What::Notification { app } => {
                s.notifications += 1;
                notes.push((a.at, app));
            }
            What::MissedCall => s.missed_calls += 1,
            What::AgentFinished => s.agents_finished += 1,
            What::Download => s.downloads += 1,
        }
    }
    notes.sort_by_key(|&(at, _)| std::cmp::Reverse(at));
    for (_, app) in notes {
        let app = app.trim();
        if app.is_empty() || s.apps.iter().any(|a| a == app) {
            continue;
        }
        if s.apps.len() == 3 {
            break;
        }
        s.apps.push(app.to_string());
    }
    s
}

/// The name the greeting uses: `chosen` (Settings) when written, else the
/// first of the account's names (`display`: «José García López», or
/// «García López, José» as some domains write it), else the sign-in name
/// (`login`: «jose» → «Jose») when it looks like a name — letters only (a
/// dot, a dash or an underscore splits it: «jose.garcia» → «Jose»); none for
/// «admin», «usuario», «user1234» or the like (then just «Hola de nuevo»).
pub fn first_name(chosen: &str, display: &str, login: &str) -> Option<String> {
    let chosen = chosen.trim();
    if !chosen.is_empty() {
        return Some(chosen.chars().take(MAX_NAME).collect());
    }
    let display = display.trim();
    let given = match display.split_once(',') {
        Some((_, given)) => given.trim(),
        None => display,
    };
    if let Some(first) = given.split_whitespace().next() {
        if first.chars().any(char::is_alphabetic) {
            return Some(first.chars().take(MAX_NAME).collect());
        }
    }
    let login = login.trim().rsplit('\\').next().unwrap_or_default();
    let first = login.split(['.', '-', '_', ' ']).next().unwrap_or_default();
    const NOT_NAMES: &[&str] = &[
        "admin",
        "administrator",
        "administrador",
        "user",
        "usuario",
        "usuari",
        "owner",
        "pc",
        "guest",
        "invitado",
    ];
    if first.chars().count() < 2 || !first.chars().all(char::is_alphabetic) || NOT_NAMES.contains(&first.to_lowercase().as_str())
    {
        return None;
    }
    let mut chars = first.chars();
    let head: String = chars.next().into_iter().flat_map(char::to_uppercase).collect();
    let name = head + &chars.as_str().to_lowercase();
    Some(name.chars().take(MAX_NAME).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: u64 = LOCKED_CHECK_MS;
    const MIN: i64 = 60_000;

    fn looks(r: &mut Return, now: &mut u64, seen: &[Seen]) -> Vec<Wake> {
        seen.iter()
            .map(|&s| {
                let w = r.check(s, *now);
                *now += LOOK;
                w
            })
            .collect()
    }

    use Seen::{Away as A, Near as N, Unknown as U};

    #[test]
    fn wakes_once_the_phone_stays_near_for_two_looks() {
        let mut r = Return::new();
        let mut now = 100_000;
        assert_eq!(
            looks(&mut r, &mut now, &[A, A, N, N]),
            [Wake::Wait, Wake::Wait, Wake::Wait, Wake::Screen]
        );
        // Still near: once is enough.
        assert_eq!(looks(&mut r, &mut now, &[N; 10]), [Wake::Wait; 10]);
    }

    #[test]
    fn walking_past_the_door_does_not_wake_it() {
        let mut r = Return::new();
        let mut now = 0;
        // One answer, then gone again; an answer that says nothing between
        // two nears breaks the run too.
        assert_eq!(looks(&mut r, &mut now, &[N, A, N, U, N, A, A]), [Wake::Wait; 7]);
        // Two looks too close together (a slow answer, then a quick one) are not enough.
        let mut q = Return::new();
        assert_eq!(q.check(N, 10_000), Wake::Wait);
        assert_eq!(q.check(N, 10_000 + NEAR_HOLD_MS - 1), Wake::Wait);
        assert_eq!(q.check(N, 10_000 + NEAR_HOLD_MS), Wake::Screen);
    }

    #[test]
    fn away_again_then_back_wakes_it_again_but_not_too_often() {
        let mut r = Return::new();
        let mut now = 0;
        assert_eq!(looks(&mut r, &mut now, &[N, N])[1], Wake::Screen);
        // Left again without unlocking: armed after three aways in a row.
        assert_eq!(looks(&mut r, &mut now, &[A, A]), [Wake::Wait; 2]);
        assert_eq!(looks(&mut r, &mut now, &[N, N]), [Wake::Wait; 2], "only two aways: not armed");
        assert_eq!(looks(&mut r, &mut now, &[A, A, A]), [Wake::Wait; 3]);
        // Back within two minutes of the last wake: it waits for the gap.
        let back = looks(&mut r, &mut now, &[N; 30]);
        let woke = back
            .iter()
            .position(|&w| w == Wake::Screen)
            .expect("wakes once the gap is over");
        assert_eq!(back.iter().filter(|&&w| w == Wake::Screen).count(), 1);
        assert!(woke > 0);
    }

    #[test]
    fn a_wake_from_sleep_starts_the_count_again() {
        let mut r = Return::new();
        assert_eq!(r.check(N, 0), Wake::Wait);
        r.rest();
        assert_eq!(r.check(N, LOOK), Wake::Wait);
        assert_eq!(r.check(N, 2 * LOOK), Wake::Screen);
    }

    #[test]
    fn whose_lock_it_was() {
        assert!(lock_cause(1_000_500, Some(1_000_000)).by_phone);
        assert!(lock_cause(1_000_000 + OWN_LOCK_WITHIN_MS, Some(1_000_000)).by_phone);
        // Win+L long after ASTRA's last lock, or before it, or never: the user's.
        assert!(!lock_cause(1_000_001 + OWN_LOCK_WITHIN_MS, Some(1_000_000)).by_phone);
        assert!(!lock_cause(999_000, Some(1_000_000)).by_phone);
        assert!(!lock_cause(1_000_000, None).by_phone);
    }

    const RULES: Rules = Rules {
        on: true,
        min_minutes: DEFAULT_MIN_MINUTES,
        only_by_phone: true,
    };

    #[test]
    fn greets_after_five_minutes_locked_for_the_phone() {
        let phone = Some(Lock { at: 0, by_phone: true });
        assert_eq!(greet(phone, 5 * MIN - 1, RULES), None);
        assert_eq!(greet(phone, 5 * MIN, RULES), Some(5 * MIN));
        assert_eq!(greet(phone, 42 * MIN, RULES), Some(42 * MIN));
        // Off; no lock seen; a clock that went back.
        assert_eq!(greet(phone, 42 * MIN, Rules { on: false, ..RULES }), None);
        assert_eq!(greet(None, 42 * MIN, RULES), None);
        assert_eq!(
            greet(
                Some(Lock {
                    at: 10 * MIN,
                    by_phone: true
                }),
                0,
                RULES
            ),
            None
        );
    }

    #[test]
    fn a_manual_lock_greets_only_when_asked() {
        let manual = Some(Lock { at: 0, by_phone: false });
        assert_eq!(greet(manual, 30 * MIN, RULES), None);
        let any = Rules {
            only_by_phone: false,
            ..RULES
        };
        assert_eq!(greet(manual, 30 * MIN, any), Some(30 * MIN));
        // The minimum chosen, kept within its range.
        assert_eq!(greet(manual, 20 * MIN, Rules { min_minutes: 30, ..any }), None);
        assert_eq!(greet(manual, 30_000, Rules { min_minutes: 0, ..any }), None);
        assert_eq!(greet(manual, MIN, Rules { min_minutes: 0, ..any }), Some(MIN));
    }

    fn note(at: i64, app: &str) -> Arrival {
        Arrival {
            at,
            what: What::Notification { app: app.into() },
        }
    }

    #[test]
    fn summary_of_a_lunch_break() {
        let (since, until) = (1_000 * MIN, 1_042 * MIN);
        let items = [
            note(999 * MIN, "Outlook"), // before leaving: not counted
            note(1_005 * MIN, "WhatsApp"),
            note(1_010 * MIN, "Discord"),
            note(1_020 * MIN, "WhatsApp"),
            note(1_030 * MIN, "Teams"),
            note(1_031 * MIN, "Slack"),
            Arrival {
                at: 1_012 * MIN,
                what: What::MissedCall,
            },
            // Waiting since before the lock: still waiting now.
            Arrival {
                at: 990 * MIN,
                what: What::AgentWaiting,
            },
            Arrival {
                at: 1_015 * MIN,
                what: What::AgentFinished,
            },
            Arrival {
                at: 995 * MIN,
                what: What::AgentFinished,
            },
            Arrival {
                at: 1_001 * MIN,
                what: What::Download,
            },
            Arrival {
                at: 1_041 * MIN,
                what: What::Download,
            },
            Arrival {
                at: 1_043 * MIN,
                what: What::Download,
            }, // after: not counted
        ];
        let s = summarize(&items, since, until);
        assert_eq!(
            s,
            Summary {
                notifications: 5,
                apps: vec!["Slack".into(), "Teams".into(), "WhatsApp".into()],
                missed_calls: 1,
                agents_waiting: 1,
                agents_finished: 1,
                downloads: 2,
            }
        );
        assert!(!s.quiet());
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["missedCalls"], 1);
        assert_eq!(json["agentsWaiting"], 1);
    }

    #[test]
    fn nothing_new_is_quiet() {
        let s = summarize(
            &[
                note(10, "Outlook"),
                Arrival {
                    at: 10,
                    what: What::Download,
                },
            ],
            100,
            200,
        );
        assert!(s.quiet());
        assert_eq!(s, Summary::default());
        assert!(summarize(&[], 0, 1).quiet());
        // An agent waiting is never quiet, whenever it began.
        assert!(!summarize(
            &[Arrival {
                at: 0,
                what: What::AgentWaiting
            }],
            100,
            200
        )
        .quiet());
    }

    #[test]
    fn names() {
        assert_eq!(first_name("  Pepe ", "José García", "jose").as_deref(), Some("Pepe"));
        assert_eq!(first_name("", "José García López", "jgr").as_deref(), Some("José"));
        assert_eq!(first_name("", "García López, José", "").as_deref(), Some("José"));
        assert_eq!(first_name("", "", "jose").as_deref(), Some("Jose"));
        assert_eq!(first_name("", "", "PC-CASA\\JOSE").as_deref(), Some("Jose"));
        assert_eq!(first_name("", "", "jose.garcia").as_deref(), Some("Jose"));
        assert_eq!(first_name("", "", "núria").as_deref(), Some("Núria"));
        for none in ["", "admin", "Usuario", "user1234", "x", "12345"] {
            assert_eq!(first_name("", "", none), None, "{none}");
        }
        // A display name that is only digits is no name: the login is used.
        assert_eq!(first_name("", "1234", "marta").as_deref(), Some("Marta"));
        assert_eq!(first_name(&"a".repeat(80), "", "").map(|n| n.chars().count()), Some(MAX_NAME));
    }
}
