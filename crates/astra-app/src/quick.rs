//! Quick alerts (M-6): a second or two in the closed notch or island when
//! something small happens — the volume or the microphone changed, a
//! Bluetooth audio device came or went, a screenshot went to Files, text was
//! copied — then back to whatever was showing. Sent to the drop as
//! `astra://hud`; the drop leaves them out while its panel is open.
//!
//! Each one has its own switch (Settings › Drop › Quick alerts), and none is
//! sent in the drop mode (no closed pill to show it in), with Do not disturb,
//! Windows' quiet (when followed) or a full-screen app in front. The sound
//! devices are listened to only while the volume or Bluetooth alert is on in
//! notch or island mode, with the system's own notifications (no polling).
//! What was copied is never sent: only that something was.
//!
//! On Windows the volume alert can also replace Windows' own volume pop-up
//! (off unless chosen): then the three volume keys are taken before Windows
//! sees them and the volume is set here (`astra_platform::volume_keys`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_core::config::QuickAlerts;
use astra_platform::audio_watch::{self, SoundChange, SoundWatch};
use astra_platform::volume_keys::{self, VolumeKeys};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

/// What the drop shows for a moment.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Hud {
    Volume {
        volume: u8,
        muted: bool,
    },
    Mic {
        muted: bool,
    },
    Bluetooth {
        name: String,
        connected: bool,
    },
    /// The new screenshot's path: the drop has its thumbnail from Files.
    Screenshot {
        path: String,
    },
    Copied,
}

impl Hud {
    fn wanted(&self, q: QuickAlerts) -> bool {
        match self {
            Hud::Volume { .. } | Hud::Mic { .. } => q.sound,
            Hud::Bluetooth { .. } => q.bluetooth,
            Hud::Screenshot { .. } => q.screenshot,
            Hud::Copied => q.copied,
        }
    }
}

impl From<SoundChange> for Hud {
    fn from(c: SoundChange) -> Self {
        match c {
            SoundChange::Volume { volume, muted } => Hud::Volume { volume, muted },
            SoundChange::Mic { muted } => Hud::Mic { muted },
            SoundChange::Bluetooth { name, connected } => Hud::Bluetooth { name, connected },
        }
    }
}

static WATCH: Mutex<Option<SoundWatch>> = Mutex::new(None);
/// The volume keys while ASTRA's alert replaces Windows' pop-up (Windows
/// only), with the flag that ends the watch that hands them back to Windows
/// whenever the alert would not show.
static KEYS: Mutex<Option<(VolumeKeys, Arc<AtomicBool>)>> = Mutex::new(None);
/// How often, while the keys are taken, ASTRA looks whether its alert would
/// show (Do not disturb, Windows' quiet, a full-screen app): where it would
/// not, the keys go to Windows and its own pop-up shows.
const HAND_ON_EVERY: Duration = Duration::from_secs(1);
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
/// Whether something asks for quiet, looked at most once a second (a volume
/// slider dragged sends dozens of changes).
static QUIET: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
const QUIET_EVERY: Duration = Duration::from_secs(1);

/// The alerts that may show now, by the settings alone.
fn settings_allow(core: &AppCore, hud: &Hud) -> bool {
    let g = core.general.lock();
    g.display_mode.is_fixed() && !g.do_not_disturb && hud.wanted(g.quick)
}

/// Something asks for quiet: Windows' Do not disturb (when followed) or a
/// full-screen app in front (a game, a video, a presentation).
fn quiet(core: &AppCore) -> bool {
    if let Some((at, q)) = *QUIET.lock() {
        if at.elapsed() < QUIET_EVERY {
            return q;
        }
    }
    let follow = core.general.lock().follow_windows_quiet;
    let q = (follow && astra_platform::power::quiet().is_some()) || surface::fullscreen_in_front();
    *QUIET.lock() = Some((Instant::now(), q));
    q
}

/// Whether `hud` would be shown now (the panel aside: the drop decides that).
pub fn would_show(core: &AppCore, hud: &Hud) -> bool {
    settings_allow(core, hud) && !quiet(core)
}

/// Shows `hud` for a moment, when it may.
pub fn show(app: &AppHandle, core: &AppCore, hud: Hud) {
    if !would_show(core, &hud) {
        return;
    }
    tracing::debug!(target: "ui", kind = ?std::mem::discriminant(&hud), "quick alert");
    let _ = app.emit_to(surface::LABEL, "astra://hud", &hud);
}

/// Text was copied (the clipboard history recorded it): "Copied", never what.
pub fn copied() {
    let Some(app) = APP.get() else { return };
    let core = app.state::<Arc<AppCore>>();
    if core.features.lock().clipboard {
        show(app, &core, Hud::Copied);
    }
}

/// Whether the volume keys are ASTRA's now (Windows' pop-up replaced by the
/// volume alert): chosen, the volume alert on, notch or island mode, and not
/// Do not disturb — where the alert would not show, Windows keeps its keys
/// and its pop-up, so a volume change is never without any sign.
fn wants_volume_keys(g: &astra_core::config::GeneralConfig) -> bool {
    cfg!(windows) && g.display_mode.is_fixed() && !g.do_not_disturb && g.quick.takes_volume_keys()
}

/// The volume alert, as `would_show` asks about it.
const SOME_VOLUME: Hud = Hud::Volume { volume: 0, muted: false };

/// Takes or hands back the volume keys, as the settings now ask. While they
/// are taken, a watch hands them on to Windows whenever ASTRA's alert would
/// not show (Do not disturb set from anywhere, Windows' quiet, a game in
/// front): a volume change always has a sign, ASTRA's or Windows'.
fn apply_keys(core: &Arc<AppCore>) {
    let wanted = wants_volume_keys(&core.general.lock());
    let mut keys = KEYS.lock();
    if wanted == keys.is_some() {
        return;
    }
    if let Some((_, stop)) = keys.take() {
        // Dropping the keys hands them back to Windows.
        stop.store(true, Ordering::Relaxed);
    }
    volume_keys::hand_on(false);
    if !wanted {
        return;
    }
    volume_keys::hand_on(!would_show(core, &SOME_VOLUME));
    let Some(taken) = volume_keys::take() else { return };
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, core) = (stop.clone(), core.clone());
    let watching = std::thread::Builder::new().name("astra-volume-quiet".into()).spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            volume_keys::hand_on(!would_show(&core, &SOME_VOLUME));
            std::thread::sleep(HAND_ON_EVERY);
        }
    });
    if watching.is_err() {
        // Without the watch the keys could go silent: Windows keeps them.
        tracing::warn!(target: "core", "volume keys: no thread to watch for quiet; Windows keeps its pop-up");
        return;
    }
    *keys = Some((taken, stop));
}

/// Do not disturb changed outside Settings (the tray, an automation, the
/// chat): the volume keys follow at once, as they do from Settings.
pub fn refresh(app: &AppHandle) {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    apply(app, &core);
}

/// Starts or stops listening to the sound devices, as the settings now ask.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let _ = APP.set(app.clone());
    apply_keys(core);
    let wanted = {
        let g = core.general.lock();
        g.display_mode.is_fixed() && g.quick.wants_audio()
    };
    let mut watch = WATCH.lock();
    if wanted == watch.is_some() {
        return;
    }
    if !wanted {
        *watch = None;
        return;
    }
    let (a, c) = (app.clone(), core.clone());
    *watch = audio_watch::watch(move |change| show(&a, &c, Hud::from(change)));
    if watch.is_none() {
        tracing::info!(target: "core", "no sound devices to listen to for the quick alerts");
    }
}

/// ASTRA is quitting: the listener goes (its thread, the `pactl` child), and
/// the volume keys go back to Windows.
pub fn stop() {
    if let Some((_, stop)) = KEYS.lock().take() {
        stop.store(true, Ordering::Relaxed);
    }
    WATCH.lock().take();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_alert_has_its_switch() {
        let all = QuickAlerts::default();
        let off = QuickAlerts {
            sound: false,
            bluetooth: false,
            screenshot: false,
            copied: false,
            replace_windows_osd: false,
        };
        let huds = [
            Hud::Volume {
                volume: 40,
                muted: false,
            },
            Hud::Mic { muted: true },
            Hud::Bluetooth {
                name: "AirPods".into(),
                connected: true,
            },
            Hud::Screenshot { path: "a.png".into() },
            Hud::Copied,
        ];
        for h in &huds {
            assert!(h.wanted(all));
            assert!(!h.wanted(off));
        }
        let only_sound = QuickAlerts { sound: true, ..off };
        assert!(huds[0].wanted(only_sound) && huds[1].wanted(only_sound));
        assert!(!huds[2].wanted(only_sound));
    }

    #[test]
    fn the_volume_keys_are_taken_only_where_the_alert_shows() {
        use astra_core::config::{DisplayMode, GeneralConfig};
        let mut g = GeneralConfig {
            display_mode: DisplayMode::Island,
            ..GeneralConfig::default()
        };
        // Off unless chosen.
        assert!(!wants_volume_keys(&g));
        g.quick.replace_windows_osd = true;
        // Only Windows has a pop-up to replace.
        assert_eq!(wants_volume_keys(&g), cfg!(windows));
        g.display_mode = DisplayMode::Notch;
        assert_eq!(wants_volume_keys(&g), cfg!(windows));
        // No closed pill to show the alert in, the alert off, or Do not
        // disturb: Windows keeps its keys and its pop-up.
        let drop = GeneralConfig {
            display_mode: DisplayMode::Bubble,
            ..g.clone()
        };
        assert!(!wants_volume_keys(&drop));
        let mut no_alert = g.clone();
        no_alert.quick.sound = false;
        assert!(!wants_volume_keys(&no_alert));
        let quiet = GeneralConfig {
            do_not_disturb: true,
            ..g
        };
        assert!(!wants_volume_keys(&quiet));
    }

    #[test]
    fn the_drop_reads_it_by_kind_and_never_gets_the_copied_text() {
        let v = serde_json::to_value(Hud::Volume { volume: 30, muted: true }).unwrap();
        assert_eq!(v, serde_json::json!({ "kind": "volume", "volume": 30, "muted": true }));
        let v = serde_json::to_value(Hud::Bluetooth {
            name: "AirPods".into(),
            connected: false,
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({ "kind": "bluetooth", "name": "AirPods", "connected": false })
        );
        assert_eq!(
            serde_json::to_value(Hud::Copied).unwrap(),
            serde_json::json!({ "kind": "copied" })
        );
        let v = serde_json::to_value(Hud::Screenshot { path: "C:/a.png".into() }).unwrap();
        assert_eq!(v["kind"], "screenshot");
    }
}
