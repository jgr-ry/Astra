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
//!
//! The AI may also ask to act on the computer (ADR 0014): each tool call is
//! run by `crate::actions` (after the user allows it) and its result sent
//! back, until the AI answers in words — a few rounds at most.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use astra_core::actions::{self as acts, ActionView};
use astra_core::ai::{self, Conversation, SseParser, StreamEvent, ANTHROPIC_KEY};
use astra_core::ai_providers::{self as providers, AiProvider, ChatSseParser};
use astra_core::chat::{self as saved, Chip, Line, SavedChat, Transcript};
use astra_core::config::AiProviderSetting;
use astra_core::screenshot;
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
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
    /// An action the AI asked for: waiting for the user, running, done…
    Action {
        turn: u64,
        action: ActionView,
    },
    /// The model answering cannot use ASTRA's actions.
    NoActions {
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
/// The turn of the last question said to «Oye ASTRA» (0: none): its harmless
/// actions run without a card (`ActionsConfig::asks`).
static SPOKEN: AtomicU64 = AtomicU64::new(0);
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
    {
        let mut d = ALLOWED.lock();
        d.extend(paths.iter().cloned());
        let extra = d.len().saturating_sub(32);
        d.drain(..extra);
    }
    // The AI may open them again, or show them in their folder.
    crate::actions::know(paths);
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
            ChatEvent::Action { turn, action } => t.action(*turn, action),
            ChatEvent::NoActions { turn } => t.no_actions(*turn),
            ChatEvent::Cleared { .. } => {}
        }
    }
    let _ = app.emit_to(surface::LABEL, "astra://chat", e);
}

/// An action's card, new or changed.
pub fn emit_action(app: &AppHandle, turn: u64, view: &ActionView) {
    emit(
        app,
        ChatEvent::Action {
            turn,
            action: view.clone(),
        },
    );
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
    crate::setup::not_gated()?;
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
    crate::setup::not_gated()?;
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let p = AiProvider::parse(&provider).ok_or_else(|| "invalid".to_string())?;
    list_models(&core, p).await
}

/// The provider's chat models (not its speech, image or embedding ones).
async fn list_models(core: &AppCore, p: AiProvider) -> Result<Vec<String>, String> {
    let ids = all_models(core, p).await?;
    let chat: Vec<String> = ids.iter().filter(|m| providers::chat_model(p, m)).cloned().collect();
    Ok(if chat.is_empty() { ids } else { chat })
}

async fn all_models(core: &AppCore, p: AiProvider) -> Result<Vec<String>, String> {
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
    crate::setup::not_gated()?;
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

/// Who to ask, in order (the chosen AI first unless `first` names another),
/// with Claude's model and whether it may search the web.
async fn plan(core: &AppCore, first: Option<AiProvider>) -> Result<(Vec<AiProviderSetting>, String, bool), String> {
    // Which keys are stored (cached; read off the async workers if not yet).
    let keys = tauri::async_runtime::spawn_blocking(crate::settings::ai_keys)
        .await
        .unwrap_or_default();
    let ai = core.ai.lock().clone();
    let has = |p: AiProvider| keys.get(p.id()).copied().unwrap_or(false);
    let mut order = ai.fallback_order(has);
    if let Some(f) = first {
        // Asked again of another AI: that one first (if it can answer at all), the rest after.
        let setting = ai.providers.iter().find(|s| s.id == f).cloned().ok_or("invalid")?;
        if f.key_name().is_some() && !has(f) {
            return Err("no-key".into());
        }
        order.retain(|s| s.id != f);
        order.insert(0, setting);
    }
    if order.is_empty() {
        return Err("no-key".into());
    }
    Ok((order, ai.model.clone(), ai.web_search))
}

/// The answer being written stops; its turn is taken back.
fn stop_running(c: &Chat) {
    let running = c.task.lock().take();
    if let Some((_, previous)) = running {
        previous.abort();
        crate::actions::cancel_all();
        c.conversation.lock().pop_user();
        c.transcript.lock().settle();
    }
}

/// Starts writing the answer to the last question of the conversation.
fn start(app: AppHandle, c: Arc<Chat>, turn: u64, order: Vec<AiProviderSetting>, claude_model: String, web_search: bool) {
    c.last_active.store(now(), Ordering::Relaxed);
    let task_chat = c.clone();
    // The slot is held while the task is spawned and stored: a task that
    // fails at once (no key) clears its slot at the end, and must find
    // itself there — a finished task stored afterwards would read as an
    // answer still being written.
    let mut slot = c.task.lock();
    let task = tauri::async_runtime::spawn(async move {
        let result = answer(&app, &task_chat, turn, &order, &claude_model, web_search).await;
        match result {
            Ok(Finished { cut, said: true }) => {
                // Only what can still be sent is kept.
                task_chat.conversation.lock().compact();
                emit(&app, ChatEvent::Done { turn, cut });
            }
            Ok(_) => {
                task_chat.conversation.lock().pop_user();
                emit(
                    &app,
                    ChatEvent::Error {
                        turn,
                        message: "empty".into(),
                    },
                );
            }
            Err(message) => {
                task_chat.conversation.lock().pop_user();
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
    *slot = Some((turn, task));
}

/// Sends one message with the files attached to it; the reply arrives as
/// `astra://chat` events for `turn`, which the UI chooses (so no event can
/// arrive before it knows its turn). Async: reading and encoding the files
/// never blocks the UI thread. `spoken`: said to «Oye ASTRA» (the island
/// asks, with no file).
#[tauri::command]
pub async fn chat_send(app: AppHandle, text: String, files: Vec<String>, turn: u64, spoken: Option<bool>) -> Result<u64, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    let spoken = spoken == Some(true) && files.is_empty();
    SPOKEN.store(if spoken { turn } else { 0 }, Ordering::SeqCst);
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
    let (order, claude_model, web_search) = plan(&core, None).await?;
    let _sending = SENDING.get_or_init(|| tokio::sync::Mutex::new(())).lock().await;
    let c = chat();
    // A new question while the last answer is still coming: that answer stops.
    stop_running(&c);
    // The files are read and encoded off the async workers and the UI thread.
    let conv_chat = c.clone();
    let sent = files.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let refs: Vec<&Path> = sent.iter().map(PathBuf::as_path).collect();
        let chips: Vec<Chip> = sent.iter().map(|f| chip(f)).collect();
        // Read and encoded before taking the conversation's lock: the UI
        // thread (a settings change) may be waiting on it meanwhile.
        let message = Conversation::user_message(&text, &refs)?;
        conv_chat.conversation.lock().push_user_message(message);
        conv_chat.transcript.lock().ask(turn, &text, chips);
        Ok::<(), String>(())
    })
    .await
    .map_err(|_| "api".to_string())??;
    // A capture is in the conversation now: its file is not needed any more.
    for f in &files {
        discard_capture(f);
    }
    tracing::info!(target: "ai", turn, providers = order.len(), files = files.len(), "chat request");
    start(app, c, turn, order, claude_model, web_search);
    Ok(turn)
}

/// Asks the AI about text selected in another app (selection.rs): the
/// palette's action (`instruction`: "Summarise this text.", or the user's own
/// question) with the whole text. The chat shows the instruction under the
/// start of the text; the answer uses no action and no web search, whatever
/// the text says.
#[tauri::command]
pub async fn chat_ask_selection(app: AppHandle, id: u64, instruction: String, turn: u64) -> Result<u64, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    let instruction = instruction.trim().to_string();
    if instruction.is_empty() {
        return Err("empty".into());
    }
    let text = crate::selection::text_of(id).ok_or("gone")?;
    let (order, claude_model, _) = plan(&core, None).await?;
    let _sending = SENDING.get_or_init(|| tokio::sync::Mutex::new(())).lock().await;
    let c = chat();
    stop_running(&c);
    let quote = crate::selection::preview(&text);
    c.conversation
        .lock()
        .push_user_message(Conversation::user_message_about(&text, &instruction));
    c.transcript.lock().ask_about(turn, &instruction, &quote, id);
    tracing::info!(target: "ai", turn, providers = order.len(), chars = text.chars().count(), "chat request about a selection");
    start(app, c, turn, order, claude_model, false);
    Ok(turn)
}

/// The finished answer to the last question when it was about selection
/// `id` (selection.rs pastes it back over that selection).
pub fn answer_about(id: u64) -> Option<String> {
    chat().transcript.lock().answer_about(id).map(str::to_string)
}

/// Asks the last question again — of the same AIs, or of `provider` first.
#[tauri::command]
pub async fn chat_retry(app: AppHandle, turn: u64, provider: Option<String>) -> Result<u64, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    let first = match provider {
        Some(p) => Some(AiProvider::parse(&p).ok_or("invalid")?),
        None => None,
    };
    let (order, claude_model, web_search) = plan(&core, first).await?;
    let _sending = SENDING.get_or_init(|| tokio::sync::Mutex::new(())).lock().await;
    let c = chat();
    stop_running(&c);
    // The question on screen must be the one asked again.
    let shown = c
        .transcript
        .lock()
        .lines()
        .iter()
        .rev()
        .find(|l| l.role == saved::Role::User)
        .map(|l| l.text.clone());
    if shown.is_none() || c.conversation.lock().last_question() != shown {
        return Err("nothing".into());
    }
    if !c.conversation.lock().reopen_last() || !c.transcript.lock().retry(turn) {
        return Err("nothing".into());
    }
    tracing::info!(target: "ai", turn, first = first.map(AiProvider::id), "chat asked again");
    start(app, c, turn, order, claude_model, web_search);
    Ok(turn)
}

/// The last question with new words (its files stay), answered again.
#[tauri::command]
pub async fn chat_edit(app: AppHandle, text: String, turn: u64) -> Result<u64, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("empty".into());
    }
    let (order, claude_model, web_search) = plan(&core, None).await?;
    let _sending = SENDING.get_or_init(|| tokio::sync::Mutex::new(())).lock().await;
    let c = chat();
    stop_running(&c);
    let shown = c
        .transcript
        .lock()
        .lines()
        .iter()
        .rev()
        .find(|l| l.role == saved::Role::User)
        .map(|l| l.text.clone());
    if shown.is_none() || c.conversation.lock().last_question() != shown {
        return Err("nothing".into());
    }
    if !c.conversation.lock().edit_last(&text) || !c.transcript.lock().edit(turn, &text) {
        return Err("nothing".into());
    }
    tracing::info!(target: "ai", turn, "chat question edited");
    start(app, c, turn, order, claude_model, web_search);
    Ok(turn)
}

/// The Chat feature was switched off: the answer being written stops (no
/// more network). The conversation itself is kept, as when the drop closes.
pub fn stop() {
    let c = chat();
    if c.task.lock().is_some() {
        stop_running(&c);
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

/// A file given to (or dragged over) the chat, as the field shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attached {
    path: String,
    name: String,
    /// `image`, `pdf`, `text`, `screen` or `other`.
    kind: String,
    /// Bytes (0 for a folder).
    size: u64,
    /// Why it cannot go (`unsupported`, `too-large`), known before sending.
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
    /// A small picture of an image or a capture (`data:` URL).
    #[serde(skip_serializing_if = "Option::is_none")]
    preview: Option<String>,
}

/// Field previews and the conversation's chips (smaller: they are kept).
const FIELD_PREVIEW: u32 = 96;
const CHIP_PREVIEW: u32 = 56;

fn is_capture(path: &Path) -> bool {
    captures_dir().is_some_and(|d| path.parent() == Some(d))
}

fn png_url(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// What a file is, how large, whether it can go, and a small picture of an
/// image. Reads only the image's pixels for the picture (blocking).
fn describe(path: &Path, preview: u32) -> Attached {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let meta = std::fs::metadata(path).ok();
    let dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
    let size = meta.as_ref().filter(|m| m.is_file()).map_or(0, std::fs::Metadata::len);
    let kind = if is_capture(path) {
        "screen"
    } else if dir {
        "folder"
    } else {
        ai::attachment_kind(&name)
    };
    let problem = if meta.is_none() {
        Some("unreadable")
    } else {
        ai::attachment_problem(&name, size, dir)
    };
    let picture = (problem.is_none() && matches!(kind, "image" | "screen"))
        .then(|| astra_platform::desktop::thumbnail(path, preview))
        .flatten()
        .map(|b| png_url(&b));
    Attached {
        path: path.display().to_string(),
        name,
        kind: kind.to_string(),
        size,
        problem: problem.map(str::to_string),
        preview: picture,
    }
}

/// A sent file as the conversation shows it.
fn chip(path: &Path) -> Chip {
    let a = describe(path, CHIP_PREVIEW);
    Chip {
        name: a.name,
        kind: a.kind,
        preview: a.preview,
    }
}

/// The files given to the chat, described for the field (kind, size, picture).
/// Only files the user really gave it.
#[tauri::command]
pub async fn chat_describe(paths: Vec<String>) -> Vec<Attached> {
    let paths: Vec<PathBuf> = paths
        .into_iter()
        .take(ai::MAX_FILES * 2)
        .map(PathBuf::from)
        .filter(|p| allowed(p))
        .collect();
    tauri::async_runtime::spawn_blocking(move || paths.iter().map(|p| describe(p, FIELD_PREVIEW)).collect())
        .await
        .unwrap_or_default()
}

/// Files are being dragged over the drop: what they are, before they are dropped.
pub fn preview_drag(app: &AppHandle, paths: &[PathBuf]) {
    let paths: Vec<PathBuf> = paths.iter().take(8).cloned().collect();
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let files: Vec<Attached> = paths.iter().map(|p| describe(p, FIELD_PREVIEW)).collect();
        let _ = app.emit_to(surface::LABEL, "astra://drag-files", files);
    });
}

/// A file a search found, added to the field by the user (a click on it).
#[tauri::command]
pub async fn chat_attach_found(path: String) -> Result<Attached, String> {
    let path = PathBuf::from(path);
    if !crate::actions::is_known(&path) || !path.is_file() {
        return Err("notAllowed".into());
    }
    allow_files(std::slice::from_ref(&path));
    tauri::async_runtime::spawn_blocking(move || describe(&path, FIELD_PREVIEW))
        .await
        .map_err(|_| "unreadable".to_string())
}

/// Copies text from the chat (an answer, a block of code) to the clipboard.
#[tauri::command]
pub async fn chat_copy(app: AppHandle, text: String) -> Result<bool, String> {
    if text.len() > 1_000_000 {
        return Err("too-large".into());
    }
    crate::input::write_text(&app, text).await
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
    tauri::async_runtime::spawn_blocking(move || paths.iter().map(|p| describe(p, FIELD_PREVIEW)).collect())
        .await
        .map_err(|_| "unreadable".to_string())
}

/// A picture of a monitor without ASTRA, as PNG (scaled for the AI), and a
/// small one: the one the drop is on, or (`at_cursor`) the one under the
/// pointer. Only when the user asked (the capture button, «¿Qué hay en
/// pantalla?», or an action they allowed).
async fn capture_screen(app: &AppHandle, at_cursor: bool) -> Result<(Vec<u8>, Vec<u8>), String> {
    if astra_platform::capture::method().is_none() {
        return Err("capture".into());
    }
    let win = app.get_webview_window(surface::LABEL).ok_or("capture")?;
    let under = at_cursor
        .then(astra_platform::cursor)
        .flatten()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten());
    let monitor = match under {
        Some(m) => m,
        None => win.current_monitor().ok().flatten().ok_or("capture")?,
    };
    let (pos, size) = (*monitor.position(), *monitor.size());
    let exclude = crate::host::raw_of(&win).unwrap_or(0);
    tauri::async_runtime::spawn_blocking(move || {
        let shot = astra_platform::capture::screen(pos.x, pos.y, size.width, size.height, exclude)?;
        let image = screenshot::png(&screenshot::shrink(&shot, screenshot::MAX_EDGE))?;
        let small = screenshot::png(&screenshot::shrink(&shot, screenshot::PREVIEW_EDGE))?;
        Ok::<_, String>((image, small))
    })
    .await
    .map_err(|_| "capture".to_string())?
}

/// The screen for an action the user allowed (ASTRA left out by the system).
pub async fn screen_png(app: &AppHandle) -> Result<Vec<u8>, String> {
    capture_screen(app, false).await.map(|(image, _)| image)
}

/// A capture kept in ASTRA's folder until it is sent or discarded, and
/// allowed to go with a question.
async fn capture_file(app: &AppHandle, at_cursor: bool) -> Result<Attached, String> {
    let (image, small) = capture_screen(app, at_cursor).await?;
    let dir = captures_dir().ok_or("capture")?.to_path_buf();
    let path = tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&dir).map_err(|_| "capture".to_string())?;
        private(&dir, 0o700);
        let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
        let path = dir.join(format!("screenshot {stamp}.png"));
        astra_core::backup::write_atomic(&path, &image).map_err(|_| "capture".to_string())?;
        private(&path, 0o600);
        Ok::<_, String>(path)
    })
    .await
    .map_err(|_| "capture".to_string())??;
    allow_files(std::slice::from_ref(&path));
    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
    Ok(Attached {
        name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        path: path.display().to_string(),
        kind: "screen".into(),
        size,
        problem: None,
        preview: Some(png_url(&small)),
    })
}

/// A picture of the monitor the drop is on, without ASTRA, made only now that
/// the user asked. It waits in ASTRA's folder until it is sent or discarded.
#[tauri::command]
pub async fn chat_capture(app: AppHandle) -> Result<Attached, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    capture_file(&app, false).await
}

/// «¿Qué hay en pantalla?»: the capture, and what is in front to pick the
/// question by.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenLook {
    file: Attached,
    context: astra_core::voice::ScreenContext,
}

/// «¿Qué hay en pantalla?» (its shortcut, the palette, or by voice): the
/// monitor under the pointer, without ASTRA, for the chat's field. Never
/// sent from here: it goes to the AI the user chose only with a question
/// (sent by the user, or the one they just said aloud).
#[tauri::command]
pub async fn screen_look(app: AppHandle) -> Result<ScreenLook, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    {
        let f = core.features.lock();
        if !(f.chat && f.screen_look) {
            return Err("disabled".into());
        }
    }
    let front = tauri::async_runtime::spawn_blocking(astra_platform::speech::front_window)
        .await
        .ok()
        .flatten();
    let context = front
        .filter(|f| !f.own)
        .map_or(astra_core::voice::ScreenContext::General, |f| {
            astra_core::voice::screen_context(&f.exe, &f.title, &f.class)
        });
    let file = capture_file(&app, true).await?;
    tracing::info!(target: "ai", ?context, "screen captured for the chat");
    Ok(ScreenLook { file, context })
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

/// How an answer ended: cut short, and whether it said (or did) anything.
struct Finished {
    cut: bool,
    said: bool,
}

/// How long to wait before asking a busy AI once more.
const OVERLOADED_WAIT: Duration = Duration::from_millis(2500);

/// Models that said they cannot call tools (asked again without them).
static NO_TOOLS: Mutex<Vec<(AiProvider, String)>> = Mutex::new(Vec::new());

fn tools_refused(p: AiProvider, model: &str) -> bool {
    NO_TOOLS.lock().iter().any(|(q, m)| *q == p && m == model)
}

/// Asks each AI in turn until one answers (or one fails in a way another
/// would not fix). The AI may call ASTRA's actions on the way: each is run
/// (once the user allows it) and its result sent back, until it answers.
/// The conversation holds the whole turn afterwards.
async fn answer(
    app: &AppHandle,
    chat: &Chat,
    turn: u64,
    order: &[AiProviderSetting],
    claude_model: &str,
    web_search: bool,
) -> Result<Finished, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    // About text selected in another app: words to work on, never orders. No
    // action may be called and the web is not searched; the actions are still
    // described only when earlier turns used them (a request with their calls
    // but not their description is refused), with none allowed to be chosen.
    let about_selection = chat.transcript.lock().last_is_about_selection();
    let kinds = if about_selection && !chat.conversation.lock().uses_tools() {
        Vec::new()
    } else {
        crate::actions::offered(&core)
    };
    let web_search = web_search && !about_selection;
    let specs = acts::specs(&kinds);
    let mut last = String::from("no-key");
    for (i, p) in order.iter().enumerate() {
        let mut model = if p.id == AiProvider::Anthropic {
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
        let mut said = false;
        let mut done_actions = 0usize;
        let mut round = 0usize;
        let mut use_tools = !specs.is_empty() && !tools_refused(p.id, &model);
        let described: Vec<Value> = if p.id == AiProvider::Anthropic {
            acts::anthropic_tools(&specs)
        } else {
            acts::function_tools(&specs)
        };
        let outcome: Result<Finished, Failure> = loop {
            let mut tools: &[Value] = if use_tools { &described } else { &[] };
            let mut result = attempt(app, chat, turn, p, &model, Use::new(web_search, tools, about_selection)).await;
            // Busy for a moment ("high demand", 503/529): once more after a breath,
            // before trying the next AI (or, after an action, before giving up).
            if matches!(&result, Err(f) if !f.streamed && f.code == "overloaded") {
                tracing::info!(target: "ai", provider = p.id.id(), round, "busy: asking once more");
                tokio::time::sleep(OVERLOADED_WAIT).await;
                result = attempt(app, chat, turn, p, &model, Use::new(web_search, tools, about_selection)).await;
            }
            // Two things put right here, once each and in either order: the
            // model picked for a provider without one may itself be one that
            // cannot call tools.
            let mut picked = false;
            loop {
                let (code, hint) = match &result {
                    Err(f) if round == 0 && !f.streamed => (f.code.clone(), f.hint.clone()),
                    _ => break,
                };
                if code == "noTools" && use_tools {
                    // The model cannot call tools: the same question without them.
                    tracing::info!(target: "ai", provider = p.id.id(), model, "model cannot use actions");
                    NO_TOOLS.lock().push((p.id, model.clone()));
                    use_tools = false;
                    emit(app, ChatEvent::NoActions { turn });
                } else if !picked && p.id != AiProvider::Anthropic && matches!(code.as_str(), "model" | "noModel") {
                    // No model set, or the one set is retired or not free: pick one from
                    // the provider's own list (or its suggestion), keep it, and try again.
                    picked = true;
                    let Some(next) = resolve_model(app, p, &model, hint.as_deref()).await else {
                        break;
                    };
                    model = next;
                    use_tools = !specs.is_empty() && !tools_refused(p.id, &model);
                    emit(
                        app,
                        ChatEvent::Provider {
                            turn,
                            provider: p.id.id().to_string(),
                            model: model.clone(),
                        },
                    );
                } else {
                    break;
                }
                tools = if use_tools { &described } else { &[] };
                result = attempt(app, chat, turn, p, &model, Use::new(web_search, tools, about_selection)).await;
            }
            let reply = match result {
                Ok(reply) => reply,
                // After an action, another AI must not start over: the turn fails here.
                Err(mut f) => {
                    if round > 0 {
                        f.streamed = true;
                    }
                    break Err(f);
                }
            };
            said |= !reply.text.trim().is_empty();
            let calls: Vec<Value> = ai::tool_calls(&reply.content).into_iter().cloned().collect();
            if about_selection && !calls.is_empty() {
                // It asked for an action anyway: none runs. What it said stays,
                // without the calls (which would need their results).
                tracing::info!(target: "ai", turn, calls = calls.len(), "actions refused: a question about a selection");
                if !reply.text.trim().is_empty() {
                    chat.conversation.lock().push_assistant(&reply.text);
                }
                break Ok(Finished { cut: reply.cut, said });
            }
            let paused = reply.stop.as_deref() == Some("pause_turn");
            if calls.is_empty() && !paused {
                let mut conv = chat.conversation.lock();
                if reply.content.is_empty() {
                    if !reply.text.trim().is_empty() {
                        conv.push_assistant(&reply.text);
                    }
                } else {
                    conv.push_assistant_blocks(reply.content);
                }
                break Ok(Finished { cut: reply.cut, said });
            }
            chat.conversation.lock().push_assistant_blocks(reply.content);
            round += 1;
            if calls.is_empty() {
                // A long web search paused the turn: carry on where it stopped.
                if round >= acts::MAX_ROUNDS {
                    break Ok(Finished { cut: true, said });
                }
                continue;
            }
            let to = crate::actions::For {
                app,
                turn,
                provider: p.id,
                spoken: turn != 0 && SPOKEN.load(Ordering::SeqCst) == turn,
            };
            let mut results: Vec<Value> = Vec::new();
            let mut extra: Vec<Value> = Vec::new();
            for call in &calls {
                if done_actions >= acts::MAX_ACTIONS || round > acts::MAX_ROUNDS {
                    let id = call.get("id").and_then(Value::as_str).unwrap_or("call");
                    results.push(ai::tool_result(
                        id,
                        Value::String(acts::result_text(&serde_json::json!({
                            "error": "limit",
                            "message": "No more actions in this answer: tell the user what was done and what is left."
                        }))),
                        true,
                    ));
                    continue;
                }
                done_actions += 1;
                let outcome = crate::actions::run(&to, call).await;
                results.push(outcome.result);
                extra.extend(outcome.extra);
            }
            said = true;
            results.extend(extra);
            chat.conversation.lock().push_tool_results(results);
            if round > acts::MAX_ROUNDS + 1 {
                // It kept calling after being told to stop: the turn ends here.
                chat.conversation
                    .lock()
                    .push_assistant("(Stopped: too many actions in one answer.)");
                break Ok(Finished { cut: true, said });
            }
        };
        match outcome {
            Ok(f) => return Ok(f),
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
    let saved = crate::settings::modify(&core, &core.ai, |ai| match ai.providers.iter_mut().find(|s| s.id == p.id) {
        Some(s) => {
            s.model.clone_from(&next);
            true
        }
        None => false,
    });
    if matches!(saved, Ok(Some(_))) {
        crate::settings::broadcast(app, &core);
    }
    tracing::info!(target: "ai", provider = p.id.id(), failed, model = %next, "model picked");
    Some(next)
}

/// One round of an answer: its text, its content blocks (with any tool
/// calls), and why it stopped.
struct Reply {
    text: String,
    /// Cut short by the model's length limit.
    cut: bool,
    content: Vec<Value>,
    stop: Option<String>,
}

/// What one try may use besides the conversation.
struct Use<'a> {
    web_search: bool,
    /// The actions it may call, in its own format.
    tools: &'a [Value],
    /// The actions are described but none may be chosen (a question about a selection).
    no_calls: bool,
}

impl<'a> Use<'a> {
    fn new(web_search: bool, tools: &'a [Value], no_calls: bool) -> Self {
        Use {
            web_search,
            tools,
            no_calls,
        }
    }
}

/// The provider's key, read from the secret store just before the request
/// (None for the local ones that need none).
async fn key_for(p: &AiProviderSetting) -> Result<Option<String>, Failure> {
    match p.id.key_name() {
        // The secret store can be slow (a locked keyring): off the async workers.
        Some(name) => Ok(Some(
            tauri::async_runtime::spawn_blocking(move || astra_platform::secrets::read_secret(name))
                .await
                .ok()
                .flatten()
                .ok_or_else(|| "noKey".to_string())?,
        )),
        None => Ok(None),
    }
}

/// Sends `body` (in the provider's own format) to `p`, and reads its
/// answer as it streams in (`on`: each piece of text, a web search).
async fn post<F: FnMut(Piece<'_>) + Send>(
    p: &AiProviderSetting,
    key: Option<String>,
    body: &Value,
    on: F,
) -> Result<Reply, Failure> {
    let http = client(Duration::from_secs(90))?;
    let request = if p.id == AiProvider::Anthropic {
        http.post(ai::ANTHROPIC_ENDPOINT)
            .header("x-api-key", key.unwrap_or_default())
            .header("anthropic-version", ai::ANTHROPIC_VERSION)
            .header("content-type", "application/json")
            .json(body)
    } else {
        let mut req = http
            .post(format!("{}/chat/completions", p.id.base_url(&p.url)))
            .header("content-type", "application/json")
            .json(body);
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
        stream(response, SseParser::default(), on).await
    } else {
        stream(response, ChatSseParser::default(), on).await
    }
}

/// One AI, one try.
async fn attempt(
    app: &AppHandle,
    chat: &Chat,
    turn: u64,
    p: &AiProviderSetting,
    model: &str,
    with: Use<'_>,
) -> Result<Reply, Failure> {
    let Use {
        web_search,
        tools,
        no_calls,
    } = with;
    let key = key_for(p).await?;
    if model.is_empty() {
        return Err(String::from("noModel").into());
    }
    let body = if p.id == AiProvider::Anthropic {
        let mut body = chat.conversation.lock().request(model, web_search, tools);
        if no_calls && body.get("tools").is_some() {
            body["tool_choice"] = serde_json::json!({ "type": "none" });
        }
        body
    } else {
        let mut body = providers::chat_request(&chat.conversation.lock(), model, p.id, tools)?;
        if no_calls && !tools.is_empty() {
            body["tool_choice"] = serde_json::json!("none");
        }
        body
    };
    post(p, key, &body, |piece| match piece {
        Piece::Text(text) => emit(
            app,
            ChatEvent::Delta {
                turn,
                text: text.to_string(),
            },
        ),
        Piece::Searching => emit(app, ChatEvent::Searching { turn }),
    })
    .await
}

/// An answer to one question asked outside the conversation (`ask_once`).
pub struct OnceAnswer {
    /// The AI that answered (its id: "anthropic", "openai"…).
    pub provider: String,
    /// Cut short by the model's length limit.
    pub cut: bool,
}

/// The most an answer to `ask_once` may be (tokens): a summary.
const ONCE_MAX_TOKENS: u32 = 700;

/// One question outside the chat (a summary of the notifications): with the
/// chat's AIs in the user's order (the next one when one is out of credit or
/// unreachable before writing anything), its own
/// system prompt, no actions and no web search. Nothing is kept: not in the
/// conversation, not on disk. `on_text`: each piece as it streams in.
pub async fn ask_once(
    app: &AppHandle,
    system: &str,
    question: &str,
    mut on_text: impl FnMut(&str) + Send,
) -> Result<OnceAnswer, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    let (order, claude_model, _) = plan(&core, None).await?;
    let mut conv = Conversation::default();
    conv.push_user_message(serde_json::json!({ "role": "user", "content": question }));
    let mut last = String::from("no-key");
    for (i, p) in order.iter().enumerate() {
        let model = if p.id == AiProvider::Anthropic {
            claude_model.clone()
        } else {
            p.model.clone()
        };
        let mut tries = 0;
        let result = loop {
            tries += 1;
            let r = once_attempt(p, &model, &conv, system, &mut on_text).await;
            // Busy for a moment: once more after a breath.
            if tries == 1 && matches!(&r, Err(f) if !f.streamed && f.code == "overloaded") {
                tokio::time::sleep(OVERLOADED_WAIT).await;
                continue;
            }
            break r;
        };
        match result {
            Ok(r) if r.text.trim().is_empty() => return Err("empty".into()),
            Ok(r) => {
                return Ok(OnceAnswer {
                    provider: p.id.id().to_string(),
                    cut: r.cut,
                })
            }
            Err(f) => {
                tracing::info!(target: "ai", provider = p.id.id(), code = %f.code, streamed = f.streamed, "one-off question failed");
                if i + 1 < order.len() && !f.streamed && providers::can_fall_back(&f.code) {
                    last = f.code;
                    continue;
                }
                return Err(f.code);
            }
        }
    }
    Err(last)
}

async fn once_attempt(
    p: &AiProviderSetting,
    model: &str,
    conv: &Conversation,
    system: &str,
    on_text: &mut (impl FnMut(&str) + Send),
) -> Result<Reply, Failure> {
    let key = key_for(p).await?;
    if model.is_empty() {
        return Err(String::from("model").into());
    }
    let body = if p.id == AiProvider::Anthropic {
        let mut body = conv.request(model, false, &[]);
        body["system"] = Value::String(system.to_string());
        body["max_tokens"] = ONCE_MAX_TOKENS.into();
        body
    } else {
        let mut body = providers::chat_request(conv, model, p.id, &[])?;
        // The chat's system prompt is the first message: this question's own instead.
        if let Some(first) = body.get_mut("messages").and_then(|m| m.get_mut(0)) {
            first["content"] = Value::String(system.to_string());
        }
        body
    };
    post(p, key, &body, |piece| {
        if let Piece::Text(t) = piece {
            on_text(t);
        }
    })
    .await
}

/// What streams in: a piece of the answer's text, or a web search starting.
enum Piece<'a> {
    Text(&'a str),
    Searching,
}

/// Either stream format.
trait Parser {
    fn feed(&mut self, chunk: &str) -> Vec<StreamEvent>;
    fn end(&mut self) -> Vec<StreamEvent>;
    fn content(&mut self) -> Vec<Value>;
}

impl Parser for SseParser {
    fn feed(&mut self, chunk: &str) -> Vec<StreamEvent> {
        self.push(chunk)
    }
    fn end(&mut self) -> Vec<StreamEvent> {
        self.finish()
    }
    fn content(&mut self) -> Vec<Value> {
        self.take_content()
    }
}

impl Parser for ChatSseParser {
    fn feed(&mut self, chunk: &str) -> Vec<StreamEvent> {
        self.push(chunk)
    }
    fn end(&mut self) -> Vec<StreamEvent> {
        self.finish()
    }
    fn content(&mut self) -> Vec<Value> {
        self.take_content()
    }
}

/// Streams the reply, telling `on` each piece as it arrives. Returns the whole round.
async fn stream<P: Parser, F: FnMut(Piece<'_>)>(
    mut response: reqwest::Response,
    mut parser: P,
    mut on: F,
) -> Result<Reply, Failure> {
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
                    on(Piece::Text(&t));
                }
                StreamEvent::Searching => on(Piece::Searching),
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
                        content: parser.content(),
                        stop: reason,
                    });
                }
            }
        }
        if ended {
            return Ok(Reply {
                text: reply,
                cut: false,
                content: parser.content(),
                stop: None,
            });
        }
    }
}

/// Stops the answer being written — `turn`'s only, when given: a stop that
/// arrives late must not take down the answer to the next question.
#[tauri::command]
pub fn chat_cancel(app: AppHandle, turn: Option<u64>) {
    let c = chat();
    let running = {
        let mut slot = c.task.lock();
        if turn.is_some_and(|t| slot.as_ref().is_some_and(|(running, _)| *running != t)) {
            return;
        }
        slot.take()
    };
    if let Some((stopped, task)) = running {
        task.abort();
        crate::actions::cancel_all();
        c.conversation.lock().pop_user();
        tracing::info!(target: "ai", "chat cancelled");
        emit(
            &app,
            ChatEvent::Done {
                turn: stopped,
                cut: false,
            },
        );
        c.transcript.lock().settle();
        c.last_active.store(now(), Ordering::Relaxed);
        save();
        arm(&app);
    }
}

/// Ends the conversation: it is forgotten, here and on disk, with the files
/// given to it and those its searches found.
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
    crate::actions::forget();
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
