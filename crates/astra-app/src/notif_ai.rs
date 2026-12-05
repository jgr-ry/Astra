//! The AI on Windows notifications, replying from the island, and parcels
//! (astra-core `notif_ai`, `parcels`).
//!
//! - «Resumir» (Settings › Notifications, on unless switched off): what the
//!   drop shows, sent to the chat's AI only on a click — or by itself back
//!   after being away, when the user turned «Resumir al volver» on. Each
//!   notification goes as its app's name, title, text and how long ago; never
//!   a muted app's; at most 30. The answer streams into the page
//!   (`astra://digest`) and is kept nowhere; the log says how many went, never
//!   what.
//! - «Responder» on a WhatsApp or Discord notification: Windows lets ASTRA
//!   read notifications but not press their buttons nor type in their reply
//!   box (UserNotificationListener has no such call), so the reply goes to
//!   the clipboard and the app opens: WhatsApp at the chat with the reply
//!   written in, when the sender is a phone number (its `whatsapp://send`
//!   link); otherwise the user pastes it (Ctrl+V). Nothing is ever sent for
//!   the user. «✦ Sugerir» asks the AI for three short replies (on a click).
//! - A tracking number (palette, Settings) opens its carrier's own page, and
//!   the number is copied (a page that ignores it still has it to paste).

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use astra_core::notif_ai::{self, Note, ReplyApp};
use astra_core::parcels::{self, Carrier};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

/// What the page is told while a summary is written.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DigestEvent {
    Delta { req: u64, text: String },
    Done { req: u64, provider: String, cut: bool },
    Error { req: u64, code: String },
}

/// The summary being written (one at a time: a new one stops it).
static DIGEST: Mutex<Option<tauri::async_runtime::JoinHandle<()>>> = Mutex::new(None);

/// The longest reply taken (characters).
const MAX_REPLY: usize = 2000;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// ASTRA's language (es, en, ca), for the AI to answer in.
fn language(core: &AppCore) -> String {
    let tag = core.catalog.lock().tag.clone();
    tag.split(['-', '_']).next().unwrap_or("es").to_lowercase()
}

fn emit(app: &AppHandle, e: DigestEvent) {
    let _ = app.emit_to(surface::LABEL, "astra://digest", e);
}

/// Sums up what the drop shows (`since_ms`: only what came from then on,
/// back after being away). `auto`: asked without a click (back after being
/// away), only with «Resumir al volver» on. The answer comes as
/// `astra://digest` events for `req`; returns how many notifications went.
#[tauri::command]
pub async fn notifications_summarize(app: AppHandle, req: u64, since_ms: Option<i64>, auto: bool) -> Result<usize, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let (muted, wanted) = {
        let f = core.features.lock();
        let c = core.notifications.lock();
        let wanted = f.notifications && f.chat && c.ai_summary && (!auto || c.summary_on_back);
        (c.muted.clone(), wanted)
    };
    if !wanted {
        return Err("disabled".into());
    }
    let items = crate::notifications::shown();
    let notes: Vec<Note> = items
        .iter()
        .map(|n| Note {
            app_id: &n.app_id,
            app: &n.app,
            title: &n.title,
            body: &n.body,
            at_ms: n.created_at_ms,
        })
        .collect();
    let digest = notif_ai::digest(&notes, &muted, since_ms, &language(&core), now_ms()).ok_or("empty")?;
    let count = digest.count;
    tracing::info!(target: "ai", count, cut = digest.cut, auto, "notifications summary asked");
    let task_app = app.clone();
    let mut slot = DIGEST.lock();
    if let Some(previous) = slot.take() {
        previous.abort();
    }
    *slot = Some(tauri::async_runtime::spawn(async move {
        let a = task_app.clone();
        let result = crate::chat::ask_once(&task_app, &digest.system, &digest.user, move |text| {
            emit(
                &a,
                DigestEvent::Delta {
                    req,
                    text: text.to_string(),
                },
            );
        })
        .await;
        match result {
            Ok(answer) => emit(
                &task_app,
                DigestEvent::Done {
                    req,
                    provider: answer.provider,
                    cut: answer.cut,
                },
            ),
            Err(code) => {
                tracing::info!(target: "ai", code, "notifications summary failed");
                emit(&task_app, DigestEvent::Error { req, code });
            }
        }
    }));
    Ok(count)
}

/// Stops the summary being written (the page went away).
#[tauri::command]
pub fn notifications_summary_cancel() {
    if let Some(task) = DIGEST.lock().take() {
        task.abort();
    }
}

/// A WhatsApp or Discord notification the drop shows, with replying on.
fn reply_target(core: &AppCore, id: u32) -> Result<(astra_platform::notifications::WinNotification, ReplyApp), String> {
    let on = core.features.lock().notifications && core.notifications.lock().quick_reply;
    if !on {
        return Err("disabled".into());
    }
    let n = crate::notifications::shown_one(id).ok_or("gone")?;
    let kind = notif_ai::reply_app(&n.app_id, &n.app).ok_or("unsupported")?;
    Ok((n, kind))
}

/// Three short replies to notification `id` (a WhatsApp or Discord message),
/// written by the chat's AI: only on a click, in the message's language.
#[tauri::command]
pub async fn notifications_suggest(app: AppHandle, id: u32) -> Result<Vec<String>, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let (n, kind) = reply_target(&core, id)?;
    let wanted = core.features.lock().chat && core.notifications.lock().reply_suggestions;
    if !wanted {
        return Err("disabled".into());
    }
    let (system, user) = notif_ai::reply_prompt(&n.app, &n.title, &n.body, &language(&core));
    tracing::info!(target: "ai", app = ?kind, "reply suggestions asked");
    let answer = crate::chat::ask_once(&app, &system, &user, |_| {}).await?;
    let list = notif_ai::parse_suggestions(&answer.text);
    if list.is_empty() {
        return Err("empty".into());
    }
    Ok(list)
}

/// Replies to notification `id`: the text goes to the clipboard and the app
/// opens — WhatsApp at the chat with the reply already written in when the
/// sender is a phone number (`"linked"`: the user presses Enter); else the
/// app (`"opened"`: the user pastes it), or nothing more when the app cannot
/// be opened (`"copied"`). ASTRA never sends it.
#[tauri::command]
pub async fn notifications_reply(app: AppHandle, id: u32, text: String) -> Result<String, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let (n, kind) = reply_target(&core, id)?;
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("empty".into());
    }
    if text.chars().count() > MAX_REPLY {
        return Err("tooLong".into());
    }
    let link = match kind {
        ReplyApp::Whatsapp => notif_ai::whatsapp_link(&n.title, &text),
        ReplyApp::Discord => None,
    };
    if !crate::input::write_text(&app, text).await? {
        return Err("clipboard".into());
    }
    let outcome = if let Some(link) = link {
        let opened = tauri::async_runtime::spawn_blocking(move || astra_platform::open::open_url(&link))
            .await
            .unwrap_or(false);
        if opened {
            "linked"
        } else {
            "copied"
        }
    } else {
        let list = crate::actions::apps().await;
        match list.iter().find(|a| a.id.eq_ignore_ascii_case(&n.app_id)).cloned() {
            Some(target) => {
                let launched = tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::launch(&target))
                    .await
                    .map(|r| r.is_ok())
                    .unwrap_or(false);
                if launched {
                    "opened"
                } else {
                    "copied"
                }
            }
            None => "copied",
        }
    };
    tracing::info!(target: "notification", app = ?kind, outcome, "reply handed to the app");
    if outcome != "copied" {
        // Answered: gone, as a notification clicked in Windows.
        crate::notifications::notifications_dismiss(app, vec![id]);
    }
    Ok(outcome.into())
}

/// A tracking number and the carriers it may be from.
#[derive(Debug, Clone, Serialize)]
pub struct Tracking {
    pub number: String,
    pub carriers: Vec<Carrier>,
}

fn parcels_on(core: &AppCore) -> bool {
    core.notifications.lock().parcels
}

/// What was typed or pasted, when it reads as a tracking number of a
/// carrier ASTRA knows (with that option on).
#[tauri::command]
pub fn parcels_detect(core: tauri::State<'_, Arc<AppCore>>, text: String) -> Option<Tracking> {
    if !parcels_on(&core) {
        return None;
    }
    let number = parcels::tracking_number(&text)?;
    let carriers: Vec<Carrier> = parcels::carriers_for(&number)
        .into_iter()
        .filter(|c| c.tracking_url(&number).is_some())
        .collect();
    (!carriers.is_empty()).then_some(Tracking { number, carriers })
}

/// Opens the carrier's own tracking page for `number`, and copies the number.
#[tauri::command]
pub async fn parcels_track(app: AppHandle, carrier: String, number: String) -> Result<(), String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !parcels_on(&core) {
        return Err("disabled".into());
    }
    let number = parcels::tracking_number(&number).ok_or("invalid")?;
    let carrier = Carrier::from_id(&carrier).ok_or("invalid")?;
    let url = carrier.tracking_url(&number).ok_or("invalid")?;
    let _ = crate::input::write_text(&app, number).await;
    let opened = tauri::async_runtime::spawn_blocking(move || astra_platform::open::open_url(&url))
        .await
        .unwrap_or(false);
    tracing::info!(target: "notification", carrier = carrier.id(), opened, "tracking page opened");
    opened.then_some(()).ok_or_else(|| "open".to_string())
}
