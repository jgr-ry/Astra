//! Presentation mode (Settings › Features): while the user presents or shares
//! the screen (a PowerPoint slide show, a call sharing it, Windows'
//! presentation mode), the drop hides and Do not disturb goes on; when it
//! ends, both go back to how they were.
//!
//! - **Seen**: `astra_platform::presentation::presenting`, every
//!   `EVERY` on a thread of its own, only while the feature is on (Windows;
//!   elsewhere it is not offered and nothing runs).
//! - **Followed**: `astra_core::presentation::Tracker` (starts at once, ends
//!   after a couple of readings without a sign; whether Do not disturb is
//!   ASTRA's doing).
//! - **Hidden**: `surface::set_presenting`, the same way the drop hides under
//!   a full-screen app.
//! - **Quiet**: `settings::set_do_not_disturb`, the path the chat, the voice
//!   and the palette take, so Settings, the tray and the drop agree. It is
//!   turned off afterwards only if ASTRA turned it on and the user left it so.
//!   A file in the state folder remembers that ASTRA turned it on, so a crash
//!   mid-presentation does not leave it on for good.
//!
//! The log says which sign it was ("teams", "slideshow"…), never a title.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use astra_core::presentation::{Step, Tracker};
use parking_lot::Mutex;
use tauri::AppHandle;

use crate::AppCore;

/// How often the windows are looked at while the feature is on.
const EVERY: Duration = Duration::from_secs(2);
/// Kept while Do not disturb is on because ASTRA turned it on.
const MARKER: &str = "presentation-dnd";

static TRACKER: Mutex<Tracker> = Mutex::new(Tracker::new());

/// The watcher's stop flag and thread while one runs.
static WATCHER: Mutex<Option<(Arc<AtomicBool>, std::thread::Thread)>> = Mutex::new(None);

fn marker(core: &AppCore) -> PathBuf {
    core.paths.state.join(MARKER)
}

fn available() -> bool {
    cfg!(windows)
}

/// At start-up: Do not disturb that ASTRA turned on for a presentation and
/// could not turn off (it closed or crashed meanwhile) goes off again.
pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    let path = marker(core);
    if !path.exists() {
        return;
    }
    let _ = std::fs::remove_file(&path);
    if core.general.lock().do_not_disturb {
        tracing::info!(target: "presentation", "do not disturb left on by a presentation; turning it off");
        if let Err(err) = crate::settings::set_do_not_disturb(app, core, false) {
            tracing::warn!(target: "presentation", %err, "cannot turn do not disturb off");
        }
    }
}

/// Starts watching (Settings › Features › Presentation mode on).
pub fn start(app: &AppHandle, core: &Arc<AppCore>) {
    if !available() || !core.features.lock().presentation {
        return;
    }
    let mut w = WATCHER.lock();
    if w.is_some() {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (app, core, flag) = (app.clone(), core.clone(), stop.clone());
    let spawned = std::thread::Builder::new().name("astra-presentation".into()).spawn(move || {
        tracing::info!(target: "presentation", "watching for presentations");
        while !flag.load(Ordering::SeqCst) {
            if !crate::system::suspended() {
                let seen = astra_platform::presentation::presenting();
                let dnd = core.general.lock().do_not_disturb;
                let (step, gave_back) = {
                    let mut t = TRACKER.lock();
                    let ours = t.owns_dnd();
                    let step = t.update(seen, dnd);
                    (step, ours && !t.owns_dnd())
                };
                if gave_back && step == Step::Nothing {
                    // The user turned it off meanwhile: no longer ASTRA's to undo.
                    let _ = std::fs::remove_file(marker(&core));
                }
                act(&app, &core, step);
            }
            std::thread::park_timeout(EVERY);
        }
        // Switched off: whatever a presentation changed goes back now, here,
        // after the last reading (never before it).
        let dnd = core.general.lock().do_not_disturb;
        let step = TRACKER.lock().stop(dnd);
        act(&app, &core, step);
        tracing::info!(target: "presentation", "no longer watching for presentations");
    });
    match spawned {
        Ok(handle) => *w = Some((stop, handle.thread().clone())),
        Err(err) => tracing::warn!(target: "presentation", %err, "cannot watch for presentations"),
    }
}

/// Stops watching (the feature switched off): the watcher puts back what a
/// presentation going on changed, and ends.
pub fn stop() {
    if let Some((flag, thread)) = WATCHER.lock().take() {
        flag.store(true, Ordering::SeqCst);
        thread.unpark();
    }
}

/// ASTRA quits: Do not disturb that a presentation turned on is saved off
/// (nothing else is left to show or hide).
pub fn at_exit(core: &AppCore) {
    if let Some((flag, _)) = WATCHER.lock().take() {
        flag.store(true, Ordering::SeqCst);
    }
    let dnd = core.general.lock().do_not_disturb;
    if let Step::End { dnd_off: true } = TRACKER.lock().stop(dnd) {
        let saved = crate::settings::modify(core, &core.general, |g| std::mem::replace(&mut g.do_not_disturb, false));
        if let Err(err) = saved {
            // The file stays: the next start turns it off.
            tracing::warn!(target: "presentation", %err, "cannot turn do not disturb off at exit");
            return;
        }
        tracing::info!(target: "presentation", "do not disturb back off at exit");
    }
    let _ = std::fs::remove_file(marker(core));
}

fn act(app: &AppHandle, core: &Arc<AppCore>, step: Step) {
    match step {
        Step::Nothing => {}
        Step::Start { why, dnd_on } => {
            tracing::info!(target: "presentation", why = why.id(), dnd_on, "presenting: ASTRA hides");
            crate::surface::set_presenting(true);
            if dnd_on {
                let _ = std::fs::write(marker(core), b"1");
                if let Err(err) = crate::settings::set_do_not_disturb(app, core, true) {
                    tracing::warn!(target: "presentation", %err, "cannot turn do not disturb on");
                    let _ = std::fs::remove_file(marker(core));
                }
            }
        }
        Step::End { dnd_off } => {
            tracing::info!(target: "presentation", dnd_off, "presentation over: ASTRA is back");
            crate::surface::set_presenting(false);
            if dnd_off {
                if let Err(err) = crate::settings::set_do_not_disturb(app, core, false) {
                    tracing::warn!(target: "presentation", %err, "cannot turn do not disturb off");
                }
            }
            let _ = std::fs::remove_file(marker(core));
        }
    }
}
