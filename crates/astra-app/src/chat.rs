//! The assistant in the drop: one conversation with Claude, streamed into the
//! panel as it is written.
//!
//! Everything happens here, not in the UI: the API key is read from Credential
//! Manager just before the request and never crosses to the UI, and file bytes
//! never cross the IPC boundary either (the UI only names the file).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use astra_core::ai::{self, ChatContext, Conversation, SseParser, StreamEvent, ANTHROPIC_KEY};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{surface, AppCore};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChatEvent {
    Delta { turn: u64, text: String },
    Searching { turn: u64 },
    Done { turn: u64 },
    Error { turn: u64, message: String },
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

pub fn allow_files(paths: &[std::path::PathBuf]) {
    let mut d = DROPPED.lock();
    d.extend(paths.iter().cloned());
    let extra = d.len().saturating_sub(32);
    d.drain(..extra);
}
static TURN: AtomicU64 = AtomicU64::new(1);

fn chat() -> Arc<Chat> {
    CHAT.get_or_init(Arc::default).clone()
}

fn emit(app: &AppHandle, e: ChatEvent) {
    let _ = app.emit_to(surface::LABEL, "astra://chat", e);
}

/// Whether an Anthropic API key is stored (the key itself never leaves Rust).
#[tauri::command]
pub fn ai_key_present() -> bool {
    astra_platform::secrets::read_secret(ANTHROPIC_KEY).is_some()
}

/// Stores (or, when empty, removes) the API key in Credential Manager.
#[tauri::command]
pub fn ai_key_set(key: String) -> Result<bool, String> {
    let key = key.trim();
    if key.is_empty() {
        astra_platform::secrets::delete_secret(ANTHROPIC_KEY)?;
        tracing::info!(target: "ai", "API key removed");
        return Ok(false);
    }
    if key.chars().any(char::is_whitespace) || key.len() < 20 {
        return Err("invalid".into());
    }
    astra_platform::secrets::write_secret(ANTHROPIC_KEY, key)?;
    tracing::info!(target: "ai", "API key stored");
    Ok(true)
}

/// Sends one message; the reply arrives as `astra://chat` events for the
/// returned turn.
#[tauri::command]
pub fn chat_send(
    app: AppHandle,
    core: State<'_, Arc<AppCore>>,
    text: String,
    context: Option<ChatContext>,
) -> Result<u64, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("empty".into());
    }
    if let Some(ChatContext::File { path }) = &context {
        if !DROPPED.lock().iter().any(|p| p.as_os_str() == std::ffi::OsStr::new(path)) {
            return Err("not-dropped".into());
        }
    }
    let key = astra_platform::secrets::read_secret(ANTHROPIC_KEY).ok_or_else(|| "no-key".to_string())?;
    let (model, web_search) = {
        let ai = core.ai.lock();
        (ai.model.clone(), ai.web_search)
    };
    let c = chat();
    let running = c.task.lock().take();
    if let Some((_, previous)) = running {
        // A new question while the last answer is still coming: that answer stops.
        previous.abort();
        c.conversation.lock().pop_user();
    }
    let body = {
        let mut conv = c.conversation.lock();
        conv.push_user(&text, context.as_ref())?;
        conv.request(&model, web_search)
    };
    let turn = TURN.fetch_add(1, Ordering::Relaxed);
    tracing::info!(target: "ai", turn, model, web_search, context = context.is_some(), "chat request");
    let task_chat = c.clone();
    let task = tauri::async_runtime::spawn(async move {
        let result = stream(&app, turn, &key, &body).await;
        let mut conv = task_chat.conversation.lock();
        match result {
            Ok(reply) if !reply.trim().is_empty() => {
                conv.push_assistant(&reply);
                drop(conv);
                emit(&app, ChatEvent::Done { turn });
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

/// Streams the reply, emitting text as it arrives. Returns the whole text.
async fn stream(app: &AppHandle, turn: u64, key: &str, body: &serde_json::Value) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(90))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .post(ai::ANTHROPIC_ENDPOINT)
        .header("x-api-key", key)
        .header("anthropic-version", ai::ANTHROPIC_VERSION)
        .header("content-type", "application/json")
        .json(body)
        .send()
        .await
        .map_err(|e| format!("network: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(format!("{}: {}", status.as_u16(), ai::error_message(&text)));
    }

    let mut parser = SseParser::default();
    let mut pending: Vec<u8> = Vec::new();
    let mut reply = String::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| format!("network: {e}"))? {
        pending.extend_from_slice(&chunk);
        // A chunk can end inside a UTF-8 character: decode only whole ones.
        let valid = match std::str::from_utf8(&pending) {
            Ok(s) => s.len(),
            Err(e) => e.valid_up_to(),
        };
        let text = String::from_utf8_lossy(&pending[..valid]).into_owned();
        pending.drain(..valid);
        for event in parser.push(&text) {
            match event {
                StreamEvent::Text(t) => {
                    reply.push_str(&t);
                    emit(app, ChatEvent::Delta { turn, text: t });
                }
                StreamEvent::Searching => emit(app, ChatEvent::Searching { turn }),
                StreamEvent::Error(m) => return Err(m),
                StreamEvent::Done(reason) => {
                    if reason.as_deref() == Some("refusal") {
                        return Err("refusal".into());
                    }
                    return Ok(reply);
                }
            }
        }
    }
    Ok(reply)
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
        emit(&app, ChatEvent::Done { turn: 0 });
    }
}

/// Starts a new conversation.
#[tauri::command]
pub fn chat_reset() {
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
        if let Ok(h) = w.hwnd() {
            astra_platform::set_focusable(h.0 as astra_platform::RawWindow, focusable);
        }
        if focusable {
            // Tauri also hands the keyboard to the webview inside the window.
            let _ = w.set_focus();
        }
    }
}
