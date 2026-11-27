//! Bluetooth devices low on battery in the closed drop (round M, M-5): the
//! levels Windows keeps for devices that report one
//! (`astra_platform::bluetooth::batteries`), read at most every 10 minutes and
//! only while the item is on in Settings › Drop. A PC where no device reports
//! a level never shows anything. Sent to the drop when the list changes
//! (`astra://low-battery`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use astra_core::config::NotchItem;
use astra_core::device_battery::{self, LowDevice};
use parking_lot::Mutex;
use tauri::{AppHandle, Emitter};

use crate::{surface, AppCore};

/// How often the levels are read (a battery does not drop fast).
const EVERY: Duration = Duration::from_secs(10 * 60);
/// The first read, once the drop is up.
const FIRST: Duration = Duration::from_secs(20);

static LOW: Mutex<Vec<LowDevice>> = Mutex::new(Vec::new());
static RUNNING: AtomicBool = AtomicBool::new(false);
/// Wakes the reader early (the item was switched on).
static WAKE: tokio::sync::Notify = tokio::sync::Notify::const_new();

fn wanted(core: &AppCore) -> bool {
    core.general
        .lock()
        .notch_items
        .iter()
        .any(|n| n.id == NotchItem::DeviceBattery && n.visible)
}

fn publish(app: &AppHandle, next: Vec<LowDevice>) {
    let changed = {
        let mut low = LOW.lock();
        let changed = *low != next;
        *low = next.clone();
        changed
    };
    if changed {
        tracing::info!(target: "core", low = next.len(), "devices low on battery");
        let _ = app.emit_to(surface::LABEL, "astra://low-battery", next);
    }
}

/// At start and when Settings › Drop changes: reads while the item is on,
/// forgets (and stops reading) when it goes off.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    if !wanted(core) {
        publish(app, Vec::new());
        return;
    }
    if RUNNING.swap(true, Ordering::AcqRel) {
        WAKE.notify_one();
        return;
    }
    let (app, core) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        let mut wait = FIRST;
        loop {
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = WAKE.notified() => {}
            }
            wait = EVERY;
            if !wanted(&core) {
                publish(&app, Vec::new());
                RUNNING.store(false, Ordering::Release);
                // Switched on again between the look and now: that `apply`
                // saw the reader still running and only woke it, so it
                // carries on rather than leaving the item without readings.
                if !wanted(&core) || RUNNING.swap(true, Ordering::AcqRel) {
                    return;
                }
                wait = FIRST;
                continue;
            }
            let read = tauri::async_runtime::spawn_blocking(|| {
                astra_platform::bluetooth::batteries()
                    .into_iter()
                    .map(|b| (b.name, b.percent))
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            publish(&app, device_battery::low_devices(read));
        }
    });
}

/// The devices low on battery now (the drop asks when it loads).
#[tauri::command]
pub fn devices_low_battery() -> Vec<LowDevice> {
    LOW.lock().clone()
}
