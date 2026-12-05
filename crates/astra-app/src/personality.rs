//! The modes and the achievements on this PC (astra_core::personality).
//!
//! A mode changes several settings at once and remembers what they were, so
//! "Normal" puts everything back exactly; the island says which mode is on
//! (`astra://mode`). Achievements are counted in `state/achievements.json`,
//! never sent anywhere; one just earned is celebrated in the island
//! (`astra://achievement`).

use std::sync::Arc;
use std::time::Duration;

use astra_core::personality::{self, AchievementsState, Mode, ModeValues, ACHIEVEMENTS};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

use crate::{settings, tray, AppCore};

const FILE: &str = "achievements.json";

/// The counters, read once at start; `None` until then.
static STATE: Mutex<Option<AchievementsState>> = Mutex::new(None);

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn save(core: &AppCore, state: &AchievementsState) {
    match serde_json::to_vec(state) {
        Ok(bytes) => {
            if let Err(e) = astra_core::backup::write_atomic(&core.paths.state.join(FILE), &bytes) {
                tracing::warn!(target: "core", "achievements not saved: {e}");
            }
        }
        Err(e) => tracing::warn!(target: "core", "achievements not saved: {e}"),
    }
}

fn load(core: &AppCore) -> AchievementsState {
    std::fs::read(core.paths.state.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<AchievementsState>(&b).ok())
        .unwrap_or_default()
        .sanitized()
}

/// Reads the counters and counts the days (a week with ASTRA).
pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    let mut state = load(core);
    let counting = core.personality.lock().achievements;
    let earned = if counting {
        let b = state.tick(now_ms());
        if b.changed {
            save(core, &state);
        }
        b.unlocked
    } else {
        Vec::new()
    };
    *STATE.lock() = Some(state);
    if !earned.is_empty() {
        // Said once the island is up.
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(8)).await;
            for id in earned {
                announce(&app, id);
            }
        });
    }
}

fn announce(app: &AppHandle, id: &str) {
    tracing::info!(target: "core", id, "achievement earned");
    let _ = app.emit("astra://achievement", json!({ "id": id }));
}

/// One more of `counter` (with achievements on), and the island celebrates
/// what it earns.
pub fn bump(app: &AppHandle, core: &AppCore, counter: &str) {
    if !core.personality.lock().achievements || !personality::is_counter(counter) {
        return;
    }
    let earned = {
        let mut slot = STATE.lock();
        let Some(state) = slot.as_mut() else { return };
        let b = state.bump(counter, now_ms());
        if b.changed {
            save(core, state);
        }
        b.unlocked
    };
    for id in earned {
        announce(app, id);
    }
}

/// Something worth counting happened in the drop (a question to the AI, the
/// palette opened…). Unknown counters are ignored.
#[tauri::command(async)]
pub fn achievement_bump(app: AppHandle, core: State<'_, Arc<AppCore>>, counter: String) {
    bump(&app, &core, &counter);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementView {
    id: &'static str,
    /// When it was earned (Unix ms); none: still to earn.
    at: Option<i64>,
    /// How far (counter, goal) for the ones still to earn.
    count: u32,
    goal: u32,
}

/// Every achievement, earned or not (Settings' grid).
#[tauri::command(async)]
pub fn achievements_get() -> Vec<AchievementView> {
    let slot = STATE.lock();
    let state = slot.clone().unwrap_or_default();
    ACHIEVEMENTS
        .iter()
        .map(|a| AchievementView {
            id: a.id,
            at: state.unlocked.get(a.id).copied(),
            count: state.counters.get(a.counter).copied().unwrap_or(0).min(a.goal),
            goal: a.goal,
        })
        .collect()
}

/// Switches to `mode`: what the previous one changed goes back, then the new
/// one's changes are made (each domain saved and applied as Settings would),
/// and the island says so.
pub fn switch_mode(app: &AppHandle, core: &Arc<AppCore>, mode: Mode) -> Result<(), String> {
    let (saved, knobs, modes) = {
        let p = core.personality.lock();
        (p.saved.clone(), p.knobs(mode).to_vec(), p.modes)
    };
    // Off: only "Normal" (putting back what a mode changed) still goes.
    if !modes && mode != Mode::Normal {
        return Err("off".into());
    }
    let g0 = core.general.lock().clone();
    let f0 = core.features.lock().clone();
    let n0 = core.notifications.lock().clone();
    let a0 = core.appearance.lock().clone();
    let (next, remember) = personality::switch(ModeValues::read(&g0, &f0, &n0, &a0), &saved, mode, &knobs);

    if let Some((before, after)) = settings::modify(core, &core.general, |g| {
        let was = g.clone();
        next.write_general(g);
        *g != was
    })? {
        settings::general_applied(app, core, &before, &after);
    }
    if let Some((before, after)) = settings::modify(core, &core.features, |f| {
        let was = f.clone();
        next.write_features(f);
        *f != was
    })? {
        crate::features::apply(app, core, &before, &after);
    }
    if let Some((before, after)) = settings::modify(core, &core.notifications, |n| {
        let was = n.clone();
        next.write_notifications(n);
        *n != was
    })? {
        crate::notifications::config_changed(app, core, &before, &after);
    }
    if let Some((_, after)) = settings::modify(core, &core.appearance, |a| {
        let was = a.clone();
        next.write_appearance(a);
        *a != was
    })? {
        settings::appearance_applied(app, &after);
    }
    settings::modify(core, &core.personality, |p| {
        p.mode = mode;
        p.saved = remember;
        true
    })?;
    tracing::info!(target: "core", mode = mode.id(), "mode switched");
    tray::refresh_now(app, core);
    settings::broadcast(app, core);
    let _ = app.emit("astra://mode", json!({ "mode": mode.id() }));
    if mode != Mode::Normal {
        bump(app, core, "mode");
    }
    if mode == Mode::Night {
        bump(app, core, "night");
    }
    Ok(())
}

/// A mode from the palette or Settings (`normal`, `work`, `game`, `night`).
#[tauri::command]
pub fn mode_apply(app: AppHandle, core: State<'_, Arc<AppCore>>, mode: String) -> Result<(), String> {
    crate::setup::not_gated()?;
    let mode = Mode::from_id(&mode).ok_or_else(|| "invalid".to_string())?;
    switch_mode(&app, core.inner(), mode)
}
