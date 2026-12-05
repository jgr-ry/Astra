//! The AI on Windows notifications (a summary) and parcels
//! (astra-core `notif_ai`, `parcels`).
//!
//! - «Resumir» (Settings › Notifications, on unless switched off): what the
//!   drop shows, sent to the chat's AI only on a click — or by itself back
//!   after being away, when the user turned «Resumir al volver» on. Each
//!   notification goes as its app's name, title, text and how long ago; never
//!   a muted app's; at most 30. The answer streams into the page
//!   (`astra://digest`) and is kept nowhere; the log says how many went, never
//!   what.
//! - A tracking number (palette, Settings) opens its carrier's own page, and
//!   the number is copied (a page that ignores it still has it to paste).

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use astra_core::notif_ai::{self, Note};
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
