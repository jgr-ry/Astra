//! The assistant in the drop: one conversation, streamed into the panel as it
//! is written, with Claude or another AI the user set up (OpenAI, Gemini,
//! OpenRouter, Ollama, LM Studio). When the AI asked first is out of tokens or
//! credit, busy or unreachable — before it has written anything — the next one
//! in the user's order answers instead, and the panel says so.
//!
//! Everything happens here, not in the UI: API keys are read from Credential
//! Manager just before each request and never cross to the UI, and file bytes
//! never cross the IPC boundary either (the UI only names the file).
//!
//! The conversation outlives the drop and ASTRA itself: it is kept in
//! `state/chat.json` (on screen and as sent to the AI) until the user ends it
//! or leaves it unused for the minutes chosen in Settings › AI (ADR 0010).
//! Files come from the drop, from the attach button (the system's Open
//! dialog) or from a screen capture the user asked for; each goes with the
//! question it was attached to.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use astra_core::ai::{self, Conversation, SseParser, StreamEvent, ANTHROPIC_KEY};
use astra_core::ai_providers::{self as providers, AiProvider, ChatSseParser};
use astra_core::chat::{self as saved, Line, SavedChat, Transcript};
use astra_core::config::AiProviderSetting;
use astra_core::screenshot;
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::{surface, AppCore};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChatEvent {
    /// Who is answering this turn (sent before each attempt).
    Provider {
        turn: u64,
        provider: String,
        model: String,
    },
    /// The previous one could not (out of credit…): the next one tries.
    Switched {
        turn: u64,
        from: String,
        reason: String,
    },
    Delta {
        turn: u64,
        text: String,
    },
    Searching {
        turn: u64,
    },
    Done {
        turn: u64,
        /// The reply was cut short (the model's length limit).
        cut: bool,
    },
    Error {
        turn: u64,
        message: String,
    },
    /// The conversation was forgotten (left unused for too long).
    Cleared {
        turn: u64,
    },
}

/// A failed attempt: its code, and whether any text had already been shown
/// (then trying another AI would mix two answers).
struct Failure {
    code: String,
    streamed: bool,
    /// The model the provider suggested instead (a retired one's successor).
    hint: Option<String>,
}

impl From<String> for Failure {
    fn from(code: String) -> Self {
        Failure {
            code,
            streamed: false,
            hint: None,
        }
    }
}

type Task = tauri::async_runtime::JoinHandle<()>;

#[derive(Default)]
struct Chat {
    conversation: Mutex<Conversation>,
    /// What is on screen.
    transcript: Mutex<Transcript>,
    /// Unix seconds of the last question or answer.
    last_active: AtomicU64,
    /// The answer being written, with its turn.
    task: Mutex<Option<(u64, Task)>>,
    /// Forgets the conversation once it has been left alone long enough.
    timer: Mutex<Option<Task>>,
}

static CHAT: OnceLock<Arc<Chat>> = OnceLock::new();
/// Files the user really gave the chat: dropped on the drop, picked in the
/// Open dialog, or a capture ASTRA made at their request. The UI names files
/// to attach; only these may be read, so the UI can never pick an arbitrary path.
static ALLOWED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// One question is set up at a time: two quick sends must not both push a
/// question and both start an answer.
static SENDING: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
/// One write of `chat.json` at a time, always of the latest state.
static WRITING: Mutex<()> = Mutex::new(());
/// Where the chat is kept, and where captures wait until they are sent.
static FILES: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();

const FILE: &str = "chat.json";
const CAPTURES: &str = "captures";
/// A saved chat larger than this is not read back (it was not written by ASTRA).
const MAX_SAVED: u64 = 64 * 1024 * 1024;

pub fn allow_files(paths: &[PathBuf]) {
    let mut d = ALLOWED.lock();
    d.extend(paths.iter().cloned());
    let extra = d.len().saturating_sub(32);
    d.drain(..extra);
}

fn allowed(path: &Path) -> bool {
    ALLOWED.lock().iter().any(|d| d.as_os_str() == path.as_os_str())
}

fn chat() -> Arc<Chat> {
    CHAT.get_or_init(Arc::default).clone()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Sends the event to the drop, and keeps what is on screen up to date.
fn emit(app: &AppHandle, e: ChatEvent) {
    {
        let c = chat();
        let mut t = c.transcript.lock();
        match &e {
            ChatEvent::Provider { turn, provider, model } => t.provider(*turn, provider, model),
            ChatEvent::Switched { turn, from, reason } => t.switched(*turn, from, reason),
            ChatEvent::Delta { turn, text } => t.delta(*turn, text),
            ChatEvent::Searching { turn } => t.searching(*turn),
            ChatEvent::Done { turn, cut } => t.done(*turn, *cut),
            ChatEvent::Error { turn, message } => t.error(*turn, message),
            ChatEvent::Cleared { .. } => {}
        }
    }
    let _ = app.emit_to(surface::LABEL, "astra://chat", e);
}

/// This user's business only (Linux; on Windows the folder already is).
fn private(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

fn chat_file() -> Option<&'static Path> {
    FILES.get().map(|(f, _)| f.as_path())
}

fn captures_dir() -> Option<&'static Path> {
    FILES.get().map(|(_, c)| c.as_path())
}

/// Writes the chat as it is now (or removes the file when there is none).
/// Off the async workers; the latest state always wins.
fn save() {
    let Some(path) = chat_file() else { return };
    tauri::async_runtime::spawn_blocking(move || {
        let _writing = WRITING.lock();
        let c = chat();
        let s = SavedChat {
            schema_version: saved::SCHEMA_VERSION,
            last_active: c.last_active.load(Ordering::Relaxed),
            conversation: c.conversation.lock().clone(),
            transcript: c.transcript.lock().clone(),
        };
        if s.is_empty() {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    tracing::warn!(target: "ai", "chat file not removed: {e}");
                }
                _ => {}
            }
            return;
        }
        let r = serde_json::to_vec(&s)
            .map_err(std::io::Error::other)
            .and_then(|bytes| astra_core::backup::write_atomic(path, &bytes))
            .map(|()| private(path, 0o600));
        if let Err(e) = r {
            tracing::warn!(target: "ai", "chat not saved: {e}");
        }
    });
}

/// At start: the chat kept from last time, unless it was left alone too long.
/// Captures never sent are removed.
pub fn restore(app: &AppHandle, core: &AppCore) {
    let file = core.paths.state.join(FILE);
    let captures = core.paths.state.join(CAPTURES);
    let _ = std::fs::remove_dir_all(&captures);
    let _ = FILES.set((file.clone(), captures));
    let Ok(meta) = std::fs::metadata(&file) else { return };
    let read = (meta.len() <= MAX_SAVED)
        .then(|| std::fs::read(&file).ok())
        .flatten()
        .and_then(|b| serde_json::from_slice::<SavedChat>(&b).ok());
    let keep = core.ai.lock().keep_chat_minutes;
    match read {
        Some(s) if !s.is_empty() && !saved::expired(s.last_active, now(), keep) => {
            let c = chat();
            *c.conversation.lock() = s.conversation;
            let mut t = s.transcript;
            t.settle();
            tracing::info!(target: "ai", lines = t.lines().len(), "chat restored");
            *c.transcript.lock() = t;
            c.last_active.store(s.last_active, Ordering::Relaxed);
            arm(app);
        }
        other => {
            tracing::info!(target: "ai", expired = other.is_some(), "saved chat forgotten");
            let _ = std::fs::remove_file(&file);
        }
    }
}

/// (Re)starts the clock that forgets an unused conversation. Called after
/// each answer, at start and when the setting changes. It looks at the wall
/// clock at least once a minute, so time spent asleep counts too.
pub fn arm(app: &AppHandle) {
    let c = chat();
    let mut timer = c.timer.lock();
    if let Some(t) = timer.take() {
        t.abort();
    }
    if c.conversation.lock().is_empty() && c.transcript.lock().is_empty() {
        return;
    }
    let keep = app.state::<Arc<AppCore>>().ai.lock().keep_chat_minutes;
    if keep == 0 {
        return;
    }
    let app = app.clone();
    let chat = c.clone();
    *timer = Some(tauri::async_runtime::spawn(async move {
        loop {
            let left = saved::remaining(chat.last_active.load(Ordering::Relaxed), now(), keep).unwrap_or(0);
            if left == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_secs(left.min(60))).await;
        }
        // An answer still being written is use: its end starts the clock again.
        if chat.task.lock().is_some() {
            return;
        }
        chat.conversation.lock().clear();
        chat.transcript.lock().clear();
        chat.timer.lock().take();
        save();
        tracing::info!(target: "ai", keep, "chat forgotten after its time without use");
        emit(&app, ChatEvent::Cleared { turn: 0 });
    }));
}

/// Whether the chat has an AI to ask: a key for a cloud one switched on, or a
/// local server switched on (whether it is running is found out by asking).
/// Off the main thread, and from the cached list of stored keys.
#[tauri::command(async)]
pub fn ai_key_present(core: tauri::State<'_, Arc<AppCore>>) -> bool {
    let order = core.ai.lock().order();
    let keys = crate::settings::ai_keys();
    order.iter().any(|p| match p.id.key_name() {
        Some(_) => keys.get(p.id.id()).copied().unwrap_or(false),
        None => true,
    })
}

/// Which providers have a key stored (never the keys).
pub fn keys_stored() -> std::collections::BTreeMap<&'static str, bool> {
    AiProvider::ALL
        .into_iter()
        .filter_map(|p| {
            p.key_name()
                .map(|name| (p.id(), astra_platform::secrets::read_secret(name).is_some()))
        })
        .collect()
}

/// Stores (or, when empty, removes) a cloud provider's API key.
#[tauri::command(async)]
pub fn ai_provider_key_set(provider: String, key: String) -> Result<bool, String> {
    let p = AiProvider::parse(&provider).ok_or_else(|| "invalid".to_string())?;
    let name = p.key_name().ok_or_else(|| "invalid".to_string())?;
    let key = key.trim();
    let store = |r: Result<(), String>| {
        r.map_err(|e| {
            tracing::warn!(target: "ai", "credential store: {e}");
            "keyStore".to_string()
        })
    };
    if key.is_empty() {
        store(astra_platform::secrets::delete_secret(name))?;
        crate::settings::keys_changed();
        tracing::info!(target: "ai", provider, "API key removed");
        return Ok(false);
    }
    if key.chars().any(char::is_whitespace) || key.len() < 16 || key.len() > 512 {
        return Err("invalid".into());
    }
    store(astra_platform::secrets::write_secret(name, key))?;
    crate::settings::keys_changed();
    tracing::info!(target: "ai", provider, "API key stored");
    Ok(true)
}

/// The models a provider offers (asked live; Claude's are ASTRA's own list).
#[tauri::command]
pub async fn ai_models(app: AppHandle, provider: String) -> Result<Vec<String>, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let p = AiProvider::parse(&provider).ok_or_else(|| "invalid".to_string())?;
    list_models(&core, p).await
}

async fn list_models(core: &AppCore, p: AiProvider) -> Result<Vec<String>, String> {
    if p == AiProvider::Anthropic {
        return Ok(ai::MODELS.iter().map(|(m, _)| (*m).to_string()).collect());
    }
    let url = core
        .ai
        .lock()
        .providers
        .iter()
        .find(|s| s.id == p)
        .map(|s| s.url.clone())
        .unwrap_or_default();
    let mut req = client(Duration::from_secs(8))?.get(format!("{}/models", p.base_url(&url)));
    if let Some(name) = p.key_name() {
        let key = tauri::async_runtime::spawn_blocking(move || astra_platform::secrets::read_secret(name))
            .await
            .ok()
            .flatten()
            .ok_or_else(|| "noKey".to_string())?;
        req = req.bearer_auth(key);
    }
    let r = req
        .send()
        .await
        .map_err(|_| if p.local() { "offline" } else { "network" }.to_string())?;
    let status = r.status();
    let body = r.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(providers::error_code(status.as_u16(), &body).to_string());
    }
    let list: serde_json::Value = serde_json::from_str(&body).map_err(|_| "api".to_string())?;
    Ok(providers::model_ids(&list))
}

fn client(read: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(read)
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "network".to_string())
}

/// Stores (or, when empty, removes) the API key in Credential Manager.
#[tauri::command(async)]
pub fn ai_key_set(key: String) -> Result<bool, String> {
    let key = key.trim();
    let store = |r: Result<(), String>| {
        r.map_err(|e| {
            tracing::warn!(target: "ai", "credential store: {e}");
            "keyStore".to_string()
        })
    };
    if key.is_empty() {
        store(astra_platform::secrets::delete_secret(ANTHROPIC_KEY))?;
        crate::settings::keys_changed();
        tracing::info!(target: "ai", "API key removed");
        return Ok(false);
    }
    if key.chars().any(char::is_whitespace) || key.len() < 20 {
        return Err("invalid".into());
    }
    store(astra_platform::secrets::write_secret(ANTHROPIC_KEY, key))?;
    crate::settings::keys_changed();
    tracing::info!(target: "ai", "API key stored");
    Ok(true)
}

/// Sends one message with the files attached to it; the reply arrives as
/// `astra://chat` events for `turn`, which the UI chooses (so no event can
/// arrive before it knows its turn). Async: reading and encoding the files
/// never blocks the UI thread.
#[tauri::command]
pub async fn chat_send(app: AppHandle, text: String, files: Vec<String>, turn: u64) -> Result<u64, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("empty".into());
    }
    if files.len() > ai::MAX_FILES {
        return Err("too-many".into());
    }
    let files: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
    for f in &files {
        if f.is_dir() {
            return Err("unsupported".into());
        }
        if !allowed(f) {
            return Err("not-dropped".into());
        }
    }
    // Which keys are stored (cached; read off the async workers if not yet).
    let keys = tauri::async_runtime::spawn_blocking(crate::settings::ai_keys)
        .await
        .unwrap_or_default();
    let (order, claude_model, web_search) = {
        let ai = core.ai.lock();
        let order = ai.fallback_order(|p| keys.get(p.id()).copied().unwrap_or(false));
        (order, ai.model.clone(), ai.web_search)
    };
    if order.is_empty() {
        return Err("no-key".into());
    }
    let _sending = SENDING.get_or_init(|| tokio::sync::Mutex::new(())).lock().await;
    let c = chat();
    let running = c.task.lock().take();
    if let Some((_, previous)) = running {
        // A new question while the last answer is still coming: that answer stops.
        previous.abort();
        c.conversation.lock().pop_user();
        c.transcript.lock().settle();
    }
    // The files are read and encoded off the async workers and the UI thread.
    let conv_chat = c.clone();
    let names: Vec<String> = files
        .iter()
        .map(|f| f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
        .collect();
    let sent = files.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let refs: Vec<&Path> = sent.iter().map(PathBuf::as_path).collect();
        conv_chat.conversation.lock().push_user(&text, &refs)?;
        conv_chat.transcript.lock().ask(turn, &text, names);
        Ok::<(), String>(())
    })
    .await
    .map_err(|_| "api".to_string())??;
    // A capture is in the conversation now: its file is not needed any more.
    for f in &files {
        discard_capture(f);
    }
    c.last_active.store(now(), Ordering::Relaxed);
    tracing::info!(target: "ai", turn, providers = order.len(), files = files.len(), "chat request");
    let task_chat = c.clone();
    let task = tauri::async_runtime::spawn(async move {
        let result = answer(&app, &task_chat, turn, &order, &claude_model, web_search).await;
        let mut conv = task_chat.conversation.lock();
        match result {
            Ok(Reply { text: reply, cut }) if !reply.trim().is_empty() => {
                conv.push_assistant(&reply);
                // Only what can still be sent is kept.
                conv.compact();
                drop(conv);
                emit(&app, ChatEvent::Done { turn, cut });
            }
            Ok(_) => {
                conv.pop_user();
                drop(conv);
                emit(
                    &app,
                    ChatEvent::Error {
                        turn,
                        message: "empty".into(),
                    },
                );
            }
            Err(message) => {
                conv.pop_user();
                drop(conv);
                tracing::warn!(target: "ai", turn, message, "chat failed");
                emit(&app, ChatEvent::Error { turn, message });
            }
        }
        task_chat.last_active.store(now(), Ordering::Relaxed);
        {
            let mut slot = task_chat.task.lock();
            if slot.as_ref().is_some_and(|(t, _)| *t == turn) {
                slot.take();
            }
        }
        save();
        arm(&app);
    });
    *c.task.lock() = Some((turn, task));
    Ok(turn)
}

/// The Chat feature was switched off: the answer being written stops (no
/// more network). The conversation itself is kept, as when the drop closes.
pub fn stop() {
    let c = chat();
    let running = c.task.lock().take();
    if let Some((_, task)) = running {
        task.abort();
        c.conversation.lock().pop_user();
        c.transcript.lock().settle();
        save();
    }
}

/// What the chat holds now, for a drop that (re)loads: the lines on screen,
/// and the turn of the answer still being written, if one is.
#[derive(Debug, Clone, Serialize)]
pub struct History {
    lines: Vec<Line>,
    turn: Option<u64>,
}

#[tauri::command]
pub fn chat_history() -> History {
    let c = chat();
    let turn = c.task.lock().as_ref().map(|(t, _)| *t);
    let lines = c.transcript.lock().lines().to_vec();
    History { lines, turn }
}

/// A file the user gave the chat.
#[derive(Debug, Clone, Serialize)]
pub struct Attached {
    path: String,
    name: String,
    /// A small picture of a screen capture (`data:` URL), for the field.
    #[serde(skip_serializing_if = "Option::is_none")]
    preview: Option<String>,
}

fn attached(path: &Path, preview: Option<String>) -> Attached {
    Attached {
        path: path.display().to_string(),
        name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        preview,
    }
}

/// The system's Open dialog, over the drop: the files picked may be sent.
#[tauri::command]
pub async fn chat_pick_files(app: AppHandle) -> Result<Vec<Attached>, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    let title = core.catalog.lock().t("chat.pickTitle", &[]);
    let window = app.get_webview_window(surface::LABEL);
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut d = dialog.file().set_title(&title);
        if let Some(w) = window.as_ref() {
            d = d.set_parent(w);
        }
        d.blocking_pick_files()
    })
    .await
    .map_err(|_| "unreadable".to_string())?;
    let paths: Vec<PathBuf> = picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.into_path().ok())
        .filter(|p| p.is_file())
        .collect();
    tracing::info!(target: "ai", files = paths.len(), "files picked for the chat");
    allow_files(&paths);
    Ok(paths.iter().map(|p| attached(p, None)).collect())
}

/// A picture of the monitor the drop is on, without ASTRA, made only now that
/// the user asked. It waits in ASTRA's folder until it is sent or discarded.
#[tauri::command]
pub async fn chat_capture(app: AppHandle) -> Result<Attached, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    if astra_platform::capture::method().is_none() {
        return Err("capture".into());
    }
    let win = app.get_webview_window(surface::LABEL).ok_or("capture")?;
    let monitor = win.current_monitor().ok().flatten().ok_or("capture")?;
    let (pos, size) = (*monitor.position(), *monitor.size());
    let exclude = crate::host::raw_of(&win).unwrap_or(0);
    let dir = captures_dir().ok_or("capture")?.to_path_buf();
    let (path, preview) = tauri::async_runtime::spawn_blocking(move || {
        let shot = astra_platform::capture::screen(pos.x, pos.y, size.width, size.height, exclude)?;
        let image = screenshot::png(&screenshot::shrink(&shot, screenshot::MAX_EDGE))?;
        let small = screenshot::png(&screenshot::shrink(&shot, screenshot::PREVIEW_EDGE))?;
        std::fs::create_dir_all(&dir).map_err(|_| "capture".to_string())?;
        private(&dir, 0o700);
        let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
        let path = dir.join(format!("screenshot {stamp}.png"));
        astra_core::backup::write_atomic(&path, &image).map_err(|_| "capture".to_string())?;
        private(&path, 0o600);
        let preview = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(small)
        );
        Ok::<_, String>((path, preview))
    })
    .await
    .map_err(|_| "capture".to_string())??;
    allow_files(std::slice::from_ref(&path));
    Ok(attached(&path, Some(preview)))
}

/// A file taken out of the field before sending: a capture is deleted.
#[tauri::command]
pub fn chat_discard(path: String) {
    discard_capture(Path::new(&path));
}

/// Deletes `path` if it is one of ASTRA's own captures (never anything else).
fn discard_capture(path: &Path) {
    let Some(dir) = captures_dir() else { return };
    if path.parent() == Some(dir) && path.extension().is_some_and(|e| e == "png") {
        let _ = std::fs::remove_file(path);
        ALLOWED.lock().retain(|p| p != path);
    }
}

/// Asks each AI in turn until one answers (or one fails in a way another
/// would not fix). Returns the whole reply.
async fn answer(
    app: &AppHandle,
    chat: &Chat,
    turn: u64,
    order: &[AiProviderSetting],
    claude_model: &str,
    web_search: bool,
) -> Result<Reply, String> {
    let mut last = String::from("no-key");
    for (i, p) in order.iter().enumerate() {
        let model = if p.id == AiProvider::Anthropic {
            claude_model.to_string()
        } else {
            p.model.clone()
        };
        emit(
            app,
            ChatEvent::Provider {
                turn,
                provider: p.id.id().to_string(),
                model: model.clone(),
            },
        );
        let mut result = attempt(app, chat, turn, p, &model, web_search).await;
        // No model set, or the one set is retired or not free: pick one from
        // the provider's own list (or its suggestion), keep it, and try again.
        if let Err(f) = &result {
            if !f.streamed && p.id != AiProvider::Anthropic && matches!(f.code.as_str(), "model" | "noModel") {
                if let Some(next) = resolve_model(app, p, &model, f.hint.as_deref()).await {
                    emit(
                        app,
                        ChatEvent::Provider {
                            turn,
                            provider: p.id.id().to_string(),
                            model: next.clone(),
                        },
                    );
                    result = attempt(app, chat, turn, p, &next, web_search).await;
                }
            }
        }
        match result {
            Ok(reply) => return Ok(reply),
            Err(f) => {
                tracing::info!(target: "ai", turn, provider = p.id.id(), code = %f.code, streamed = f.streamed, "attempt failed");
                let more = i + 1 < order.len();
                if more && !f.streamed && providers::can_fall_back(&f.code) {
                    emit(
                        app,
                        ChatEvent::Switched {
                            turn,
                            from: p.id.id().to_string(),
                            reason: f.code.clone(),
                        },
                    );
                    last = f.code;
                    continue;
                }
                return Err(f.code);
            }
        }
    }
    Err(last)
}

/// A model for `p` instead of `failed` (none set, retired, not free), saved
/// in Settings so the next question uses it straight away.
async fn resolve_model(app: &AppHandle, p: &AiProviderSetting, failed: &str, hint: Option<&str>) -> Option<String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let ids = list_models(&core, p.id).await.unwrap_or_default();
    let next = providers::pick_model(p.id, &ids, failed, hint)?;
    if next == failed {
        return None;
    }
    let saved = {
        let mut ai = core.ai.lock();
        if let Some(s) = ai.providers.iter_mut().find(|s| s.id == p.id) {
            s.model.clone_from(&next);
        }
        ai.clone()
    };
    if core.save(&saved).is_ok() {
        crate::settings::broadcast(app, &core);
    }
    tracing::info!(target: "ai", provider = p.id.id(), failed, model = %next, "model picked");
    Some(next)
}

/// A whole answer.
struct Reply {
    text: String,
    /// Cut short by the model's length limit.
    cut: bool,
}

/// One AI, one try.
async fn attempt(
    app: &AppHandle,
    chat: &Chat,
    turn: u64,
    p: &AiProviderSetting,
    model: &str,
    web_search: bool,
) -> Result<Reply, Failure> {
    let key = match p.id.key_name() {
        // The secret store can be slow (a locked keyring): off the async workers.
        Some(name) => Some(
            tauri::async_runtime::spawn_blocking(move || astra_platform::secrets::read_secret(name))
                .await
                .ok()
                .flatten()
                .ok_or_else(|| "noKey".to_string())?,
        ),
        None => None,
    };
    if model.is_empty() {
        return Err(String::from("noModel").into());
    }
    let http = client(Duration::from_secs(90))?;
    let request = if p.id == AiProvider::Anthropic {
        let body = chat.conversation.lock().request(model, web_search);
        http.post(ai::ANTHROPIC_ENDPOINT)
            .header("x-api-key", key.unwrap_or_default())
            .header("anthropic-version", ai::ANTHROPIC_VERSION)
            .header("content-type", "application/json")
            .json(&body)
    } else {
        let body = providers::chat_request(&chat.conversation.lock(), model)?;
        let mut req = http
            .post(format!("{}/chat/completions", p.id.base_url(&p.url)))
            .header("content-type", "application/json")
            .json(&body);
        if let Some(k) = key {
            req = req.bearer_auth(k);
        }
        if p.id == AiProvider::Openrouter {
            // OpenRouter's optional attribution headers.
            req = req.header("X-Title", "ASTRA");
        }
        req
    };
    let response = request.send().await.map_err(|e| {
        tracing::warn!(target: "ai", provider = p.id.id(), "network: {e}");
        if p.id.local() { "offline" } else { "network" }.to_string()
    })?;
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        tracing::warn!(target: "ai", provider = p.id.id(), status = status.as_u16(), detail = %ai::error_message(&text), "API error");
        let code = if p.id == AiProvider::Anthropic {
            ai::error_code(status.as_u16(), &text)
        } else {
            providers::error_code(status.as_u16(), &text)
        };
        return Err(Failure {
            code: code.to_string(),
            streamed: false,
            hint: providers::suggested_model(&text),
        });
    }
    if p.id == AiProvider::Anthropic {
        stream(app, turn, response, SseParser::default()).await
    } else {
        stream(app, turn, response, ChatSseParser::default()).await
    }
}

/// Either stream format.
trait Parser {
    fn feed(&mut self, chunk: &str) -> Vec<StreamEvent>;
    fn end(&mut self) -> Vec<StreamEvent>;
}

impl Parser for SseParser {
    fn feed(&mut self, chunk: &str) -> Vec<StreamEvent> {
        self.push(chunk)
    }
    fn end(&mut self) -> Vec<StreamEvent> {
        self.finish()
    }
}

impl Parser for ChatSseParser {
    fn feed(&mut self, chunk: &str) -> Vec<StreamEvent> {
        self.push(chunk)
    }
    fn end(&mut self) -> Vec<StreamEvent> {
        self.finish()
    }
}

/// Streams the reply, emitting text as it arrives. Returns the whole text.
async fn stream<P: Parser>(app: &AppHandle, turn: u64, mut response: reqwest::Response, mut parser: P) -> Result<Reply, Failure> {
    let mut pending: Vec<u8> = Vec::new();
    let mut reply = String::new();
    let mut ended = false;
    loop {
        let events = if ended {
            parser.end()
        } else {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    pending.extend_from_slice(&chunk);
                    let text = ai::take_utf8(&mut pending);
                    parser.feed(&text)
                }
                Ok(None) => {
                    // The server closed: a last frame without its blank line still counts.
                    ended = true;
                    continue;
                }
                Err(e) => {
                    tracing::warn!(target: "ai", "stream: {e}");
                    return Err(Failure {
                        code: "network".into(),
                        streamed: !reply.is_empty(),
                        hint: None,
                    });
                }
            }
        };
        for event in events {
            match event {
                StreamEvent::Text(t) => {
                    reply.push_str(&t);
                    emit(app, ChatEvent::Delta { turn, text: t });
                }
                StreamEvent::Searching => emit(app, ChatEvent::Searching { turn }),
                StreamEvent::Error { code, message } => {
                    tracing::warn!(target: "ai", code, "stream error: {message}");
                    return Err(Failure {
                        code,
                        streamed: !reply.is_empty(),
                        hint: None,
                    });
                }
                StreamEvent::Done(reason) => {
                    if reason.as_deref() == Some("refusal") {
                        return Err(Failure {
                            code: "refusal".into(),
                            streamed: !reply.is_empty(),
                            hint: None,
                        });
                    }
                    return Ok(Reply {
                        cut: ai::truncated(reason.as_deref()),
                        text: reply,
                    });
                }
            }
        }
        if ended {
            return Ok(Reply { text: reply, cut: false });
        }
    }
}

/// Stops the answer being written.
#[tauri::command]
pub fn chat_cancel(app: AppHandle) {
    let c = chat();
    let running = c.task.lock().take();
    if let Some((_, task)) = running {
        task.abort();
        c.conversation.lock().pop_user();
        tracing::info!(target: "ai", "chat cancelled");
        emit(&app, ChatEvent::Done { turn: 0, cut: false });
        c.transcript.lock().settle();
        c.last_active.store(now(), Ordering::Relaxed);
        save();
        arm(&app);
    }
}

/// Ends the conversation: it is forgotten, here and on disk, with the files
/// given to it.
#[tauri::command]
pub fn chat_reset() {
    let c = chat();
    let running = c.task.lock().take();
    if let Some((_, task)) = running {
        task.abort();
    }
    if let Some(t) = c.timer.lock().take() {
        t.abort();
    }
    c.conversation.lock().clear();
    c.transcript.lock().clear();
    ALLOWED.lock().clear();
    if let Some(dir) = captures_dir() {
        let _ = std::fs::remove_dir_all(dir);
    }
    save();
    tracing::info!(target: "ai", "chat ended");
}

/// Lets the drop take the keyboard (typing a question) or gives it back.
#[tauri::command]
pub fn surface_set_focusable(app: AppHandle, focusable: bool) {
    if let Some(w) = app.get_webview_window(surface::LABEL) {
        crate::host::set_focusable(&w, focusable);
        if focusable {
            // Tauri also hands the keyboard to the webview inside the window.
            let _ = w.set_focus();
        }
    }
}
