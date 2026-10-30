//! The camera and microphone dot (ADR 0022): which apps are using them now,
//! sent to the drop whenever that changes (`astra://in-use`). The notch and
//! the island show a green dot for the camera, a yellow one for the
//! microphone; a click on it says which apps.
//!
//! Read from what Windows itself records for its privacy indicator
//! (`astra_platform::inuse`); only names, never anything recorded, and only
//! while the feature is on (Settings › Features).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use astra_platform::inuse::{self, InUse};
use parking_lot::Mutex;
use tauri::{AppHandle, Emitter};

use crate::AppCore;

static NOW: Mutex<InUse> = Mutex::new(InUse {
    camera: Vec::new(),
    microphone: Vec::new(),
});
/// The watcher's stop flag while one runs.
static WATCHER: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

/// Store apps' names as the Start menu shows them, by package family name
/// (read once, when a Store app first uses a device).
fn store_names() -> HashMap<String, String> {
    astra_platform::desktop::apps()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| {
            let (family, _) = a.id.split_once('!')?;
            Some((family.to_string(), a.name))
        })
        .collect()
}

fn named(mut now: InUse, names: &mut Option<HashMap<String, String>>) -> InUse {
    for u in now.camera.iter_mut().chain(now.microphone.iter_mut()) {
        if let Some(family) = &u.package {
            let names = names.get_or_insert_with(store_names);
            if let Some(n) = names.get(family) {
                u.name.clone_from(n);
            }
        }
    }
    now
}

/// Starts watching (Settings › Features › Camera and microphone on).
pub fn start(app: &AppHandle, core: &Arc<AppCore>) {
    if !core.features.lock().in_use {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut w = WATCHER.lock();
        if w.is_some() {
            return;
        }
        *w = Some(stop.clone());
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("astra-in-use".into()).spawn(move || {
        let mut names: Option<HashMap<String, String>> = None;
        let mut look = || {
            let now = named(inuse::read(), &mut names);
            let mut last = NOW.lock();
            // Looked at under the lock `stop` clears it with: nothing old is
            // published after the dot went.
            if stop.load(Ordering::SeqCst) {
                return;
            }
            if *last != now {
                tracing::info!(target: "core", camera = now.camera.len(), microphone = now.microphone.len(), "camera and microphone");
                (*last).clone_from(&now);
                drop(last);
                let _ = app.emit("astra://in-use", &now);
            }
        };
        inuse::watch(&stop, &mut look);
    });
    if spawned.is_err() {
        *WATCHER.lock() = None;
    }
}

/// Stops watching; the dot goes.
pub fn stop(app: &AppHandle) {
    if let Some(flag) = WATCHER.lock().take() {
        flag.store(true, Ordering::SeqCst);
    }
    let mut now = NOW.lock();
    if !now.camera.is_empty() || !now.microphone.is_empty() {
        *now = InUse::default();
        let _ = app.emit("astra://in-use", &*now);
    }
}

/// What uses the camera and the microphone now, for a page that (re)loads.
#[tauri::command]
pub fn in_use_snapshot() -> InUse {
    NOW.lock().clone()
}
