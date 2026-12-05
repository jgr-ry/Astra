//! Printing on the island: the document printing with its pages, a short
//! "Impreso" once it is through, or a printer that needs a hand — from
//! Windows' print queue (`astra_platform::printer`, `astra_core::printer`).
//! Nothing is sent anywhere and nothing is changed in the queue.
//!
//! Looked at every 5 s (sooner when the spooler says a job was added or
//! changed) and every second while something prints or was just printed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use astra_core::printer::{PrintNow, PrintTracker};
use astra_platform::printer::Changes;
use parking_lot::Mutex;
use tauri::{AppHandle, Emitter};

use crate::{surface, AppCore};

const IDLE_EVERY: Duration = Duration::from_secs(5);
const BUSY_EVERY: Duration = Duration::from_secs(1);
/// The spooler could not be asked: tried again this often.
const NO_SPOOLER_EVERY: Duration = Duration::from_secs(60);

static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// What the island shows now (for a page that starts late).
static NOW: Mutex<Option<PrintNow>> = Mutex::new(None);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn start(app: &AppHandle, core: &Arc<AppCore>) {
    if !core.features.lock().printer {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut r = RUNNING.lock();
        if r.is_some() {
            return;
        }
        *r = Some(stop.clone());
    }
    let (app, core) = (app.clone(), core.clone());
    let spawned = std::thread::Builder::new()
        .name("astra-printer".into())
        .spawn(move || watch(&app, &core, &stop));
    if spawned.is_err() {
        *RUNNING.lock() = None;
    }
}

pub fn stop(app: &AppHandle) {
    if let Some(stop) = RUNNING.lock().take() {
        stop.store(true, Ordering::SeqCst);
    }
    if NOW.lock().take().is_some() {
        let _ = app.emit_to(surface::LABEL, "astra://printer", Option::<PrintNow>::None);
    }
}

/// What prints now, if anything (the page asks when it starts).
#[tauri::command]
pub fn printer_now() -> Option<PrintNow> {
    NOW.lock().clone()
}

/// Opens Windows' queue window for that printer (Windows' printers page when
/// it is not one installed here).
#[tauri::command]
pub async fn printer_queue(printer: String) -> Result<(), String> {
    if printer.len() > 512 {
        return Err("invalid".into());
    }
    tauri::async_runtime::spawn_blocking(move || astra_platform::printer::open_queue(&printer))
        .await
        .map_err(|_| "system".to_string())?
}

/// A problem the user has not been shown yet (a new one, or another).
fn new_problem(before: Option<&PrintNow>, now: Option<&PrintNow>) -> bool {
    match (before, now) {
        (_, Some(PrintNow::Problem { .. })) => before != now,
        _ => false,
    }
}

fn watch(app: &AppHandle, core: &Arc<AppCore>, stop: &AtomicBool) {
    let mut tracker = PrintTracker::new();
    let mut changes = Changes::new();
    tracing::info!(target: "core", "print queue watched");
    while !stop.load(Ordering::SeqCst) {
        let Some(jobs) = astra_platform::printer::jobs() else {
            wait(&mut changes, stop, NO_SPOOLER_EVERY);
            continue;
        };
        let now = tracker.read(&jobs, now_ms());
        let alert = {
            let mut last = NOW.lock();
            if stop.load(Ordering::SeqCst) {
                return;
            }
            if *last == now {
                false
            } else {
                let alert = new_problem(last.as_ref(), now.as_ref());
                (*last).clone_from(&now);
                drop(last);
                if let Some(PrintNow::Problem { problem, .. }) = &now {
                    tracing::info!(target: "core", ?problem, "printer needs a hand");
                }
                let _ = app.emit_to(surface::LABEL, "astra://printer", &now);
                alert
            }
        };
        if alert && !crate::notifications::quiet(core) && !surface::fullscreen_in_front() {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
        let every = if tracker.busy() { BUSY_EVERY } else { IDLE_EVERY };
        wait(&mut changes, stop, every);
    }
}

/// Waits up to `d`, woken early by a change in a queue or by `stop`.
fn wait(changes: &mut Changes, stop: &AtomicBool, d: Duration) {
    let until = Instant::now() + d;
    while !stop.load(Ordering::SeqCst) {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || changes.wait(left.min(Duration::from_millis(500))) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_core::printer::PrintProblem;

    #[test]
    fn only_a_new_problem_opens_the_drop() {
        let p = |problem| PrintNow::Problem {
            printer: "HP".into(),
            document: "a.pdf".into(),
            problem,
        };
        let printing = PrintNow::Printing {
            printer: "HP".into(),
            document: "a.pdf".into(),
            printed: 1,
            total: 2,
        };
        assert!(new_problem(None, Some(&p(PrintProblem::PaperOut))));
        assert!(new_problem(Some(&printing), Some(&p(PrintProblem::PaperOut))));
        assert!(new_problem(
            Some(&p(PrintProblem::PaperOut)),
            Some(&p(PrintProblem::PaperJam))
        ));
        assert!(!new_problem(
            Some(&p(PrintProblem::PaperOut)),
            Some(&p(PrintProblem::PaperOut))
        ));
        assert!(!new_problem(Some(&p(PrintProblem::PaperOut)), Some(&printing)));
        assert!(!new_problem(None, None));
    }
}
