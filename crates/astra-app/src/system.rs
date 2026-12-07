//! Reacting to Windows: animation effects switched, text size, contrast
//! theme, transparency or accent colour changed, the wallpaper changed,
//! language or regional formats changed, sleep and wake, lock and unlock, power changes.
//!
//! The surface window receives the messages (`astra_platform::watch_system`);
//! this module turns them into state and events for the rest of ASTRA.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use astra_core::Source;
use astra_platform::SystemEvent;
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::AppCore;

static APP: OnceLock<AppHandle> = OnceLock::new();
/// The PC is asleep (or going to sleep): pollers wait instead of failing.
static SUSPENDED: AtomicBool = AtomicBool::new(false);

pub fn suspended() -> bool {
    SUSPENDED.load(Ordering::Relaxed)
}

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// Called on the surface window's thread for every system change.
pub fn on_event(event: SystemEvent) {
    let Some(app) = APP.get().cloned() else { return };
    tracing::debug!(target: "windows", ?event, "system event");
    // Off the window thread: nothing here may stall the message loop.
    tauri::async_runtime::spawn(async move {
        let core = app.state::<Arc<AppCore>>().inner().clone();
        handle(&app, &core, event);
    });
}

/// Called on a system thread when the text size, the contrast theme, the
/// transparency effects or the accent colour change (`look::watch_look`).
pub fn on_look() {
    on_event(SystemEvent::Look);
}

fn handle(app: &AppHandle, core: &Arc<AppCore>, event: SystemEvent) {
    match event {
        SystemEvent::Animations => {
            let reduced = !astra_platform::animations_enabled();
            core.system_reduced_motion.store(reduced, Ordering::Relaxed);
            tracing::info!(target: "windows", reduced, "animation effects changed");
            crate::settings::broadcast(app, core);
        }
        SystemEvent::Look => {
            let look = astra_platform::look::system_look();
            let changed = {
                let mut current = core.system_look.lock();
                let changed = *current != look;
                *current = look;
                changed
            };
            // The four events arrive in bursts (a theme change fires them
            // all); every window redraws once per real change.
            if changed {
                tracing::info!(target: "windows", look = ?core.system_look.lock(), "system look changed");
                crate::settings::grow_windows(app, core);
                crate::settings::broadcast(app, core);
            }
        }
        SystemEvent::Wallpaper => crate::wallpaper::changed(),
        SystemEvent::Locale => {
            // "Automatic" follows Windows' display language; formats follow the region.
            crate::settings::follow_system_language(app, core);
        }
        SystemEvent::Suspend => {
            SUSPENDED.store(true, Ordering::Relaxed);
            core.bus.publish("power.suspend", Source::Platform, json!({}));
        }
        SystemEvent::Resume | SystemEvent::Unlock => {
            if event == SystemEvent::Unlock {
                crate::screen_time::set_locked(false);
            }
            let was = SUSPENDED.swap(false, Ordering::Relaxed);
            // «Bloquear al alejarte»: a quiet minute, and the phone seen again first.
            if event == SystemEvent::Unlock {
                crate::proximity::session_locked(false);
                // «Hola de nuevo»: decided before «Mientras no estabas» looks.
                crate::welcome::session_unlocked(app, core);
                // «Olvidaste los AirPods»: said now, before «Mientras no estabas» looks.
                crate::airpods_smart::session_locked(false);
            } else {
                crate::proximity::rest();
            }
            // Monitors may have changed while away; data is stale.
            crate::surface::display_changed();
            if was {
                crate::integrations::refresh_all();
                crate::live::refresh_all();
                crate::smart_home::refresh();
            }
            // Back from sleep or the lock screen: «Mientras no estabas» looks now.
            crate::away::look_now();
            let topic = if event == SystemEvent::Resume {
                "power.resume"
            } else {
                "session.unlock"
            };
            core.bus.publish(topic, Source::Platform, json!({}));
        }
        SystemEvent::Lock => {
            crate::screen_time::set_locked(true);
            crate::proximity::session_locked(true);
            crate::welcome::session_locked();
            crate::airpods_smart::session_locked(true);
            core.bus.publish("session.lock", Source::Platform, json!({}));
        }
        SystemEvent::Power => {
            let state = astra_platform::power::power_state();
            core.bus.publish(
                "power.changed",
                Source::Platform,
                serde_json::to_value(state).unwrap_or_default(),
            );
            crate::settings::power_changed(app, core);
        }
    }
}
