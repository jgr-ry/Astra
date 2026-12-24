//! Dictation (ADR 0022): a click on the microphone in the chat or the
//! palette, the user speaks, and the words appear in the field to be checked
//! and sent as if typed. Whisper runs on the PC (`astra-voice`); the voice is
//! kept in memory while it is turned into text and then dropped.
//!
//! What leaves the PC: once, when the user asks for it, the model's files from
//! OpenAI's page on Hugging Face (pinned to a revision, checked by SHA-256).
//! Never the voice, never the text.
//!
//! The model is loaded for each dictation and let go a few seconds after it (it
//! takes 150 or 300 MB while loaded, and loading it again takes 0.1–0.2 s). «Oye ASTRA» uses the
//! same copy (`shared_model`): never two in memory.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_voice::{Listener, Model, Transcriber};
use parking_lot::Mutex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::AppCore;

/// The longest dictation (Whisper reads 30 s at a time).
const MAX_RECORDING: Duration = Duration::from_secs(30);
/// The model is let go this long after the last dictation.
const KEEP_LOADED: Duration = Duration::from_secs(15);
/// How often the meter moves.
const LEVEL_EVERY: Duration = Duration::from_millis(60);
/// A download that stalls this long has failed.
const STALL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Idle,
    Listening,
    Transcribing,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub model: Model,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationStatus {
    /// Dictation can be offered here (the feature is on and the system can
    /// record: on Linux, `parec`).
    pub available: bool,
    /// The model on the PC, ready.
    pub model: Option<Model>,
    pub download: Option<Download>,
    pub phase: Phase,
}

/// What a dictation came to.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationResult {
    pub id: u64,
    pub text: String,
    /// "nothing" (nothing was said), "noMic", "denied", "noModel", "model", "system".
    pub error: Option<String>,
}

struct Live {
    phase: Phase,
    download: Option<Download>,
}

static LIVE: Mutex<Live> = Mutex::new(Live {
    phase: Phase::Idle,
    download: None,
});
static SEQ: AtomicU64 = AtomicU64::new(0);
/// Finish the recording now (and write what was said).
static STOP: AtomicBool = AtomicBool::new(false);
/// Drop the recording (nothing is written).
static DISCARD: AtomicBool = AtomicBool::new(false);
static CANCEL_DOWNLOAD: AtomicBool = AtomicBool::new(false);
/// The loaded model, shared by dictation and «Oye ASTRA».
pub(crate) type SharedModel = Arc<Mutex<Transcriber>>;
/// The loaded model and when dictation last used it (`None`: only «Oye
/// ASTRA» has).
static LOADED: Mutex<Option<(Model, SharedModel, Option<Instant>)>> = Mutex::new(None);
/// One load at a time: two asking at once get the same copy.
static LOADING: Mutex<()> = Mutex::new(());
/// Moves on whenever the models on disk change (downloaded, deleted): a model
/// loaded before that is not put back.
static MODELS: AtomicU64 = AtomicU64::new(0);

/// The model in memory, loaded from disk if it has to be (blocking: 0.1–0.2 s,
/// a little more the first time), shared with whoever else is using it. It stays loaded while
/// someone holds it, and for `KEEP_LOADED` after dictation last used it.
pub(crate) fn shared_model(core: &AppCore, model: Model) -> Result<SharedModel, String> {
    let _one = LOADING.lock();
    if let Some((m, t, _)) = LOADED.lock().as_ref() {
        if *m == model {
            return Ok(t.clone());
        }
    }
    let generation = MODELS.load(Ordering::SeqCst);
    let loaded = Arc::new(Mutex::new(Transcriber::load(&models_dir(core).join(model.folder()))?));
    // Not kept for later if the models on disk changed meanwhile.
    let mut slot = LOADED.lock();
    if MODELS.load(Ordering::SeqCst) == generation {
        *slot = Some((model, loaded.clone(), None));
    }
    Ok(loaded)
}

/// Lets the model go if dictation has not used it for `KEEP_LOADED` and
/// nobody else («Oye ASTRA») holds it.
pub(crate) fn let_go_if_idle() {
    let mut loaded = LOADED.lock();
    let idle = loaded
        .as_ref()
        .is_some_and(|(_, t, used)| Arc::strong_count(t) == 1 && used.is_none_or(|u| u.elapsed() >= KEEP_LOADED));
    if idle {
        *loaded = None;
        tracing::info!(target: "dictation", "model let go");
    }
}

pub(crate) fn models_dir(core: &AppCore) -> PathBuf {
    core.paths.root.join("models")
}

/// The model folder on the PC, if one is there whole (the download writes a
/// `.part` folder and renames it only once every file matched).
pub(crate) fn installed(core: &AppCore) -> Option<Model> {
    let dir = models_dir(core);
    // The better one first, should both be there.
    [Model::Better, Model::Fast]
        .into_iter()
        .find(|m| m.files().iter().all(|f| dir.join(m.folder()).join(f.name).is_file()))
}

pub(crate) fn can_record() -> bool {
    if cfg!(windows) {
        return true;
    }
    if cfg!(target_os = "linux") {
        return std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("parec").is_file()));
    }
    false
}

pub fn status(core: &AppCore) -> DictationStatus {
    let live = LIVE.lock();
    DictationStatus {
        available: core.features.lock().dictation && can_record(),
        model: installed(core),
        download: live.download.clone(),
        phase: live.phase,
    }
}

fn publish(app: &AppHandle, core: &AppCore) {
    let _ = app.emit("astra://dictation", status(core));
    // «Oye ASTRA» follows the model (downloaded, deleted) and the switch.
    crate::voice::apply(app, core);
}

/// A dictation is being heard or written now (the wake word waits meanwhile).
pub(crate) fn busy() -> bool {
    LIVE.lock().phase != Phase::Idle
}

/// The feature was switched: the microphones come or go.
pub fn status_changed(app: &AppHandle, core: &AppCore) {
    publish(app, core);
}

fn set_phase(app: &AppHandle, core: &AppCore, phase: Phase) {
    LIVE.lock().phase = phase;
    publish(app, core);
}

/// The language the user speaks: ASTRA's (es, en, ca).
pub(crate) fn language(core: &AppCore) -> String {
    let tag = core.catalog.lock().tag.clone();
    tag.split(['-', '_']).next().unwrap_or("en").to_lowercase()
}

// --- Download ---------------------------------------------------------------

async fn fetch_file(
    client: &reqwest::Client,
    url: &str,
    path: &std::path::Path,
    file: &astra_voice::File,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;
    // A server that takes the connection and never answers holds nothing up for ever.
    let mut resp = match tokio::time::timeout(STALL, client.get(url).send()).await {
        Ok(Ok(r)) => r,
        _ => return Err("network".into()),
    };
    if !resp.status().is_success() {
        return Err("network".into());
    }
    let mut out = tokio::fs::File::create(path).await.map_err(|_| "disk".to_string())?;
    let mut hash = Sha256::new();
    let mut got: u64 = 0;
    loop {
        if CANCEL_DOWNLOAD.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        let chunk = match tokio::time::timeout(STALL, resp.chunk()).await {
            Ok(Ok(Some(c))) => c,
            Ok(Ok(None)) => break,
            _ => return Err("network".into()),
        };
        got += chunk.len() as u64;
        if got > file.size {
            return Err("corrupt".into());
        }
        hash.update(&chunk);
        out.write_all(&chunk).await.map_err(|_| "disk".to_string())?;
        progress(chunk.len() as u64);
    }
    out.flush().await.map_err(|_| "disk".to_string())?;
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != file.size || digest != file.sha256 {
        return Err("corrupt".into());
    }
    Ok(())
}

async fn download(app: AppHandle, core: Arc<AppCore>, model: Model) -> Result<(), String> {
    let dir = models_dir(&core);
    let part = dir.join(format!("{}.part", model.folder()));
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).map_err(|_| "disk".to_string())?;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "network".to_string())?;
    let total = model.size();
    let mut done: u64 = 0;
    let mut told = Instant::now();
    for file in model.files() {
        let url = model.url(&file);
        tracing::info!(target: "dictation", file = file.name, "downloading");
        fetch_file(&client, &url, &part.join(file.name), &file, |n| {
            done += n;
            if told.elapsed() >= Duration::from_millis(125) {
                told = Instant::now();
                LIVE.lock().download = Some(Download { model, done, total });
                publish(&app, &core);
            }
        })
        .await?;
    }
    // Every file matched: the folder becomes the model, the other one goes.
    // The loaded model is let go first: on Windows a mapped file cannot be
    // removed, and its folder would stay behind (or block the rename).
    MODELS.fetch_add(1, Ordering::SeqCst);
    *LOADED.lock() = None;
    let _ = tauri::async_runtime::spawn_blocking(crate::voice::release).await;
    *LOADED.lock() = None;
    let target = dir.join(model.folder());
    let _ = std::fs::remove_dir_all(&target);
    std::fs::rename(&part, &target).map_err(|_| "disk".to_string())?;
    for other in Model::ALL.into_iter().filter(|m| *m != model) {
        let _ = std::fs::remove_dir_all(dir.join(other.folder()));
    }
    tracing::info!(target: "dictation", model = model.id(), "model ready");
    Ok(())
}

#[tauri::command]
pub async fn dictation_download(app: AppHandle, model: String) -> Result<(), String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().dictation {
        return Err("disabled".into());
    }
    let model = Model::from_id(&model).ok_or("model")?;
    {
        let mut live = LIVE.lock();
        if live.download.is_some() {
            return Err("busy".into());
        }
        live.download = Some(Download {
            model,
            done: 0,
            total: model.size(),
        });
    }
    CANCEL_DOWNLOAD.store(false, Ordering::SeqCst);
    publish(&app, &core);
    let result = download(app.clone(), core.clone(), model).await;
    if result.is_err() {
        let _ = std::fs::remove_dir_all(models_dir(&core).join(format!("{}.part", model.folder())));
    }
    LIVE.lock().download = None;
    publish(&app, &core);
    if let Err(e) = &result {
        tracing::warn!(target: "dictation", error = %e, "model download failed");
    }
    result
}

#[tauri::command]
pub fn dictation_cancel_download() {
    CANCEL_DOWNLOAD.store(true, Ordering::SeqCst);
}

/// Settings › the model: removed from the PC (it can be downloaded again).
/// (Off the window's thread: removing 290 MB may take a moment.)
#[tauri::command(async)]
pub fn dictation_delete(app: AppHandle, core: State<'_, Arc<AppCore>>) {
    MODELS.fetch_add(1, Ordering::SeqCst);
    *LOADED.lock() = None;
    crate::voice::release();
    // «Oye ASTRA» may have loaded it again on its way out.
    *LOADED.lock() = None;
    for m in Model::ALL {
        let _ = std::fs::remove_dir_all(models_dir(&core).join(m.folder()));
    }
    publish(&app, &core);
}

#[tauri::command]
pub fn dictation_status(core: State<'_, Arc<AppCore>>) -> DictationStatus {
    status(&core)
}

// --- Dictating --------------------------------------------------------------

/// Starts listening; the words come as `astra://dictation-result` with the id
/// returned here.
#[tauri::command]
pub fn dictation_start(app: AppHandle, core: State<'_, Arc<AppCore>>) -> Result<u64, String> {
    let core = core.inner().clone();
    if !core.features.lock().dictation || !can_record() {
        return Err("disabled".into());
    }
    let model = installed(&core).ok_or("noModel")?;
    {
        let mut live = LIVE.lock();
        if live.phase != Phase::Idle {
            return Err("busy".into());
        }
        live.phase = Phase::Listening;
    }
    STOP.store(false, Ordering::SeqCst);
    DISCARD.store(false, Ordering::SeqCst);
    let id = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    publish(&app, &core);
    let lang = language(&core);
    let spawned = std::thread::Builder::new().name("astra-dictation".into()).spawn(move || {
        let (a, c) = (app.clone(), core.clone());
        if !guarded(move || listen_and_write(a, c, model, id, lang)) {
            publish(&app, &core);
            let _ = app.emit(
                "astra://dictation-result",
                DictationResult {
                    id,
                    text: String::new(),
                    error: Some("system".into()),
                },
            );
        }
    });
    if spawned.is_err() {
        LIVE.lock().phase = Phase::Idle;
        return Err("system".into());
    }
    Ok(id)
}

/// Finish now: what was said so far is written.
#[tauri::command]
pub fn dictation_stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// Stop and forget it.
#[tauri::command]
pub fn dictation_discard() {
    DISCARD.store(true, Ordering::SeqCst);
    STOP.store(true, Ordering::SeqCst);
}

/// The feature went off: whatever is being heard is dropped, and a model
/// still downloading stops.
pub fn stop_all() {
    dictation_discard();
    CANCEL_DOWNLOAD.store(true, Ordering::SeqCst);
}

/// Runs a dictation; a panic inside it (the model, the microphone) ends it
/// instead of leaving it `Listening` or `Transcribing`, "busy" until a
/// restart. False when it panicked (the phase is then back to idle).
fn guarded(run: impl FnOnce()) -> bool {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_ok() {
        return true;
    }
    tracing::error!(target: "dictation", "dictation panicked");
    LIVE.lock().phase = Phase::Idle;
    false
}

fn listen_and_write(app: AppHandle, core: Arc<AppCore>, model: Model, id: u64, lang: String) {
    let mut pcm: Vec<f32> = Vec::with_capacity(16_000 * 8);
    let mut listener = Listener::new();
    let mut speech = false;
    let mut last_level = Instant::now();
    tracing::info!(target: "dictation", "listening");
    let recorded = astra_platform::mic::record(&STOP, MAX_RECORDING, &mut |samples| {
        pcm.extend_from_slice(samples);
        let heard = listener.feed(samples);
        speech |= heard.speech;
        if last_level.elapsed() >= LEVEL_EVERY {
            last_level = Instant::now();
            let _ = app.emit(
                "astra://dictation-level",
                serde_json::json!({ "level": heard.level, "speech": heard.speech }),
            );
        }
        !heard.done
    });
    let finish = |text: String, error: Option<String>| {
        set_phase(&app, &core, Phase::Idle);
        let _ = app.emit("astra://dictation-result", DictationResult { id, text, error });
    };
    if DISCARD.load(Ordering::SeqCst) {
        tracing::info!(target: "dictation", "discarded");
        return finish(String::new(), Some("discarded".into()));
    }
    if let Err(e) = recorded {
        tracing::warn!(target: "dictation", error = %e, "cannot record");
        return finish(String::new(), Some(e));
    }
    if !speech {
        return finish(String::new(), Some("nothing".into()));
    }
    set_phase(&app, &core, Phase::Transcribing);
    let started = Instant::now();
    // The model in memory (loaded from disk if it has to be), the same copy
    // «Oye ASTRA» listens with.
    let transcriber = match shared_model(&core, model) {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(target: "dictation", error = %e, "cannot load the model");
            return finish(String::new(), Some("model".into()));
        }
    };
    let text = transcriber.lock().transcribe(&pcm, &lang);
    drop(transcriber);
    if let Some((m, _, used)) = LOADED.lock().as_mut() {
        if *m == model {
            *used = Some(Instant::now());
        }
    }
    // Let the model go when it has not been used for a while.
    tauri::async_runtime::spawn(async {
        tokio::time::sleep(KEEP_LOADED).await;
        let_go_if_idle();
    });
    // The recording is gone with this function; only the words go on.
    drop(pcm);
    tracing::info!(target: "dictation", ms = started.elapsed().as_millis() as u64, "written");
    // Put aside (or the feature went off) while it was being written: dropped.
    if DISCARD.load(Ordering::SeqCst) {
        tracing::info!(target: "dictation", "discarded");
        return finish(String::new(), Some("discarded".into()));
    }
    match text {
        Ok(t) if t.is_empty() => finish(String::new(), Some("nothing".into())),
        Ok(t) => finish(t, None),
        Err(e) => {
            tracing::warn!(target: "dictation", error = %e, "cannot transcribe");
            finish(String::new(), Some("system".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_while_writing_leaves_dictation_free() {
        let ok = guarded(|| {
            LIVE.lock().phase = Phase::Transcribing;
            panic!("candle");
        });
        assert!(!ok);
        assert_eq!(LIVE.lock().phase, Phase::Idle);
        assert!(guarded(|| {}));
    }
}
