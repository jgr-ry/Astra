//! Reacting to Windows: animation effects switched, language or regional
//! formats changed, sleep and wake, lock and unlock, power changes.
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

fn handle(app: &AppHandle, core: &Arc<AppCore>, event: SystemEvent) {
    match event {
        SystemEvent::Animations => {
            let reduced = !astra_platform::animations_enabled();
            core.system_reduced_motion.store(reduced, Ordering::Relaxed);
            tracing::info!(target: "windows", reduced, "animation effects changed");
            crate::settings::broadcast(app, core);
        }
        SystemEvent::Locale => {
            // "Automatic" follows Windows' display language; formats follow the region.
            crate::settings::follow_system_language(app, core);
        }
        SystemEvent::Suspend => {
            SUSPENDED.store(true, Ordering::Relaxed);
            core.bus.publish("power.suspend", Source::Platform, json!({}));
        }
        SystemEvent::Resume | SystemEvent::Unlock => {
            let was = SUSPENDED.swap(false, Ordering::Relaxed);
            // Monitors may have changed while away; data is stale.
            crate::surface::display_changed();
            if was {
                crate::integrations::refresh_all();
            }
            let topic = if event == SystemEvent::Resume {
                "power.resume"
            } else {
                "session.unlock"
            };
            core.bus.publish(topic, Source::Platform, json!({}));
        }
        SystemEvent::Lock => {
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
