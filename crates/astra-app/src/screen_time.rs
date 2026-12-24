//! Screen time (Settings › Your PC): how long the PC was used today and this
//! week, per app. Every 10 s, while the user is there (touched something in
//! the last two minutes, the session not locked), the app in front gets those
//! seconds (`astra_core::screen_time`). Only the program's name is kept —
//! never a window title — in `state/screen-time.json`, five weeks, never
//! sent anywhere. ASTRA itself is not counted. Off until switched on.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_core::actions::App;
use astra_core::screen_time::{self, Range, ScreenTime, Summary};
use parking_lot::Mutex;
use serde::Serialize;

use crate::AppCore;

const FILE: &str = "screen-time.json";
const EVERY: Duration = Duration::from_secs(10);
/// Written to disk at most this often (and when it stops).
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// The Start menu's names, listed again this often.
const APPS_EVERY: Duration = Duration::from_secs(3600);

static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// What is counted so far (loaded when first needed).
static DATA: Mutex<Option<ScreenTime>> = Mutex::new(None);
/// The session is locked (from Windows' session notifications).
static LOCKED: AtomicBool = AtomicBool::new(false);

/// Settings' view: the summary and each listed app's icon.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenTimeView {
    #[serde(flatten)]
    pub summary: Summary,
    /// App name → icon (`data:` URL), when its program has one.
    pub icons: BTreeMap<String, String>,
}

/// The session was locked or unlocked (or the PC went to sleep and back).
pub fn set_locked(locked: bool) {
    LOCKED.store(locked, Ordering::Relaxed);
}

/// Whether the session is locked now (Windows' session notifications;
/// never on Linux, which sends none).
pub fn locked() -> bool {
    LOCKED.load(Ordering::Relaxed)
}

/// Today as a local day number (days since 1970-01-01).
fn today() -> i64 {
    use chrono::Datelike;
    i64::from(chrono::Local::now().date_naive().num_days_from_ce()) - 719_163
}

fn load(core: &AppCore) -> ScreenTime {
    std::fs::read(core.paths.state.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(core: &AppCore, data: &ScreenTime) {
    if let Ok(bytes) = serde_json::to_vec(data) {
        if let Err(err) = astra_core::backup::write_atomic(&core.paths.state.join(FILE), &bytes) {
            tracing::warn!(target: "core", %err, "cannot keep the screen time");
        }
    }
}

/// Runs `f` on what is counted (read from disk the first time).
fn with_data<T>(core: &AppCore, f: impl FnOnce(&mut ScreenTime) -> T) -> T {
    let mut d = DATA.lock();
    let data = d.get_or_insert_with(|| load(core));
    f(data)
}

pub fn start(core: &Arc<AppCore>) {
    if !core.features.lock().screen_time {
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
    let core = core.clone();
    let spawned = std::thread::Builder::new()
        .name("astra-screen-time".into())
        .spawn(move || watch(&core, &stop));
    if spawned.is_err() {
        *RUNNING.lock() = None;
    }
}

pub fn stop() {
    if let Some(stop) = RUNNING.lock().take() {
        stop.store(true, Ordering::SeqCst);
    }
}

/// Today's and this week's time, and the range's top apps with their icons.
#[tauri::command]
pub async fn screen_time_summary(core: tauri::State<'_, Arc<AppCore>>, range: Range) -> Result<ScreenTimeView, String> {
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let day = today();
        let (summary, exes) = with_data(&core, |d| {
            let s = d.summary(day, range);
            let exes: Vec<(String, String)> = s
                .apps
                .iter()
                .filter_map(|a| d.exe_of(&a.name).map(|e| (a.name.clone(), e.to_string())))
                .collect();
            (s, exes)
        });
        let icons = exes
            .into_iter()
            .filter_map(|(name, exe)| crate::sound::icon(&exe).map(|i| (name, i)))
            .collect();
        ScreenTimeView { summary, icons }
    })
    .await
    .map_err(|_| "system".to_string())
}

/// Forgets everything counted so far (the switch stays as it is).
#[tauri::command]
pub fn screen_time_clear(core: tauri::State<'_, Arc<AppCore>>) -> Result<(), String> {
    *DATA.lock() = Some(ScreenTime::default());
    let path = core.paths.state.join(FILE);
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("disk".into()),
    }
    tracing::info!(target: "core", "screen time cleared");
    Ok(())
}

fn watch(core: &Arc<AppCore>, stop: &AtomicBool) {
    let mut idle = astra_platform::idle::IdleClock::new();
    let mut apps: Vec<App> = Vec::new();
    let mut apps_at: Option<Instant> = None;
    let mut saved_at = Instant::now();
    let mut dirty = false;
    let own = std::process::id();
    tracing::info!(target: "core", "screen time counted");
    with_data(core, |d| d.prune(today()));
    while !stop.load(Ordering::SeqCst) {
        let secs = idle.idle().map(|d| d.as_secs());
        if screen_time::active(secs, LOCKED.load(Ordering::Relaxed)) {
            if let Some(front) = astra_platform::front::front_app().filter(|f| f.pid != own) {
                let file = front.exe.rsplit(['\\', '/']).next().unwrap_or("");
                if screen_time::counted(file) {
                    if apps_at.is_none_or(|t| t.elapsed() >= APPS_EVERY) {
                        apps = astra_platform::desktop::apps().unwrap_or_default();
                        apps_at = Some(Instant::now());
                    }
                    if let Some(name) = screen_time::display_name(&front.exe, front.description.as_deref(), &apps) {
                        let day = today();
                        with_data(core, |d| d.add(day, &name, Some(&front.exe), EVERY.as_secs() as u32));
                        dirty = true;
                    }
                }
            }
        }
        if dirty && saved_at.elapsed() >= SAVE_EVERY {
            keep(core);
            saved_at = Instant::now();
            dirty = false;
        }
        sleep(stop, EVERY);
    }
    if dirty {
        keep(core);
    }
}

fn keep(core: &AppCore) {
    let data = with_data(core, |d| {
        d.prune(today());
        d.clone()
    });
    save(core, &data);
}

fn sleep(stop: &AtomicBool, d: Duration) {
    let step = Duration::from_millis(250);
    let mut left = d;
    while !left.is_zero() && !stop.load(Ordering::SeqCst) {
        let s = left.min(step);
        std::thread::sleep(s);
        left -= s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_counts_from_1970() {
        // Not before the day this was written, not a century later.
        let d = today();
        assert!(d > 20_400 && d < 60_000, "{d}");
    }
}
