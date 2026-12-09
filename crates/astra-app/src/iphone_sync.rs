//! The iPhone and the PC through Shortcuts (`astra_core::iphone_sync` has
//! the rules and their tests): the clipboard both ways, the iPhone's
//! Reminders, notes for its Notes app. On the Shortcuts listener
//! (`crate::shortcuts`: the same token, limits and home-network rule), each
//! off until switched on in Settings › iPhone › Atajos; off, its paths 404.
//!
//! - **The clipboard**: `/clipboard` puts the iPhone's text (or a PNG) on
//!   the PC's («Copiado del iPhone» in the island); `/clipboard/get` gives
//!   the PC's text — never while the PC is locked, never a private copy (a
//!   password manager's, a code ASTRA copied: the platform reads those as
//!   nothing, and ASTRA's own last code is checked again here).
//! - **Reminders**: the latest set the iPhone sent, kept in
//!   `state/iphone-reminders.json` while the switch is on (forgotten when it
//!   goes off); shown, read-only, in Today and the palette.
//! - **Notes**: the queue for the iPhone (`state/iphone-notes.json`), filled
//!   from the palette or the quick note, emptied by `/notes/done`.
//!
//! What arrives or leaves is never logged: only its kind and counts.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use astra_core::iphone_sync::{self, ClipIn, NoteQueue, QueueError, Reminder};
use astra_core::shortcuts::{Endpoint, Reject};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::quick::{self, Hud};
use crate::AppCore;

const REMINDERS_FILE: &str = "iphone-reminders.json";
const NOTES_FILE: &str = "iphone-notes.json";

/// The iPhone's reminders as last sent, with when (Unix ms).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SavedReminders {
    pub at: u64,
    pub items: Vec<Reminder>,
}

static REMINDERS: Mutex<Option<SavedReminders>> = Mutex::new(None);
static NOTES: Mutex<Option<NoteQueue>> = Mutex::new(None);

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn load<T: Default + for<'de> Deserialize<'de>>(core: &AppCore, name: &str) -> T {
    std::fs::read(core.paths.state.join(name))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Saved (atomically), or the file removed when there is nothing to keep.
fn save<T: Serialize>(core: &AppCore, name: &str, value: Option<&T>) {
    let path = core.paths.state.join(name);
    match value {
        Some(v) => {
            let _ = std::fs::create_dir_all(&core.paths.state);
            let bytes = serde_json::to_vec(v).unwrap_or_default();
            if let Err(err) = astra_core::backup::write_atomic(&path, &bytes) {
                tracing::warn!(target: "phone", %err, file = name, "iphone: cannot save");
            }
        }
        None => {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn with_notes<R>(core: &AppCore, f: impl FnOnce(&mut NoteQueue) -> R) -> R {
    let mut slot = NOTES.lock();
    let q = slot.get_or_insert_with(|| load::<NoteQueue>(core, NOTES_FILE).sanitized());
    let r = f(q);
    save(core, NOTES_FILE, (!q.items.is_empty()).then_some(&*q));
    r
}

/// Whether `endpoint` (one of these) is switched on.
pub(crate) fn enabled(core: &AppCore, endpoint: Endpoint) -> bool {
    let i = &core.general.lock().iphone;
    match endpoint {
        Endpoint::Do => i.siri,
        Endpoint::Clipboard | Endpoint::ClipboardGet => i.clipboard,
        Endpoint::Reminders => i.reminders,
        Endpoint::NotesPending | Endpoint::NotesDone => i.notes,
        _ => false,
    }
}

/// A request to one of these, its body read: done, with what to answer.
pub(crate) async fn take(
    app: &AppHandle,
    core: &Arc<AppCore>,
    endpoint: Endpoint,
    body: &[u8],
) -> Result<serde_json::Value, Reject> {
    match endpoint {
        Endpoint::Do => crate::siri::take(app, core, body).await,
        Endpoint::Clipboard => clipboard_in(app, core, iphone_sync::parse_clip(body)?).await,
        Endpoint::ClipboardGet => clipboard_out().await,
        Endpoint::Reminders => {
            let items = iphone_sync::parse_reminders(body, &chrono::Local)?;
            let open = items.iter().filter(|r| !r.done).count();
            let kept = items.len();
            {
                let saved = SavedReminders { at: unix_ms(), items };
                save(core, REMINDERS_FILE, Some(&saved));
                *REMINDERS.lock() = Some(saved);
            }
            tracing::info!(target: "phone", kept, open, "iphone: reminders");
            crate::iphone::emit(app, core);
            Ok(json!({ "ok": true, "kept": kept, "open": open }))
        }
        Endpoint::NotesPending => {
            let answer = {
                let mut slot = NOTES.lock();
                slot.get_or_insert_with(|| load::<NoteQueue>(core, NOTES_FILE).sanitized())
                    .pending()
            };
            tracing::info!(target: "phone", count = answer["count"].as_u64().unwrap_or(0), "iphone: notes fetched");
            Ok(answer)
        }
        Endpoint::NotesDone => {
            let up_to = iphone_sync::parse_done(body)?;
            let (made, left) = with_notes(core, |q| (q.done(up_to), q.items.len()));
            tracing::info!(target: "phone", made, left, "iphone: notes made");
            crate::iphone::emit(app, core);
            Ok(json!({ "ok": true, "made": made, "left": left }))
        }
        _ => Err(Reject::NotFound),
    }
}

// ── The clipboard ─────────────────────────────────────────────────────────────

async fn clipboard_in(app: &AppHandle, core: &Arc<AppCore>, clip: ClipIn) -> Result<serde_json::Value, Reject> {
    let image = matches!(clip, ClipIn::Png(_));
    match clip {
        ClipIn::Text(text) => {
            // The clipboard history hears this write too: no «Copiado» over ours.
            quick::iphone_clipboard_coming();
            if !crate::input::write_text(app, text).await.unwrap_or(false) {
                return Err(Reject::Cannot("could not write the PC's clipboard"));
            }
        }
        ClipIn::Png(png) => {
            if !cfg!(windows) {
                return Err(Reject::Cannot("pictures go on the clipboard on Windows only; send text"));
            }
            let (w, h) = iphone_sync::png_size(&png).ok_or(Reject::BadRequest)?;
            if !iphone_sync::picture_fits(w, h) {
                return Err(Reject::TooLarge);
            }
            let decoded = tauri::async_runtime::spawn_blocking(move || astra_core::screenshot::decode_png_rgba(&png))
                .await
                .map_err(|_| Reject::BadRequest)?
                .map_err(|_| Reject::BadRequest)?;
            let (w, h, rgba) = decoded;
            if !crate::input::write_image(app, w, h, rgba).await.unwrap_or(false) {
                return Err(Reject::Cannot("could not write the PC's clipboard"));
            }
        }
    }
    tracing::info!(target: "phone", image, "iphone: clipboard to the PC");
    quick::show(app, core, Hud::IphoneClipboard { image });
    Ok(json!({ "ok": true, "image": image }))
}

async fn clipboard_out() -> Result<serde_json::Value, Reject> {
    let locked = crate::screen_time::locked() || crate::system::suspended();
    if locked {
        tracing::info!(target: "phone", "iphone: the PC's clipboard asked for while locked: nothing");
    }
    let read = if locked {
        None
    } else {
        tauri::async_runtime::spawn_blocking(astra_platform::clipboard_text)
            .await
            .ok()
            .flatten()
    };
    // ASTRA's own last code, even if its private mark was lost on the way.
    let read = read.filter(|t| !crate::input::is_secret(t));
    let text = iphone_sync::pc_clipboard(read, locked)?;
    tracing::info!(target: "phone", some = !text.is_empty(), "iphone: the PC's clipboard to the iPhone");
    Ok(json!({ "ok": true, "text": text, "empty": text.is_empty() }))
}

// ── Status, Settings ──────────────────────────────────────────────────────────

/// The reminders to show (none while the switch is off), and when they came.
pub fn reminders(core: &AppCore) -> (Vec<Reminder>, Option<u64>) {
    if !core.general.lock().iphone.reminders {
        return (Vec::new(), None);
    }
    let mut slot = REMINDERS.lock();
    let saved = slot.get_or_insert_with(|| load(core, REMINDERS_FILE));
    let at = (saved.at > 0).then_some(saved.at);
    (saved.items.clone(), at)
}

/// How many notes wait for the iPhone, and since when (the oldest).
pub fn notes_waiting(core: &AppCore) -> (usize, Option<u64>) {
    if !core.general.lock().iphone.notes {
        return (0, None);
    }
    let mut slot = NOTES.lock();
    let q = slot.get_or_insert_with(|| load::<NoteQueue>(core, NOTES_FILE).sanitized());
    (q.items.len(), q.items.first().map(|n| n.at))
}

/// The switches went off: Reminders are forgotten, the notes' queue emptied.
pub fn settings_changed(core: &AppCore, before: &astra_core::config::IphoneSettings, after: &astra_core::config::IphoneSettings) {
    if before.reminders && !after.reminders {
        *REMINDERS.lock() = Some(SavedReminders::default());
        save::<SavedReminders>(core, REMINDERS_FILE, None);
        tracing::info!(target: "phone", "iphone reminders: switched off, forgotten");
    }
    if before.notes && !after.notes {
        *NOTES.lock() = Some(NoteQueue::default());
        save::<NoteQueue>(core, NOTES_FILE, None);
        tracing::info!(target: "phone", "iphone notes: switched off, queue emptied");
    }
}

// ── Commands ──────────────────────────────────────────────────────────────────

/// «Para el iPhone»: the quick note, as saved, waits for the iPhone's Notes.
/// The page names no text of its own. How many wait now.
#[tauri::command]
pub fn iphone_note_queue(app: AppHandle) -> Result<usize, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.general.lock().iphone.notes {
        return Err("off".into());
    }
    let text = crate::note::get(&core).text;
    let pushed = with_notes(&core, |q| q.push(&text, unix_ms()).map(|_| q.items.len()));
    let pending = pushed.map_err(|e| match e {
        QueueError::Empty => "empty".to_string(),
        QueueError::TooLong => "tooLong".to_string(),
        QueueError::Full => "full".to_string(),
    })?;
    tracing::info!(target: "phone", pending, "iphone: a note waits for the iPhone");
    quick::show(&app, &core, Hud::IphoneNote { pending });
    crate::iphone::emit(&app, &core);
    Ok(pending)
}

/// Empties the queue (Settings).
#[tauri::command]
pub fn iphone_notes_clear(app: AppHandle) {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    with_notes(&core, |q| q.items.clear());
    tracing::info!(target: "phone", "iphone notes: queue emptied by hand");
    crate::iphone::emit(&app, &core);
}
