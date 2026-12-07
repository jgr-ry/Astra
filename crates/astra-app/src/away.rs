//! «Mientras no estabas» and «Buenos días» (ADR 0022, plan L-6 and L-7).
//!
//! A thread looks at how long it has been since the last key or mouse
//! movement (`astra_platform::idle`): every 20 seconds, and every second once
//! the user has been away ten minutes, so the return is seen at once. Back
//! from ten minutes or more (the screen locked, the PC asleep or just left),
//! the drop is told (`astra://back`) when it left off and when it came back;
//! the page shows what arrived meanwhile, if anything did. The first time
//! back each morning (from 5:00, or the first start of the day) also brings
//! the weather, today's events and reminders: once a day
//! (`state/morning.json`).
//!
//! Only times are read: never which keys, never where; nothing leaves the PC.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::away::{came_back, morning_due, AWAY_MS};
use astra_platform::idle::IdleClock;
use chrono::{Local, NaiveDate};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

const FILE: &str = "morning.json";
/// How often the idle time is looked at while the user is here…
const HERE: Duration = Duration::from_secs(20);
/// …and once away, to see the return at once.
const AWAY: Duration = Duration::from_secs(1);
/// A system that does not say how long it has been idle is asked again now and then.
const UNKNOWN: Duration = Duration::from_secs(60);

/// What the drop is told when the user is back.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Back {
    /// The last key or mouse movement before leaving, Unix ms.
    pub since: i64,
    /// The first one back.
    pub until: i64,
    /// The first time back this morning: the greeting with the day ahead.
    pub morning: bool,
    /// «Hola de nuevo» greets the user in the island just now: the drop
    /// does not come out over it (its tap opens this page).
    pub greeted: bool,
    /// «Olvidaste los AirPods»: the model of the AirPods heard next to the
    /// PC meanwhile (airpods_smart.rs), if they were.
    pub airpods_left: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Morning {
    /// The day the greeting was last given (local, `2026-10-30`).
    day: Option<String>,
}

enum Msg {
    Look,
    Stop,
}

static WATCH: Mutex<Option<Sender<Msg>>> = Mutex::new(None);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn wanted(core: &AppCore) -> bool {
    let f = core.features.lock();
    f.away || f.morning
}

/// The morning's greeting, if it is due now; once given it is not due again
/// until tomorrow.
fn morning_now(core: &AppCore) -> bool {
    if !core.features.lock().morning || crate::setup::gated() {
        return false;
    }
    let path = core.paths.state.join(FILE);
    let last: Morning = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let now = Local::now().naive_local();
    let last_day = last.day.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok());
    if !morning_due(now, last_day) {
        return false;
    }
    let today = Morning {
        day: Some(now.date().format("%Y-%m-%d").to_string()),
    };
    if let Ok(bytes) = serde_json::to_vec(&today) {
        if let Err(e) = astra_core::backup::write_atomic(&path, &bytes) {
            tracing::warn!(target: "core", error = %e, "cannot keep the morning's day");
        }
    }
    true
}

fn back(app: &AppHandle, core: &AppCore, since: i64, until: i64) {
    let away = core.features.lock().away;
    let morning = morning_now(core);
    if !away && !morning {
        return;
    }
    tracing::info!(target: "core", minutes = (until - since) / 60_000, morning, "back");
    let greeted = crate::welcome::greeted_recently();
    let airpods_left = crate::airpods_smart::left_during(since, until);
    let _ = app.emit_to(
        surface::LABEL,
        "astra://back",
        Back {
            since,
            until,
            morning,
            greeted,
            airpods_left,
        },
    );
}

/// Starts looking (Settings › Features: «Mientras no estabas» or «Buenos días» on).
pub fn start(app: &AppHandle, core: &Arc<AppCore>) {
    if !wanted(core) {
        return;
    }
    let (tx, rx) = mpsc::channel::<Msg>();
    {
        let mut w = WATCH.lock();
        if w.is_some() {
            return;
        }
        *w = Some(tx);
    }
    let app = app.clone();
    let core = core.clone();
    let spawned = std::thread::Builder::new().name("astra-away".into()).spawn(move || {
        let mut clock = IdleClock::new();
        // The last key or mouse movement seen at the previous look.
        let mut before: Option<i64> = None;
        loop {
            let wait = match clock.idle() {
                None => UNKNOWN,
                Some(idle) => {
                    let idle_ms = i64::try_from(idle.as_millis()).unwrap_or(i64::MAX);
                    let last = now_ms().saturating_sub(idle_ms);
                    if let Some((since, until)) = before.and_then(|b| came_back(b, last)) {
                        back(&app, &core, since, until);
                    }
                    before = Some(last);
                    if idle_ms >= AWAY_MS {
                        AWAY
                    } else {
                        HERE
                    }
                }
            };
            match rx.recv_timeout(wait) {
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Msg::Look) | Err(RecvTimeoutError::Timeout) => {}
            }
        }
    });
    if spawned.is_err() {
        *WATCH.lock() = None;
    }
}

/// Stops looking (both switched off).
pub fn stop() {
    if let Some(tx) = WATCH.lock().take() {
        let _ = tx.send(Msg::Stop);
    }
}

/// The session was unlocked or the PC woke up: look now, not in 20 seconds.
pub fn look_now() {
    if let Some(tx) = WATCH.lock().as_ref() {
        let _ = tx.send(Msg::Look);
    }
}

/// The drop's page (re)started: the morning's greeting if this is the first
/// start of the day (it is not given again today).
#[tauri::command]
pub fn away_boot(app: AppHandle) -> Option<Back> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !morning_now(&core) {
        return None;
    }
    let now = now_ms();
    tracing::info!(target: "core", "good morning at start");
    Some(Back {
        since: now,
        until: now,
        morning: true,
        greeted: false,
        airpods_left: None,
    })
}
