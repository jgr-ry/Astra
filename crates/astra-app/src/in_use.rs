//! The camera and microphone dot (ADR 0022): which apps are using them now,
//! sent to the drop whenever that changes (`astra://in-use`). The notch and
//! the island show a green dot for the camera, a yellow one for the
//! microphone; a click on it says which apps.
//!
//! Read from what Windows itself records for its privacy indicator
//! (`astra_platform::inuse`); only names, never anything recorded, and only
//! while the feature is on (Settings › Features).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use astra_platform::inuse::{self, InUse, UsedBy};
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

/// Whether `u` is ASTRA itself (its dictation): by its program file on
/// Windows, by its name where only names are known (Linux's recordings).
fn is_own(u: &UsedBy, me: Option<&Path>) -> bool {
    let Some(me) = me else { return false };
    if let Some(exe) = &u.exe {
        return exe.eq_ignore_ascii_case(&me.to_string_lossy());
    }
    let stem = me.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    u.package.is_none() && (u.name.eq_ignore_ascii_case(&stem) || u.name.eq_ignore_ascii_case("astra"))
}

/// Another app is using the camera or the microphone now (a call, a
/// recording). ASTRA's own ear does not count: «Oye ASTRA» keeps the
/// microphone open all day.
pub fn by_another_app() -> bool {
    let me = std::env::current_exe().ok();
    any_other(&inuse::read(), me.as_deref())
}

fn any_other(now: &InUse, me: Option<&Path>) -> bool {
    now.camera.iter().chain(&now.microphone).any(|u| !is_own(u, me))
}

fn named(mut now: InUse, names: &mut Option<HashMap<String, String>>, me: Option<&Path>) -> InUse {
    for u in now.camera.iter_mut().chain(now.microphone.iter_mut()) {
        u.own = is_own(u, me);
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
        let me: Option<PathBuf> = std::env::current_exe().ok();
        let mut look = || {
            let now = named(inuse::read(), &mut names, me.as_deref());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn used(name: &str, exe: Option<&str>, package: Option<&str>) -> UsedBy {
        UsedBy {
            name: name.into(),
            exe: exe.map(Into::into),
            package: package.map(Into::into),
            since_ms: None,
            own: false,
        }
    }

    #[test]
    fn astras_own_ear_is_not_a_call() {
        let me = Path::new("/opt/astra/astra");
        let own = used("astra", Some("/opt/astra/astra"), None);
        let mut now = InUse::default();
        assert!(!any_other(&now, Some(me)));
        now.microphone.push(own);
        assert!(!any_other(&now, Some(me)));
        now.microphone.push(used("Discord", Some("/usr/bin/discord"), None));
        assert!(any_other(&now, Some(me)));
        now.microphone.clear();
        now.camera
            .push(used("WindowsCamera", None, Some("Microsoft.WindowsCamera_8wekyb3d8bbwe")));
        assert!(any_other(&now, Some(me)));
    }

    #[test]
    fn astra_knows_its_own_dictation() {
        let me = Path::new("/opt/astra/astra");
        assert!(is_own(&used("astra", None, None), Some(me)));
        assert!(is_own(&used("ASTRA", None, None), Some(me)));
        assert!(is_own(&used("whatever", Some("/opt/astra/astra"), None), Some(me)));
        assert!(!is_own(&used("Discord", None, None), Some(me)));
        assert!(!is_own(&used("Discord", Some("/usr/bin/discord"), None), Some(me)));
        // A Store app called "astra" is not this one.
        assert!(!is_own(&used("astra", None, Some("Some.Astra_123")), Some(me)));
        assert!(!is_own(&used("astra", None, None), None));
    }
}
