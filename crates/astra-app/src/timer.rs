//! The timer page (ADR 0015): a countdown or a pomodoro that keeps running
//! with the drop closed (and across a restart: it lives in `state/timer.json`),
//! wakes up when its time comes, says so in the drop with a sound, and — if
//! the user wants — keeps ASTRA in Do not disturb while a pomodoro's focus runs.

use std::sync::atomic::{AtomicBool, Ordering};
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
/// The pomodoro switched Do not disturb on (and so switches it off after).
static QUIETED: AtomicBool = AtomicBool::new(false);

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

fn view(core: &AppCore) -> View {
    let p = core.general.lock().pomodoro;
    STATE.lock().view(&p, now_ms())
}

fn save(core: &AppCore, t: &Timer) {
    let path = core.paths.state.join(FILE);
    if *t == Timer::Idle {
        let _ = std::fs::remove_file(path);
    } else if let Ok(bytes) = serde_json::to_vec(t) {
        let _ = astra_core::backup::write_atomic(&path, &bytes);
    }
}

/// Do not disturb follows a pomodoro's focus (when the user wants it, and only
/// if it was off: a Do not disturb the user set is left alone).
fn quiet_for(app: &AppHandle, core: &Arc<AppCore>, t: &Timer) {
    let (wanted, dnd) = {
        let g = core.general.lock();
        (g.focus_quiet, g.do_not_disturb)
    };
    if wanted && t.focusing() && !dnd && !QUIETED.load(Ordering::Relaxed) {
        if crate::settings::set_do_not_disturb(app, core, true).is_ok() {
            QUIETED.store(true, Ordering::Relaxed);
        }
    } else if !t.focusing() && QUIETED.swap(false, Ordering::Relaxed) {
        let _ = crate::settings::set_do_not_disturb(app, core, false);
    }
}

fn changed(app: &AppHandle, core: &Arc<AppCore>, t: Timer, ended: Option<Ended>) -> View {
    *STATE.lock() = t;
    save(core, &t);
    quiet_for(app, core, &t);
    WAKE.notify_one();
    let v = view(core);
    let _ = app.emit_to(surface::LABEL, "astra://timer", TimerEvent { view: v, ended });
    v
}

/// Its time came: the next phase (or idle), a sound and the drop.
fn fire(app: &AppHandle, core: &Arc<AppCore>) {
    let p = core.general.lock().pomodoro;
    let (next, ended) = STATE.lock().tick(&p, now_ms());
    let Some(ended) = ended else { return };
    tracing::info!(target: "core", phase = ?ended.phase, next = ?ended.next, "timer ended");
    changed(app, core, next, Some(ended));
    if !core.general.lock().do_not_disturb {
        if let Some(s) = surface::surface() {
            s.alert(false);
        }
    }
}

/// At start: the timer as it was left. One that ended while ASTRA was closed
/// moves on quietly (no sound for something long past).
pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    let path = core.paths.state.join(FILE);
    let saved: Option<Timer> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(t) = saved {
        let p = core.general.lock().pomodoro;
        let (t, _) = t.tick(&p, now_ms());
        *STATE.lock() = t;
        save(core, &t);
    }
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        loop {
            let due = STATE.lock().due();
            match due {
                Some(at) => {
                    let wait = Duration::from_millis(at.saturating_sub(now_ms()));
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
pub fn timer_get(core: State<'_, Arc<AppCore>>) -> View {
    view(&core)
}

/// Starts a countdown of `seconds`, or a pomodoro (its next round if one waits).
#[tauri::command]
pub fn timer_start(app: AppHandle, core: State<'_, Arc<AppCore>>, pomodoro: bool, seconds: Option<u64>) -> Result<View, String> {
    let now = now_ms();
    let t = if pomodoro {
        let p = core.general.lock().pomodoro;
        STATE.lock().pomodoro(&p, now)
    } else {
        let secs = seconds.ok_or("seconds")?;
        Timer::countdown(secs.saturating_mul(1000), now)
    };
    Ok(changed(&app, &core, t, None))
}

#[tauri::command]
pub fn timer_pause(app: AppHandle, core: State<'_, Arc<AppCore>>) -> View {
    let t = STATE.lock().pause(now_ms());
    changed(&app, &core, t, None)
}

#[tauri::command]
pub fn timer_resume(app: AppHandle, core: State<'_, Arc<AppCore>>) -> View {
    let t = STATE.lock().resume(now_ms());
    changed(&app, &core, t, None)
}

#[tauri::command]
pub fn timer_stop(app: AppHandle, core: State<'_, Arc<AppCore>>) -> View {
    changed(&app, &core, Timer::Idle, None)
}

/// Ends the current phase now (a pomodoro moves on to what comes next).
#[tauri::command]
pub fn timer_skip(app: AppHandle, core: State<'_, Arc<AppCore>>) -> View {
    let p = core.general.lock().pomodoro;
    let (t, _) = STATE.lock().finish(&p, now_ms());
    changed(&app, &core, t, None)
}

/// A few minutes more.
#[tauri::command]
pub fn timer_add(app: AppHandle, core: State<'_, Arc<AppCore>>, minutes: u32) -> View {
    let t = STATE.lock().add(u64::from(minutes.min(60)) * 60_000);
    changed(&app, &core, t, None)
}
