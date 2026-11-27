//! Reminders with words (ADR 0021): "llamar a Ana a las 17:00", "in 20 min
//! take the pizza out", "demà a les 9 trucar al Pau". One phrase says what
//! and when; this reads the when — a delay, a time of day, a day — in
//! Spanish, English and Catalan at once (the words do not clash), and keeps
//! the rest as the what. Pure: the app passes the local time and keeps the
//! list (`state/reminders.json`).

use chrono::{Datelike, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Weekday};
use serde::{Deserialize, Serialize};

/// One reminder, as kept and as the UI gets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: u64,
    pub text: String,
    /// When (Unix ms).
    pub at: i64,
}

/// What a phrase said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub text: String,
    /// When, on the clock on the wall.
    pub at: NaiveDateTime,
    /// Said as a delay of hours, minutes or seconds ("en 20 min"): that much
    /// real time from now, whatever the clocks do meanwhile (a change of
    /// clocks tonight does not make "in 2 hours" one or three).
    pub delay: Option<TimeDelta>,
}

impl Parsed {
    /// When, as Unix ms, for a phrase read at `now_ms` in the zone `tz`.
    pub fn unix_ms<Tz: TimeZone>(&self, tz: &Tz, now_ms: i64) -> Option<i64> {
        match self.delay {
            Some(d) => now_ms.checked_add(d.num_milliseconds()),
            None => wall_ms(tz, self.at),
        }
    }
}

/// A reading of the clock on the wall as an instant (Unix ms) in `tz`. When
/// the clocks go back some readings come twice: the first. When they go
/// forward some never come: the same reading past the jump ("a las 2:30" that
/// night is 3:30).
pub fn wall_ms<Tz: TimeZone>(tz: &Tz, at: NaiveDateTime) -> Option<i64> {
    match tz.from_local_datetime(&at) {
        LocalResult::Single(t) => Some(t.timestamp_millis()),
        LocalResult::Ambiguous(first, _) => Some(first.timestamp_millis()),
        LocalResult::None => [1, 2]
            .into_iter()
            .find_map(|h| tz.from_local_datetime(&(at + TimeDelta::hours(h))).earliest())
            .map(|t| t.timestamp_millis()),
    }
}

/// The most kept at once; the oldest due go first anyway.
pub const MAX: usize = 50;
pub const MAX_TEXT: usize = 200;
/// How far ahead a reminder may be set (a year).
pub const MAX_AHEAD_DAYS: i64 = 366;

/// Words that open the phrase and are not part of the what.
const OPENERS: &[&str] = &[
    "recuérdame que",
    "recuérdame",
    "recuerdame que",
    "recuerdame",
    "recordarme que",
    "recordarme",
    "recordatorio:",
    "recordatorio",
    "avísame que",
    "avísame",
    "avisame",
    "remind me to",
    "remind me that",
    "remind me",
    "reminder:",
    "reminder",
    "recorda'm que",
    "recorda'm de",
    "recorda'm",
    "recordam que",
    "recordam",
    "avisa'm que",
    "avisa'm",
];

/// Smallest first: the parts of a delay go down ("2 horas y 30 minutos").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Second,
    Minute,
    Hour,
    Day,
}

impl Unit {
    fn seconds(self) -> f64 {
        match self {
            Unit::Second => 1.0,
            Unit::Minute => 60.0,
            Unit::Hour => 3_600.0,
            Unit::Day => 86_400.0,
        }
    }
}

fn unit(word: &str) -> Option<Unit> {
    Some(match word {
        "s" | "seg" | "segs" | "sec" | "secs" | "segundo" | "segundos" | "second" | "seconds" | "segon" | "segons" => {
            Unit::Second
        }
        "m" | "min" | "mins" | "minuto" | "minutos" | "minute" | "minutes" | "minut" | "minuts" => Unit::Minute,
        "h" | "hr" | "hrs" | "hora" | "horas" | "hour" | "hours" | "hores" => Unit::Hour,
        "d" | "día" | "días" | "dia" | "dias" | "day" | "days" | "dies" => Unit::Day,
        _ => return None,
    })
}

fn number_word(word: &str) -> Option<f64> {
    Some(match word {
        "un" | "una" | "uno" | "one" | "a" | "an" => 1.0,
        "dos" | "two" | "dues" => 2.0,
        "tres" | "three" => 3.0,
        "cuatro" | "four" | "quatre" => 4.0,
        "cinco" | "five" | "cinc" => 5.0,
        "seis" | "six" | "sis" => 6.0,
        "siete" | "seven" | "set" => 7.0,
        "ocho" | "eight" | "vuit" => 8.0,
        "nueve" | "nine" | "nou" => 9.0,
        "diez" | "ten" | "deu" => 10.0,
        "quince" | "fifteen" | "quinze" => 15.0,
        "veinte" | "twenty" | "vint" => 20.0,
        "treinta" | "thirty" | "trenta" => 30.0,
        "media" | "half" | "mitja" => 0.5,
        _ => return None,
    })
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "lunes" | "monday" | "dilluns" => Weekday::Mon,
        "martes" | "tuesday" | "dimarts" => Weekday::Tue,
        "miércoles" | "miercoles" | "wednesday" | "dimecres" => Weekday::Wed,
        "jueves" | "thursday" | "dijous" => Weekday::Thu,
        "viernes" | "friday" | "divendres" => Weekday::Fri,
        "sábado" | "sabado" | "saturday" | "dissabte" => Weekday::Sat,
        "domingo" | "sunday" | "diumenge" => Weekday::Sun,
        _ => return None,
    })
}

/// The hour in a word like `17`, `17:30`, `17.30`, `17h`, `17h30`, `5pm`, `5am`.
/// Returns (hour, minute, am/pm when said).
fn clock(word: &str) -> Option<(u32, u32, Option<bool>)> {
    let w = word.trim_end_matches(['.', ',']);
    let (w, pm) = if let Some(s) = w.strip_suffix("pm") {
        (s, Some(true))
    } else if let Some(s) = w.strip_suffix("am") {
        (s, Some(false))
    } else {
        (w, None)
    };
    let w = w.trim_end_matches('h');
    let (h, m) = match w.split_once([':', '.', 'h']) {
        Some((h, m)) => (h, m),
        None => (w, "0"),
    };
    if h.is_empty() || h.len() > 2 || !h.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let m = if m.is_empty() { "0" } else { m };
    if m.len() > 2 || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    if h > 23 || m > 59 {
        return None;
    }
    Some((h, m, pm))
}

/// A word that is a number (possibly glued to a unit: `20min`, `2h`).
fn number_and_unit(word: &str) -> (Option<f64>, Option<Unit>) {
    if let Some(n) = number_word(word) {
        return (Some(n), None);
    }
    let digits: String = word
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
        .collect();
    if digits.is_empty() {
        return (None, None);
    }
    let rest = &word[digits.len()..];
    let n: f64 = digits
        .replace(',', ".")
        .parse()
        .ok()
        .filter(|n: &f64| *n >= 0.0 && *n < 10_000.0)
        .unwrap_or(-1.0);
    if n < 0.0 {
        return (None, None);
    }
    (Some(n), if rest.is_empty() { None } else { unit(rest) })
}

/// A delay from `words[at]`: "20 min", "an hour and a half", "2 horas y 30
/// minutos", "1h 30m", "3 días". Returns its seconds, whether it is whole days
/// and nothing else (a day, not a stretch of time: it can take a time of
/// day), and how many words it took.
fn read_delay(words: &[String], at: usize) -> Option<(f64, bool, usize)> {
    let w = |k: usize| words.get(at + k).map(String::as_str).unwrap_or("");
    let mut k = 0;
    let mut secs = 0.0;
    let mut whole_days = true;
    let mut last: Option<Unit> = None;
    loop {
        let mut j = k;
        // Between two parts: "y", "and", "i", or nothing ("1h 30m").
        if last.is_some() && matches!(w(j), "y" | "and" | "i") {
            j += 1;
        }
        let (n, glued) = number_and_unit(w(j));
        let Some(n) = n else { break };
        j += 1;
        // "half an hour", "media hora": an article may sit before the unit.
        if glued.is_none() && matches!(w(j), "an" | "a" | "un" | "una") && unit(w(j + 1)).is_some() {
            j += 1;
        }
        let Some(u) = glued.or_else(|| unit(w(j))) else { break };
        if glued.is_none() {
            j += 1;
        }
        // Each part smaller than the one before.
        if last.is_some_and(|l| u >= l) {
            break;
        }
        secs += n * u.seconds();
        whole_days &= u == Unit::Day && n.fract() == 0.0;
        last = Some(u);
        k = j;
        // "una hora y media", "an hour and a half", "una hora i mitja", "… y cuarto".
        if u == Unit::Hour && matches!(w(k), "y" | "and" | "i") {
            let (extra, taken) = match (w(k + 1), w(k + 2)) {
                ("media" | "mitja" | "half", _) => (1_800.0, 2),
                ("a", "half") => (1_800.0, 3),
                ("cuarto" | "quart" | "quarter", _) => (900.0, 2),
                ("a", "quarter") => (900.0, 3),
                _ => (0.0, 0),
            };
            if taken > 0 {
                secs += extra;
                whole_days = false;
                k += taken;
                break;
            }
        }
    }
    last.map(|_| (secs, whole_days, k))
}

/// When in the day an hour was said to be: "de la mañana" / "am", "de la
/// tarde" / "pm", "de la noche" / "at night".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Period {
    Morning,
    Afternoon,
    Night,
}

impl Period {
    /// Whether `hour` (1–12, as said) is after noon. At night the late hours
    /// are the evening ("las 11 de la noche" is 23:00) but twelve is midnight
    /// and one to four are the small hours ("las 12 de la noche" is 0:00,
    /// "la 1 de la noche" is 1:00, as "de la madrugada").
    fn pm(self, hour: u32) -> bool {
        match self {
            Period::Morning => false,
            Period::Afternoon => true,
            Period::Night => !(hour == 12 || hour <= 4),
        }
    }
}

/// "de la tarde", "pm", "at night"…: when in the day the hour is. Eats the
/// words it reads.
fn period(words: &[String], i: usize) -> Option<(Period, usize)> {
    let w = |k: usize| words.get(i + k).map(String::as_str).unwrap_or("");
    match (w(0), w(1), w(2)) {
        ("pm" | "p.m." | "p.m", _, _) => Some((Period::Afternoon, 1)),
        ("am" | "a.m." | "a.m", _, _) => Some((Period::Morning, 1)),
        ("de", "la", "noche" | "nit") => Some((Period::Night, 3)),
        ("de", "la", "tarde" | "tarda") => Some((Period::Afternoon, 3)),
        ("del", "vespre" | "mediodía" | "migdia", _) => Some((Period::Afternoon, 2)),
        ("de", "la", "mañana" | "manana" | "madrugada" | "matinada") => Some((Period::Morning, 3)),
        ("del", "matí" | "mati", _) => Some((Period::Morning, 2)),
        ("in", "the", "afternoon" | "evening") => Some((Period::Afternoon, 3)),
        ("at", "night", _) => Some((Period::Night, 2)),
        ("in", "the", "morning") => Some((Period::Morning, 3)),
        _ => None,
    }
}

/// Minutes said with the hour, after "y" / "i" or "menos" / "menys": the
/// quarter, the half, and five to fifty-five in fives ("y diez", "y 20",
/// "menos cinco"). Other numbers are left alone ("a las 8 y 2 cafés").
fn minutes_word(word: &str) -> Option<u32> {
    let n = match word {
        "cuarto" | "quart" | "quarter" => 15,
        "media" | "mitja" | "half" => 30,
        "veinticinco" | "vint-i-cinc" => 25,
        _ => match number_word(word) {
            Some(n) if n >= 1.0 && n.fract() == 0.0 => n as u32,
            _ => word.parse::<u32>().ok()?,
        },
    };
    (n % 5 == 0 && (5..=55).contains(&n)).then_some(n)
}

/// Reads the phrase. `now` is the local time. None when it says no time.
pub fn parse(input: &str, now: NaiveDateTime) -> Option<Parsed> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    // An opener ("recuérdame que…") is never the what.
    let lower_all = trimmed.to_lowercase();
    let body = OPENERS
        .iter()
        .find_map(|o| {
            let rest = lower_all.strip_prefix(o)?;
            let boundary = rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == ',' || c == ':');
            boundary.then(|| trimmed[o.len()..].trim_start_matches([',', ':', ' ']).to_string())
        })
        .unwrap_or_else(|| trimmed.to_string());

    let original: Vec<String> = body.split_whitespace().map(str::to_string).collect();
    // Matched without case or the punctuation that trails a word ("hora,").
    let words: Vec<String> = original
        .iter()
        .map(|w| w.to_lowercase().trim_end_matches([',', ';', '!', '?', '.']).to_string())
        .collect();
    let mut used = vec![false; words.len()];

    // A delay of hours, minutes or seconds; one of whole days is a day instead
    // ("en 2 días a las 10").
    let mut delay: Option<TimeDelta> = None;
    let mut days_ahead: Option<i64> = None;
    let mut time: Option<(u32, u32, Option<bool>)> = None;
    // The hour is the small hours of a night said by its day ("hoy a las 12
    // de la noche", "el lunes a la 1 de la noche"): the night that follows it.
    let mut night_after = false;
    let mut day_offset: Option<i64> = None;
    let mut on_weekday: Option<Weekday> = None;

    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        let next = |k: usize| words.get(i + k).map(String::as_str).unwrap_or("");

        // Days: tomorrow, the day after, a weekday, today.
        if delay.is_none() && days_ahead.is_none() && day_offset.is_none() && on_weekday.is_none() {
            if (w == "pasado" || w == "demà" || w == "dema")
                && (next(1) == "mañana" || next(1) == "manana" || next(1) == "passat")
            {
                day_offset = Some(2);
                used[i] = true;
                used[i + 1] = true;
                i += 2;
                continue;
            }
            if w == "the" && next(1) == "day" && next(2) == "after" && next(3) == "tomorrow" {
                day_offset = Some(2);
                for k in 0..4 {
                    used[i + k] = true;
                }
                i += 4;
                continue;
            }
            if matches!(w, "mañana" | "manana" | "tomorrow" | "demà" | "dema") {
                day_offset = Some(1);
                used[i] = true;
                i += 1;
                continue;
            }
            if matches!(w, "hoy" | "today" | "avui") {
                day_offset = Some(0);
                used[i] = true;
                i += 1;
                continue;
            }
            if let Some(d) = weekday(w) {
                on_weekday = Some(d);
                used[i] = true;
                // "el lunes", "on monday", "next friday", "este viernes", "aquest dilluns".
                if i > 0
                    && matches!(
                        words[i - 1].as_str(),
                        "el" | "on" | "next" | "this" | "este" | "aquest" | "proper" | "próximo" | "proximo"
                    )
                    && !used[i - 1]
                {
                    used[i - 1] = true;
                }
                i += 1;
                continue;
            }
        }

        // A delay: "en 20 min", "in an hour", "d'aquí a 2 hores", "dentro de
        // media hora", "en 2 horas y 30 minutos". One of days may go with a
        // time of day, before or after it ("a las 10 en 2 días").
        if delay.is_none() && days_ahead.is_none() && day_offset.is_none() && on_weekday.is_none() {
            let opener = match (w, next(1), next(2)) {
                ("dentro" | "dins" | "dintre", "de", _) => 2,
                ("en" | "in" | "dins", _, _) => 1,
                ("d'aquí" | "d'aqui" | "daquí" | "daqui", "a", _) => 2,
                ("d'aquí" | "d'aqui" | "daquí" | "daqui", _, _) => 1,
                ("de", "aquí", "a") => 3,
                _ => 0,
            };
            if opener > 0 {
                if let Some((secs, whole_days, k)) = read_delay(&words, i + opener) {
                    let k = opener + k;
                    if secs >= 1.0 && secs <= (MAX_AHEAD_DAYS as f64) * 86_400.0 && (whole_days || time.is_none()) {
                        if whole_days {
                            days_ahead = Some((secs / 86_400.0).round() as i64);
                        } else {
                            delay = Some(TimeDelta::seconds(secs.round() as i64));
                        }
                        for j in 0..k {
                            used[i + j] = true;
                        }
                        i += k;
                        continue;
                    }
                }
            }
        }

        // A time of day: "a las 17:30", "at 5pm", "a les 9", "a la una".
        if time.is_none() && delay.is_none() {
            let opener = match (w, next(1)) {
                ("a", "las" | "la" | "les") => 2,
                ("at", _) => 1,
                ("hacia", "las") | ("sobre", "las") | ("cap", "a") => 2,
                _ => 0,
            };
            if opener > 0 {
                let mut k = opener;
                let word = next(k);
                let read = clock(word).or_else(|| {
                    // "a la una", "at noon", "a les dues".
                    match word {
                        "una" | "one" => Some((1, 0, None)),
                        // Not English "at once".
                        "once" if w != "at" => Some((11, 0, None)),
                        "onze" | "eleven" => Some((11, 0, None)),
                        "doce" | "dotze" | "twelve" => Some((12, 0, None)),
                        "noon" | "mediodía" | "migdia" => Some((12, 0, Some(true))),
                        "midnight" | "medianoche" | "mitjanit" => Some((0, 0, Some(false))),
                        _ => number_word(word)
                            .filter(|n| n.fract() == 0.0 && *n <= 12.0)
                            .map(|n| (n as u32, 0, None)),
                    }
                });
                if let Some((mut h, m, pm)) = read {
                    k += 1;
                    // "y media", "y cuarto", "y diez", "i quart"; "menos cuarto",
                    // "menos diez", "menys cinc": the hour before, so many
                    // minutes to it ("a las 8 menos cuarto" is 7:45).
                    let mut minute = m;
                    if m == 0 {
                        match (next(k), minutes_word(next(k + 1))) {
                            ("y" | "i" | "and", Some(x)) => {
                                minute = x;
                                k += 2;
                            }
                            ("menos" | "menys", Some(x)) if x != 30 && h > 0 && h <= 12 => {
                                minute = 60 - x;
                                h = if h == 1 { 12 } else { h - 1 };
                                k += 2;
                            }
                            _ => {}
                        }
                    }
                    let mut pm = pm;
                    if let Some((p, n)) = period(&words, i + k) {
                        pm = Some(p.pm(h));
                        night_after = p == Period::Night && pm == Some(false);
                        k += n;
                    }
                    time = Some((h, minute, pm));
                    for j in 0..k {
                        used[i + j] = true;
                    }
                    i += k;
                    continue;
                }
            }
        }
        i += 1;
    }

    // When.
    let at = if let Some(d) = delay {
        now + d
    } else if let Some((h, m, pm)) = time {
        // The hour as said: "a las 5 de la tarde" is 17, "at 5am" is 5; "a
        // las 5" alone may be either (from one to eleven).
        let said = match pm {
            Some(true) if h < 12 => Some(h + 12),
            Some(false) if h == 12 => Some(0),
            Some(_) => Some(h),
            None if h == 0 || h >= 12 => Some(h),
            None => None,
        };
        let on = |date: NaiveDate, hour: u32| NaiveTime::from_hms_opt(hour, m, 0).map(|t| date.and_time(t));
        // Today: the first of its readings still to come ("a las 5" at two in
        // the afternoon is five in the afternoon).
        let today_at = |date: NaiveDate| -> Option<NaiveDateTime> {
            let hours = match said {
                Some(x) => [x, x],
                None => [h, h + 12],
            };
            hours.into_iter().filter_map(|x| on(date, x)).find(|c| *c > now)
        };
        // Another day: one to six is the afternoon ("mañana a las 5", "el lunes
        // a la una"), seven to eleven the morning ("mañana a las 9").
        let other_day = |date: NaiveDate| {
            let date = if night_after { date.succ_opt()? } else { date };
            on(date, said.unwrap_or(if h <= 6 { h + 12 } else { h }))
        };
        let today = now.date();
        if let Some(days) = days_ahead {
            other_day(today + TimeDelta::days(days))?
        } else if let Some(wd) = on_weekday {
            let ahead = (wd.num_days_from_monday() as i64 - today.weekday().num_days_from_monday() as i64).rem_euclid(7);
            // "el viernes a las 4" said on a Friday morning: this afternoon;
            // once that hour has gone, next Friday.
            match other_day(today).filter(|c| ahead == 0 && *c > now) {
                Some(c) => c,
                None => other_day(today + TimeDelta::days(if ahead == 0 { 7 } else { ahead }))?,
            }
        } else {
            match day_offset {
                // "hoy a las 5": only today.
                Some(0) if night_after => other_day(today)?,
                Some(0) => today_at(today)?,
                Some(d) => other_day(today + TimeDelta::days(d))?,
                // No day said: the next time the clock reads it.
                None => match today_at(today) {
                    Some(c) => c,
                    None => on(today + TimeDelta::days(1), said.unwrap_or(h))?,
                },
            }
        }
    } else if let Some(days) = days_ahead {
        // "en 3 días": that day, at this time.
        now + TimeDelta::days(days)
    } else if let Some(d) = day_offset.filter(|d| *d > 0) {
        // "mañana" alone: nine in the morning.
        (now.date() + TimeDelta::days(d)).and_time(NaiveTime::from_hms_opt(9, 0, 0)?)
    } else {
        // A weekday alone: that day at nine in the morning (next week when it is today).
        let wd = on_weekday?;
        let today = now.weekday().num_days_from_monday() as i64;
        let mut ahead = (wd.num_days_from_monday() as i64 - today).rem_euclid(7);
        if ahead == 0 {
            ahead = 7;
        }
        (now.date() + TimeDelta::days(ahead)).and_time(NaiveTime::from_hms_opt(9, 0, 0)?)
    };
    if at <= now || at - now > TimeDelta::days(MAX_AHEAD_DAYS) {
        return None;
    }

    // What: the words not read, with the joints trimmed.
    let mut rest: Vec<&str> = original
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(w, _)| w.as_str())
        .collect();
    while let Some(first) = rest.first() {
        if matches!(first.to_lowercase().as_str(), "que" | "de" | "to" | "a" | "," | "-" | "–") {
            rest.remove(0);
        } else {
            break;
        }
    }
    while let Some(last) = rest.last() {
        if matches!(
            last.to_lowercase().as_str(),
            "que"
                | "de"
                | "del"
                | "to"
                | "a"
                | ","
                | "-"
                | "–"
                | "el"
                | "la"
                | "the"
                | "on"
                | "at"
                | "en"
                | "per"
                | "for"
                | "this"
                | "next"
                | "este"
                | "aquest"
        ) {
            rest.pop();
        } else {
            break;
        }
    }
    let mut text = rest.join(" ");
    text = text.trim_matches([',', ' ', '.', ':', '-']).to_string();
    if text.chars().count() > MAX_TEXT {
        text = text.chars().take(MAX_TEXT).collect::<String>().trim_end().to_string();
    }
    let mut chars = text.chars();
    let text = match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    };
    Some(Parsed { text, at, delay })
}

/// The kept list, in time order, trimmed to [`MAX`].
pub fn add(list: &mut Vec<Reminder>, r: Reminder) {
    list.retain(|x| x.id != r.id);
    list.push(r);
    list.sort_by_key(|r| (r.at, r.id));
    if list.len() > MAX {
        list.truncate(MAX);
    }
}

/// The ones whose time has come (removed from the list), in order.
pub fn due(list: &mut Vec<Reminder>, now_ms: i64) -> Vec<Reminder> {
    let (fired, kept): (Vec<_>, Vec<_>) = std::mem::take(list).into_iter().partition(|r| r.at <= now_ms);
    *list = kept;
    fired
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(y: i32, mo: u32, d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }
    // A Friday, two in the afternoon.
    fn now() -> NaiveDateTime {
        at(2026, 10, 30, 14, 0)
    }
    fn p(s: &str) -> Parsed {
        parse(s, now()).unwrap_or_else(|| panic!("{s:?} should parse"))
    }
    /// What and when (on the wall clock).
    fn pt(s: &str) -> (String, NaiveDateTime) {
        let r = p(s);
        (r.text, r.at)
    }

    #[test]
    fn delays_in_three_languages() {
        assert_eq!(
            pt("Sacar la pizza en 20 min"),
            ("Sacar la pizza".into(), at(2026, 10, 30, 14, 20))
        );
        assert_eq!(
            pt("en 2 horas llamar a Ana"),
            ("Llamar a Ana".into(), at(2026, 10, 30, 16, 0))
        );
        assert_eq!(
            pt("remind me to stretch in an hour"),
            ("Stretch".into(), at(2026, 10, 30, 15, 0))
        );
        assert_eq!(
            pt("in 90 seconds check the oven"),
            ("Check the oven".into(), at(2026, 10, 30, 14, 1) + TimeDelta::seconds(30))
        );
        assert_eq!(
            pt("d'aquí a 10 minuts trucar al Pau"),
            ("Trucar al Pau".into(), at(2026, 10, 30, 14, 10))
        );
        assert_eq!(
            p("recorda'm que dins de mitja hora he de sortir").at,
            at(2026, 10, 30, 14, 30)
        );
        assert_eq!(p("dentro de media hora, el café").text, "El café");
        assert_eq!(p("en 3 días renovar el DNI").at, at(2026, 11, 2, 14, 0));
        assert_eq!(p("Regar en 2h").text, "Regar");
        assert_eq!(pt("en 1 hora y media salir"), ("Salir".into(), at(2026, 10, 30, 15, 30)));
        assert_eq!(p("in an hour and a half leave").at, at(2026, 10, 30, 15, 30));
        assert_eq!(p("d'aquí a 2 hores i quart sortir").at, at(2026, 10, 30, 16, 15));
    }

    #[test]
    fn times_of_day_pick_the_next_one_that_makes_sense() {
        // Five said at two in the afternoon: five in the afternoon.
        assert_eq!(pt("llamar a mamá a las 5"), ("Llamar a mamá".into(), at(2026, 10, 30, 17, 0)));
        assert_eq!(p("a las 17:30 reunión").at, at(2026, 10, 30, 17, 30));
        assert_eq!(pt("at 5pm call mom"), ("Call mom".into(), at(2026, 10, 30, 17, 0)));
        assert_eq!(p("call mom at 5 in the afternoon").at, at(2026, 10, 30, 17, 0));
        // Nine said at two in the afternoon: tomorrow at nine (nine at night is also there, but the morning is meant by "de la mañana").
        assert_eq!(p("a las 9 de la mañana gimnasio").at, at(2026, 10, 31, 9, 0));
        assert_eq!(p("a las 9 gimnasio").at, at(2026, 10, 30, 21, 0));
        assert_eq!(p("a les 8 del matí despertar-me").at, at(2026, 10, 31, 8, 0));
        assert_eq!(p("a la una comer").at, at(2026, 10, 31, 1, 0));
        assert_eq!(p("in half an hour tea").at, at(2026, 10, 30, 14, 30));
        assert_eq!(p("a las 7 y media cena").at, at(2026, 10, 30, 19, 30));
        assert_eq!(p("a las 22h apagar").at, at(2026, 10, 30, 22, 0));
        assert_eq!(p("at noon lunch").at, at(2026, 10, 31, 12, 0));
    }

    #[test]
    fn minutes_to_and_past_the_hour() {
        // Said at two in the afternoon (Friday 30 October 2026).
        assert_eq!(pt("a las 8 menos cuarto bus"), ("Bus".into(), at(2026, 10, 30, 19, 45)));
        assert_eq!(p("a las 8 menos cuarto de la mañana bus").at, at(2026, 10, 31, 7, 45));
        assert_eq!(p("a las 5 menos diez salir").at, at(2026, 10, 30, 16, 50));
        // "La una menos cuarto": a quarter to one, the next 12:45 (noon; at night it says so).
        assert_eq!(p("a la una menos cuarto comer").at, at(2026, 10, 31, 12, 45));
        assert_eq!(p("a la una menos cuarto de la noche dormir").at, at(2026, 10, 31, 0, 45));
        assert_eq!(pt("a las 6 y diez llamar"), ("Llamar".into(), at(2026, 10, 30, 18, 10)));
        assert_eq!(p("a las 6 y 20 llamar").at, at(2026, 10, 30, 18, 20));
        assert_eq!(p("a les 6 i quart sortir").at, at(2026, 10, 30, 18, 15));
        assert_eq!(p("a les 7 menys cinc sopar").at, at(2026, 10, 30, 18, 55));
        // Not minutes: a number that is part of the what stays there.
        assert_eq!(pt("a las 8 y 2 cafés"), ("Y 2 cafés".into(), at(2026, 10, 30, 20, 0)));
    }

    #[test]
    fn twelve_at_night_is_midnight() {
        assert_eq!(pt("a las 12 de la noche apagar"), ("Apagar".into(), at(2026, 10, 31, 0, 0)));
        assert_eq!(p("a las 11 de la noche apagar").at, at(2026, 10, 30, 23, 0));
        assert_eq!(p("a la 1 de la noche apagar").at, at(2026, 10, 31, 1, 0));
        assert_eq!(p("a les 12 de la nit apagar").at, at(2026, 10, 31, 0, 0));
        assert_eq!(p("at 12 at night lights off").at, at(2026, 10, 31, 0, 0));
        assert_eq!(p("at 10 at night lights off").at, at(2026, 10, 30, 22, 0));
        // The afternoon's twelve is noon.
        assert_eq!(p("a las 12 de la tarde comer").at, at(2026, 10, 31, 12, 0));
        // A night said by its day is the night after it.
        assert_eq!(p("hoy a las 12 de la noche apagar").at, at(2026, 10, 31, 0, 0));
        assert_eq!(p("el lunes a las 12 de la noche apagar").at, at(2026, 11, 3, 0, 0));
        assert_eq!(p("mañana a las 11 de la noche apagar").at, at(2026, 10, 31, 23, 0));
        assert_eq!(p("mañana a las 3 de la madrugada vuelo").at, at(2026, 10, 31, 3, 0));
        // Eleven and twelve in words.
        assert_eq!(p("a las doce de la noche apagar").at, at(2026, 10, 31, 0, 0));
        assert_eq!(p("a las once tomar café").at, at(2026, 10, 30, 23, 0));
        assert_eq!(p("a les dotze dinar").at, at(2026, 10, 31, 12, 0));
        // "At once" is not eleven o'clock.
        assert_eq!(parse("call her at once", now()), None);
    }

    #[test]
    fn days_and_weekdays() {
        assert_eq!(pt("mañana a las 9 dentista"), ("Dentista".into(), at(2026, 10, 31, 9, 0)));
        assert_eq!(p("tomorrow at 9:15 standup").at, at(2026, 10, 31, 9, 15));
        assert_eq!(p("demà a les 9 dentista").at, at(2026, 10, 31, 9, 0));
        assert_eq!(p("pasado mañana a las 10 revisión").at, at(2026, 11, 1, 10, 0));
        assert_eq!(p("mañana comprar pan").at, at(2026, 10, 31, 9, 0));
        // Friday at two: "el viernes a las 10" is next Friday; "el lunes a las 10" is in three days.
        assert_eq!(p("el viernes a las 10 informe").at, at(2026, 11, 6, 10, 0));
        assert_eq!(pt("el lunes a las 10 informe"), ("Informe".into(), at(2026, 11, 2, 10, 0)));
        assert_eq!(p("on monday at 10am report").at, at(2026, 11, 2, 10, 0));
        assert_eq!(p("dilluns a les 10 informe").at, at(2026, 11, 2, 10, 0));
        assert_eq!(p("el viernes a las 16 café").at, at(2026, 10, 30, 16, 0));
        assert_eq!(p("el domingo llamar a los abuelos").at, at(2026, 11, 1, 9, 0));
        // The joint before a day or a time is not the what.
        assert_eq!(p("informe del viernes a las 10").text, "Informe");
        assert_eq!(p("call Ana on monday at 10am").text, "Call Ana");
    }

    #[test]
    fn today_a_weekday_and_another_day_read_the_hour_as_it_is_meant() {
        // "hoy a las 5" at two: five in the afternoon (it used to be nothing).
        assert_eq!(p("hoy a las 5 llamar").at, at(2026, 10, 30, 17, 0));
        assert_eq!(p("today at 3 call").at, at(2026, 10, 30, 15, 0));
        assert_eq!(p("avui a les 6 trucar").at, at(2026, 10, 30, 18, 0));
        // Today, with both readings gone: nothing, never tomorrow by surprise.
        assert!(parse("hoy a las 1 nada", now()).is_none());
        // Another day: one to six is the afternoon, seven to eleven the morning.
        assert_eq!(p("mañana a las 5 gimnasio").at, at(2026, 10, 31, 17, 0));
        assert_eq!(p("mañana a la una comer").at, at(2026, 10, 31, 13, 0));
        assert_eq!(p("el lunes a las 5 dentista").at, at(2026, 11, 2, 17, 0));
        assert_eq!(p("el lunes a las 5 de la mañana vuelo").at, at(2026, 11, 2, 5, 0));
        // Today's weekday: this afternoon while it is still ahead.
        assert_eq!(p("el viernes a las 4 café").at, at(2026, 10, 30, 16, 0));
    }

    #[test]
    fn both_parts_of_a_delay_and_a_day_with_its_time_are_read() {
        assert_eq!(
            pt("en 2 horas y 30 minutos salir"),
            ("Salir".into(), at(2026, 10, 30, 16, 30))
        );
        assert_eq!(pt("in 1h 30m stretch"), ("Stretch".into(), at(2026, 10, 30, 15, 30)));
        assert_eq!(p("in 1 hour 15 minutes tea").at, at(2026, 10, 30, 15, 15));
        assert_eq!(p("d'aquí a 1 hora i 10 minuts sortir").at, at(2026, 10, 30, 15, 10));
        assert_eq!(pt("in 2 days at 10am dentist"), ("Dentist".into(), at(2026, 11, 1, 10, 0)));
        assert_eq!(pt("a las 10 en 2 días revisión"), ("Revisión".into(), at(2026, 11, 1, 10, 0)));
        assert_eq!(p("en 2 días a las 5 llamar").at, at(2026, 11, 1, 17, 0));
        // Days alone keep the time it is (on the clock); hours count real time.
        assert_eq!(p("en 3 días renovar").delay, None);
        assert_eq!(p("en 2 horas y 30 minutos salir").delay, Some(TimeDelta::minutes(150)));
        // A second part that does not go down is not part of it.
        assert_eq!(p("en 5 minutos y 2 horas").text, "Y 2 horas");
    }

    #[test]
    fn a_change_of_clocks_neither_loses_nor_moves_a_reminder() {
        use chrono_tz::Europe::Madrid;
        let ms = |y: i32, mo: u32, d: u32, h: u32, mi: u32| {
            chrono::Utc.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap().timestamp_millis()
        };
        // 29 March 2026, 2:00 jumps to 3:00: "a las 2:30" that night is 3:30 (UTC+2).
        assert_eq!(wall_ms(&Madrid, at(2026, 3, 29, 2, 30)), Some(ms(2026, 3, 29, 1, 30)));
        // 25 October 2026, 3:00 goes back to 2:00: 2:30 comes twice; the first (UTC+2).
        assert_eq!(wall_ms(&Madrid, at(2026, 10, 25, 2, 30)), Some(ms(2026, 10, 25, 0, 30)));
        assert_eq!(wall_ms(&Madrid, at(2026, 10, 30, 17, 0)), Some(ms(2026, 10, 30, 16, 0)));
        // "En 2 horas" at 1:00 that night: two real hours, not three.
        let said = ms(2026, 10, 24, 23, 0);
        let r = parse("en 2 horas salir", at(2026, 10, 25, 1, 0)).unwrap();
        assert_eq!(r.unix_ms(&Madrid, said), Some(said + 2 * 3_600_000));
        // A reading of the clock is the clock's: nine that morning is UTC+1 already.
        let r = parse("mañana a las 9 dentista", at(2026, 10, 24, 20, 0)).unwrap();
        assert_eq!(r.unix_ms(&Madrid, said), Some(ms(2026, 10, 25, 8, 0)));
    }

    #[test]
    fn openers_and_joints_are_not_the_what() {
        assert_eq!(p("Recuérdame que llame a Ana a las 17:00").text, "Llame a Ana");
        assert_eq!(p("recuérdame comprar leche en 1 hora").text, "Comprar leche");
        assert_eq!(p("Remind me to call Ana at 17:00").text, "Call Ana");
        assert_eq!(p("Recorda'm de trucar a l'Anna a les 17:00").text, "Trucar a l'Anna");
        assert_eq!(
            p("Recordatorio: reunión con el equipo en 15 min").text,
            "Reunión con el equipo"
        );
        assert_eq!(p("en 10 min").text, "");
    }

    #[test]
    fn phrases_without_a_time_or_in_the_past_say_nothing() {
        assert!(parse("comprar leche", now()).is_none());
        assert!(parse("", now()).is_none());
        assert!(parse("en 0 min", now()).is_none());
        assert!(parse("a las 25:00 nada", now()).is_none());
        // Yesterday's weekday with a time already gone today is next week, never the past.
        assert!(parse("el viernes a las 10", now()).unwrap().at > now());
        assert!(parse("en 400 días", now()).is_none());
    }

    #[test]
    fn the_list_stays_in_order_and_fires_what_is_due() {
        let mut list = Vec::new();
        add(
            &mut list,
            Reminder {
                id: 2,
                text: "b".into(),
                at: 2_000,
            },
        );
        add(
            &mut list,
            Reminder {
                id: 1,
                text: "a".into(),
                at: 1_000,
            },
        );
        add(
            &mut list,
            Reminder {
                id: 3,
                text: "c".into(),
                at: 3_000,
            },
        );
        assert_eq!(list.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2, 3]);
        let fired = due(&mut list, 2_000);
        assert_eq!(fired.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(list.len(), 1);
        for i in 0..(MAX as u64 + 5) {
            add(
                &mut list,
                Reminder {
                    id: 100 + i,
                    text: String::new(),
                    at: 10_000 + i as i64,
                },
            );
        }
        assert_eq!(list.len(), MAX);
    }
}
