//! "Record the screen" (palette, Files): the monitor the drop is on, to an
//! MP4 in Videos\ASTRA (astra-platform `record` explains how). While it
//! records, the notch or island shows a red dot and how long (a tap stops
//! it); the recording then shows like a screenshot (shots.rs) and is listed
//! in Files. It stops by itself after two hours or with the disk nearly
//! full, and when ASTRA closes (the file is finished, never lost).
//!
//! The sound is what the PC plays and, unless switched off in Settings › Top
//! (`general.record_mic`), what the microphone hears (the default one or the
//! one chosen there), mixed in one track. Windows shows the microphone in use
//! while it records.
//!
//! Only while asked: nothing is captured otherwise, and nothing leaves the PC.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::recording::{self, Machine, State, StopWhy};
use astra_platform::audio::SoundInput;
use astra_platform::record::{Finished, Recording, Sound};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

static MACHINE: Mutex<Machine> = Mutex::new(Machine::new());
static ACTIVE: Mutex<Option<Recording>> = Mutex::new(None);

/// What the drop shows (`astra://recording`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordStatus {
    #[serde(flatten)]
    pub state: State,
    /// Recording can be done here (and is on in Features).
    pub available: bool,
    /// Why the last one failed ("unsupported", "capture", "encoder", "disk", "folder").
    pub error: Option<String>,
    /// Why the last one ended, when it stopped by itself.
    pub why: Option<StopWhy>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Since when the screen is being recorded (Unix ms), if it is.
pub fn recording_since() -> Option<u64> {
    match MACHINE.lock().state() {
        State::Recording { since } => Some(since),
        _ => None,
    }
}

pub fn available(core: &AppCore) -> bool {
    core.features.lock().record && astra_platform::record::available()
}

fn status(core: &AppCore, error: Option<String>, why: Option<StopWhy>) -> RecordStatus {
    RecordStatus {
        state: MACHINE.lock().state(),
        available: available(core),
        error,
        why,
    }
}

fn tell(app: &AppHandle, error: Option<String>, why: Option<StopWhy>) {
    let core = app.state::<Arc<AppCore>>();
    let _ = app.emit_to(surface::LABEL, "astra://recording", status(&core, error, why));
}

/// Where recordings go (made when needed).
fn folder() -> Result<PathBuf, String> {
    let dir = astra_platform::folders::videos().ok_or("folder")?.join("ASTRA");
    std::fs::create_dir_all(&dir).map_err(|_| "folder".to_string())?;
    Ok(dir)
}

/// The drop out of the recording (its red dot is not in the video) while
/// one goes on, where the system can leave a window out (Windows 10 2004+).
fn hold_out(app: &AppHandle, on: bool) {
    let Some(window) = app.get_webview_window(surface::LABEL).and_then(|w| crate::host::raw_of(&w)) else {
        return;
    };
    let _ = app.run_on_main_thread(move || {
        let ok = astra_platform::capture::hold_out(window, on);
        tracing::debug!(target: "ui", on, ok, "the drop kept out of the recording");
    });
}

/// A finished (or failed) recording: shown, listed, and the recorder idle.
fn finished(app: &AppHandle, result: Result<Finished, String>, shown: bool) {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    MACHINE.lock().finish();
    hold_out(app, false);
    match result {
        Ok(fin) => {
            tracing::info!(
                target: "core",
                ms = fin.duration_ms,
                audio = fin.audio,
                mic = fin.mic,
                mic_error = fin.mic_error.as_deref().unwrap_or(""),
                why = ?fin.why,
                "screen recording saved"
            );
            crate::recent::add_recording(app, &core, &fin.path);
            let why = (fin.why != StopWhy::Asked).then_some(fin.why);
            tell(app, None, why);
            if fin.why != StopWhy::Exit {
                crate::shots::on_video(app, &core, &fin, shown);
            }
        }
        Err(e) => {
            tracing::warn!(target: "core", error = %e, "screen recording failed");
            tell(app, Some(e), None);
        }
    }
}

/// Stops the recording going on (if any) and finishes its file: blocks.
fn stop_blocking(app: &AppHandle, why: StopWhy) {
    if !MACHINE.lock().stop() {
        return;
    }
    tell(app, None, None);
    let taken = ACTIVE.lock().take();
    // Still starting: the start finishes it as soon as it has it.
    if let Some(rec) = taken {
        finished(app, rec.stop(why), true);
    }
}

/// Watches the recording going on: one that ended by itself (two hours,
/// the disk full, the capture lost) is finished.
fn watch(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let ended = match ACTIVE.lock().as_ref() {
                Some(r) => r.ended(),
                None => return,
            };
            if ended {
                let app2 = app.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    if MACHINE.lock().stop() {
                        tell(&app2, None, None);
                        let taken = ACTIVE.lock().take();
                        if let Some(rec) = taken {
                            // Why it ended is the recorder's own (it was not asked).
                            finished(&app2, rec.stop(StopWhy::Asked), true);
                        }
                    }
                })
                .await;
                return;
            }
        }
    });
}

/// The recording's file name ("Grabación 2026-12-04 153012.mp4"), free in `dir`.
fn path_in(core: &AppCore, dir: &Path) -> PathBuf {
    let stamp = astra_core::shots::stamp(&chrono::Local::now().naive_local());
    let base = core.catalog.lock().t("record.fileName", &[("stamp", &stamp)]);
    astra_core::shots::unique_path(dir, &base, "mp4", Path::exists)
}

/// The sound a new recording takes: the PC's, and the microphone unless
/// switched off (the one chosen, or the default).
fn sound_of(core: &AppCore) -> Sound {
    let g = core.general.lock();
    Sound {
        system: true,
        mic: g.record_mic.then(|| g.record_mic_id.clone()),
    }
}

/// The microphones a recording can take (Settings › Top): the active inputs,
/// the default one marked.
#[tauri::command]
pub async fn record_mics() -> Result<Vec<SoundInput>, String> {
    tauri::async_runtime::spawn_blocking(astra_platform::audio::inputs)
        .await
        .map_err(|_| "system".to_string())?
}

#[tauri::command]
pub fn record_status(app: AppHandle) -> RecordStatus {
    let core = app.state::<Arc<AppCore>>();
    status(&core, None, None)
}

/// Starts recording the monitor the drop is on.
#[tauri::command]
pub async fn record_start(app: AppHandle) -> Result<(), String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !available(&core) {
        return Err("unsupported".into());
    }
    MACHINE.lock().start()?;
    tell(&app, None, None);
    let window = app
        .get_webview_window(surface::LABEL)
        .and_then(|w| crate::host::raw_of(&w))
        .unwrap_or_default();
    let app2 = app.clone();
    let started = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let dir = folder()?;
        // Room for a long one at 1080p (4 GB at most) and some to spare.
        let free = astra_platform::folders::free_bytes(&dir);
        if free.is_some_and(|f| !recording::room_to_start(f, recording::bitrate(1920, 1080, recording::FPS))) {
            return Err("disk".into());
        }
        let path = path_in(&core, &dir);
        let rec = astra_platform::record::start(window, &path, sound_of(&core))?;
        let mut m = MACHINE.lock();
        if m.state() == State::Starting {
            // There before anyone can see it as recording: a stop in between
            // found nothing to stop, and it went on recording for good.
            *ACTIVE.lock() = Some(rec);
            m.started(now_ms());
            drop(m);
            hold_out(&app2, true);
            tracing::info!(target: "core", "screen recording started");
            Ok(())
        } else {
            // Stopped while it was starting: finished at once.
            drop(m);
            finished(&app2, rec.stop(StopWhy::Asked), true);
            Ok(())
        }
    })
    .await
    // A fault while starting is a failed start too: the recorder is idle again.
    .unwrap_or_else(|_| Err("encoder".into()));
    match started {
        Ok(()) => {
            tell(&app, None, None);
            watch(app);
            Ok(())
        }
        Err(e) => {
            MACHINE.lock().finish();
            tracing::warn!(target: "core", error = %e, "screen recording could not start");
            tell(&app, Some(e.clone()), None);
            Err(e)
        }
    }
}

/// Stops the recording and saves it (it then shows like a screenshot).
#[tauri::command]
pub async fn record_stop(app: AppHandle) -> Result<(), String> {
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || stop_blocking(&app2, StopWhy::Asked))
        .await
        .map_err(|_| "encoder".to_string())
}

/// Recording switched off in Features: one going on is saved.
pub fn apply(app: &AppHandle, core: &AppCore) {
    if !core.features.lock().record {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || stop_blocking(&app, StopWhy::Asked));
    } else {
        tell(app, None, None);
    }
}

/// ASTRA is closing: a recording going on is finished (its file kept).
pub fn stop_at_exit(app: &AppHandle) {
    stop_blocking(app, StopWhy::Exit);
}
