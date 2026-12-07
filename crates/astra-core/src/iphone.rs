//! iPhone → PC through Shortcuts (Atajos): what the iPhone may tell ASTRA
//! besides a note (`crate::shortcuts`), on the same listener, with the same
//! token, limits and home-network rule. Pure; the app runs it
//! (crates/astra-app/src/iphone.rs). Each one is off until switched on in
//! Settings › iPhone (`config::IphoneSettings`), and a switch that is off
//! answers 404, as if it did not exist.
//!
//! - `POST /focus` `{"focus": "Trabajo", "on": true}`: a Focus came on or
//!   went off on the iPhone (a Personal Automation «Al activar/desactivar un
//!   modo de concentración»). Each Focus maps to Do not disturb, one of
//!   ASTRA's modes or nothing (Settings, `FocusRule`). Off puts back only
//!   what ASTRA did for it (`FocusState`).
//! - `POST /open` `{"value": "https://…" | "text"}`: «Abrir en el PC», from
//!   the share sheet. A link (http or https only) waits for a click on
//!   Abrir; text has Copiar, cut at `MAX_TEXT` characters. Nothing opens by
//!   itself.
//! - `POST /battery` `{"level": 45, "charging": false}`: the iPhone's
//!   battery (an automation «Nivel de batería» or «Cargador»). Kept to show
//!   beside the PC's own; under the threshold (20 % by default), an alert.

use serde::{Deserialize, Serialize};

use crate::personality::Mode;
use crate::shortcuts::{clean, safe_link, Reject};

pub const PATH_FOCUS: &str = "/focus";
pub const PATH_OPEN: &str = "/open";
pub const PATH_BATTERY: &str = "/battery";
/// The longest body for a Focus or a battery level.
pub const MAX_SMALL_BODY: usize = 1024;
/// The most characters of text «Abrir en el PC» keeps (the rest is cut).
pub const MAX_TEXT: usize = 4000;
/// The longest Focus name kept (iOS names are short).
pub const MAX_FOCUS_NAME: usize = 40;
/// How many Focus rules Settings keeps.
pub const MAX_RULES: usize = 12;
/// The low-battery threshold: its range and default (percent).
pub const LOW_RANGE: std::ops::RangeInclusive<u8> = 5..=50;
pub const LOW_DEFAULT: u8 = 20;
/// A battery level older than this is not shown in the closed island.
pub const BATTERY_FRESH_MS: u64 = 2 * 60 * 60 * 1000;
/// …nor anywhere, older than this.
pub const BATTERY_KEEP_MS: u64 = 24 * 60 * 60 * 1000;

// ── Reading a value as the Shortcuts app sends it ─────────────────────────────

/// A yes or no as a Shortcut may send it: a Boolean, a number, or the words
/// its "Text" fields hold in Spanish, Catalan or English.
fn yes_no(v: &serde_json::Value) -> Option<bool> {
    match v {
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::Number(n) => n.as_f64().map(|f| f != 0.0),
        serde_json::Value::String(s) => match fold(s).as_str() {
            "true" | "yes" | "si" | "on" | "1" | "activado" | "activada" | "activat" | "encendido" => Some(true),
            "false" | "no" | "off" | "0" | "desactivado" | "desactivada" | "desactivat" | "apagado" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// Lower case, no accents, single spaces: how names are compared.
pub fn fold(s: &str) -> String {
    let lower: String = s
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ç' => 'c',
            '’' | '\'' => '\'',
            c => c,
        })
        .collect();
    lower.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn object(bytes: &[u8], max: usize) -> Result<serde_json::Map<String, serde_json::Value>, Reject> {
    if bytes.len() > max {
        return Err(Reject::TooLarge);
    }
    match serde_json::from_slice(bytes).map_err(|_| Reject::BadRequest)? {
        serde_json::Value::Object(map) => Ok(map),
        _ => Err(Reject::BadRequest),
    }
}

/// The first of `keys` present in `map`.
fn field<'a>(map: &'a serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<&'a serde_json::Value> {
    keys.iter().find_map(|k| map.get(*k))
}

fn text_of(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

// ── Focus ─────────────────────────────────────────────────────────────────────

/// A Focus came on or went off on the iPhone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusChange {
    /// As the iPhone names it ("Trabajo"); empty only when going off (then:
    /// whichever ASTRA acted for).
    pub name: String,
    pub on: bool,
}

/// The body of `/focus`: `{"focus": "<name>", "on": true|false}`.
pub fn parse_focus(bytes: &[u8]) -> Result<FocusChange, Reject> {
    let map = object(bytes, MAX_SMALL_BODY)?;
    let on = field(&map, &["on", "state", "active"])
        .and_then(yes_no)
        .ok_or(Reject::BadRequest)?;
    let name = match field(&map, &["focus", "name", "mode"]) {
        Some(v) => text_of(v).ok_or(Reject::BadRequest)?,
        None => String::new(),
    };
    let name: String = clean(&name).replace(['\n', '\t'], " ").chars().take(MAX_FOCUS_NAME).collect();
    let name = name.trim().to_string();
    if name.is_empty() && on {
        return Err(Reject::BadRequest);
    }
    Ok(FocusChange { name, on })
}

/// What a Focus does on the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FocusAction {
    /// Nothing (only the alert).
    Nothing,
    /// ASTRA's Do not disturb.
    Dnd,
    /// One of ASTRA's modes.
    Work,
    Game,
    Night,
}

impl FocusAction {
    pub fn mode(self) -> Option<Mode> {
        match self {
            FocusAction::Work => Some(Mode::Work),
            FocusAction::Game => Some(Mode::Game),
            FocusAction::Night => Some(Mode::Night),
            FocusAction::Nothing | FocusAction::Dnd => None,
        }
    }
}

/// One line of the table in Settings: a Focus by its name, and what it does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusRule {
    pub name: String,
    pub action: FocusAction,
}

/// The iPhone's own Focus modes as named in other languages: the same rule
/// answers for each (a phone in English, a Settings table in Spanish).
const SAME_FOCUS: &[(&str, &[&str])] = &[
    ("no molestar", &["do not disturb", "no molestis", "dnd"]),
    ("dormir", &["sleep", "son"]),
    ("trabajo", &["work", "feina"]),
    ("personal", &[]),
    ("conducir", &["driving", "conduccio"]),
    ("lectura", &["reading"]),
    ("fitness", &[]),
    ("juego", &["gaming", "game", "joc"]),
    ("atencion plena", &["mindfulness", "atencio plena"]),
];

/// The name a Focus is matched by: folded, and the system Focus modes in
/// English or Catalan as their Spanish name.
pub fn focus_key(name: &str) -> String {
    let f = fold(name);
    SAME_FOCUS
        .iter()
        .find(|(es, others)| *es == f || others.contains(&f.as_str()))
        .map_or(f, |(es, _)| es.to_string())
}

/// The table ASTRA starts with: No molestar and Dormir → Do not disturb,
/// Trabajo → the Work mode, Personal → nothing.
pub fn default_rules() -> Vec<FocusRule> {
    let rule = |name: &str, action| FocusRule {
        name: name.to_string(),
        action,
    };
    vec![
        rule("No molestar", FocusAction::Dnd),
        rule("Dormir", FocusAction::Dnd),
        rule("Trabajo", FocusAction::Work),
        rule("Personal", FocusAction::Nothing),
    ]
}

/// The table as kept: names cleaned and short, no empty one, each Focus once
/// (the first wins), at most `MAX_RULES`.
pub fn sanitize_rules(rules: Vec<FocusRule>) -> Vec<FocusRule> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for r in rules {
        let name: String = clean(&r.name)
            .replace(['\n', '\t'], " ")
            .chars()
            .take(MAX_FOCUS_NAME)
            .collect();
        let name = name.trim().to_string();
        let key = focus_key(&name);
        if name.is_empty() || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(FocusRule { name, action: r.action });
        if out.len() == MAX_RULES {
            break;
        }
    }
    out
}

/// What the Focus `name` does: its rule, or nothing for one not in the table.
pub fn action_for(rules: &[FocusRule], name: &str) -> FocusAction {
    let key = focus_key(name);
    rules
        .iter()
        .find(|r| focus_key(&r.name) == key)
        .map_or(FocusAction::Nothing, |r| r.action)
}

/// Where things stand on the PC when a Focus changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub dnd: bool,
    pub mode: Mode,
}

/// What to change on the PC (nothing where `None`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Plan {
    pub dnd: Option<bool>,
    pub mode: Option<Mode>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.dnd.is_none() && self.mode.is_none()
    }

    /// Without the changes that would leave things as they are (a Focus
    /// that replaces another one doing the same: no flicker).
    fn net(mut self, now: Now) -> Plan {
        if self.dnd == Some(now.dnd) {
            self.dnd = None;
        }
        if self.mode == Some(now.mode) {
            self.mode = None;
        }
        self
    }
}

/// What ASTRA did for the Focus on now, to put back when it goes off (kept
/// in a state file: a restart in between still undoes it).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FocusState {
    /// The Focus ASTRA acted for (its key, `focus_key`).
    pub focus: Option<String>,
    /// Do not disturb is on because ASTRA turned it on.
    pub dnd_ours: bool,
    /// The mode ASTRA switched from, and to.
    pub mode_from: Option<Mode>,
    pub mode_to: Option<Mode>,
}

impl FocusState {
    /// Whether ASTRA has something of its own to put back.
    pub fn holds(&self) -> bool {
        self.dnd_ours || self.mode_to.is_some()
    }

    /// The Focus `name` came on, asking for `action`. A Focus ASTRA acted
    /// for before is undone first (the iPhone has one Focus at a time; its
    /// "off" may come after the next one's "on").
    pub fn turn_on(&mut self, name: &str, action: FocusAction, now: Now) -> Plan {
        let mut plan = self.undo(now);
        let after = Now {
            dnd: plan.dnd.unwrap_or(now.dnd),
            mode: plan.mode.unwrap_or(now.mode),
        };
        match action {
            FocusAction::Dnd if !after.dnd => {
                plan.dnd = Some(true);
                self.dnd_ours = true;
            }
            a => {
                if let Some(m) = a.mode().filter(|m| *m != after.mode) {
                    plan.mode = Some(m);
                    self.mode_from = Some(after.mode);
                    self.mode_to = Some(m);
                }
            }
        }
        self.focus = self.holds().then(|| focus_key(name));
        plan.net(now)
    }

    /// The Focus `name` went off: what ASTRA did for it goes back. Another
    /// Focus going off (one ASTRA did nothing for) changes nothing; an empty
    /// name is whichever is on.
    pub fn turn_off(&mut self, name: &str, now: Now) -> Plan {
        let Some(focus) = &self.focus else { return Plan::default() };
        if !name.trim().is_empty() && focus_key(name) != *focus {
            return Plan::default();
        }
        self.undo(now)
    }

    /// The feature was switched off: whatever it did goes back now.
    pub fn stop(&mut self, now: Now) -> Plan {
        self.undo(now)
    }

    /// What the user changed meanwhile is theirs: Do not disturb they turned
    /// off, a mode they left. Called before each change.
    pub fn observe(&mut self, now: Now) {
        if self.dnd_ours && !now.dnd {
            self.dnd_ours = false;
        }
        if self.mode_to.is_some_and(|m| m != now.mode) {
            self.mode_from = None;
            self.mode_to = None;
        }
        if !self.holds() {
            self.focus = None;
        }
    }

    fn undo(&mut self, now: Now) -> Plan {
        self.observe(now);
        let plan = Plan {
            dnd: self.dnd_ours.then_some(false),
            mode: self.mode_to.and(self.mode_from),
        };
        *self = FocusState::default();
        plan
    }
}

/// What the island says about a Focus change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusDid {
    /// Do not disturb came on.
    Dnd,
    /// This mode came on.
    Mode(Mode),
    /// What ASTRA did was put back.
    Back,
    /// Nothing changed on the PC.
    Nothing,
}

impl FocusDid {
    /// As the island reads it: `dnd`, `work`, `game`, `night`, `back`, `nothing`.
    pub fn id(self) -> &'static str {
        match self {
            FocusDid::Dnd => "dnd",
            FocusDid::Mode(m) => m.id(),
            FocusDid::Back => "back",
            FocusDid::Nothing => "nothing",
        }
    }
}

/// What a change did, from the plan made for it.
pub fn did(on: bool, plan: &Plan) -> FocusDid {
    match (on, plan.mode, plan.dnd) {
        (true, Some(m), _) if m != Mode::Normal => FocusDid::Mode(m),
        (true, _, Some(true)) => FocusDid::Dnd,
        (_, None, None) => FocusDid::Nothing,
        _ => FocusDid::Back,
    }
}

/// Whether a change is worth an alert: a Focus on always is (the user set
/// the automation up for it); one going off only if something went back.
pub fn worth_saying(on: bool, did: FocusDid) -> bool {
    on || did != FocusDid::Nothing
}

// ── «Abrir en el PC» ─────────────────────────────────────────────────────────

/// What «Abrir en el PC» brings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handoff {
    /// A link (http or https only), opened only by a click on Abrir.
    Link(String),
    /// Text, with Copiar; `cut` when it was longer than `MAX_TEXT`.
    Text { text: String, cut: bool },
}

/// The body of `/open`: `{"value": "…"}`, and optionally `"type"`: `url`
/// (refused unless an http or https link) or `text`. Without a type, an
/// http/https link (or `www.…`) is a link and anything else is text — a
/// `file:` or `javascript:` link is only ever text to copy.
pub fn parse_open(bytes: &[u8]) -> Result<Handoff, Reject> {
    let map = object(bytes, crate::shortcuts::MAX_BODY)?;
    let raw = field(&map, &["value", "url", "text", "input"])
        .and_then(text_of)
        .ok_or(Reject::BadRequest)?;
    let value = clean(&raw);
    if value.is_empty() {
        return Err(Reject::BadRequest);
    }
    let kind = match field(&map, &["type", "kind"]) {
        Some(v) => Some(fold(&text_of(v).ok_or(Reject::BadRequest)?)),
        None => None,
    };
    let as_link = || {
        safe_link(&value).or_else(|| {
            let bare = value.to_ascii_lowercase().starts_with("www.") && !value.contains(char::is_whitespace);
            bare.then(|| safe_link(&format!("https://{value}"))).flatten()
        })
    };
    match kind.as_deref() {
        Some("url" | "link" | "enlace") => as_link().map(Handoff::Link).ok_or(Reject::BadRequest),
        Some("text" | "texto" | "text plain") => Ok(cut_text(&value)),
        Some(_) => Err(Reject::BadRequest),
        None => Ok(as_link().map_or_else(|| cut_text(&value), Handoff::Link)),
    }
}

fn cut_text(value: &str) -> Handoff {
    let count = value.chars().count();
    if count <= MAX_TEXT {
        return Handoff::Text {
            text: value.to_string(),
            cut: false,
        };
    }
    let mut text: String = value.chars().take(MAX_TEXT - 1).collect();
    text = text.trim_end().to_string();
    text.push('…');
    Handoff::Text { text, cut: true }
}

/// A link's domain as shown: the host without `www.`, the port or the path.
pub fn domain_of(link: &str) -> String {
    let rest = link.split_once("://").map_or(link, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if host.starts_with('[') {
        host.split_inclusive(']').next().unwrap_or(host)
    } else {
        host.split(':').next().unwrap_or(host)
    };
    let host = host.to_ascii_lowercase();
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

// ── Battery ───────────────────────────────────────────────────────────────────

/// The iPhone's battery as it said it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryReport {
    pub percent: u8,
    pub charging: bool,
}

/// The body of `/battery`: `{"level": 0–100, "charging": true|false}`.
/// «Obtener nivel de batería» gives 0–100; a fraction under 1 (0.45) is
/// taken as one of the whole. `charging` may be left out (not charging).
pub fn parse_battery(bytes: &[u8]) -> Result<BatteryReport, Reject> {
    let map = object(bytes, MAX_SMALL_BODY)?;
    let level = match field(&map, &["level", "battery", "percent"]).ok_or(Reject::BadRequest)? {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>().ok(),
        _ => None,
    }
    .filter(|f| f.is_finite())
    .ok_or(Reject::BadRequest)?;
    let level = if level > 0.0 && level < 1.0 { level * 100.0 } else { level };
    if !(0.0..=100.0).contains(&level) {
        return Err(Reject::BadRequest);
    }
    let charging = match field(&map, &["charging", "isCharging", "charger"]) {
        Some(v) => yes_no(v).ok_or(Reject::BadRequest)?,
        None => false,
    };
    Ok(BatteryReport {
        percent: level.round() as u8,
        charging,
    })
}

/// A threshold as kept: in `LOW_RANGE`.
pub fn sanitize_low(threshold: u8) -> u8 {
    threshold.clamp(*LOW_RANGE.start(), *LOW_RANGE.end())
}

/// An alert a new level is worth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryAlert {
    /// Down to the threshold (or under), not charging: once, until it
    /// charges or goes back over it.
    Low,
    /// It started charging.
    Charging,
}

/// The battery's last level, and whether the low alert was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BatteryWatch {
    pub last: Option<BatteryReport>,
    pub warned: bool,
}

impl BatteryWatch {
    /// A new level: the alert it is worth, if any.
    pub fn report(&mut self, r: BatteryReport, threshold: u8) -> Option<BatteryAlert> {
        let was_charging = self.last.is_some_and(|l| l.charging);
        self.last = Some(r);
        if r.charging || r.percent > threshold {
            self.warned = false;
        }
        if r.charging {
            return (!was_charging).then_some(BatteryAlert::Charging);
        }
        if r.percent <= threshold && !self.warned {
            self.warned = true;
            return Some(BatteryAlert::Low);
        }
        None
    }
}

/// Whether a level read at `at_ms` may still show at `now_ms` (Unix ms):
/// in the closed island (`island`) or at all.
pub fn battery_fresh(at_ms: u64, now_ms: u64, island: bool) -> bool {
    now_ms.saturating_sub(at_ms) <= if island { BATTERY_FRESH_MS } else { BATTERY_KEEP_MS }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: Now = Now {
        dnd: false,
        mode: Mode::Normal,
    };

    #[test]
    fn focus_bodies_as_shortcuts_send_them() {
        assert_eq!(
            parse_focus(br#"{"focus":" Trabajo ","on":true}"#),
            Ok(FocusChange {
                name: "Trabajo".into(),
                on: true
            })
        );
        assert_eq!(
            parse_focus(br#"{"name":"Dormir","state":"Desactivado"}"#),
            Ok(FocusChange {
                name: "Dormir".into(),
                on: false
            })
        );
        assert_eq!(parse_focus(r#"{"focus":"Sí","on":"sí"}"#.as_bytes()).map(|f| f.on), Ok(true));
        assert_eq!(parse_focus(br#"{"on":0}"#).map(|f| f.name), Ok(String::new()));
        let long = format!(r#"{{"focus":"{}","on":true}}"#, "a".repeat(200));
        assert_eq!(parse_focus(long.as_bytes()).map(|f| f.name.len()), Ok(MAX_FOCUS_NAME));
        for bad in [
            &br#"{"focus":"Trabajo"}"#[..],
            br#"{"focus":"Trabajo","on":"maybe"}"#,
            br#"{"focus":"  ","on":true}"#,
            br#"{"focus":["Trabajo"],"on":true}"#,
            br#"["Trabajo",true]"#,
            b"Trabajo",
            b"",
        ] {
            assert_eq!(parse_focus(bad), Err(Reject::BadRequest), "{}", String::from_utf8_lossy(bad));
        }
        let huge = format!(r#"{{"focus":"Trabajo","on":true,"x":"{}"}}"#, "a".repeat(MAX_SMALL_BODY));
        assert_eq!(parse_focus(huge.as_bytes()), Err(Reject::TooLarge));
    }

    #[test]
    fn focus_names_match_in_any_case_accent_or_language() {
        let rules = default_rules();
        assert_eq!(action_for(&rules, "Trabajo"), FocusAction::Work);
        assert_eq!(action_for(&rules, "  TRABAJO "), FocusAction::Work);
        assert_eq!(action_for(&rules, "Work"), FocusAction::Work);
        assert_eq!(action_for(&rules, "Feina"), FocusAction::Work);
        assert_eq!(action_for(&rules, "Do Not Disturb"), FocusAction::Dnd);
        assert_eq!(action_for(&rules, "No molestis"), FocusAction::Dnd);
        assert_eq!(action_for(&rules, "Sleep"), FocusAction::Dnd);
        assert_eq!(action_for(&rules, "Personal"), FocusAction::Nothing);
        // One not in the table: nothing (only the alert).
        assert_eq!(action_for(&rules, "Gimnasio"), FocusAction::Nothing);
        let mine = vec![FocusRule {
            name: "Estudiar ñ".into(),
            action: FocusAction::Night,
        }];
        assert_eq!(action_for(&mine, "estudiar Ñ"), FocusAction::Night);
    }

    #[test]
    fn the_table_is_kept_clean() {
        let r = |name: &str, action| FocusRule {
            name: name.into(),
            action,
        };
        let kept = sanitize_rules(vec![
            r(" Trabajo\n", FocusAction::Work),
            r("trabajo", FocusAction::Dnd),
            r("Work", FocusAction::Dnd),
            r("   ", FocusAction::Dnd),
            r(&"x".repeat(90), FocusAction::Nothing),
        ]);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0], r("Trabajo", FocusAction::Work));
        assert_eq!(kept[1].name.chars().count(), MAX_FOCUS_NAME);
        let many = (0..30).map(|i| r(&format!("F{i}"), FocusAction::Nothing)).collect();
        assert_eq!(sanitize_rules(many).len(), MAX_RULES);
        assert_eq!(sanitize_rules(default_rules()), default_rules());
    }

    #[test]
    fn a_focus_turns_dnd_on_and_off_again() {
        let mut s = FocusState::default();
        let plan = s.turn_on("Dormir", FocusAction::Dnd, N);
        assert_eq!(
            plan,
            Plan {
                dnd: Some(true),
                mode: None
            }
        );
        assert_eq!(did(true, &plan), FocusDid::Dnd);
        assert_eq!(did(true, &plan).id(), "dnd");
        let on = Now { dnd: true, ..N };
        // Another Focus going off is not this one.
        assert!(s.turn_off("Trabajo", on).is_empty());
        let back = s.turn_off("dormir", on);
        assert_eq!(
            back,
            Plan {
                dnd: Some(false),
                mode: None
            }
        );
        assert_eq!(did(false, &back), FocusDid::Back);
        assert_eq!(s, FocusState::default());
        // Twice off: nothing more.
        assert!(s.turn_off("Dormir", N).is_empty());
    }

    #[test]
    fn dnd_already_on_is_the_users_and_stays() {
        let mut s = FocusState::default();
        let on = Now { dnd: true, ..N };
        let plan = s.turn_on("No molestar", FocusAction::Dnd, on);
        assert!(plan.is_empty());
        assert_eq!(did(true, &plan), FocusDid::Nothing);
        assert!(worth_saying(true, FocusDid::Nothing));
        assert!(s.turn_off("No molestar", on).is_empty());
        assert!(!worth_saying(false, FocusDid::Nothing));
    }

    #[test]
    fn what_the_user_changed_meanwhile_is_theirs() {
        // Do not disturb turned off by hand: the Focus going off leaves it.
        let mut s = FocusState::default();
        s.turn_on("Dormir", FocusAction::Dnd, N);
        assert!(s.turn_off("Dormir", N).is_empty());
        // A mode switched by hand meanwhile (Work → Game): not put back.
        let mut s = FocusState::default();
        let plan = s.turn_on("Trabajo", FocusAction::Work, N);
        assert_eq!(plan.mode, Some(Mode::Work));
        assert_eq!(did(true, &plan), FocusDid::Mode(Mode::Work));
        assert_eq!(did(true, &plan).id(), "work");
        let game = Now { mode: Mode::Game, ..N };
        assert!(s.turn_off("Trabajo", game).is_empty());
    }

    #[test]
    fn a_mode_goes_back_to_the_one_before() {
        let mut s = FocusState::default();
        let night = Now { mode: Mode::Night, ..N };
        let plan = s.turn_on("Trabajo", FocusAction::Work, night);
        assert_eq!(plan.mode, Some(Mode::Work));
        let work = Now { mode: Mode::Work, ..N };
        assert_eq!(s.turn_off("", work).mode, Some(Mode::Night));
        // Already in that mode: nothing to do, nothing to undo.
        let mut s = FocusState::default();
        assert!(s.turn_on("Trabajo", FocusAction::Work, work).is_empty());
        assert!(!s.holds() && s.focus.is_none());
        assert!(s.turn_off("Trabajo", work).is_empty());
    }

    #[test]
    fn one_focus_after_another_undoes_the_first() {
        // Trabajo (Work mode) → Dormir (Do not disturb): Work goes back to
        // Normal, Do not disturb comes on; then Trabajo's late "off" is ignored.
        let mut s = FocusState::default();
        s.turn_on("Trabajo", FocusAction::Work, N);
        let work = Now { mode: Mode::Work, ..N };
        let plan = s.turn_on("Dormir", FocusAction::Dnd, work);
        assert_eq!(
            plan,
            Plan {
                dnd: Some(true),
                mode: Some(Mode::Normal)
            }
        );
        let sleeping = Now { dnd: true, ..N };
        assert!(s.turn_off("Trabajo", sleeping).is_empty());
        assert_eq!(s.turn_off("Dormir", sleeping).dnd, Some(false));
        // Dormir → No molestar (both Do not disturb): no flicker, still ours.
        let mut s = FocusState::default();
        s.turn_on("Dormir", FocusAction::Dnd, N);
        assert!(s.turn_on("No molestar", FocusAction::Dnd, sleeping).is_empty());
        assert!(s.dnd_ours);
        assert_eq!(s.turn_off("Do Not Disturb", sleeping).dnd, Some(false));
        // Then one that does nothing: what the first did goes back.
        let mut s = FocusState::default();
        s.turn_on("Dormir", FocusAction::Dnd, N);
        let plan = s.turn_on("Personal", FocusAction::Nothing, sleeping);
        assert_eq!(plan.dnd, Some(false));
        assert_eq!(did(true, &plan), FocusDid::Back);
    }

    #[test]
    fn switched_off_puts_back_and_survives_a_restart() {
        let mut s = FocusState::default();
        s.turn_on("Trabajo", FocusAction::Work, N);
        let kept: FocusState = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(kept, s);
        let mut kept = kept;
        let work = Now { mode: Mode::Work, ..N };
        assert_eq!(kept.stop(work).mode, Some(Mode::Normal));
        assert!(kept.stop(N).is_empty());
        // A file from elsewhere (or broken) reads as nothing held.
        let odd: FocusState = serde_json::from_str(r#"{"focus":3}"#).unwrap_or_default();
        assert!(!odd.holds());
    }

    #[test]
    fn open_takes_links_and_text_never_other_links() {
        assert_eq!(
            parse_open(br#"{"value":" https://www.youtube.com/watch?v=1 "}"#),
            Ok(Handoff::Link("https://www.youtube.com/watch?v=1".into()))
        );
        assert_eq!(
            parse_open(br#"{"value":"www.elpais.com/hoy"}"#),
            Ok(Handoff::Link("https://www.elpais.com/hoy".into()))
        );
        assert_eq!(
            parse_open(br#"{"url":"http://192.168.1.5:8080","type":"URL"}"#),
            Ok(Handoff::Link("http://192.168.1.5:8080".into()))
        );
        assert_eq!(
            parse_open(r#"{"value":"Hola\r\nqué tal"}"#.as_bytes()),
            Ok(Handoff::Text {
                text: "Hola\nqué tal".into(),
                cut: false
            })
        );
        // Without a type, other links are only text (Copiar, never Abrir).
        for other in [
            "javascript:alert(1)",
            "file:///C:/Windows/System32/calc.exe",
            "ms-settings:display",
        ] {
            let body = format!(r#"{{"value":"{other}"}}"#);
            assert!(matches!(parse_open(body.as_bytes()), Ok(Handoff::Text { .. })), "{other}");
            let typed = format!(r#"{{"type":"url","value":"{other}"}}"#);
            assert_eq!(parse_open(typed.as_bytes()), Err(Reject::BadRequest), "{other}");
        }
        assert_eq!(
            parse_open(br#"{"type":"url","value":"https://bank.com@evil.example/"}"#),
            Err(Reject::BadRequest)
        );
        assert!(matches!(
            parse_open(br#"{"value":"https://bank.com@evil.example/"}"#),
            Ok(Handoff::Text { .. })
        ));
        for bad in [
            &br#"{"value":"   "}"#[..],
            br#"{"type":"file","value":"x"}"#,
            br#"{"value":["a"]}"#,
            br#"{"other":"a"}"#,
            b"hola",
        ] {
            assert_eq!(parse_open(bad), Err(Reject::BadRequest), "{}", String::from_utf8_lossy(bad));
        }
        let big = format!(r#"{{"value":"{}"}}"#, "a".repeat(crate::shortcuts::MAX_BODY));
        assert_eq!(parse_open(big.as_bytes()), Err(Reject::TooLarge));
    }

    #[test]
    fn long_text_is_cut() {
        let body = format!(r#"{{"value":"{}"}}"#, "ñ".repeat(MAX_TEXT + 50));
        match parse_open(body.as_bytes()) {
            Ok(Handoff::Text { text, cut: true }) => {
                assert_eq!(text.chars().count(), MAX_TEXT);
                assert!(text.ends_with('…'));
            }
            other => panic!("{other:?}"),
        }
        let exact = format!(r#"{{"value":"{}"}}"#, "a".repeat(MAX_TEXT));
        assert!(matches!(parse_open(exact.as_bytes()), Ok(Handoff::Text { cut: false, .. })));
    }

    #[test]
    fn domains_as_shown() {
        assert_eq!(domain_of("https://www.YouTube.com/watch?v=1"), "youtube.com");
        assert_eq!(domain_of("http://192.168.1.5:8080/a"), "192.168.1.5");
        assert_eq!(domain_of("https://es.wikipedia.org#x"), "es.wikipedia.org");
        assert_eq!(domain_of("http://[fd00::2]:80/"), "[fd00::2]");
    }

    #[test]
    fn battery_bodies() {
        let r = |percent, charging| Ok(BatteryReport { percent, charging });
        assert_eq!(parse_battery(br#"{"level":45,"charging":false}"#), r(45, false));
        assert_eq!(parse_battery(r#"{"level":"80 %","charging":"Sí"}"#.as_bytes()), r(80, true));
        assert_eq!(parse_battery(br#"{"level":0.37}"#), r(37, false));
        assert_eq!(parse_battery(br#"{"battery":"19,6","isCharging":1}"#), r(20, true));
        assert_eq!(parse_battery(br#"{"level":100}"#), r(100, false));
        assert_eq!(parse_battery(br#"{"level":0}"#), r(0, false));
        for bad in [
            &br#"{"level":101}"#[..],
            br#"{"level":-1}"#,
            br#"{"level":"mucha"}"#,
            r#"{"level":45,"charging":"quizá"}"#.as_bytes(),
            br#"{"charging":true}"#,
            br#"{"level":[45]}"#,
            b"45",
            b"",
        ] {
            assert_eq!(
                parse_battery(bad),
                Err(Reject::BadRequest),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        let huge = format!(r#"{{"level":45,"x":"{}"}}"#, "a".repeat(MAX_SMALL_BODY));
        assert_eq!(parse_battery(huge.as_bytes()), Err(Reject::TooLarge));
    }

    #[test]
    fn low_battery_is_said_once_until_it_charges() {
        let r = |percent, charging| BatteryReport { percent, charging };
        let mut w = BatteryWatch::default();
        assert_eq!(w.report(r(50, false), 20), None);
        assert_eq!(w.report(r(20, false), 20), Some(BatteryAlert::Low));
        assert_eq!(w.report(r(15, false), 20), None);
        assert_eq!(w.report(r(15, true), 20), Some(BatteryAlert::Charging));
        assert_eq!(w.report(r(16, true), 20), None);
        // Unplugged still low: said again.
        assert_eq!(w.report(r(16, false), 20), Some(BatteryAlert::Low));
        // Over the threshold and down again: said again.
        assert_eq!(w.report(r(30, false), 20), None);
        assert_eq!(w.report(r(19, false), 20), Some(BatteryAlert::Low));
        // A first report already low, and one charging from the start.
        assert_eq!(BatteryWatch::default().report(r(5, false), 20), Some(BatteryAlert::Low));
        assert_eq!(BatteryWatch::default().report(r(5, true), 20), Some(BatteryAlert::Charging));
        assert_eq!(sanitize_low(0), 5);
        assert_eq!(sanitize_low(90), 50);
        assert_eq!(sanitize_low(LOW_DEFAULT), 20);
    }

    #[test]
    fn old_levels_fade_out() {
        assert!(battery_fresh(0, BATTERY_FRESH_MS, true));
        assert!(!battery_fresh(0, BATTERY_FRESH_MS + 1, true));
        assert!(battery_fresh(0, BATTERY_FRESH_MS + 1, false));
        assert!(!battery_fresh(0, BATTERY_KEEP_MS + 1, false));
        // A clock that went back: still fresh.
        assert!(battery_fresh(10_000, 5_000, true));
    }
}
