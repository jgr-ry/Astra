//! Reminders with words (ADR 0021): "llamar a Ana a las 17:00", "in 20 min
//! take the pizza out", "demà a les 9 trucar al Pau". One phrase says what
//! and when; this reads the when — a delay, a time of day, a day — in
//! Spanish, English and Catalan at once (the words do not clash), and keeps
//! the rest as the what. Pure: the app passes the local time and keeps the
//! list (`state/reminders.json`).

use chrono::{Datelike, NaiveDateTime, NaiveTime, TimeDelta, Weekday};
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
    pub at: NaiveDateTime,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Second,
    Minute,
    Hour,
    Day,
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

/// "de la tarde", "pm", "at night"…: whether the hour is in the afternoon or
/// night (true), the morning (false). Eats the words it reads.
fn period(words: &[String], i: usize) -> Option<(bool, usize)> {
    let w = |k: usize| words.get(i + k).map(String::as_str).unwrap_or("");
    match (w(0), w(1), w(2)) {
        ("pm" | "p.m." | "p.m", _, _) => Some((true, 1)),
        ("am" | "a.m." | "a.m", _, _) => Some((false, 1)),
        ("de", "la", "tarde" | "noche" | "tarda" | "nit")
        | ("del", "vespre", _)
        | ("del", "mediodía", _)
        | ("del", "migdia", _) => Some((true, if w(0) == "del" { 2 } else { 3 })),
        ("de", "la", "mañana" | "manana" | "madrugada" | "matinada") | ("del", "matí", _) | ("del", "mati", _) => {
            Some((false, if w(0) == "del" { 2 } else { 3 }))
        }
        ("in", "the", "afternoon" | "evening") | ("at", "night", _) => Some((true, if w(0) == "at" { 2 } else { 3 })),
        ("in", "the", "morning") => Some((false, 3)),
        _ => None,
    }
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

    let mut delay: Option<TimeDelta> = None;
    let mut time: Option<(u32, u32, Option<bool>)> = None;
    let mut day_offset: Option<i64> = None;
    let mut on_weekday: Option<Weekday> = None;

    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        let next = |k: usize| words.get(i + k).map(String::as_str).unwrap_or("");

        // Days: tomorrow, the day after, a weekday, today.
        if delay.is_none() && day_offset.is_none() && on_weekday.is_none() {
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

        // A delay: "en 20 min", "in an hour", "d'aquí a 2 hores", "dentro de media hora".
        if delay.is_none() && time.is_none() {
            let mut k = 0;
            let opener = match (w, next(1), next(2)) {
                ("dentro" | "dins" | "dintre", "de", _) => 2,
                ("en" | "in" | "dins", _, _) => 1,
                ("d'aquí" | "d'aqui" | "daquí" | "daqui", "a", _) => 2,
                ("d'aquí" | "d'aqui" | "daquí" | "daqui", _, _) => 1,
                ("de", "aquí", "a") => 3,
                _ => 0,
            };
            if opener > 0 {
                k += opener;
                let (n, glued) = number_and_unit(next(k));
                if let Some(n) = n {
                    k += 1;
                    // "half an hour", "media hora": an article may sit before the unit.
                    if glued.is_none() && matches!(next(k), "an" | "a" | "un" | "una") && unit(next(k + 1)).is_some() {
                        k += 1;
                    }
                    let u = glued.or_else(|| unit(next(k)));
                    if let Some(u) = u {
                        if glued.is_none() {
                            k += 1;
                        }
                        let secs = match u {
                            Unit::Second => n,
                            Unit::Minute => n * 60.0,
                            Unit::Hour => n * 3600.0,
                            Unit::Day => n * 86_400.0,
                        };
                        if secs >= 1.0 && secs <= (MAX_AHEAD_DAYS as f64) * 86_400.0 {
                            delay = Some(TimeDelta::seconds(secs.round() as i64));
                            for j in 0..k {
                                used[i + j] = true;
                            }
                            i += k;
                            continue;
                        }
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
                        "noon" | "mediodía" | "migdia" => Some((12, 0, Some(true))),
                        "midnight" | "medianoche" | "mitjanit" => Some((0, 0, Some(false))),
                        _ => number_word(word)
                            .filter(|n| n.fract() == 0.0 && *n <= 12.0)
                            .map(|n| (n as u32, 0, None)),
                    }
                });
                if let Some((h, m, pm)) = read {
                    k += 1;
                    // "y media", "y cuarto", "and a half"? Only "y media" / "y cuarto" / "i mitja" / "i quart".
                    let mut minute = m;
                    if m == 0 && matches!(next(k), "y" | "i" | "and") {
                        match next(k + 1) {
                            "media" | "mitja" | "half" => {
                                minute = 30;
                                k += 2;
                            }
                            "cuarto" | "quart" | "quarter" => {
                                minute = 15;
                                k += 2;
                            }
                            _ => {}
                        }
                    }
                    let mut pm = pm;
                    if let Some((p, n)) = period(&words, i + k) {
                        pm = Some(p);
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
        let hour = match pm {
            Some(true) if h < 12 => h + 12,
            Some(false) if h == 12 => 0,
            _ => h,
        };
        let t = NaiveTime::from_hms_opt(hour, m, 0)?;
        let base = if let Some(wd) = on_weekday {
            let today = now.weekday().num_days_from_monday() as i64;
            let mut ahead = (wd.num_days_from_monday() as i64 - today).rem_euclid(7);
            // "el lunes" said on a Monday after that hour: next Monday.
            if ahead == 0 && now.time() >= t {
                ahead = 7;
            }
            now.date() + TimeDelta::days(ahead)
        } else {
            now.date() + TimeDelta::days(day_offset.unwrap_or(0))
        };
        let candidate = base.and_time(t);
        if candidate > now {
            candidate
        } else if pm.is_none()
            && h < 12
            && day_offset.is_none()
            && on_weekday.is_none()
            && base.and_time(t + TimeDelta::hours(12)) > now
        {
            // "a las 5" at two in the afternoon: five in the afternoon.
            base.and_time(t + TimeDelta::hours(12))
        } else if day_offset.is_none() && on_weekday.is_none() {
            // Already past today: tomorrow.
            (base + TimeDelta::days(1)).and_time(t)
        } else {
            return None;
        }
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
            "que" | "de" | "to" | "a" | "," | "-" | "–" | "el" | "la" | "the"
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
    Some(Parsed { text, at })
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

    #[test]
    fn delays_in_three_languages() {
        assert_eq!(
            p("Sacar la pizza en 20 min"),
            Parsed {
                text: "Sacar la pizza".into(),
                at: at(2026, 10, 30, 14, 20)
            }
        );
        assert_eq!(
            p("en 2 horas llamar a Ana"),
            Parsed {
                text: "Llamar a Ana".into(),
                at: at(2026, 10, 30, 16, 0)
            }
        );
        assert_eq!(
            p("remind me to stretch in an hour"),
            Parsed {
                text: "Stretch".into(),
                at: at(2026, 10, 30, 15, 0)
            }
        );
        assert_eq!(
            p("in 90 seconds check the oven"),
            Parsed {
                text: "Check the oven".into(),
                at: at(2026, 10, 30, 14, 1) + TimeDelta::seconds(30)
            }
        );
        assert_eq!(
            p("d'aquí a 10 minuts trucar al Pau"),
            Parsed {
                text: "Trucar al Pau".into(),
                at: at(2026, 10, 30, 14, 10)
            }
        );
        assert_eq!(
            p("recorda'm que dins de mitja hora he de sortir").at,
            at(2026, 10, 30, 14, 30)
        );
        assert_eq!(p("dentro de media hora, el café").text, "El café");
        assert_eq!(p("en 3 días renovar el DNI").at, at(2026, 11, 2, 14, 0));
        assert_eq!(p("Regar en 2h").text, "Regar");
    }

    #[test]
    fn times_of_day_pick_the_next_one_that_makes_sense() {
        // Five said at two in the afternoon: five in the afternoon.
        assert_eq!(
            p("llamar a mamá a las 5"),
            Parsed {
                text: "Llamar a mamá".into(),
                at: at(2026, 10, 30, 17, 0)
            }
        );
        assert_eq!(p("a las 17:30 reunión").at, at(2026, 10, 30, 17, 30));
        assert_eq!(
            p("at 5pm call mom"),
            Parsed {
                text: "Call mom".into(),
                at: at(2026, 10, 30, 17, 0)
            }
        );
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
    fn days_and_weekdays() {
        assert_eq!(
            p("mañana a las 9 dentista"),
            Parsed {
                text: "Dentista".into(),
                at: at(2026, 10, 31, 9, 0)
            }
        );
        assert_eq!(p("tomorrow at 9:15 standup").at, at(2026, 10, 31, 9, 15));
        assert_eq!(p("demà a les 9 dentista").at, at(2026, 10, 31, 9, 0));
        assert_eq!(p("pasado mañana a las 10 revisión").at, at(2026, 11, 1, 10, 0));
        assert_eq!(p("mañana comprar pan").at, at(2026, 10, 31, 9, 0));
        // Friday at two: "el viernes a las 10" is next Friday; "el lunes a las 10" is in three days.
        assert_eq!(p("el viernes a las 10 informe").at, at(2026, 11, 6, 10, 0));
        assert_eq!(
            p("el lunes a las 10 informe"),
            Parsed {
                text: "Informe".into(),
                at: at(2026, 11, 2, 10, 0)
            }
        );
        assert_eq!(p("on monday at 10am report").at, at(2026, 11, 2, 10, 0));
        assert_eq!(p("dilluns a les 10 informe").at, at(2026, 11, 2, 10, 0));
        assert_eq!(p("el viernes a las 16 café").at, at(2026, 10, 30, 16, 0));
        assert_eq!(p("el domingo llamar a los abuelos").at, at(2026, 11, 1, 9, 0));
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
