//! Calendar feeds for the Today page (ADR 0015): the user's next events, read from
//! private iCal (ICS) feed URLs such as Google Calendar's "secret address in iCal
//! format" or an Outlook.com published calendar.
//!
//! The app downloads the feed text; this module turns it into the event instances
//! that overlap a time window. It unfolds RFC 5545 content lines, reads only VEVENT
//! components, resolves times (UTC, IANA `TZID`s, the Windows zone names Outlook
//! writes, and floating or all-day times in the user's own zone), expands RRULEs with
//! the `rrule` crate, and applies EXDATE, RDATE and per-instance overrides
//! (RECURRENCE-ID, `STATUS:CANCELLED`). Pure: no clock, no I/O, the user's zone comes
//! in as a function, so every rule is tested here.
//!
//! What it deliberately does not do: fetch anything, write or edit calendars, read
//! VTIMEZONE definitions (zones are looked up by name instead), handle tasks, alarms,
//! attendees or free/busy, or honour `RANGE=THISANDFUTURE` (an override replaces only
//! its own instance).

use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};
use rrule::{Frequency, RRule, RRuleSet, Unvalidated};
use serde::{Deserialize, Serialize};

const SECOND_MS: i64 = 1_000;
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;

/// At most this many instances of one recurring event are expanded per call.
const MAX_INSTANCES_PER_EVENT: u16 = 2000;

/// A rule whose expander would walk more recurrence periods than this between DTSTART
/// and the window (say, `FREQ=SECONDLY` started years ago) is not expanded at all: the
/// crate always walks from DTSTART, so this bounds the work.
const MAX_PERIODS: i64 = 200_000;

/// The RRULE parts handed to the `rrule` crate; UNTIL is resolved here (see [`until_for`])
/// and anything else (X- names) is dropped so one odd part does not lose the whole rule.
const RULE_PARTS: &[&str] = &[
    "FREQ",
    "INTERVAL",
    "COUNT",
    "BYSECOND",
    "BYMINUTE",
    "BYHOUR",
    "BYDAY",
    "BYMONTHDAY",
    "BYYEARDAY",
    "BYWEEKNO",
    "BYMONTH",
    "BYSETPOS",
    "WKST",
];

/// Windows time zone names, as Outlook writes them in `TZID`, and their IANA zone: the
/// CLDR windowsZones mapping for territory "001". Only the common ones; any other
/// unknown `TZID` falls back to the user's own zone.
const WINDOWS_ZONES: &[(&str, &str)] = &[
    ("Dateline Standard Time", "Etc/GMT+12"),
    ("Hawaiian Standard Time", "Pacific/Honolulu"),
    ("Alaskan Standard Time", "America/Anchorage"),
    ("Pacific Standard Time", "America/Los_Angeles"),
    ("US Mountain Standard Time", "America/Phoenix"),
    ("Mountain Standard Time", "America/Denver"),
    ("Central America Standard Time", "America/Guatemala"),
    ("Central Standard Time", "America/Chicago"),
    ("Central Standard Time (Mexico)", "America/Mexico_City"),
    ("Canada Central Standard Time", "America/Regina"),
    ("SA Pacific Standard Time", "America/Bogota"),
    ("Eastern Standard Time", "America/New_York"),
    ("Venezuela Standard Time", "America/Caracas"),
    ("Atlantic Standard Time", "America/Halifax"),
    ("SA Western Standard Time", "America/La_Paz"),
    ("Pacific SA Standard Time", "America/Santiago"),
    ("Newfoundland Standard Time", "America/St_Johns"),
    ("E. South America Standard Time", "America/Sao_Paulo"),
    ("Argentina Standard Time", "America/Buenos_Aires"),
    ("UTC", "Etc/UTC"),
    ("GMT Standard Time", "Europe/London"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik"),
    ("W. Europe Standard Time", "Europe/Berlin"),
    ("Central Europe Standard Time", "Europe/Budapest"),
    ("Romance Standard Time", "Europe/Paris"),
    ("Central European Standard Time", "Europe/Warsaw"),
    ("Morocco Standard Time", "Africa/Casablanca"),
    ("W. Central Africa Standard Time", "Africa/Lagos"),
    ("GTB Standard Time", "Europe/Bucharest"),
    ("Egypt Standard Time", "Africa/Cairo"),
    ("E. Europe Standard Time", "Europe/Chisinau"),
    ("South Africa Standard Time", "Africa/Johannesburg"),
    ("FLE Standard Time", "Europe/Kiev"),
    ("Israel Standard Time", "Asia/Jerusalem"),
    ("Turkey Standard Time", "Europe/Istanbul"),
    ("Arab Standard Time", "Asia/Riyadh"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("E. Africa Standard Time", "Africa/Nairobi"),
    ("Iran Standard Time", "Asia/Tehran"),
    ("Arabian Standard Time", "Asia/Dubai"),
    ("Pakistan Standard Time", "Asia/Karachi"),
    ("India Standard Time", "Asia/Calcutta"),
    ("Bangladesh Standard Time", "Asia/Dhaka"),
    ("SE Asia Standard Time", "Asia/Bangkok"),
    ("China Standard Time", "Asia/Shanghai"),
    ("Singapore Standard Time", "Asia/Singapore"),
    ("W. Australia Standard Time", "Australia/Perth"),
    ("Taipei Standard Time", "Asia/Taipei"),
    ("Tokyo Standard Time", "Asia/Tokyo"),
    ("Korea Standard Time", "Asia/Seoul"),
    ("Cen. Australia Standard Time", "Australia/Adelaide"),
    ("E. Australia Standard Time", "Australia/Brisbane"),
    ("AUS Eastern Standard Time", "Australia/Sydney"),
    ("New Zealand Standard Time", "Pacific/Auckland"),
];

/// One instance of a calendar event, ready for the Today page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// The event's UID; every instance of a recurring event shares it.
    pub uid: String,
    /// SUMMARY, unescaped; empty if the event has none.
    pub title: String,
    /// LOCATION, unescaped; `None` if missing or blank.
    pub location: Option<String>,
    /// Start, Unix milliseconds (a UTC instant).
    pub start: i64,
    /// End, Unix milliseconds. Without DTEND or DURATION: one hour after a timed
    /// start, one day after an all-day one.
    pub end: i64,
    /// A whole-day event (`VALUE=DATE`), placed at local midnight.
    pub all_day: bool,
    /// The video call it can be joined with, when its link is one of
    /// [`Service`]'s (ADR 0022). The page gets only which service: the link
    /// stays in Rust and is opened by the event, never from a page's URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join: Option<Service>,
    #[serde(skip)]
    pub meeting: Option<String>,
}

/// The video-call services a meeting is joined with from ASTRA: their own
/// https links only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Service {
    Meet,
    Teams,
    Zoom,
    Webex,
}

/// Longer than this is not a meeting link.
const MAX_LINK: usize = 2048;
/// How much of a long DESCRIPTION is looked through for one.
const MAX_SCAN: usize = 64 * 1024;

/// The service of an https link, when it is one of them: Google Meet and
/// Teams by their exact host, Zoom and Webex also by their subdomains (each
/// company has its own). No user name, no port, nothing but plain ASCII.
pub fn service_of(url: &str) -> Option<Service> {
    if url.len() > MAX_LINK || !url.chars().all(|c| c.is_ascii_graphic()) {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.is_empty() || authority.contains(['@', ':', '\\']) {
        return None;
    }
    let host = authority.trim_end_matches('.').to_ascii_lowercase();
    let under = |domain: &str| host == domain || host.strip_suffix(domain).is_some_and(|sub| sub.ends_with('.'));
    match host.as_str() {
        "meet.google.com" => Some(Service::Meet),
        "teams.microsoft.com" | "teams.live.com" => Some(Service::Teams),
        _ if under("zoom.us") => Some(Service::Zoom),
        _ if under("webex.com") => Some(Service::Webex),
        _ => None,
    }
}

/// The first video-call link in `text` (a LOCATION, a DESCRIPTION, a URL).
pub fn meeting_in(text: &str) -> Option<(String, Service)> {
    let mut end = text.len().min(MAX_SCAN);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut rest = &text[..end];
    while let Some(i) = rest.find("https://") {
        let tail = &rest[i..];
        let stop = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '`' | '{' | '}' | '|' | '\\' | '^'))
            .unwrap_or(tail.len());
        // Punctuation that ends the sentence, not the link.
        let url = tail[..stop].trim_end_matches(['.', ',', ';', ':', ')', ']', '!', '?']);
        if let Some(service) = service_of(url) {
            return Some((url.to_string(), service));
        }
        rest = &tail["https://".len()..];
    }
    None
}

/// Parses an ICS feed and returns the event instances that overlap [from, to) (Unix ms),
/// sorted by start then title, at most `limit`. `local` turns a floating local date-time
/// (no TZID, no Z) or an all-day date (midnight) into Unix ms in the user's own time zone
/// (the app passes chrono::Local; tests pass a fixed offset).
///
/// Malformed lines and events are skipped; the only error is text that is not an
/// iCalendar feed at all (no `BEGIN:VCALENDAR`).
pub fn upcoming(
    ics: &str,
    from: i64,
    to: i64,
    limit: usize,
    local: &dyn Fn(chrono::NaiveDateTime) -> Option<i64>,
) -> Result<Vec<Event>, String> {
    let raw = parse_calendar(ics)?;

    // Instances that an override (same UID + RECURRENCE-ID) replaces or cancels.
    let replaced: HashSet<(&str, i64)> = raw
        .iter()
        .filter_map(|ev| Some((ev.uid.as_str(), prop_ms(ev.recurrence_id.as_ref()?, local)?)))
        .collect();

    let mut out = Vec::new();
    for ev in &raw {
        if ev.cancelled {
            continue;
        }
        let meeting = ev.meeting();
        let Some(start) = ev.dtstart.as_ref().and_then(prop_when) else {
            continue;
        };
        let Some(first) = slot(start, local) else {
            continue;
        };
        let length = length_of(ev, start, first.start, local);
        let is_override = ev.recurrence_id.is_some();

        let mut slots = vec![first];
        // An override is one moved instance: its own RRULE/RDATE, if any, mean nothing.
        if !is_override {
            if let Some(rule) = &ev.rrule {
                slots.extend(expand_rule(rule, start, length.span_ms(), from, to, local).unwrap_or_default());
            }
            for rdate in &ev.rdates {
                slots.extend(prop_whens(rdate).into_iter().filter_map(|w| slot(w, local)));
            }
        }

        let excluded: HashSet<i64> = ev
            .exdates
            .iter()
            .flat_map(prop_whens)
            .filter_map(|w| when_ms(w, local))
            .collect();

        let mut seen = HashSet::new();
        for s in slots {
            if !seen.insert(s.start)
                || excluded.contains(&s.start)
                || (!is_override && replaced.contains(&(ev.uid.as_str(), s.start)))
            {
                continue;
            }
            let end = length.end_of(s, local);
            if overlaps(s.start, end, from, to) {
                out.push(Event {
                    uid: ev.uid.clone(),
                    title: ev.summary.clone().unwrap_or_default(),
                    location: ev.location.clone(),
                    start: s.start,
                    end,
                    all_day: matches!(start, When::Date(_)),
                    join: meeting.as_ref().map(|(_, service)| *service),
                    meeting: meeting.as_ref().map(|(link, _)| link.clone()),
                });
            }
        }
    }

    out.sort_by(|a, b| {
        (a.start, &a.title, &a.uid, a.end, &a.location, a.all_day).cmp(&(
            b.start,
            &b.title,
            &b.uid,
            b.end,
            &b.location,
            b.all_day,
        ))
    });
    out.dedup();
    out.truncate(limit);
    Ok(out)
}

/// Whether [start, end) overlaps [from, to); a zero-length event counts at its start.
fn overlaps(start: i64, end: i64, from: i64, to: i64) -> bool {
    start < to && (end > from || start >= from)
}

// ---------------------------------------------------------------------------
// Content lines
// ---------------------------------------------------------------------------

/// One content line: `NAME;PARAM=value:VALUE`, name and parameter keys upper-cased.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// Joins folded lines (a CRLF or LF followed by a space or tab continues the previous
/// line) and drops blank ones.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = raw.strip_prefix([' ', '\t']) {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        if !raw.trim().is_empty() {
            lines.push(raw.to_string());
        }
    }
    lines
}

/// Splits `s` on `sep` outside double quotes (parameter values may quote `;` and `:`).
fn split_unquoted(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut quoted, mut begin) = (false, 0);
    for (i, c) in s.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c == sep && !quoted {
            parts.push(&s[begin..i]);
            begin = i + c.len_utf8();
        }
    }
    parts.push(&s[begin..]);
    parts
}

/// Parses one unfolded line; `None` for anything without a name and a `:`.
fn parse_line(line: &str) -> Option<Prop> {
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(i, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        (c == ':' && !quoted).then_some(i)
    })?;
    let mut head = split_unquoted(&line[..colon], ';').into_iter();
    let name = head.next()?.trim().to_ascii_uppercase();
    if name.is_empty() {
        return None;
    }
    let params = head
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.trim().to_ascii_uppercase(), v.trim().trim_matches('"').to_string()))
        })
        .collect();
    Some(Prop {
        name,
        params,
        value: line[colon + 1..].to_string(),
    })
}

/// Undoes RFC 5545 TEXT escaping: `\n`, `\,`, `\;`, `\\`.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

/// The VEVENT properties this module uses, as read from the feed.
#[derive(Debug, Default)]
struct RawEvent {
    uid: String,
    summary: Option<String>,
    location: Option<String>,
    dtstart: Option<Prop>,
    dtend: Option<Prop>,
    duration: Option<String>,
    rrule: Option<String>,
    rdates: Vec<Prop>,
    exdates: Vec<Prop>,
    recurrence_id: Option<Prop>,
    cancelled: bool,
    /// Where a video-call link may be, most specific first: Google's and
    /// Microsoft's own properties, then URL, LOCATION and DESCRIPTION.
    conference: Option<String>,
    url: Option<String>,
    description: Option<String>,
}

impl RawEvent {
    fn meeting(&self) -> Option<(String, Service)> {
        [&self.conference, &self.url, &self.location, &self.description]
            .into_iter()
            .flatten()
            .find_map(|text| meeting_in(text))
    }
}

impl RawEvent {
    fn apply(&mut self, prop: Prop) {
        match prop.name.as_str() {
            "UID" => self.uid = prop.value.trim().to_string(),
            "SUMMARY" => self.summary = Some(unescape(&prop.value)),
            "LOCATION" => {
                let location = unescape(&prop.value);
                self.location = (!location.trim().is_empty()).then_some(location);
            }
            "DTSTART" => self.dtstart = Some(prop),
            "DTEND" => self.dtend = Some(prop),
            "DURATION" => self.duration = Some(prop.value),
            // A second RRULE is deprecated by RFC 5545; the first one wins.
            "RRULE" if self.rrule.is_none() => self.rrule = Some(prop.value),
            "RDATE" => self.rdates.push(prop),
            "EXDATE" => self.exdates.push(prop),
            "RECURRENCE-ID" => self.recurrence_id = Some(prop),
            "STATUS" => self.cancelled = prop.value.trim().eq_ignore_ascii_case("CANCELLED"),
            "X-GOOGLE-CONFERENCE" | "X-MICROSOFT-SKYPETEAMSMEETINGURL" if self.conference.is_none() => {
                self.conference = Some(prop.value.trim().to_string());
            }
            "URL" => self.url = Some(prop.value.trim().to_string()),
            "DESCRIPTION" => self.description = Some(unescape(&prop.value)),
            _ => {}
        }
    }
}

/// Reads every VEVENT of the feed. Properties count only when VEVENT is the innermost
/// open component, so a VALARM's SUMMARY or a VTIMEZONE's DTSTART never leak in.
fn parse_calendar(ics: &str) -> Result<Vec<RawEvent>, String> {
    let mut stack: Vec<String> = Vec::new();
    let mut current: Option<RawEvent> = None;
    let mut events = Vec::new();
    let mut is_calendar = false;

    for line in unfold(ics.trim_start_matches('\u{feff}')) {
        let Some(prop) = parse_line(&line) else {
            continue;
        };
        match prop.name.as_str() {
            "BEGIN" => {
                let component = prop.value.trim().to_ascii_uppercase();
                is_calendar |= component == "VCALENDAR";
                if component == "VEVENT" && current.is_none() {
                    current = Some(RawEvent::default());
                }
                stack.push(component);
            }
            "END" => {
                let component = prop.value.trim().to_ascii_uppercase();
                // Close it, and anything left open inside it; a stray END is ignored.
                if let Some(pos) = stack.iter().rposition(|c| *c == component) {
                    stack.truncate(pos);
                    if component == "VEVENT" {
                        if let Some(mut ev) = current.take() {
                            if ev.uid.is_empty() {
                                // Without a UID nothing can override it; keep it unique.
                                ev.uid = format!("astra-no-uid-{}", events.len());
                            }
                            events.push(ev);
                        }
                    }
                }
            }
            _ if stack.last().is_some_and(|c| c == "VEVENT") => {
                if let Some(ev) = current.as_mut() {
                    ev.apply(prop);
                }
            }
            _ => {}
        }
    }

    if is_calendar {
        Ok(events)
    } else {
        Err("not an iCalendar feed (no BEGIN:VCALENDAR)".to_string())
    }
}

// ---------------------------------------------------------------------------
// Times
// ---------------------------------------------------------------------------

/// A DATE or DATE-TIME value, before it becomes an instant.
#[derive(Debug, Clone, Copy, PartialEq)]
enum When {
    /// `...Z`.
    Utc(NaiveDateTime),
    /// With a `TZID` this module knows.
    Zoned(NaiveDateTime, chrono_tz::Tz),
    /// No zone (or an unknown `TZID`): the user's own wall clock.
    Floating(NaiveDateTime),
    /// `VALUE=DATE`: a whole day, from local midnight.
    Date(NaiveDate),
}

/// Parses one value; the form of the value decides DATE vs DATE-TIME.
fn parse_when(value: &str, tzid: Option<&str>) -> Option<When> {
    let value = value.trim();
    if value.len() == 8 {
        return NaiveDate::parse_from_str(value, "%Y%m%d").ok().map(When::Date);
    }
    let (value, utc) = match value.strip_suffix(['Z', 'z']) {
        Some(rest) => (rest, true),
        None => (value, false),
    };
    let naive = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok()?;
    Some(if utc {
        When::Utc(naive)
    } else if let Some(tz) = tzid.and_then(resolve_tz) {
        When::Zoned(naive, tz)
    } else {
        When::Floating(naive)
    })
}

fn prop_when(prop: &Prop) -> Option<When> {
    parse_when(&prop.value, prop.param("TZID"))
}

/// Every value of a list property (RDATE, EXDATE); a PERIOD keeps only its start.
fn prop_whens(prop: &Prop) -> Vec<When> {
    let tzid = prop.param("TZID");
    prop.value
        .split(',')
        .filter_map(|v| parse_when(v.split('/').next().unwrap_or(v), tzid))
        .collect()
}

fn prop_ms(prop: &Prop, local: &dyn Fn(NaiveDateTime) -> Option<i64>) -> Option<i64> {
    when_ms(prop_when(prop)?, local)
}

/// An IANA name, a Windows name (see [`WINDOWS_ZONES`]), or an IANA name behind a vendor
/// prefix such as `/mozilla.org/20050126_1/Europe/Madrid`.
fn resolve_tz(tzid: &str) -> Option<chrono_tz::Tz> {
    let name = tzid.trim().trim_matches('"');
    if let Ok(tz) = name.parse() {
        return Some(tz);
    }
    if let Some((_, iana)) = WINDOWS_ZONES.iter().find(|(windows, _)| windows.eq_ignore_ascii_case(name)) {
        return iana.parse().ok();
    }
    name.match_indices('/').find_map(|(i, _)| name[i + 1..].parse().ok())
}

/// A wall time in `tz`. A time skipped by a DST jump is read one hour later (as calendar
/// apps do); a repeated one takes its first occurrence.
fn in_zone<T: TimeZone>(tz: &T, naive: NaiveDateTime) -> Option<DateTime<T>> {
    tz.from_local_datetime(&naive).earliest().or_else(|| {
        tz.from_local_datetime(&naive.checked_add_signed(TimeDelta::hours(1))?)
            .earliest()
    })
}

/// A wall time in the user's zone, with the same DST-gap rule as [`in_zone`].
fn local_ms(naive: NaiveDateTime, local: &dyn Fn(NaiveDateTime) -> Option<i64>) -> Option<i64> {
    local(naive).or_else(|| local(naive.checked_add_signed(TimeDelta::hours(1))?))
}

fn when_ms(when: When, local: &dyn Fn(NaiveDateTime) -> Option<i64>) -> Option<i64> {
    match when {
        When::Utc(naive) => Some(naive.and_utc().timestamp_millis()),
        When::Zoned(naive, tz) => in_zone(&tz, naive).map(|dt| dt.timestamp_millis()),
        When::Floating(naive) => local_ms(naive, local),
        When::Date(date) => local_ms(date.and_time(NaiveTime::MIN), local),
    }
}

/// The user's wall clock at a UTC instant: `local` only goes the other way, so the
/// zone's offset is measured at that wall time and added.
fn utc_to_wall(utc: NaiveDateTime, local: &dyn Fn(NaiveDateTime) -> Option<i64>) -> Option<NaiveDateTime> {
    let offset = utc.and_utc().timestamp_millis().checked_sub(local_ms(utc, local)?)?;
    utc.checked_add_signed(TimeDelta::try_milliseconds(offset)?)
}

fn end_of_day(date: NaiveDate) -> NaiveDateTime {
    date.and_time(NaiveTime::from_hms_opt(23, 59, 59).unwrap_or(NaiveTime::MIN))
}

/// One instance's start; `wall` keeps the local date-time of floating and all-day
/// instances (an all-day end is a later local midnight, not a fixed number of hours).
#[derive(Debug, Clone, Copy)]
struct Slot {
    start: i64,
    wall: Option<NaiveDateTime>,
}

fn slot(when: When, local: &dyn Fn(NaiveDateTime) -> Option<i64>) -> Option<Slot> {
    let wall = match when {
        When::Floating(naive) => Some(naive),
        When::Date(date) => Some(date.and_time(NaiveTime::MIN)),
        When::Utc(_) | When::Zoned(..) => None,
    };
    Some(Slot {
        start: when_ms(when, local)?,
        wall,
    })
}

/// How long each instance lasts.
#[derive(Debug, Clone, Copy)]
enum Length {
    /// A timed event: the same exact duration for every instance.
    Exact(i64),
    /// An all-day event: this many local days.
    Days(i64),
}

impl Length {
    /// The longest an instance can last, to widen the expansion window backwards.
    fn span_ms(self) -> i64 {
        match self {
            Length::Exact(ms) => ms,
            Length::Days(days) => days.saturating_mul(DAY_MS),
        }
    }

    fn end_of(self, slot: Slot, local: &dyn Fn(NaiveDateTime) -> Option<i64>) -> i64 {
        match self {
            Length::Exact(ms) => slot.start.saturating_add(ms),
            Length::Days(days) => slot
                .wall
                .and_then(|wall| wall.checked_add_signed(TimeDelta::try_days(days)?))
                .and_then(|end| local_ms(end, local))
                .unwrap_or_else(|| slot.start.saturating_add(days.saturating_mul(DAY_MS))),
        }
    }
}

/// From DTEND, else DURATION, else the default (1 hour, or 1 day when all-day).
fn length_of(ev: &RawEvent, start: When, start_ms: i64, local: &dyn Fn(NaiveDateTime) -> Option<i64>) -> Length {
    let end = ev.dtend.as_ref().and_then(prop_when);
    let duration = ev.duration.as_deref().and_then(parse_duration);
    if let When::Date(start_date) = start {
        let days = match (end, duration) {
            (Some(When::Date(end_date)), _) => (end_date - start_date).num_days(),
            (None, Some((days, secs))) => days.saturating_add(secs.saturating_add(86_399) / 86_400),
            _ => 1,
        };
        return Length::Days(days.max(1));
    }
    let ms = match (end, duration) {
        (Some(end), _) => when_ms(end, local).and_then(|end_ms| end_ms.checked_sub(start_ms)),
        (None, Some((days, secs))) => days
            .checked_mul(86_400)
            .and_then(|d| d.checked_add(secs))
            .and_then(|s| s.checked_mul(SECOND_MS)),
        (None, None) => None,
    };
    Length::Exact(ms.filter(|ms| *ms >= 0).unwrap_or(HOUR_MS))
}

/// Parses an RFC 5545 DURATION (`PT1H30M`, `P1D`, `P2W`, `P1DT12H`) into (days, seconds).
/// Days are nominal for all-day events and taken as 24 hours for timed ones. Negative or
/// malformed durations give `None`.
fn parse_duration(text: &str) -> Option<(i64, i64)> {
    let text = text.trim();
    let text = text.strip_prefix('+').unwrap_or(text);
    let body = text.strip_prefix(['P', 'p'])?;
    let (mut days, mut secs, mut number, mut in_time, mut units) = (0i64, 0i64, None::<i64>, false, 0);
    for c in body.chars() {
        if let Some(digit) = c.to_digit(10) {
            number = Some(number.unwrap_or(0).checked_mul(10)?.checked_add(i64::from(digit))?);
            continue;
        }
        let c = c.to_ascii_uppercase();
        if c == 'T' && number.is_none() && !in_time {
            in_time = true;
            continue;
        }
        let n = number.take()?;
        match (c, in_time) {
            ('W', false) => days = days.checked_add(n.checked_mul(7)?)?,
            ('D', false) => days = days.checked_add(n)?,
            ('H', true) => secs = secs.checked_add(n.checked_mul(3_600)?)?,
            ('M', true) => secs = secs.checked_add(n.checked_mul(60)?)?,
            ('S', true) => secs = secs.checked_add(n)?,
            _ => return None,
        }
        units += 1;
    }
    (number.is_none() && units > 0).then_some((days, secs))
}

// ---------------------------------------------------------------------------
// Recurrence
// ---------------------------------------------------------------------------

/// Expands an RRULE around the window [from - span, to). Zoned and UTC events expand in
/// their own zone (so 10:00 Madrid stays 10:00 across DST); floating and all-day events
/// expand on the wall clock (in UTC, which has no DST) and go through `local` afterwards.
/// `None` for a rule the crate rejects, which leaves just the DTSTART instance.
fn expand_rule(
    rule: &str,
    start: When,
    span: i64,
    from: i64,
    to: i64,
    local: &dyn Fn(NaiveDateTime) -> Option<i64>,
) -> Option<Vec<Slot>> {
    let utc = rrule::Tz::UTC;
    let (dt_start, wall_clock) = match start {
        When::Utc(naive) => (utc.from_utc_datetime(&naive), false),
        When::Zoned(naive, tz) => (in_zone(&rrule::Tz::Tz(tz), naive)?, false),
        When::Floating(naive) => (utc.from_utc_datetime(&naive), true),
        When::Date(date) => (utc.from_utc_datetime(&date.and_time(NaiveTime::MIN)), true),
    };

    let mut until = None;
    let mut parts = Vec::new();
    for part in rule.split(';') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_uppercase();
        if key == "UNTIL" {
            until = until_for(value, start, local);
        } else if RULE_PARTS.contains(&key.as_str()) {
            parts.push(format!("{key}={}", value.trim().to_ascii_uppercase()));
        }
    }
    let mut rrule: RRule<Unvalidated> = parts.join(";").parse().ok()?;
    if let Some(until) = until {
        rrule = rrule.until(until);
    }

    // The crate walks every period from DTSTART: refuse rules that would walk too far.
    let period = match rrule.get_freq() {
        Frequency::Yearly => 365 * DAY_MS,
        Frequency::Monthly => 28 * DAY_MS,
        Frequency::Weekly => 7 * DAY_MS,
        Frequency::Daily => DAY_MS,
        Frequency::Hourly => HOUR_MS,
        Frequency::Minutely => 60 * SECOND_MS,
        Frequency::Secondly => SECOND_MS,
    };
    let step = period.saturating_mul(i64::from(rrule.get_interval().max(1)));
    if to.saturating_sub(dt_start.timestamp_millis()) / step > MAX_PERIODS {
        return None;
    }

    let rrule = rrule.validate(dt_start).ok()?;
    // Wall-clock instants are off by the user's offset (under a day), hence the margin.
    let zone = dt_start.timezone();
    let after = utc
        .timestamp_millis_opt(from.saturating_sub(span).saturating_sub(DAY_MS))
        .single()?;
    let before = utc.timestamp_millis_opt(to.saturating_add(DAY_MS)).single()?;
    let set = RRuleSet::new(dt_start)
        .rrule(rrule)
        .after(after.with_timezone(&zone))
        .before(before.with_timezone(&zone));
    // The crate is third-party code fed with untrusted text: a panic in it costs this
    // event's recurrences, not the whole feed.
    let dates = catch_unwind(AssertUnwindSafe(|| set.all(MAX_INSTANCES_PER_EVENT)))
        .ok()?
        .dates;

    Some(
        dates
            .into_iter()
            .filter_map(|dt| {
                if wall_clock {
                    let wall = dt.naive_utc();
                    Some(Slot {
                        start: local_ms(wall, local)?,
                        wall: Some(wall),
                    })
                } else {
                    Some(Slot {
                        start: dt.timestamp_millis(),
                        wall: None,
                    })
                }
            })
            .collect(),
    )
}

/// UNTIL in the form the crate accepts: a UTC instant for zoned rules (a date or floating
/// UNTIL is read in the event's zone), the wall clock for floating and all-day rules (a
/// UTC UNTIL is moved into the user's zone first). A date UNTIL includes that whole day.
fn until_for(value: &str, start: When, local: &dyn Fn(NaiveDateTime) -> Option<i64>) -> Option<DateTime<rrule::Tz>> {
    let until = parse_when(value, None)?;
    let utc = rrule::Tz::UTC;
    match start {
        When::Utc(_) | When::Zoned(..) => {
            let zone = match start {
                When::Zoned(_, tz) => tz,
                _ => chrono_tz::Tz::UTC,
            };
            let instant = match until {
                When::Utc(naive) => naive.and_utc(),
                When::Zoned(naive, _) | When::Floating(naive) => in_zone(&zone, naive)?.to_utc(),
                When::Date(date) => in_zone(&zone, end_of_day(date))?.to_utc(),
            };
            Some(instant.with_timezone(&utc))
        }
        When::Floating(_) | When::Date(_) => {
            let wall = match until {
                When::Utc(naive) => utc_to_wall(naive, local)?,
                When::Zoned(naive, _) | When::Floating(naive) => naive,
                When::Date(date) => end_of_day(date),
            };
            Some(utc.from_utc_datetime(&wall))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    /// The user's zone in these tests: a fixed UTC+2 (Madrid in summer).
    fn local(naive: NaiveDateTime) -> Option<i64> {
        FixedOffset::east_opt(2 * 3600)?
            .from_local_datetime(&naive)
            .single()
            .map(|dt| dt.timestamp_millis())
    }

    /// Unix ms of an RFC 3339 instant.
    fn ms(rfc3339: &str) -> i64 {
        DateTime::parse_from_rfc3339(rfc3339)
            .expect("test instant")
            .timestamp_millis()
    }

    /// Wraps VEVENT lines in a calendar, with CRLF line ends as feeds have them.
    fn cal(body: &str) -> String {
        let lines: Vec<&str> = body.lines().map(str::trim_start).filter(|l| !l.is_empty()).collect();
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{}\r\nEND:VCALENDAR\r\n",
            lines.join("\r\n")
        )
    }

    fn events(body: &str, from: &str, to: &str) -> Vec<Event> {
        upcoming(&cal(body), ms(from), ms(to), 100, &local).expect("a calendar")
    }

    fn starts(events: &[Event]) -> Vec<i64> {
        events.iter().map(|e| e.start).collect()
    }

    const OCT: (&str, &str) = ("2026-10-01T00:00:00Z", "2026-11-30T00:00:00Z");

    #[test]
    fn folded_lines_are_joined_and_text_unescaped() {
        // Folds with CRLF + space and LF + tab, written by hand (cal() would trim them).
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Lunch\\, then\r\n  review\\; notes \\\\ \n\tdone\\nok\r\n\
                   LOCATION:Room 4\\, floor 2\r\nDTSTART:20261008T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR";
        let got = upcoming(ics, ms(OCT.0), ms(OCT.1), 10, &local).expect("a calendar");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].title, "Lunch, then review; notes \\ done\nok");
        assert_eq!(got[0].location.as_deref(), Some("Room 4, floor 2"));
    }

    #[test]
    fn video_calls_are_known_by_their_own_https_links_only() {
        assert_eq!(service_of("https://meet.google.com/abc-defg-hij"), Some(Service::Meet));
        assert_eq!(
            service_of("https://teams.microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0"),
            Some(Service::Teams)
        );
        assert_eq!(service_of("https://teams.live.com/meet/9876"), Some(Service::Teams));
        assert_eq!(service_of("https://us02web.zoom.us/j/123456?pwd=abc"), Some(Service::Zoom));
        assert_eq!(service_of("https://zoom.us/j/1"), Some(Service::Zoom));
        assert_eq!(service_of("https://acme.webex.com/meet/ana"), Some(Service::Webex));
        assert_eq!(service_of("https://Meet.Google.com/x"), Some(Service::Meet));
        for bad in [
            "http://meet.google.com/abc",
            "https://evil.com/meet.google.com",
            "https://meet.google.com.evil.com/x",
            "https://zoom.us.evil.com/j/1",
            "https://notzoom.us/j/1",
            "https://ana@zoom.us/j/1",
            "https://zoom.us:8443/j/1",
            "https://zoom.us\\@evil.com/",
            "https://meet.google.com/caf\u{e9}",
            "javascript:alert(1)",
            "https://",
        ] {
            assert_eq!(service_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_meeting_link_is_found_in_the_invitation_text() {
        let teams = "Reunión de Microsoft Teams\n________________\nUnirse: <https://teams.microsoft.com/l/meetup-join/19%3ameeting_ab%40thread.v2/0?context=%7b%7d>\nId: 123";
        assert_eq!(
            meeting_in(teams).map(|(l, s)| (s, l.ends_with("%7b%7d"))),
            Some((Service::Teams, true))
        );
        assert_eq!(
            meeting_in("Join (https://us02web.zoom.us/j/555?pwd=k). Then https://meet.google.com/x"),
            Some(("https://us02web.zoom.us/j/555?pwd=k".to_string(), Service::Zoom))
        );
        // A first link of another site does not hide the call after it.
        assert_eq!(
            meeting_in("Agenda: https://docs.google.com/d/1 — call: https://meet.google.com/abc-defg-hij.").map(|(l, _)| l),
            Some("https://meet.google.com/abc-defg-hij".to_string())
        );
        assert_eq!(meeting_in("Sala 2, planta 3"), None);
        assert_eq!(
            meeting_in("https://evil.example/?u=https://meet.google.com/x").map(|(l, _)| l),
            Some("https://meet.google.com/x".to_string())
        );
    }

    #[test]
    fn events_say_which_call_they_join_but_never_carry_the_link_to_the_page() {
        let got = events(
            "BEGIN:VEVENT
             UID:g
             SUMMARY:Diseño
             DTSTART:20261008T100000Z
             LOCATION:Sala 2
             DESCRIPTION:Agenda en https://docs.example.com/x
             X-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij
             END:VEVENT
             BEGIN:VEVENT
             UID:z
             SUMMARY:Cliente
             DTSTART:20261009T100000Z
             DESCRIPTION:Únete a Zoom:\\nhttps://us02web.zoom.us/j/555?pwd=k\\nGracias
             END:VEVENT
             BEGIN:VEVENT
             UID:n
             SUMMARY:Comida
             DTSTART:20261010T100000Z
             LOCATION:https://maps.example.com/x
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert_eq!(got.len(), 3);
        assert_eq!(
            (got[0].join, got[0].meeting.as_deref()),
            (Some(Service::Meet), Some("https://meet.google.com/abc-defg-hij"))
        );
        assert_eq!(
            (got[1].join, got[1].meeting.as_deref()),
            (Some(Service::Zoom), Some("https://us02web.zoom.us/j/555?pwd=k"))
        );
        assert_eq!((got[2].join, got[2].meeting.as_deref()), (None, None));
        let json = serde_json::to_string(&got[0]).unwrap();
        assert!(json.contains("\"join\":\"meet\""), "{json}");
        assert!(!json.contains("meet.google.com"), "{json}");
    }

    #[test]
    fn content_lines_keep_quoted_parameters() {
        let p = parse_line("DTSTART;TZID=\"Europe/Madrid\";X-NOTE=\"a:b;c\":20261008T100000").expect("a line");
        assert_eq!(p.name, "DTSTART");
        assert_eq!(p.param("TZID"), Some("Europe/Madrid"));
        assert_eq!(p.param("X-NOTE"), Some("a:b;c"));
        assert_eq!(p.value, "20261008T100000");
        let p = parse_line("dtstart;value=DATE:20261010").expect("a line");
        assert_eq!((p.name.as_str(), p.param("VALUE")), ("DTSTART", Some("DATE")));
        assert_eq!(parse_line("no colon here"), None);
        assert_eq!(parse_line(":value without name"), None);
    }

    #[test]
    fn only_vevents_count_and_nested_blocks_do_not_leak() {
        let got = events(
            "BEGIN:VTIMEZONE
             TZID:Europe/Madrid
             BEGIN:STANDARD
             DTSTART:19701025T030000
             END:STANDARD
             END:VTIMEZONE
             BEGIN:VTODO
             UID:todo
             SUMMARY:A task
             DTSTART:20261008T100000Z
             END:VTODO
             BEGIN:VEVENT
             UID:ev
             SUMMARY:Standup
             DTSTART:20261008T080000Z
             BEGIN:VALARM
             ACTION:EMAIL
             SUMMARY:Alarm text
             DTSTART:20261009T080000Z
             END:VALARM
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].uid.as_str(), got[0].title.as_str()), ("ev", "Standup"));
        assert_eq!(got[0].start, ms("2026-10-08T08:00:00Z"));
    }

    #[test]
    fn utc_times_and_dtend() {
        let got = events(
            "BEGIN:VEVENT
             UID:a
             DTSTART:20261008T100000Z
             DTEND:20261008T113000Z
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert_eq!(
            (got[0].start, got[0].end),
            (ms("2026-10-08T10:00:00Z"), ms("2026-10-08T11:30:00Z"))
        );
        assert!(!got[0].all_day);
    }

    #[test]
    fn iana_tzid_follows_daylight_saving() {
        let got = events(
            "BEGIN:VEVENT
             UID:summer
             DTSTART;TZID=Europe/Madrid:20261008T100000
             END:VEVENT
             BEGIN:VEVENT
             UID:winter
             DTSTART;TZID=Europe/Madrid:20261108T100000
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert_eq!(starts(&got), vec![ms("2026-10-08T08:00:00Z"), ms("2026-11-08T09:00:00Z")]);
    }

    #[test]
    fn windows_zone_names_map_to_iana() {
        let cases = [
            ("Romance Standard Time", "2026-10-08T10:00:00+02:00"),
            ("W. Europe Standard Time", "2026-10-08T10:00:00+02:00"),
            ("GMT Standard Time", "2026-10-08T10:00:00+01:00"),
            ("Eastern Standard Time", "2026-10-08T10:00:00-04:00"),
            ("Pacific Standard Time", "2026-10-08T10:00:00-07:00"),
            ("India Standard Time", "2026-10-08T10:00:00+05:30"),
            ("Tokyo Standard Time", "2026-10-08T10:00:00+09:00"),
            ("AUS Eastern Standard Time", "2026-10-08T10:00:00+11:00"),
            ("UTC", "2026-10-08T10:00:00Z"),
        ];
        for (zone, expected) in cases {
            let got = events(
                &format!("BEGIN:VEVENT\nUID:a\nDTSTART;TZID={zone}:20261008T100000\nEND:VEVENT"),
                OCT.0,
                OCT.1,
            );
            assert_eq!(starts(&got), vec![ms(expected)], "{zone}");
        }
    }

    #[test]
    fn every_windows_zone_in_the_table_is_a_known_iana_zone() {
        for (windows, iana) in WINDOWS_ZONES {
            assert!(iana.parse::<chrono_tz::Tz>().is_ok(), "{windows} -> {iana}");
        }
    }

    #[test]
    fn unknown_tzid_and_floating_times_use_the_local_zone() {
        let got = events(
            "BEGIN:VEVENT
             UID:unknown
             DTSTART;TZID=\"(UTC+01:00) Somewhere odd\":20261008T100000
             END:VEVENT
             BEGIN:VEVENT
             UID:floating
             DTSTART:20261009T100000
             END:VEVENT
             BEGIN:VEVENT
             UID:prefixed
             DTSTART;TZID=/mozilla.org/20050126_1/America/New_York:20261010T100000
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert_eq!(
            starts(&got),
            vec![
                ms("2026-10-08T08:00:00Z"),
                ms("2026-10-09T08:00:00Z"),
                ms("2026-10-10T14:00:00Z")
            ]
        );
    }

    #[test]
    fn all_day_events_start_at_local_midnight() {
        let got = events(
            "BEGIN:VEVENT
             UID:holiday
             SUMMARY:Holiday
             DTSTART;VALUE=DATE:20261012
             DTEND;VALUE=DATE:20261014
             END:VEVENT
             BEGIN:VEVENT
             UID:no-end
             DTSTART;VALUE=DATE:20261020
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert!(got.iter().all(|e| e.all_day));
        assert_eq!(
            (got[0].start, got[0].end),
            (ms("2026-10-12T00:00:00+02:00"), ms("2026-10-14T00:00:00+02:00"))
        );
        assert_eq!(
            (got[1].start, got[1].end),
            (ms("2026-10-20T00:00:00+02:00"), ms("2026-10-21T00:00:00+02:00"))
        );
    }

    #[test]
    fn missing_end_defaults_and_durations() {
        let got = events(
            "BEGIN:VEVENT
             UID:a
             DTSTART:20261008T100000Z
             END:VEVENT
             BEGIN:VEVENT
             UID:b
             DTSTART:20261009T100000Z
             DURATION:PT1H30M
             END:VEVENT
             BEGIN:VEVENT
             UID:c
             DTSTART:20261010T100000Z
             DURATION:P1D
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        let lengths: Vec<i64> = got.iter().map(|e| e.end - e.start).collect();
        assert_eq!(lengths, vec![HOUR_MS, 90 * 60_000, DAY_MS]);
    }

    #[test]
    fn duration_values_parse() {
        assert_eq!(parse_duration("PT1H30M"), Some((0, 5_400)));
        assert_eq!(parse_duration("P1D"), Some((1, 0)));
        assert_eq!(parse_duration("P2W"), Some((14, 0)));
        assert_eq!(parse_duration("P1DT12H"), Some((1, 43_200)));
        assert_eq!(parse_duration("+PT15M"), Some((0, 900)));
        assert_eq!(parse_duration("-PT15M"), None);
        assert_eq!(parse_duration("P"), None);
        assert_eq!(parse_duration("PT"), None);
        assert_eq!(parse_duration("P1H"), None);
        assert_eq!(parse_duration("PT5"), None);
        assert_eq!(parse_duration("1 hour"), None);
    }

    #[test]
    fn events_in_progress_overlap_the_window() {
        let body = "BEGIN:VEVENT
                    UID:meeting
                    DTSTART:20261008T090000Z
                    DTEND:20261008T110000Z
                    END:VEVENT
                    BEGIN:VEVENT
                    UID:over
                    DTSTART:20261008T080000Z
                    DTEND:20261008T100000Z
                    END:VEVENT
                    BEGIN:VEVENT
                    UID:today
                    DTSTART;VALUE=DATE:20261008
                    END:VEVENT";
        let got = events(body, "2026-10-08T10:00:00Z", "2026-10-09T10:00:00Z");
        let uids: Vec<&str> = got.iter().map(|e| e.uid.as_str()).collect();
        assert_eq!(uids, vec!["today", "meeting"]);
    }

    #[test]
    fn weekly_byday_with_count() {
        let got = events(
            "BEGIN:VEVENT
             UID:w
             DTSTART;TZID=Europe/Madrid:20261005T100000
             RRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=4
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert_eq!(
            starts(&got),
            vec![
                ms("2026-10-05T08:00:00Z"),
                ms("2026-10-07T08:00:00Z"),
                ms("2026-10-12T08:00:00Z"),
                ms("2026-10-14T08:00:00Z"),
            ]
        );
    }

    #[test]
    fn daily_with_interval_and_utc_until() {
        let got = events(
            "BEGIN:VEVENT
             UID:d
             DTSTART;TZID=Europe/Madrid:20261005T100000
             RRULE:FREQ=DAILY;INTERVAL=2;UNTIL=20261011T080000Z
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert_eq!(
            starts(&got),
            vec![
                ms("2026-10-05T08:00:00Z"),
                ms("2026-10-07T08:00:00Z"),
                ms("2026-10-09T08:00:00Z"),
                ms("2026-10-11T08:00:00Z"),
            ]
        );
    }

    #[test]
    fn monthly_and_yearly_rules() {
        let got = events(
            "BEGIN:VEVENT
             UID:rent
             DTSTART:20260115T090000Z
             RRULE:FREQ=MONTHLY;BYMONTHDAY=15
             END:VEVENT
             BEGIN:VEVENT
             UID:last-friday
             DTSTART:20260130T170000Z
             RRULE:FREQ=MONTHLY;BYDAY=-1FR
             END:VEVENT
             BEGIN:VEVENT
             UID:birthday
             DTSTART;VALUE=DATE:20001103
             RRULE:FREQ=YEARLY;BYMONTH=11;BYMONTHDAY=3
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        let got: Vec<(&str, i64)> = got.iter().map(|e| (e.uid.as_str(), e.start)).collect();
        assert_eq!(
            got,
            vec![
                ("rent", ms("2026-10-15T09:00:00Z")),
                ("last-friday", ms("2026-10-30T17:00:00Z")),
                ("birthday", ms("2026-11-03T00:00:00+02:00")),
                ("rent", ms("2026-11-15T09:00:00Z")),
                ("last-friday", ms("2026-11-27T17:00:00Z")),
            ]
        );
    }

    #[test]
    fn recurrences_keep_their_wall_time_across_dst() {
        // Europe ends summer time on 25 October 2026.
        let got = events(
            "BEGIN:VEVENT
             UID:w
             DTSTART;TZID=Romance Standard Time:20261019T100000
             RRULE:FREQ=WEEKLY
             END:VEVENT",
            "2026-10-18T00:00:00Z",
            "2026-10-28T00:00:00Z",
        );
        assert_eq!(starts(&got), vec![ms("2026-10-19T08:00:00Z"), ms("2026-10-26T09:00:00Z")]);
    }

    #[test]
    fn endless_rules_expand_only_inside_the_window() {
        let got = events(
            "BEGIN:VEVENT
             UID:old
             SUMMARY:Since 2016
             DTSTART:20160101T070000Z
             DTEND:20160101T073000Z
             RRULE:FREQ=DAILY
             END:VEVENT",
            "2026-10-08T00:00:00Z",
            "2026-10-11T00:00:00Z",
        );
        assert_eq!(
            starts(&got),
            vec![
                ms("2026-10-08T07:00:00Z"),
                ms("2026-10-09T07:00:00Z"),
                ms("2026-10-10T07:00:00Z")
            ]
        );
    }

    #[test]
    fn runaway_rules_are_capped() {
        // Every minute for three days: 4320 instances, capped at 2000 per event.
        let body = "BEGIN:VEVENT\nUID:m\nDTSTART:20261008T000000Z\nDURATION:PT1M\nRRULE:FREQ=MINUTELY\nEND:VEVENT";
        let got = upcoming(
            &cal(body),
            ms("2026-10-08T00:00:00Z"),
            ms("2026-10-11T00:00:00Z"),
            10_000,
            &local,
        )
        .expect("a calendar");
        assert_eq!(got.len(), usize::from(MAX_INSTANCES_PER_EVENT));
        // Every second since 2020: too many periods to walk, so only DTSTART remains.
        let body = "BEGIN:VEVENT\nUID:s\nDTSTART:20200101T000000Z\nRRULE:FREQ=SECONDLY\nEND:VEVENT";
        let got = upcoming(&cal(body), ms("2026-10-08T00:00:00Z"), ms("2026-10-09T00:00:00Z"), 10, &local).expect("a calendar");
        assert!(got.is_empty());
    }

    #[test]
    fn exdates_remove_instances() {
        let got = events(
            "BEGIN:VEVENT
             UID:d
             DTSTART;TZID=Europe/Madrid:20261005T100000
             RRULE:FREQ=DAILY;COUNT=6
             EXDATE;TZID=Europe/Madrid:20261006T100000,20261008T100000
             EXDATE:20261009T080000Z
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert_eq!(
            starts(&got),
            vec![
                ms("2026-10-05T08:00:00Z"),
                ms("2026-10-07T08:00:00Z"),
                ms("2026-10-10T08:00:00Z")
            ]
        );
    }

    #[test]
    fn overrides_move_or_cancel_one_instance() {
        let got = events(
            "BEGIN:VEVENT
             UID:series
             SUMMARY:Sync
             DTSTART;TZID=Europe/Madrid:20261005T100000
             DTEND;TZID=Europe/Madrid:20261005T103000
             RRULE:FREQ=DAILY;COUNT=4
             END:VEVENT
             BEGIN:VEVENT
             UID:series
             RECURRENCE-ID;TZID=Europe/Madrid:20261006T100000
             SUMMARY:Sync (moved)
             DTSTART;TZID=Europe/Madrid:20261006T150000
             DTEND;TZID=Europe/Madrid:20261006T160000
             END:VEVENT
             BEGIN:VEVENT
             UID:series
             RECURRENCE-ID:20261007T080000Z
             STATUS:CANCELLED
             DTSTART;TZID=Europe/Madrid:20261007T100000
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        let got: Vec<(&str, i64, i64)> = got.iter().map(|e| (e.title.as_str(), e.start, e.end)).collect();
        assert_eq!(
            got,
            vec![
                ("Sync", ms("2026-10-05T08:00:00Z"), ms("2026-10-05T08:30:00Z")),
                ("Sync (moved)", ms("2026-10-06T13:00:00Z"), ms("2026-10-06T14:00:00Z")),
                ("Sync", ms("2026-10-08T08:00:00Z"), ms("2026-10-08T08:30:00Z")),
            ]
        );
    }

    #[test]
    fn cancelled_events_are_dropped() {
        let got = events(
            "BEGIN:VEVENT
             UID:gone
             STATUS:CANCELLED
             DTSTART:20261008T100000Z
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert!(got.is_empty());
    }

    #[test]
    fn rdates_add_instances() {
        let got = events(
            "BEGIN:VEVENT
             UID:r
             DTSTART:20261005T100000Z
             RDATE:20261020T100000Z,20261021T120000Z
             RDATE;VALUE=PERIOD:20261022T100000Z/PT2H
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        assert_eq!(
            starts(&got),
            vec![
                ms("2026-10-05T10:00:00Z"),
                ms("2026-10-20T10:00:00Z"),
                ms("2026-10-21T12:00:00Z"),
                ms("2026-10-22T10:00:00Z"),
            ]
        );
    }

    #[test]
    fn all_day_rules_honour_date_and_utc_until() {
        let got = events(
            "BEGIN:VEVENT
             UID:date-until
             DTSTART;VALUE=DATE:20261006
             RRULE:FREQ=WEEKLY;UNTIL=20261020
             EXDATE;VALUE=DATE:20261013
             END:VEVENT
             BEGIN:VEVENT
             UID:utc-until
             DTSTART;VALUE=DATE:20261007
             RRULE:FREQ=WEEKLY;UNTIL=20261020T220000Z
             END:VEVENT",
            OCT.0,
            OCT.1,
        );
        let got: Vec<(&str, i64)> = got.iter().map(|e| (e.uid.as_str(), e.start)).collect();
        assert_eq!(
            got,
            vec![
                ("date-until", ms("2026-10-06T00:00:00+02:00")),
                ("utc-until", ms("2026-10-07T00:00:00+02:00")),
                ("utc-until", ms("2026-10-14T00:00:00+02:00")),
                ("date-until", ms("2026-10-20T00:00:00+02:00")),
                ("utc-until", ms("2026-10-21T00:00:00+02:00")),
            ]
        );
    }

    #[test]
    fn results_are_sorted_by_start_then_title_and_limited() {
        let body = "BEGIN:VEVENT\nUID:1\nSUMMARY:Beta\nDTSTART:20261008T100000Z\nEND:VEVENT
                    BEGIN:VEVENT\nUID:2\nSUMMARY:Alpha\nDTSTART:20261008T100000Z\nEND:VEVENT
                    BEGIN:VEVENT\nUID:3\nSUMMARY:Early\nDTSTART:20261008T090000Z\nEND:VEVENT";
        let got = upcoming(&cal(body), ms(OCT.0), ms(OCT.1), 2, &local).expect("a calendar");
        let titles: Vec<&str> = got.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, vec!["Early", "Alpha"]);
    }

    #[test]
    fn events_serialise_in_camel_case() {
        let got = events("BEGIN:VEVENT\nUID:a\nDTSTART;VALUE=DATE:20261010\nEND:VEVENT", OCT.0, OCT.1);
        let json = serde_json::to_value(&got[0]).expect("json");
        assert_eq!(json["allDay"], serde_json::json!(true));
        assert_eq!(json["title"], serde_json::json!(""));
        assert_eq!(json["location"], serde_json::Value::Null);
    }

    #[test]
    fn text_that_is_not_a_calendar_is_an_error() {
        assert!(upcoming("<html>Sign in</html>", 0, i64::MAX, 10, &local).is_err());
        assert!(upcoming("", 0, i64::MAX, 10, &local).is_err());
        assert_eq!(
            upcoming("BEGIN:VCALENDAR\nEND:VCALENDAR", 0, i64::MAX, 10, &local),
            Ok(vec![])
        );
    }

    #[test]
    fn malformed_input_is_skipped_without_panicking() {
        let body = "garbage line without colon
                    ;;;:
                    BEGIN:VEVENT
                    UID:bad-start
                    DTSTART:2026-10-08 10:00
                    END:VEVENT
                    BEGIN:VEVENT
                    UID:bad-rule
                    DTSTART:20261008T100000Z
                    RRULE:FREQ=SOMETIMES;BYDAY=XX;UNTIL=nope
                    DURATION:forever
                    EXDATE:not-a-date
                    END:VEVENT
                    BEGIN:VEVENT
                    UID:until-before-start
                    DTSTART:20261009T100000Z
                    RRULE:FREQ=DAILY;UNTIL=20200101T000000Z
                    DTEND:20261009T090000Z
                    END:VEVENT
                    BEGIN:VEVENT
                    UID:bad-quote
                    SUMMARY;LANGUAGE=\"unterminated:x
                    DTSTART:20261010T100000Z
                    END:VEVENT
                    END:VTODO
                    BEGIN:VEVENT
                    UID:never-closed
                    DTSTART:20261011T100000Z";
        let got = events(body, OCT.0, OCT.1);
        let got: Vec<(&str, i64, i64)> = got.iter().map(|e| (e.uid.as_str(), e.start, e.end - e.start)).collect();
        assert_eq!(
            got,
            vec![
                ("bad-rule", ms("2026-10-08T10:00:00Z"), HOUR_MS),
                ("until-before-start", ms("2026-10-09T10:00:00Z"), HOUR_MS),
                ("bad-quote", ms("2026-10-10T10:00:00Z"), HOUR_MS),
            ]
        );
        // Extreme windows and limits do not overflow.
        assert!(upcoming(&cal(body), i64::MIN, i64::MAX, usize::MAX, &local).is_ok());
    }
}
