//! The Today page (ADR 0015): the weather of the city the user picked
//! (Open-Meteo) and the next events of the calendars they added (private iCal
//! links, kept in the Credential Manager / Secret Service, never in a file or
//! in a page). A notice a few minutes before each event.
//!
//! Nothing is asked of anyone until the user sets a city or adds a calendar.
//! The weather is read every 30 minutes, the calendars every 15 (four times
//! less often while saving battery), and never while the PC sleeps.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use astra_core::calendar::{self, Event};
use astra_core::config::{CalendarEntry, TodayConfig};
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
const MAX_EVENTS: usize = 30;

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
    /// A calendar that could not be read ("network", "notCalendar", "noLink").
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
    let resp = client()?.get(link).send().await.map_err(|_| "network".to_string())?;
    if !resp.status().is_success() {
        return Err(if resp.status().as_u16() == 404 || resp.status().as_u16() == 403 {
            "notFound".into()
        } else {
            "network".into()
        });
    }
    let bytes = resp.bytes().await.map_err(|_| "network".to_string())?;
    if bytes.len() > MAX_FEED {
        return Err("tooBig".into());
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| "notCalendar".to_string())
}

/// The user's own time zone for floating times and all-day dates.
fn local(dt: chrono::NaiveDateTime) -> Option<i64> {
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

async fn read_calendars(cals: &[CalendarEntry]) -> (Vec<DayEvent>, Option<String>) {
    let now = now_ms();
    let mut all = Vec::new();
    let mut error = None;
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
        match fetch_feed(&link).await {
            Ok(ics) => match calendar::upcoming(&ics, now - 12 * 3_600_000, now + AHEAD_MS, MAX_EVENTS, &local) {
                Ok(events) => all.extend(events.into_iter().map(|event| DayEvent {
                    event,
                    calendar: c.name.clone(),
                })),
                Err(_) => error = Some("notCalendar".to_string()),
            },
            Err(e) => error = Some(e),
        }
    }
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
    let resp = client()?
        .get(weather::forecast_url(place, fahrenheit))
        .send()
        .await
        .map_err(|_| "network".to_string())?;
    if !resp.status().is_success() {
        return Err("network".into());
    }
    let text = resp.text().await.map_err(|_| "network".to_string())?;
    weather::parse_forecast(&text)
}

fn config(core: &AppCore) -> TodayConfig {
    core.general.lock().today.clone()
}

/// A notice (and the drop) a few minutes before each event, once.
fn remind(app: &AppHandle, core: &Arc<AppCore>) {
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
    for e in soon {
        let key = (e.event.uid.clone(), e.event.start);
        if !REMINDED.lock().insert(key) {
            continue;
        }
        let catalog = core.catalog.lock().clone();
        let left = ((e.event.start - now) as f64 / 60_000.0).ceil().max(1.0) as i64;
        let title = catalog.t("today.reminderTitle", &[("count", &left.to_string())]);
        let text = match &e.event.location {
            Some(l) if !l.is_empty() => format!("{} · {l}", e.event.title),
            _ => e.event.title.clone(),
        };
        tracing::info!(target: "core", minutes = left, "event reminder");
        let _ = app.emit_to(
            surface::LABEL,
            "astra://notice",
            serde_json::json!({ "id": format!("event-{}-{}", e.event.uid, e.event.start), "title": title, "text": text }),
        );
        if !core.general.lock().do_not_disturb {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
    }
    // Forget what is long past.
    REMINDED.lock().retain(|(_, start)| *start > now - 24 * 3_600_000);
}

/// Reads now (Settings changed, or a calendar was added).
pub fn refresh() {
    WAKE.notify_one();
}

pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        let mut last_weather: Option<(std::time::Instant, Option<Place>, bool)> = None;
        let mut last_calendar: Option<(std::time::Instant, Vec<CalendarEntry>)> = None;
        loop {
            let cfg = config(&core);
            let slow = if crate::power::saving() { 4 } else { 1 };
            let awake = !crate::system::suspended();
            // The weather: when the city or the units changed, or it is time.
            let weather_due = last_weather
                .as_ref()
                .is_none_or(|(at, p, f)| *p != cfg.place || *f != cfg.fahrenheit || at.elapsed() >= WEATHER_EVERY * slow);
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
                        }
                        Some(Err(e)) => st.weather_error = Some(e),
                        None => {
                            st.weather = None;
                            st.weather_error = None;
                        }
                    }
                }
                last_weather = Some((std::time::Instant::now(), cfg.place.clone(), cfg.fahrenheit));
                emit(&app);
            }
            let calendar_due = last_calendar
                .as_ref()
                .is_none_or(|(at, c)| *c != cfg.calendars || at.elapsed() >= CALENDAR_EVERY * slow);
            if awake && calendar_due {
                let (events, error) = read_calendars(&cfg.calendars).await;
                {
                    let mut st = STATE.lock();
                    st.events = events;
                    st.calendar_error = error;
                }
                last_calendar = Some((std::time::Instant::now(), cfg.calendars.clone()));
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

/// Cities named like `query` (Settings › Today), from Open-Meteo's geocoding.
#[tauri::command]
pub async fn today_search_place(core: State<'_, Arc<AppCore>>, query: String) -> Result<Vec<Place>, String> {
    let q: String = query.trim().chars().take(80).collect();
    if q.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let lang = core.language.lock().tag.clone();
    let resp = client()?
        .get(weather::search_url(&q, &lang))
        .send()
        .await
        .map_err(|_| "network".to_string())?;
    let text = resp.text().await.map_err(|_| "network".to_string())?;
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
    let mut next = core.general.lock().clone();
    next.today.calendars.retain(|c| c.slot != slot);
    next.today.calendars.push(CalendarEntry {
        slot,
        name: name.clone(),
    });
    crate::settings::save_general(&app, &core, next)?;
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
    let mut next = core.general.lock().clone();
    next.today.calendars.retain(|c| c.slot != slot);
    crate::settings::save_general(&app, &core, next)?;
    refresh();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
