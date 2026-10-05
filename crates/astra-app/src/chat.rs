//! The assistant in the drop: one conversation, streamed into the panel as it
//! is written, with Claude or another AI the user set up (OpenAI, Gemini,
//! OpenRouter, Ollama, LM Studio). When the AI asked first is out of tokens or
//! credit, busy or unreachable — before it has written anything — the next one
//! in the user's order answers instead, and the panel says so.
//!
//! Everything happens here, not in the UI: API keys are read from Credential
//! Manager just before each request and never cross to the UI, and file bytes
//! never cross the IPC boundary either (the UI only names the file).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use astra_core::ai::{self, ChatContext, Conversation, SseParser, StreamEvent, ANTHROPIC_KEY};
use astra_core::ai_providers::{self as providers, AiProvider, ChatSseParser};
use astra_core::config::AiProviderSetting;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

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
}

/// A failed attempt: its code, and whether any text had already been shown
/// (then trying another AI would mix two answers).
struct Failure {
    code: String,
    streamed: bool,
}

impl From<String> for Failure {
    fn from(code: String) -> Self {
        Failure { code, streamed: false }
    }
}

#[derive(Default)]
struct Chat {
    conversation: Mutex<Conversation>,
    /// The answer being written, with its turn.
    task: Mutex<Option<(u64, tauri::async_runtime::JoinHandle<()>)>>,
}

static CHAT: OnceLock<Arc<Chat>> = OnceLock::new();
/// Files the user really dropped on the drop. The UI names a file to attach;
/// only one of these may be read, so the UI can never pick an arbitrary path.
static DROPPED: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());
/// One question is set up at a time: two quick sends must not both push a
/// question and both start an answer.
static SENDING: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

pub fn allow_files(paths: &[std::path::PathBuf]) {
    let mut d = DROPPED.lock();
    d.extend(paths.iter().cloned());
    let extra = d.len().saturating_sub(32);
    d.drain(..extra);
}

fn chat() -> Arc<Chat> {
    CHAT.get_or_init(Arc::default).clone()
}

fn emit(app: &AppHandle, e: ChatEvent) {
    let _ = app.emit_to(surface::LABEL, "astra://chat", e);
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

/// Sends one message; the reply arrives as `astra://chat` events for `turn`,
/// which the UI chooses (so no event can arrive before it knows its turn).
/// Async: reading and encoding an attached file never blocks the UI thread.
#[tauri::command]
pub async fn chat_send(app: AppHandle, text: String, context: Option<ChatContext>, turn: u64) -> Result<u64, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().chat {
        return Err("disabled".into());
    }
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("empty".into());
    }
    if let Some(ChatContext::File { path }) = &context {
        let p = std::path::Path::new(path);
        if p.is_dir() {
            return Err("unsupported".into());
        }
        if !DROPPED.lock().iter().any(|d| d.as_os_str() == p.as_os_str()) {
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
    }
    // The attachment is read and encoded off the async workers and the UI thread.
    let conv_chat = c.clone();
    tauri::async_runtime::spawn_blocking(move || conv_chat.conversation.lock().push_user(&text, context.as_ref()))
        .await
        .map_err(|_| "api".to_string())??;
    tracing::info!(target: "ai", turn, providers = order.len(), "chat request");
    let task_chat = c.clone();
    let task = tauri::async_runtime::spawn(async move {
        let result = answer(&app, &task_chat, turn, &order, &claude_model, web_search).await;
        let mut conv = task_chat.conversation.lock();
        match result {
            Ok(Reply { text: reply, cut }) if !reply.trim().is_empty() => {
                conv.push_assistant(&reply);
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
        let mut slot = task_chat.task.lock();
        if slot.as_ref().is_some_and(|(t, _)| *t == turn) {
            slot.take();
        }
    });
    *c.task.lock() = Some((turn, task));
    Ok(turn)
}

/// The Chat feature was switched off: the conversation and the files the user
/// dropped are forgotten.
pub fn forget() {
    let c = chat();
    let running = c.task.lock().take();
    if let Some((_, task)) = running {
        task.abort();
    }
    c.conversation.lock().clear();
    DROPPED.lock().clear();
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
        let result = attempt(app, chat, turn, p, &model, web_search).await;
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
        return Err(code.to_string().into());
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
                    });
                }
                StreamEvent::Done(reason) => {
                    if reason.as_deref() == Some("refusal") {
                        return Err(Failure {
                            code: "refusal".into(),
                            streamed: !reply.is_empty(),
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
    }
}

/// Starts a new conversation.
#[tauri::command]
pub fn chat_reset() {
    reset();
}

pub fn reset() {
    let c = chat();
    let running = c.task.lock().take();
    if let Some((_, task)) = running {
        task.abort();
    }
    c.conversation.lock().clear();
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
