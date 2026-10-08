//! Automations: the user's own rules — WHEN something happens, IF some
//! conditions hold, THEN do a few things.
//!
//! Everything here is pure (no clock, no Windows): the app feeds what happened
//! and the facts of the moment, and gets back which actions to run. Only rules
//! the user wrote run; actions are a short, safe list (no commands or scripts),
//! and every run is logged.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{ConfigDomain, MigrationError};
use crate::media::MediaCommand;

/// A rule fires at most once a minute, so two rules can never ping-pong.
pub const COOLDOWN_MS: i64 = 60_000;
pub const MAX_RULES: usize = 50;
pub const MAX_STEPS: usize = 8;
pub const MAX_TEXT: usize = 140;
pub const MAX_NAME: usize = 60;
/// Views a rule may open the drop on.
pub const VIEWS: &[&str] = &["clock", "media", "system", "integrations", "chat", "agent"];

/// WHEN: what starts a rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Trigger {
    /// ASTRA starts (with Windows, if it starts with Windows).
    Started,
    /// At a time of day ("HH:MM"), on some days (1 = Monday … 7 = Sunday; none = every day).
    At {
        time: String,
        #[serde(default)]
        days: Vec<u8>,
    },
    MediaStarted,
    MediaStopped,
    /// Claude Code finished, or stopped on an error.
    AgentFinished,
    /// Claude Code asks for permission or has a question.
    AgentNeedsYou,
    /// A game, a video or a presentation goes full screen.
    FullscreenEntered,
    FullscreenLeft,
    /// The battery drops below `percent`.
    BatteryBelow {
        percent: u8,
    },
    /// Something happened in an integration (a payment, a deploy…); any if none named.
    Integration {
        #[serde(default)]
        provider: Option<String>,
    },
}

/// IF: what must be true for the rule to go on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Condition {
    /// Local time between `from` and `to` ("HH:MM"); wraps past midnight.
    Between {
        from: String,
        to: String,
    },
    Days {
        days: Vec<u8>,
    },
    DoNotDisturb {
        on: bool,
    },
    Fullscreen {
        on: bool,
    },
    MediaPlaying {
        on: bool,
    },
    Charging {
        on: bool,
    },
}

/// THEN: what the rule does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Action {
    DoNotDisturb {
        on: bool,
    },
    /// "toggle", "next" or "previous" (what Windows lets ASTRA ask of a player).
    Media {
        command: String,
    },
    /// Open the drop on a view.
    Show {
        view: String,
    },
    /// A short note in the drop.
    Notify {
        text: String,
    },
    /// Open an https address in the default browser.
    OpenUrl {
        url: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub when: Trigger,
    #[serde(default, rename = "if")]
    pub conditions: Vec<Condition>,
    pub then: Vec<Action>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AutomationsConfig {
    pub rules: Vec<Rule>,
}

impl AutomationsConfig {
    /// What `validate` would refuse, dropped (a hand-edited file): a rule with
    /// a problem, a second rule with the same id, rules past the most allowed.
    /// Otherwise one bad rule would make every later save from Settings fail.
    pub fn sanitized(mut self) -> Self {
        let mut seen = std::collections::HashSet::new();
        self.rules.retain(|r| r.problem().is_none() && seen.insert(r.id.clone()));
        self.rules.truncate(MAX_RULES);
        self
    }
}

impl ConfigDomain for AutomationsConfig {
    const FILE: &'static str = "automations.json";
    const VERSION: u32 = 1;

    fn migrate(from: u32, _value: Value) -> Result<Value, MigrationError> {
        Err(MigrationError::Unsupported(from))
    }
}

/// "HH:MM" → minutes after midnight.
pub fn parse_time(s: &str) -> Option<u16> {
    let (h, m) = s.split_once(':')?;
    if h.len() != 2 || m.len() != 2 {
        return None;
    }
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn days_ok(days: &[u8]) -> bool {
    days.len() <= 7 && days.iter().all(|d| (1..=7).contains(d))
}

fn text_ok(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(|c| c.is_control())
}

/// An https address with a host, nothing a shell could misread.
pub fn url_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && url.len() <= 2048 && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"')
}

impl Rule {
    /// Why this rule cannot be saved, if it cannot.
    pub fn problem(&self) -> Option<&'static str> {
        if self.id.is_empty() || self.id.len() > 40 || !self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Some("id");
        }
        if !text_ok(&self.name, MAX_NAME) {
            return Some("name");
        }
        match &self.when {
            Trigger::At { time, days } if parse_time(time).is_none() || !days_ok(days) => return Some("when"),
            Trigger::BatteryBelow { percent } if !(1..=99).contains(percent) => return Some("when"),
            Trigger::Integration { provider: Some(p) } if !crate::integrations::Provider::ALL.iter().any(|q| q.id() == p) => {
                return Some("when")
            }
            _ => {}
        }
        if self.conditions.len() > MAX_STEPS {
            return Some("if");
        }
        for c in &self.conditions {
            let bad = match c {
                Condition::Between { from, to } => parse_time(from).is_none() || parse_time(to).is_none(),
                Condition::Days { days } => days.is_empty() || !days_ok(days),
                _ => false,
            };
            if bad {
                return Some("if");
            }
        }
        if self.then.is_empty() || self.then.len() > MAX_STEPS {
            return Some("then");
        }
        for a in &self.then {
            let bad = match a {
                Action::Media { command } => MediaCommand::parse(command).is_none(),
                Action::Show { view } => !VIEWS.contains(&view.as_str()),
                Action::Notify { text } => !text_ok(text, MAX_TEXT),
                Action::OpenUrl { url } => !url_ok(url),
                Action::DoNotDisturb { .. } => false,
            };
            if bad {
                return Some("then");
            }
        }
        None
    }

    pub fn uses_time(&self) -> bool {
        matches!(self.when, Trigger::At { .. })
    }

    pub fn uses_battery(&self) -> bool {
        matches!(self.when, Trigger::BatteryBelow { .. })
    }

    pub fn uses_fullscreen(&self) -> bool {
        matches!(self.when, Trigger::FullscreenEntered | Trigger::FullscreenLeft)
    }
}

/// Checks a whole set before it is saved: valid rules, unique ids.
pub fn validate(config: &AutomationsConfig) -> Result<(), String> {
    if config.rules.len() > MAX_RULES {
        return Err("too many rules".into());
    }
    let mut seen = std::collections::HashSet::new();
    for r in &config.rules {
        if let Some(p) = r.problem() {
            return Err(format!("{}: {p}", r.id));
        }
        if !seen.insert(r.id.as_str()) {
            return Err(format!("{}: duplicate id", r.id));
        }
    }
    Ok(())
}

/// Something that happened, as the engine sees it.
#[derive(Debug, Clone, PartialEq)]
pub enum Happening {
    Started,
    /// A new minute of local time.
    Minute,
    MediaStarted,
    MediaStopped,
    AgentFinished,
    AgentNeedsYou,
    FullscreenEntered,
    FullscreenLeft,
    /// A battery reading; `previous` is the one before (None for the first).
    Battery {
        percent: u8,
        previous: Option<u8>,
    },
    Integration {
        provider: String,
    },
}

/// The moment a rule is checked in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    /// Local minutes after midnight and ISO weekday (1 = Monday).
    pub minutes: u16,
    pub weekday: u8,
    pub dnd: bool,
    pub fullscreen: bool,
    pub media_playing: bool,
    pub charging: bool,
}

impl Trigger {
    fn matches(&self, h: &Happening, f: &Facts) -> bool {
        match (self, h) {
            (Trigger::Started, Happening::Started)
            | (Trigger::MediaStarted, Happening::MediaStarted)
            | (Trigger::MediaStopped, Happening::MediaStopped)
            | (Trigger::AgentFinished, Happening::AgentFinished)
            | (Trigger::AgentNeedsYou, Happening::AgentNeedsYou)
            | (Trigger::FullscreenEntered, Happening::FullscreenEntered)
            | (Trigger::FullscreenLeft, Happening::FullscreenLeft) => true,
            (Trigger::At { time, days }, Happening::Minute) => {
                parse_time(time) == Some(f.minutes) && (days.is_empty() || days.contains(&f.weekday))
            }
            (Trigger::BatteryBelow { percent }, Happening::Battery { percent: now, previous }) => {
                *now < *percent && previous.is_none_or(|p| p >= *percent)
            }
            (Trigger::Integration { provider }, Happening::Integration { provider: p }) => {
                provider.as_ref().is_none_or(|want| want == p)
            }
            _ => false,
        }
    }
}

impl Condition {
    fn holds(&self, f: &Facts) -> bool {
        match self {
            Condition::Between { from, to } => match (parse_time(from), parse_time(to)) {
                (Some(a), Some(b)) if a < b => (a..b).contains(&f.minutes),
                (Some(a), Some(b)) if a > b => f.minutes >= a || f.minutes < b,
                _ => false,
            },
            Condition::Days { days } => days.contains(&f.weekday),
            Condition::DoNotDisturb { on } => f.dnd == *on,
            Condition::Fullscreen { on } => f.fullscreen == *on,
            Condition::MediaPlaying { on } => f.media_playing == *on,
            Condition::Charging { on } => f.charging == *on,
        }
    }
}

/// A rule that fired, with what to do.
#[derive(Debug, Clone, PartialEq)]
pub struct Firing {
    pub id: String,
    pub name: String,
    pub actions: Vec<Action>,
}

/// Remembers when each rule last fired (for the cooldown and for Settings).
#[derive(Debug, Default)]
pub struct Engine {
    last: HashMap<String, i64>,
}

impl Engine {
    pub fn fire(&mut self, rules: &[Rule], h: &Happening, f: &Facts, now_ms: i64) -> Vec<Firing> {
        let mut out = Vec::new();
        for r in rules {
            if !r.enabled || r.problem().is_some() || !r.when.matches(h, f) {
                continue;
            }
            // `t > now` (the clock went back) does not count as "just ran".
            if self.last.get(&r.id).is_some_and(|t| (0..COOLDOWN_MS).contains(&(now_ms - t))) {
                continue;
            }
            if !r.conditions.iter().all(|c| c.holds(f)) {
                continue;
            }
            self.last.insert(r.id.clone(), now_ms);
            out.push(Firing {
                id: r.id.clone(),
                name: r.name.clone(),
                actions: r.then.clone(),
            });
        }
        out
    }

    /// Marks a rule as run by hand ("Try it").
    pub fn ran(&mut self, id: &str, now_ms: i64) {
        self.last.insert(id.to_string(), now_ms);
    }

    pub fn last_runs(&self) -> HashMap<String, i64> {
        self.last.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(when: Trigger, conditions: Vec<Condition>) -> Rule {
        Rule {
            id: "r1".into(),
            name: "Rule".into(),
            enabled: true,
            when,
            conditions,
            then: vec![Action::DoNotDisturb { on: true }],
        }
    }

    fn facts(minutes: u16, weekday: u8) -> Facts {
        Facts {
            minutes,
            weekday,
            ..Facts::default()
        }
    }

    #[test]
    fn times_parse_strictly() {
        assert_eq!(parse_time("00:00"), Some(0));
        assert_eq!(parse_time("23:59"), Some(1439));
        for bad in ["24:00", "7:00", "07:60", "0700", "aa:bb", ""] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_time_rule_fires_on_its_minute_and_days() {
        let r = vec![rule(
            Trigger::At {
                time: "23:00".into(),
                days: vec![1, 2, 3, 4, 5],
            },
            vec![],
        )];
        let mut e = Engine::default();
        assert!(e.fire(&r, &Happening::Minute, &facts(22 * 60 + 59, 1), 0).is_empty());
        assert!(e.fire(&r, &Happening::Minute, &facts(23 * 60, 6), 0).is_empty(), "Saturday");
        assert_eq!(e.fire(&r, &Happening::Minute, &facts(23 * 60, 1), 0).len(), 1);
    }

    #[test]
    fn conditions_must_all_hold_and_windows_wrap_midnight() {
        let night = Condition::Between {
            from: "22:00".into(),
            to: "07:00".into(),
        };
        let r = vec![rule(
            Trigger::MediaStarted,
            vec![night, Condition::DoNotDisturb { on: false }],
        )];
        let mut e = Engine::default();
        assert_eq!(e.fire(&r, &Happening::MediaStarted, &facts(23 * 60, 3), 0).len(), 1);
        let mut e = Engine::default();
        assert_eq!(e.fire(&r, &Happening::MediaStarted, &facts(6 * 60, 3), 0).len(), 1);
        let mut e = Engine::default();
        assert!(e.fire(&r, &Happening::MediaStarted, &facts(12 * 60, 3), 0).is_empty());
        let busy = Facts {
            dnd: true,
            ..facts(23 * 60, 3)
        };
        let mut e = Engine::default();
        assert!(e.fire(&r, &Happening::MediaStarted, &busy, 0).is_empty());
    }

    #[test]
    fn a_rule_rests_a_minute_between_runs() {
        let r = vec![rule(Trigger::FullscreenEntered, vec![])];
        let mut e = Engine::default();
        let f = Facts::default();
        assert_eq!(e.fire(&r, &Happening::FullscreenEntered, &f, 1_000).len(), 1);
        assert!(e.fire(&r, &Happening::FullscreenEntered, &f, 30_000).is_empty());
        assert_eq!(e.fire(&r, &Happening::FullscreenEntered, &f, 61_001).len(), 1);
        assert!(e.fire(&r, &Happening::FullscreenLeft, &f, 200_000).is_empty());
    }

    #[test]
    fn battery_fires_when_it_crosses_the_line() {
        let r = vec![rule(Trigger::BatteryBelow { percent: 20 }, vec![])];
        let low = |percent, previous| Happening::Battery { percent, previous };
        let mut e = Engine::default();
        assert!(e.fire(&r, &low(25, Some(26)), &Facts::default(), 0).is_empty());
        assert!(
            e.fire(&r, &low(19, Some(19)), &Facts::default(), 0).is_empty(),
            "already below"
        );
        assert_eq!(e.fire(&r, &low(19, Some(20)), &Facts::default(), 0).len(), 1);
        let mut e = Engine::default();
        assert_eq!(e.fire(&r, &low(10, None), &Facts::default(), 0).len(), 1, "first reading");
    }

    #[test]
    fn integrations_match_by_provider() {
        let any = rule(Trigger::Integration { provider: None }, vec![]);
        let stripe = Rule {
            id: "r2".into(),
            ..rule(
                Trigger::Integration {
                    provider: Some("stripe".into()),
                },
                vec![],
            )
        };
        let mut e = Engine::default();
        let fired = e.fire(
            &[any, stripe],
            &Happening::Integration {
                provider: "vercel".into(),
            },
            &Facts::default(),
            0,
        );
        assert_eq!(fired.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), vec!["r1"]);
    }

    #[test]
    fn disabled_or_invalid_rules_never_fire() {
        let mut off = rule(Trigger::Started, vec![]);
        off.enabled = false;
        let mut bad = rule(Trigger::Started, vec![]);
        bad.id = "r2".into();
        bad.then = vec![Action::OpenUrl {
            url: "file:///C:/Windows".into(),
        }];
        let mut e = Engine::default();
        assert!(e.fire(&[off, bad], &Happening::Started, &Facts::default(), 0).is_empty());
    }

    #[test]
    fn validation_names_the_broken_part() {
        let mut r = rule(Trigger::Started, vec![]);
        assert_eq!(r.problem(), None);
        r.name = " ".into();
        assert_eq!(r.problem(), Some("name"));
        r.name = "ok".into();
        r.when = Trigger::At {
            time: "25:00".into(),
            days: vec![],
        };
        assert_eq!(r.problem(), Some("when"));
        r.when = Trigger::Started;
        r.then = vec![Action::Show { view: "settings".into() }];
        assert_eq!(r.problem(), Some("then"));
        r.then = vec![Action::Media { command: "rm".into() }];
        assert_eq!(r.problem(), Some("then"));
        r.then = vec![];
        assert_eq!(r.problem(), Some("then"));
        r.then = vec![Action::Notify { text: "Hi".into() }];
        r.id = "a b".into();
        assert_eq!(r.problem(), Some("id"));

        let dup = AutomationsConfig {
            rules: vec![rule(Trigger::Started, vec![]), rule(Trigger::MediaStopped, vec![])],
        };
        assert!(validate(&dup).unwrap_err().contains("duplicate"));
        assert!(url_ok("https://example.com/a?b=c"));
        for bad in ["http://example.com", "https://", "https://a b", "javascript:alert(1)"] {
            assert!(!url_ok(bad), "{bad}");
        }
    }

    #[test]
    fn a_bad_or_doubled_rule_is_dropped_when_read() {
        // One bad rule in a hand-edited file would make every save from Settings fail.
        let mut bad = rule(Trigger::Started, vec![]);
        bad.id = "bad".into();
        bad.then = vec![];
        let c = AutomationsConfig {
            rules: vec![rule(Trigger::Started, vec![]), rule(Trigger::MediaStopped, vec![]), bad],
        }
        .sanitized();
        assert_eq!(c.rules.len(), 1);
        assert_eq!(c.rules[0].when, Trigger::Started);
        assert_eq!(validate(&c), Ok(()));

        let many = AutomationsConfig {
            rules: (0..MAX_RULES + 5)
                .map(|i| Rule {
                    id: format!("r{i}"),
                    ..rule(Trigger::Started, vec![])
                })
                .collect(),
        }
        .sanitized();
        assert_eq!(many.rules.len(), MAX_RULES);
        assert_eq!(validate(&many), Ok(()));
    }

    #[test]
    fn rules_read_and_write_as_written() {
        let json = r#"{"rules":[{"id":"night","name":"Night","when":{"kind":"at","time":"23:00"},
            "if":[{"kind":"mediaPlaying","on":true}],"then":[{"kind":"media","command":"toggle"},{"kind":"notify","text":"Good night"}]}]}"#;
        let c: AutomationsConfig = serde_json::from_str(json).unwrap();
        assert!(c.rules[0].enabled);
        assert_eq!(validate(&c), Ok(()));
        let back: AutomationsConfig = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(back, c);
    }
}
