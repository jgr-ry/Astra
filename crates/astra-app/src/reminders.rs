//! Reminders (ADR 0021): "llamar a Ana a las 17:00" typed in the drop, said
//! to the chat's AI or picked in the palette. They live in
//! `state/reminders.json` (so they survive a restart), wait with the drop
//! closed and, when their time comes, say their words in the drop with a
//! sound, like a note from an automation. All on the PC; nothing leaves.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::reminders::{self, Reminder};
use chrono::Local;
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

fn save(path: &Path, list: &[Reminder]) {
    if list.is_empty() {
        let _ = std::fs::remove_file(path);
    } else if let Ok(bytes) = serde_json::to_vec(list) {
        let _ = astra_core::backup::write_atomic(path, &bytes);
    }
}

/// Writes the list and tells (`tell`) while holding it: two changes at once
/// are written (and told) in the order they were made, so the newest is the
/// one left on disk and on the page. A copy comes back.
fn persist(path: &Path, tell: impl FnOnce(&[Reminder])) -> Vec<Reminder> {
    let list = LIST.lock();
    save(path, &list);
    tell(&list);
    list.clone()
}

/// Saves the list as it is, wakes the waiting loop and tells the page.
fn publish(app: &AppHandle, core: &AppCore) -> Vec<Reminder> {
    let list = persist(&core.paths.state.join(FILE), |list| {
        let _ = app.emit_to(surface::LABEL, "astra://reminders", list);
    });
    WAKE.notify_one();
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
    let mut live = false;
    for r in &fired {
        tracing::info!(target: "core", id = r.id, "reminder due");
        crate::push::alert(core, astra_core::webpush::Kind::Reminder, &title, &r.text);
        live |= surface::notice(
            app,
            serde_json::json!({ "id": format!("reminder-{}", r.id), "title": title, "text": r.text }),
        );
    }
    publish(app, core);
    if live && !core.general.lock().do_not_disturb {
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

/// When a parsed phrase falls, as Unix ms: a delay is real time from now, a
/// reading of the clock is the local zone's (`reminders::wall_ms` says what a
/// change of clocks does to it).
pub fn unix_ms(parsed: &reminders::Parsed) -> Option<i64> {
    parsed.unix_ms(&Local, now_ms())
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
    let at = unix_ms(&parsed).ok_or("noTime")?;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Many changes at once, each saving as it goes: what is on disk at the
    /// end is the list as it ended up (it was the list of whichever change
    /// wrote last, an older one at times).
    #[test]
    fn the_newest_list_is_the_one_on_disk() {
        let dir = std::env::temp_dir().join(format!("astra-reminders-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let threads: Vec<_> = (0..8u64)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for i in 0..25u64 {
                        let id = t * 1000 + i + 1;
                        LIST.lock().push(Reminder {
                            id,
                            text: format!("r{id}"),
                            at: id as i64,
                        });
                        persist(&path, |_| {});
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let on_disk: Vec<Reminder> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let ids = |l: &[Reminder]| l.iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(&on_disk), ids(&LIST.lock()));
        assert_eq!(on_disk.len(), 200);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
