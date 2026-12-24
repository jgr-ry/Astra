//! iPhone → PC through Shortcuts (`astra_core::iphone` has the rules and
//! their tests), on the Shortcuts listener (`crate::shortcuts`: the same
//! token, limits and home-network rule). Each one off until switched on in
//! Settings › iPhone (`general.iphone`); off, its path answers 404.
//!
//! - **Focus**: a Focus on the iPhone turns on Do not disturb or one of
//!   ASTRA's modes, as the table in Settings says; going off, only what ASTRA
//!   did for it goes back (`FocusState`, kept in `state/iphone-focus.json`
//!   so a restart in between still undoes it). The island says so.
//! - **«Abrir en el PC»**: a link (Abrir, only on a click) or text (Copiar),
//!   on the Shortcut's card (`crate::shortcuts::show`).
//! - **Battery**: the iPhone's level and whether it charges, kept (with its
//!   time) in `state/iphone-battery.json` while the switch is on and
//!   forgotten when it goes off; low, or starting to charge, a moment in the
//!   island. Shown in the System page and, when low, in the closed island.
//!
//! «Oye Siri», the clipboard both ways, Reminders and notes for the iPhone
//! are on the same listener too (`crate::siri`, `crate::iphone_sync`).
//! - **«Mandar al PC»**: files from the share sheet, streamed to disk
//!   (`crate::upload`).
//!
//! What arrives is never logged: only its kind (and a Focus's action).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use astra_core::iphone::{self, BatteryAlert, BatteryReport, BatteryWatch, FocusAction, FocusChange, FocusState, Handoff, Now};
use astra_core::shortcuts::{Endpoint, Push, Reject};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::quick::{self, Hud};
use crate::AppCore;

const FOCUS_FILE: &str = "iphone-focus.json";
const BATTERY_FILE: &str = "iphone-battery.json";

/// The iPhone's battery as last told, with when (Unix ms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IphoneBattery {
    pub percent: u8,
    pub charging: bool,
    pub at: u64,
}

/// What Settings and the island show (`astra://iphone`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IphoneStatus {
    /// The last level (none: off, never told, or more than a day old).
    pub battery: Option<IphoneBattery>,
    /// The Focus ASTRA acted for, on now (its name as matched).
    pub focus: Option<String>,
    /// The iPhone's reminders as last sent (none while off), and when.
    pub reminders: Vec<astra_core::iphone_sync::Reminder>,
    pub reminders_at: Option<u64>,
    /// Notes waiting for the iPhone's Notes, and since when.
    pub notes_pending: usize,
    pub notes_oldest: Option<u64>,
    /// Where «Mandar al PC» saves files (the folder chosen, or the default).
    pub upload_folder: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct SavedBattery {
    watch: BatteryWatch,
    at: u64,
}

/// Loaded from its file the first time it is needed.
static FOCUS: Mutex<Option<FocusState>> = Mutex::new(None);
static BATTERY: Mutex<Option<SavedBattery>> = Mutex::new(None);

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn file(core: &AppCore, name: &str) -> PathBuf {
    core.paths.state.join(name)
}

fn load<T: Default + for<'de> Deserialize<'de>>(core: &AppCore, name: &str) -> T {
    std::fs::read(file(core, name))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Saved, or the file removed when there is nothing to keep.
fn save<T: Serialize>(core: &AppCore, name: &str, value: Option<&T>) {
    let path = file(core, name);
    match value {
        Some(v) => {
            let _ = std::fs::create_dir_all(&core.paths.state);
            if let Err(err) = astra_core::backup::write_atomic(&path, &serde_json::to_vec(v).unwrap_or_default()) {
                tracing::warn!(target: "phone", %err, file = name, "iphone: cannot save");
            }
        }
        None => {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Whether `endpoint` is switched on.
pub(crate) fn enabled(core: &AppCore, endpoint: Endpoint) -> bool {
    match endpoint {
        Endpoint::Push => core.features.lock().shortcuts,
        Endpoint::Focus => core.general.lock().iphone.focus,
        Endpoint::Open => core.general.lock().iphone.open_on_pc,
        Endpoint::Battery => core.general.lock().iphone.battery,
        Endpoint::Upload => core.general.lock().iphone.send_to_pc,
        e => crate::iphone_sync::enabled(core, e),
    }
}

/// A request to one of the iPhone's own endpoints, its body read: done, with
/// what to answer the Shortcut.
pub(crate) async fn take(
    app: &AppHandle,
    core: &Arc<AppCore>,
    endpoint: Endpoint,
    body: &[u8],
) -> Result<serde_json::Value, Reject> {
    match endpoint {
        Endpoint::Focus => {
            let change = iphone::parse_focus(body)?;
            let (app, core) = (app.clone(), core.clone());
            // Modes and Do not disturb save settings files: off the listener's thread.
            let did = tauri::async_runtime::spawn_blocking(move || focus_changed(&app, &core, change))
                .await
                .map_err(|_| Reject::BadRequest)?;
            Ok(serde_json::json!({ "ok": true, "did": did }))
        }
        Endpoint::Open => {
            let push = match iphone::parse_open(body)? {
                Handoff::Link(l) => (Push::Link(l), false),
                Handoff::Text { text, cut } => (Push::Text(text), cut),
            };
            tracing::info!(target: "phone", "iphone: open on the PC");
            crate::shortcuts::show(app, core, push.0, true, push.1)
                .await
                .map_err(|_| Reject::BadRequest)?;
            Ok(serde_json::json!({ "ok": true, "cut": push.1 }))
        }
        Endpoint::Battery => {
            let r = iphone::parse_battery(body)?;
            battery_told(app, core, r);
            Ok(serde_json::json!({ "ok": true }))
        }
        // Pushes are read by the listener; files are streamed (`crate::upload`).
        Endpoint::Push | Endpoint::Upload => Err(Reject::NotFound),
        e => crate::iphone_sync::take(app, core, e, body).await,
    }
}

// ── Focus ─────────────────────────────────────────────────────────────────────

fn now(core: &AppCore) -> Now {
    Now {
        dnd: core.general.lock().do_not_disturb,
        mode: core.personality.lock().mode,
    }
}

/// Does what the plan says: the mode first (it may change Do not disturb
/// itself), then Do not disturb.
fn carry_out(app: &AppHandle, core: &Arc<AppCore>, plan: iphone::Plan) {
    if let Some(mode) = plan.mode {
        if let Err(err) = crate::personality::switch_mode(app, core, mode) {
            tracing::warn!(target: "phone", %err, mode = mode.id(), "iphone focus: cannot switch the mode");
        }
    }
    if let Some(on) = plan.dnd {
        if let Err(err) = crate::settings::set_do_not_disturb(app, core, on) {
            tracing::warn!(target: "phone", %err, on, "iphone focus: cannot set do not disturb");
        }
    }
}

fn with_focus<R>(core: &AppCore, f: impl FnOnce(&mut FocusState) -> R) -> R {
    let mut slot = FOCUS.lock();
    let state = slot.get_or_insert_with(|| load(core, FOCUS_FILE));
    let r = f(state);
    save(core, FOCUS_FILE, state.holds().then_some(&*state));
    r
}

/// A Focus came on or went off: what it does on the PC, and the alert.
fn focus_changed(app: &AppHandle, core: &Arc<AppCore>, change: FocusChange) -> &'static str {
    let mut action = iphone::action_for(&core.general.lock().iphone.focus_rules, &change.name);
    // A mode with the modes switched off (Settings › Personality): nothing.
    if action.mode().is_some() && !core.personality.lock().modes {
        action = FocusAction::Nothing;
    }
    let now = now(core);
    let plan = with_focus(core, |s| {
        if change.on {
            s.turn_on(&change.name, action, now)
        } else {
            s.turn_off(&change.name, now)
        }
    });
    carry_out(app, core, plan);
    let did = iphone::did(change.on, &plan);
    tracing::info!(target: "phone", on = change.on, did = did.id(), "iphone: focus");
    if iphone::worth_saying(change.on, did) {
        quick::show(
            app,
            core,
            Hud::IphoneFocus {
                focus: change.name,
                on: change.on,
                did: did.id(),
            },
        );
    }
    emit(app, core);
    did.id()
}

/// The Focus switch went off: what it did goes back now.
fn focus_stopped(app: &AppHandle, core: &Arc<AppCore>) {
    let now = now(core);
    let plan = with_focus(core, |s| s.stop(now));
    if !plan.is_empty() {
        tracing::info!(target: "phone", "iphone focus: switched off, putting back what it did");
        carry_out(app, core, plan);
    }
}

// ── Battery ───────────────────────────────────────────────────────────────────

fn battery_told(app: &AppHandle, core: &Arc<AppCore>, r: BatteryReport) {
    let threshold = core.general.lock().iphone.low_battery;
    let alert = {
        let mut slot = BATTERY.lock();
        let saved = slot.get_or_insert_with(|| load(core, BATTERY_FILE));
        let alert = saved.watch.report(r, threshold);
        saved.at = unix_ms();
        save(core, BATTERY_FILE, Some(&*saved));
        alert
    };
    tracing::info!(target: "phone", low = alert == Some(BatteryAlert::Low), "iphone: battery");
    if let Some(alert) = alert {
        quick::show(
            app,
            core,
            Hud::IphoneBattery {
                percent: r.percent,
                charging: r.charging,
                low: alert == BatteryAlert::Low,
            },
        );
    }
    emit(app, core);
}

fn battery(core: &AppCore) -> Option<IphoneBattery> {
    if !core.general.lock().iphone.battery {
        return None;
    }
    let mut slot = BATTERY.lock();
    let saved = slot.get_or_insert_with(|| load(core, BATTERY_FILE));
    let last = saved.watch.last?;
    iphone::battery_fresh(saved.at, unix_ms(), false).then_some(IphoneBattery {
        percent: last.percent,
        charging: last.charging,
        at: saved.at,
    })
}

// ── Settings ──────────────────────────────────────────────────────────────────

pub fn status(core: &AppCore) -> IphoneStatus {
    let focus = if core.general.lock().iphone.focus {
        FOCUS.lock().get_or_insert_with(|| load(core, FOCUS_FILE)).focus.clone()
    } else {
        None
    };
    let (reminders, reminders_at) = crate::iphone_sync::reminders(core);
    let (notes_pending, notes_oldest) = crate::iphone_sync::notes_waiting(core);
    IphoneStatus {
        battery: battery(core),
        focus,
        reminders,
        reminders_at,
        notes_pending,
        notes_oldest,
        upload_folder: crate::upload::folder(core).map(|p| p.display().to_string()),
    }
}

pub(crate) fn emit(app: &AppHandle, core: &AppCore) {
    let _ = app.emit("astra://iphone", status(core));
}

/// Settings › iPhone changed: the listener (and its token) follow the
/// switches; the Focus switched off puts back what it did; the battery
/// switched off is forgotten.
pub fn settings_changed(
    app: &AppHandle,
    core: &Arc<AppCore>,
    before: &astra_core::config::IphoneSettings,
    after: &astra_core::config::IphoneSettings,
) {
    let switches = |s: &astra_core::config::IphoneSettings| {
        (
            s.focus,
            s.open_on_pc,
            s.battery,
            s.siri,
            s.clipboard,
            s.reminders,
            s.notes,
            s.send_to_pc,
        )
    };
    crate::upload::settings_changed(before, after);
    if switches(before) != switches(after) {
        crate::shortcuts::apply(app, core);
    }
    if before.focus && !after.focus {
        let (app, core) = (app.clone(), core.clone());
        tauri::async_runtime::spawn_blocking(move || {
            focus_stopped(&app, &core);
            emit(&app, &core);
        });
    }
    if before.battery && !after.battery {
        *BATTERY.lock() = Some(SavedBattery::default());
        save::<SavedBattery>(core, BATTERY_FILE, None);
        tracing::info!(target: "phone", "iphone battery: switched off, forgotten");
    }
    crate::iphone_sync::settings_changed(core, before, after);
    if before != after {
        emit(app, core);
    }
}

// ── Commands ──────────────────────────────────────────────────────────────────

/// The iPhone's battery and the Focus ASTRA acted for (Settings, the island).
#[tauri::command]
pub fn iphone_status(app: AppHandle) -> IphoneStatus {
    status(&app.state::<Arc<AppCore>>())
}
