//! Reminders (ADR 0021): "llamar a Ana a las 17:00" typed in the drop, said
//! to the chat's AI or picked in the palette. They live in
//! `state/reminders.json` (so they survive a restart), wait with the drop
//! closed and, when their time comes, say their words in the drop with a
//! sound, like a note from an automation. All on the PC; nothing leaves.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::reminders::{self, Reminder};
use chrono::{Local, TimeZone};
use parking_lot::Mutex;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Notify;

use crate::{surface, AppCore};

const FILE: &str = "reminders.json";

static LIST: Mutex<Vec<Reminder>> = Mutex::new(Vec::new());
static WAKE: Notify = Notify::const_new();

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn save(core: &AppCore, list: &[Reminder]) {
    let path = core.paths.state.join(FILE);
    if list.is_empty() {
        let _ = std::fs::remove_file(path);
    } else if let Ok(bytes) = serde_json::to_vec(list) {
        let _ = astra_core::backup::write_atomic(&path, &bytes);
    }
}

/// Saves the list as it is, wakes the waiting loop and tells the page.
fn publish(app: &AppHandle, core: &AppCore) -> Vec<Reminder> {
    let list = LIST.lock().clone();
    save(core, &list);
    WAKE.notify_one();
    let _ = app.emit_to(surface::LABEL, "astra://reminders", &list);
    list
}

/// The ones whose time has come: each says its words in the drop.
fn fire(app: &AppHandle, core: &Arc<AppCore>) {
    let fired = reminders::due(&mut LIST.lock(), now_ms());
    if fired.is_empty() {
        return;
    }
    let catalog = core.catalog.lock().clone();
    let title = catalog.t("reminders.noticeTitle", &[]);
    for r in &fired {
        tracing::info!(target: "core", id = r.id, "reminder due");
        let _ = app.emit_to(
            surface::LABEL,
            "astra://notice",
            serde_json::json!({ "id": format!("reminder-{}", r.id), "title": title, "text": r.text }),
        );
    }
    publish(app, core);
    if !core.general.lock().do_not_disturb {
        if let Some(s) = surface::surface() {
            s.alert(false);
        }
    }
}

/// At start: the list as it was left; one whose time came while ASTRA was
/// closed is said now (better late than never, and it is one notice each).
pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    let path = core.paths.state.join(FILE);
    if let Ok(bytes) = std::fs::read(&path) {
        let mut list: Vec<Reminder> = serde_json::from_slice(&bytes).unwrap_or_default();
        list.sort_by_key(|r| (r.at, r.id));
        list.truncate(reminders::MAX);
        *LIST.lock() = list;
    }
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        loop {
            let due = LIST.lock().first().map(|r| r.at);
            match due {
                Some(at) => {
                    // At most half a minute at a time: the wait runs on a clock
                    // that stops while the PC sleeps, the reminder does not.
                    let wait = Duration::from_millis(at.saturating_sub(now_ms()).clamp(0, 30_000) as u64);
                    tokio::select! {
                        _ = tokio::time::sleep(wait) => fire(&app, &core),
                        _ = WAKE.notified() => {}
                    }
                }
                None => WAKE.notified().await,
            }
        }
    });
}

/// Reads a phrase against the clock on the wall.
pub fn parse(phrase: &str) -> Option<reminders::Parsed> {
    reminders::parse(phrase, Local::now().naive_local())
}

/// A parsed time as Unix ms (the local zone; a time that does not exist, in
/// a change of clocks, takes the later reading).
pub fn unix_ms(at: chrono::NaiveDateTime) -> Option<i64> {
    Local.from_local_datetime(&at).latest().map(|d| d.timestamp_millis())
}

/// Adds a reminder with its words and its time (Unix ms); the id is the time it
/// was made, so two in the same ms never collide with the kept ones.
pub fn add(app: &AppHandle, core: &AppCore, text: &str, at: i64) -> Result<Reminder, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("noText".into());
    }
    if at <= now_ms() {
        return Err("past".into());
    }
    let text: String = text.chars().take(reminders::MAX_TEXT).collect();
    let r = {
        let mut list = LIST.lock();
        if list.len() >= reminders::MAX {
            return Err("full".into());
        }
        let mut id = now_ms() as u64;
        while list.iter().any(|r| r.id == id) {
            id += 1;
        }
        let r = Reminder { id, text, at };
        reminders::add(&mut list, r.clone());
        r
    };
    tracing::info!(target: "core", id = r.id, "reminder set");
    publish(app, core);
    Ok(r)
}

/// A phrase with its time inside ("llamar a Ana a las 17:00").
pub fn add_phrase(app: &AppHandle, core: &AppCore, phrase: &str) -> Result<Reminder, String> {
    let parsed = parse(phrase).ok_or("noTime")?;
    let at = unix_ms(parsed.at).ok_or("noTime")?;
    add(app, core, &parsed.text, at)
}

#[tauri::command]
pub fn reminders_get() -> Vec<Reminder> {
    LIST.lock().clone()
}

#[tauri::command]
pub fn reminder_add(app: AppHandle, core: State<'_, Arc<AppCore>>, phrase: String) -> Result<Reminder, String> {
    add_phrase(&app, &core, &phrase)
}

#[tauri::command]
pub fn reminder_remove(app: AppHandle, core: State<'_, Arc<AppCore>>, id: u64) -> Vec<Reminder> {
    LIST.lock().retain(|r| r.id != id);
    publish(&app, &core)
}
