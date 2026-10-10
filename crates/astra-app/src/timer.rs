//! The timer page (ADR 0015): a countdown that keeps running with the drop
//! closed (and across a restart: it lives in `state/timer.json`), wakes up when
//! its time comes and says so in the drop with a sound.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::timer::{Ended, Timer, View};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Notify;

use crate::{surface, AppCore};

const FILE: &str = "timer.json";

static STATE: Mutex<Timer> = Mutex::new(Timer::Idle);
static WAKE: Notify = Notify::const_new();

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerEvent {
    pub view: View,
    /// What just ended by itself (its time came), for the sound and the drop.
    pub ended: Option<Ended>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn view() -> View {
    STATE.lock().view(now_ms())
}

fn save(core: &AppCore, t: &Timer) {
    let path = core.paths.state.join(FILE);
    if *t == Timer::Idle {
        let _ = std::fs::remove_file(path);
    } else if let Ok(bytes) = serde_json::to_vec(t) {
        let _ = astra_core::backup::write_atomic(&path, &bytes);
    }
}

fn changed(app: &AppHandle, core: &Arc<AppCore>, t: Timer, ended: Option<Ended>) -> View {
    *STATE.lock() = t;
    publish(app, core, ended)
}

/// Reads and changes the timer under one lock: a timer that `fire` ended at
/// this very moment is not brought back as paused or longer by a stale copy.
fn change(app: &AppHandle, core: &Arc<AppCore>, f: impl FnOnce(&Timer) -> Timer) -> View {
    {
        let mut state = STATE.lock();
        *state = f(&state);
    }
    publish(app, core, None)
}

/// Saves the timer as it is now, wakes the waiting loop and tells the page.
fn publish(app: &AppHandle, core: &Arc<AppCore>, ended: Option<Ended>) -> View {
    let t = *STATE.lock();
    save(core, &t);
    WAKE.notify_one();
    let v = view();
    let _ = app.emit_to(surface::LABEL, "astra://timer", TimerEvent { view: v, ended });
    v
}

/// Its time came: idle again, a sound and the drop.
fn fire(app: &AppHandle, core: &Arc<AppCore>) {
    // Looked at and changed under one lock: a timer started at this very
    // moment is not overwritten by the one that ended.
    let ended = {
        let mut state = STATE.lock();
        let (next, ended) = state.tick(now_ms());
        if ended.is_some() {
            *state = next;
        }
        ended
    };
    let Some(ended) = ended else { return };
    tracing::info!(target: "core", total = ended.total, "timer ended");
    publish(app, core, Some(ended));
    if !core.general.lock().do_not_disturb {
        if let Some(s) = surface::surface() {
            s.alert(false);
        }
    }
}

/// At start: the timer as it was left. One that ended while ASTRA was closed
/// is just over (no sound for something long past); one that cannot be read
/// (a pomodoro round from an earlier build) is dropped.
pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    let path = core.paths.state.join(FILE);
    if let Ok(bytes) = std::fs::read(&path) {
        let t = serde_json::from_slice::<Timer>(&bytes).map_or(Timer::Idle, |t| t.tick(now_ms()).0);
        *STATE.lock() = t;
        save(core, &t);
    }
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        loop {
            let due = STATE.lock().due();
            match due {
                Some(at) => {
                    // At most half a minute at a time: the wait runs on a clock
                    // that stops while the PC sleeps (Linux), the end does not.
                    let wait = Duration::from_millis(at.saturating_sub(now_ms()).min(30_000));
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

#[tauri::command]
pub fn timer_get() -> View {
    view()
}

/// Starts a countdown of `seconds`.
#[tauri::command]
pub fn timer_start(app: AppHandle, core: State<'_, Arc<AppCore>>, seconds: u64) -> View {
    changed(&app, &core, Timer::countdown(seconds.saturating_mul(1000), now_ms()), None)
}

#[tauri::command]
pub fn timer_pause(app: AppHandle, core: State<'_, Arc<AppCore>>) -> View {
    change(&app, &core, |t| t.pause(now_ms()))
}

#[tauri::command]
pub fn timer_resume(app: AppHandle, core: State<'_, Arc<AppCore>>) -> View {
    change(&app, &core, |t| t.resume(now_ms()))
}

#[tauri::command]
pub fn timer_stop(app: AppHandle, core: State<'_, Arc<AppCore>>) -> View {
    changed(&app, &core, Timer::Idle, None)
}

/// A few minutes more.
#[tauri::command]
pub fn timer_add(app: AppHandle, core: State<'_, Arc<AppCore>>, minutes: u32) -> View {
    change(&app, &core, |t| t.add(u64::from(minutes.min(60)) * 60_000, now_ms()))
}
