//! The Today page (ADR 0015): the weather of the city the user picked
//! (Open-Meteo) and the next events of the calendars they added (private iCal
//! links, kept in the Credential Manager / Secret Service, never in a file or
//! in a page) and of their iCloud calendar (CalDAV, `icloud`). A notice a
//! few minutes before each event.
//!
//! Nothing is asked of anyone until the user sets a city or adds a calendar.
//! The weather is read every 30 minutes, the calendars every 15 (four times
//! less often while saving battery), and never while the PC sleeps.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use astra_core::calendar::{self, Event};
use astra_core::config::{CalendarEntry, IcloudCalendars, TodayConfig};
use astra_core::weather::{self, Place, Weather};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Notify;

use crate::{surface, AppCore};

const WEATHER_EVERY: Duration = Duration::from_secs(30 * 60);
const CALENDAR_EVERY: Duration = Duration::from_secs(15 * 60);
/// Events up to this far ahead.
const AHEAD_MS: i64 = 7 * 24 * 3_600_000;
/// The biggest calendar feed read (a feed with years of history can be large).
const MAX_FEED: usize = 8 * 1024 * 1024;
/// Ten days of forecast are some tens of KB; a list of places, a few.
const MAX_WEATHER: usize = 1024 * 1024;
const MAX_PLACES: usize = 256 * 1024;
const MAX_EVENTS: usize = 30;
/// After a failed read, the next tries come sooner than the usual interval.
const RETRY: [Duration; 4] = [
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(300),
];
/// Reminders already given, kept across a restart (`state/`).
const REMINDED_FILE: &str = "reminded.json";

static STATE: Mutex<Today> = Mutex::new(Today {
    weather: None,
    weather_error: None,
    events: Vec::new(),
    calendar_error: None,
});
static WAKE: Notify = Notify::const_new();
/// Events already announced (uid + start).
static REMINDED: Mutex<BTreeSet<(String, i64)>> = Mutex::new(BTreeSet::new());

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Today {
    pub weather: Option<Weather>,
    /// Why there is no weather ("network", "weather").
    pub weather_error: Option<String>,
    pub events: Vec<DayEvent>,
    /// A calendar that could not be read ("network", "notCalendar", "noLink",
    /// "icloudAuth", "icloudNoPassword"…).
    pub calendar_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayEvent {
    #[serde(flatten)]
    pub event: Event,
    /// Which calendar (its name).
    pub calendar: String,
}

fn secret(slot: u8) -> String {
    format!("calendar-{slot}")
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "network".to_string())
}

fn emit(app: &AppHandle) {
    let today = STATE.lock().clone();
    let _ = app.emit_to(surface::LABEL, "astra://today", today);
}

/// A calendar link as typed: `webcal://` is the same feed over https; only https.
pub fn normalize_link(raw: &str) -> Option<String> {
    let t = raw.trim();
    let rest = t
        .strip_prefix("webcal://")
        .or_else(|| t.strip_prefix("webcals://"))
        .map(|r| format!("https://{r}"))
        .unwrap_or_else(|| t.to_string());
    let ok = rest.starts_with("https://")
        && rest.len() > 12
        && rest.len() <= 2000
        && !rest.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then_some(rest)
}

async fn fetch_feed(link: &str) -> Result<String, String> {
    let mut resp = client()?.get(link).send().await.map_err(|_| "network".to_string())?;
    if !resp.status().is_success() {
        return Err(if resp.status().as_u16() == 404 || resp.status().as_u16() == 403 {
            "notFound".into()
        } else {
            "network".into()
        });
    }
    let bytes = read_capped(&mut resp, MAX_FEED).await?;
    String::from_utf8(bytes).map_err(|_| "notCalendar".to_string())
}

/// A reply's body, read piece by piece: one bigger than `max` stops at the
/// limit ("tooBig") instead of filling memory first, with or without a length.
pub(crate) async fn read_capped(resp: &mut reqwest::Response, max: usize) -> Result<Vec<u8>, String> {
    if resp.content_length().is_some_and(|n| n > max as u64) {
        return Err("tooBig".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| "network".to_string())? {
        if bytes.len() + chunk.len() > max {
            return Err("tooBig".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// The user's own time zone for floating times and all-day dates.
pub(crate) fn local(dt: chrono::NaiveDateTime) -> Option<i64> {
    use chrono::TimeZone;
    chrono::Local
        .from_local_datetime(&dt)
        .earliest()
        .map(|t| t.timestamp_millis())
}

/// The calendar's own name (`X-WR-CALNAME`), if it has one.
fn feed_name(ics: &str) -> Option<String> {
    ics.lines()
        .find_map(|l| l.strip_prefix("X-WR-CALNAME:"))
        .map(|n| n.trim().replace("\\,", ",").replace("\\;", ";"))
        .filter(|n| !n.is_empty())
        .map(|n| n.chars().take(60).collect())
}

/// Where `kept` holds the iCloud calendar's events (the links' are by slot).
const ICLOUD_KEPT: &str = "icloud";

fn slot_key(slot: u8) -> String {
    format!("link-{slot}")
}

/// Reads every calendar. One that cannot be read now (no network yet after
/// waking up, the secret store busy) keeps the events it had last time in
/// `kept`, so its events and their reminders do not vanish until it can.
/// iCloud's go when its password is wrong or it is switched off.
async fn read_calendars(cfg: &TodayConfig, kept: &mut BTreeMap<String, Vec<DayEvent>>) -> (Vec<DayEvent>, Option<String>) {
    let now = now_ms();
    let mut error = None;
    let cals = &cfg.calendars;
    let icloud_on = cfg.icloud.active();
    kept.retain(|key, _| cals.iter().any(|c| *key == slot_key(c.slot)) || (icloud_on && key == ICLOUD_KEPT));
    if icloud_on {
        match crate::icloud::read(&cfg.icloud, now, now + AHEAD_MS).await {
            Ok(events) => {
                kept.insert(ICLOUD_KEPT.to_string(), events);
            }
            Err(e) => {
                if e != "network" {
                    kept.remove(ICLOUD_KEPT);
                }
                error = Some(e);
            }
        }
    }
    for c in cals {
        let slot = c.slot;
        let link = tauri::async_runtime::spawn_blocking(move || astra_platform::secrets::read_secret(&secret(slot)))
            .await
            .ok()
            .flatten();
        let Some(link) = link else {
            error = Some("noLink".to_string());
            continue;
        };
        // From now: the overlap keeps an event that is on right now, and ended
        // ones do not take up the room of the ones to come.
        match fetch_feed(&link).await {
            Ok(ics) => match calendar::upcoming(&ics, now, now + AHEAD_MS, MAX_EVENTS, &local) {
                Ok(events) => {
                    let events = events
                        .into_iter()
                        .map(|event| DayEvent {
                            event,
                            calendar: c.name.clone(),
                        })
                        .collect();
                    kept.insert(slot_key(slot), events);
                }
                Err(_) => error = Some("notCalendar".to_string()),
            },
            Err(e) => error = Some(e),
        }
    }
    let mut all: Vec<DayEvent> = kept.values().flatten().cloned().collect();
    // Only what has not ended yet.
    all.retain(|e| e.event.end > now);
    all.sort_by(|a, b| {
        a.event
            .start
            .cmp(&b.event.start)
            .then_with(|| a.event.title.cmp(&b.event.title))
    });
    all.truncate(MAX_EVENTS);
    (all, error)
}

async fn read_weather(place: &Place, fahrenheit: bool) -> Result<Weather, String> {
    let mut resp = client()?
        .get(weather::forecast_url(place, fahrenheit))
        .send()
        .await
        .map_err(|_| "network".to_string())?;
    if !resp.status().is_success() {
        return Err("network".into());
    }
    let bytes = read_capped(&mut resp, MAX_WEATHER).await.map_err(|_| "network".to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "network".to_string())?;
    let mut w = weather::parse_forecast(&text)?;
    w.fahrenheit = fahrenheit;
    Ok(w)
}

fn config(core: &AppCore) -> TodayConfig {
    core.general.lock().today.clone()
}

fn load_reminded(core: &AppCore) {
    let path = core.paths.state.join(REMINDED_FILE);
    let saved: Vec<(String, i64)> = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    REMINDED.lock().extend(saved);
}

fn save_reminded(core: &AppCore) {
    let list: Vec<(String, i64)> = REMINDED.lock().iter().cloned().collect();
    if let Ok(bytes) = serde_json::to_vec(&list) {
        let _ = astra_core::backup::write_atomic(&core.paths.state.join(REMINDED_FILE), &bytes);
    }
}

/// When to try again: the usual interval, or soon after a failure.
fn next_after(fails: u32, every: Duration) -> Duration {
    match fails {
        0 => every,
        n => RETRY[(n as usize - 1).min(RETRY.len() - 1)].min(every),
    }
}

/// How long a notice given is remembered after its event.
const REMEMBER_MS: i64 = 24 * 3_600_000;

/// What says a countdown's day was told: its noon, in ms like the events'
/// starts, so `remind` does not forget it before that day is over.
fn countdown_key(name: &str, day: chrono::NaiveDate) -> (String, i64) {
    let noon = day.and_hms_opt(12, 0, 0);
    (format!("countdown#{name}"), noon.and_then(local).unwrap_or_default())
}

fn long_past(start: i64, now: i64) -> bool {
    start <= now - REMEMBER_MS
}

/// The day of a countdown: a notice, once that day (also across a restart).
fn countdown_day(app: &AppHandle, core: &Arc<AppCore>) {
    let today = chrono::Local::now().date_naive();
    let due: Vec<String> = config(core)
        .countdowns
        .iter()
        .filter(|c| c.days_left(today) == Some(0))
        .map(|c| c.name.clone())
        .collect();
    for name in due {
        let key = countdown_key(&name, today);
        if !REMINDED.lock().insert(key) {
            continue;
        }
        let title = core.catalog.lock().t("today.countdownToday", &[]);
        tracing::info!(target: "core", "countdown day");
        let notice = serde_json::json!({ "id": format!("countdown-{name}-{today}"), "title": title, "text": name });
        if surface::notice(app, notice) && !core.general.lock().do_not_disturb {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
        save_reminded(core);
    }
}

/// A notice (and the drop) a few minutes before each event, once (also
/// across a restart within those minutes).
fn remind(app: &AppHandle, core: &Arc<AppCore>) {
    countdown_day(app, core);
    let minutes = config(core).remind_minutes;
    if minutes == 0 {
        return;
    }
    let now = now_ms();
    let soon: Vec<DayEvent> = STATE
        .lock()
        .events
        .iter()
        .filter(|e| !e.event.all_day && e.event.start > now && e.event.start - now <= i64::from(minutes) * 60_000)
        .cloned()
        .collect();
    let mut given = false;
    // A video call starting now (in its first 90 s): one more nudge with the
    // button to join, as the first one came minutes ago.
    let starting: Vec<DayEvent> = STATE
        .lock()
        .events
        .iter()
        .filter(|e| !e.event.all_day && e.event.join.is_some() && now >= e.event.start && now - e.event.start <= 90_000)
        .cloned()
        .collect();
    for e in starting {
        if !REMINDED.lock().insert((format!("{}#now", e.event.uid), e.event.start)) {
            continue;
        }
        given = true;
        let title = core.catalog.lock().t("today.startsNow", &[]);
        tracing::info!(target: "core", "video call starting");
        let Some(service) = e.event.join else { continue };
        let notice = serde_json::json!({
            "id": format!("event-{}-{}-now", e.event.uid, e.event.start),
            "title": title,
            "text": e.event.title,
            "join": { "uid": e.event.uid, "start": e.event.start, "service": service },
        });
        if surface::notice(app, notice) && !core.general.lock().do_not_disturb {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
    }
    for e in soon {
        let key = (e.event.uid.clone(), e.event.start);
        if !REMINDED.lock().insert(key) {
            continue;
        }
        given = true;
        let catalog = core.catalog.lock().clone();
        let left = ((e.event.start - now) as f64 / 60_000.0).ceil().max(1.0) as i64;
        let title = catalog.t("today.reminderTitle", &[("count", &left.to_string())]);
        let text = match &e.event.location {
            Some(l) if !l.is_empty() => format!("{} · {l}", e.event.title),
            _ => e.event.title.clone(),
        };
        tracing::info!(target: "core", minutes = left, "event reminder");
        let mut notice =
            serde_json::json!({ "id": format!("event-{}-{}", e.event.uid, e.event.start), "title": title, "text": text });
        // A video call: the note can join it (the link stays here; see `today_join`).
        if let Some(service) = e.event.join {
            notice["join"] = serde_json::json!({ "uid": e.event.uid, "start": e.event.start, "service": service });
        }
        let live = surface::notice(app, notice);
        if live && !core.general.lock().do_not_disturb {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
    }
    // Forget what is long past.
    let before = REMINDED.lock().len();
    REMINDED.lock().retain(|(_, start)| !long_past(*start, now));
    if given || REMINDED.lock().len() != before {
        save_reminded(core);
    }
}

/// Reads now (Settings changed, or a calendar was added).
pub fn refresh() {
    WAKE.notify_one();
}

pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    load_reminded(core);
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        let mut last_weather: Option<(std::time::Instant, Option<Place>, bool)> = None;
        let mut last_calendar: Option<(std::time::Instant, Vec<CalendarEntry>, IcloudCalendars)> = None;
        let (mut weather_fails, mut calendar_fails) = (0u32, 0u32);
        let mut kept: BTreeMap<String, Vec<DayEvent>> = BTreeMap::new();
        let mut was_awake = true;
        loop {
            let cfg = config(&core);
            let slow = if crate::power::saving() { 4 } else { 1 };
            let awake = !crate::system::suspended();
            if awake && !was_awake {
                // Back from sleep: what was read before is old news.
                last_weather = None;
                last_calendar = None;
            }
            was_awake = awake;
            // The weather: when the city or the units changed, or it is time.
            let weather_every = next_after(weather_fails, WEATHER_EVERY * slow);
            let weather_due = last_weather
                .as_ref()
                .is_none_or(|(at, p, f)| *p != cfg.place || *f != cfg.fahrenheit || at.elapsed() >= weather_every);
            if awake && weather_due {
                let result = match &cfg.place {
                    Some(p) => Some(read_weather(p, cfg.fahrenheit).await),
                    None => None,
                };
                {
                    let mut st = STATE.lock();
                    match result {
                        Some(Ok(w)) => {
                            st.weather = Some(w);
                            st.weather_error = None;
                            weather_fails = 0;
                        }
                        Some(Err(e)) => {
                            st.weather_error = Some(e);
                            weather_fails += 1;
                        }
                        None => {
                            st.weather = None;
                            st.weather_error = None;
                            weather_fails = 0;
                        }
                    }
                }
                last_weather = Some((std::time::Instant::now(), cfg.place.clone(), cfg.fahrenheit));
                emit(&app);
            }
            let calendar_every = next_after(calendar_fails, CALENDAR_EVERY * slow);
            let calendar_due = last_calendar
                .as_ref()
                .is_none_or(|(at, c, i)| *c != cfg.calendars || *i != cfg.icloud || at.elapsed() >= calendar_every);
            if awake && calendar_due {
                let (events, error) = read_calendars(&cfg, &mut kept).await;
                calendar_fails = if error.is_some() { calendar_fails + 1 } else { 0 };
                {
                    let mut st = STATE.lock();
                    st.events = events;
                    st.calendar_error = error;
                }
                last_calendar = Some((std::time::Instant::now(), cfg.calendars.clone(), cfg.icloud.clone()));
                emit(&app);
            }
            remind(&app, &core);
            // Every half minute (reminders), sooner when Settings change.
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                _ = WAKE.notified() => {
                    // A changed link (same slot) is read again at once.
                    last_calendar = None;
                }
            }
        }
    });
}

#[tauri::command]
pub fn today_snapshot() -> Today {
    STATE.lock().clone()
}

/// Joins the video call of today's event `uid` starting at `start` (Unirse a
/// reuniones, ADR 0022): its own link, read from the calendar and kept here,
/// opened in the browser (or the service's app). The page names the event,
/// never a URL.
#[tauri::command]
pub async fn today_join(uid: String, start: i64) -> Result<(), String> {
    let link = STATE
        .lock()
        .events
        .iter()
        .find(|e| e.event.uid == uid && e.event.start == start)
        .and_then(|e| e.event.meeting.clone())
        .ok_or("gone")?;
    // Checked again where it is opened: a video call's own https link only.
    if astra_core::calendar::service_of(&link).is_none() {
        return Err("invalid".into());
    }
    tracing::info!(target: "core", "joining a meeting");
    tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::open_uri(&link))
        .await
        .map_err(|_| "system".to_string())?
}

/// Cities named like `query` (Settings › Today), from Open-Meteo's geocoding.
#[tauri::command]
pub async fn today_search_place(core: State<'_, Arc<AppCore>>, query: String) -> Result<Vec<Place>, String> {
    let q: String = query.trim().chars().take(80).collect();
    if q.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let lang = core.language.lock().tag.clone();
    let mut resp = client()?
        .get(weather::search_url(&q, &lang))
        .send()
        .await
        .map_err(|_| "network".to_string())?;
    let bytes = read_capped(&mut resp, MAX_PLACES).await.map_err(|_| "network".to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "network".to_string())?;
    weather::parse_places(&text)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub name: String,
    /// Events in the next week (to show it worked).
    pub upcoming: usize,
}

/// Adds a calendar from its private link: read once to check it is a
/// calendar, then the link goes to the system's secret store (Rust only; the
/// page gets back a name and a count). `slot` 1–3 (a slot in use is replaced).
#[tauri::command]
pub async fn today_add_calendar(app: AppHandle, core: State<'_, Arc<AppCore>>, slot: u8, link: String) -> Result<Added, String> {
    if !(1..=TodayConfig::MAX_CALENDARS).contains(&slot) {
        return Err("invalid".into());
    }
    let link = normalize_link(&link).ok_or("badLink")?;
    let ics = fetch_feed(&link).await?;
    let now = now_ms();
    let events = calendar::upcoming(&ics, now, now + AHEAD_MS, 500, &local).map_err(|_| "notCalendar".to_string())?;
    let name = {
        let catalog = core.catalog.lock().clone();
        feed_name(&ics).unwrap_or_else(|| catalog.t("today.calendarN", &[("n", &slot.to_string())]))
    };
    let stored = link.clone();
    tauri::async_runtime::spawn_blocking(move || astra_platform::secrets::write_secret(&secret(slot), &stored))
        .await
        .map_err(|_| "keyStore".to_string())?
        .map_err(|_| "keyStore".to_string())?;
    crate::settings::change_general(&app, &core, |g| {
        g.today.calendars.retain(|c| c.slot != slot);
        g.today.calendars.push(CalendarEntry {
            slot,
            name: name.clone(),
        });
    })?;
    tracing::info!(target: "core", slot, events = events.len(), "calendar added");
    refresh();
    Ok(Added {
        name,
        upcoming: events.len(),
    })
}

/// Removes a calendar and forgets its link.
#[tauri::command]
pub async fn today_remove_calendar(app: AppHandle, core: State<'_, Arc<AppCore>>, slot: u8) -> Result<(), String> {
    let _ = tauri::async_runtime::spawn_blocking(move || astra_platform::secrets::delete_secret(&secret(slot))).await;
    crate::settings::change_general(&app, &core, |g| g.today.calendars.retain(|c| c.slot != slot))?;
    refresh();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_countdowns_day_is_told_once_until_it_is_over() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        let (_, at) = countdown_key("Navidad", day);
        for (h, m) in [(0, 0), (12, 0), (23, 59)] {
            let now = local(day.and_hms_opt(h, m, 0).unwrap()).unwrap();
            assert!(!long_past(at, now), "{h}:{m}");
        }
        let later = local((day + chrono::Days::new(2)).and_hms_opt(12, 0, 0).unwrap()).unwrap();
        assert!(long_past(at, later));
    }

    #[test]
    fn calendar_links_are_https_only() {
        assert_eq!(
            normalize_link(" webcal://calendar.google.com/calendar/ical/x/private-abc/basic.ics ").as_deref(),
            Some("https://calendar.google.com/calendar/ical/x/private-abc/basic.ics")
        );
        assert!(normalize_link("https://outlook.live.com/owa/calendar/1/2/calendar.ics").is_some());
        for bad in [
            "http://example.com/a.ics",
            "file:///C:/a.ics",
            "https://a b.com/x",
            "",
            "javascript:alert(1)",
        ] {
            assert!(normalize_link(bad).is_none(), "{bad}");
        }
        assert_eq!(
            feed_name("BEGIN:VCALENDAR\nX-WR-CALNAME:Trabajo\\, casa\nEND:VCALENDAR").as_deref(),
            Some("Trabajo, casa")
        );
    }
}
