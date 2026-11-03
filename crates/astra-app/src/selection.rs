//! Actions with the selected text (ADR 0022, plan L-5). The palette's
//! shortcut (or `astra --palette`) reads the text selected in the app in
//! front before the drop takes the keyboard; the palette shows its start and
//! offers to summarise, translate, correct or explain it, or a question about
//! it. Nothing goes to the AI until the user picks one (chat.rs,
//! `chat_ask_selection`). An answer can then be pasted back over the
//! selection (Windows) or copied.
//!
//! The text lives in memory only, a few at a time, for a quarter of an hour;
//! the logs only ever say how long it was.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_platform::selection::{self, Selected};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

/// The most characters taken from one selection; the rest is left out (and
/// the palette says so).
pub const MAX_CHARS: usize = 20_000;
/// How long a selection is kept to act on, or to paste an answer back over.
const KEEP: Duration = Duration::from_secs(15 * 60);
/// How many are kept: the newest few (an answer still coming may paste back
/// over the one before).
const KEPT: usize = 4;
/// How much of it the palette and the chat show.
const PREVIEW_CHARS: usize = 280;

struct Held {
    id: u64,
    text: String,
    window: Option<(astra_platform::RawWindow, u32)>,
    at: Instant,
}

static HELD: Mutex<VecDeque<Held>> = Mutex::new(VecDeque::new());
static SEQ: AtomicU64 = AtomicU64::new(0);

/// What the palette is told: never more than the start of the text.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionInfo {
    pub id: u64,
    pub preview: String,
    pub chars: usize,
    /// Longer than MAX_CHARS: only the start goes.
    pub cut: bool,
    /// An answer can be pasted back over it (Windows).
    pub replace: bool,
}

/// The start of a text, on one line, as the palette and the chat show it.
pub fn preview(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (mut start, cut) = selection::clip(&flat, PREVIEW_CHARS);
    if cut {
        start.push('…');
    }
    start
}

/// Reading it is wanted: the feature is on, and so are the palette and the
/// chat that act on it.
fn wanted(core: &AppCore) -> bool {
    let f = core.features.lock();
    f.selection && f.chat && f.palette
}

fn kept() -> parking_lot::MutexGuard<'static, VecDeque<Held>> {
    let mut held = HELD.lock();
    held.retain(|h| h.at.elapsed() < KEEP);
    held
}

/// The palette's shortcut: the selection is read first, and `open` runs as
/// soon as the app in front is pinned down (ASTRA taking the keyboard then
/// changes nothing), or at once when there is nothing to read.
pub fn capture_then(app: &AppHandle, open: fn(&AppHandle)) {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !wanted(&core) {
        open(app);
        return;
    }
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("astra-selection-read".into())
        .spawn(move || {
            let mut pending = Some(open);
            let read = selection::read(MAX_CHARS, &mut || {
                if let Some(open) = pending.take() {
                    open(&handle);
                }
            });
            if let Some(open) = pending.take() {
                open(&handle);
            }
            remember(&handle, read);
        });
    if spawned.is_err() {
        open(app);
    }
}

fn remember(app: &AppHandle, read: Option<Selected>) {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let info = read.and_then(|s| {
        let mut held = kept();
        // Switched off while it was being read (up to 1.5 s): `forget_all`
        // may already have run, and the text would stay a quarter of an hour.
        // Looked at under the lock `forget_all` takes after the switch.
        if !wanted(&core) {
            return None;
        }
        let id = SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        let info = SelectionInfo {
            id,
            preview: preview(&s.text),
            chars: s.text.chars().count(),
            cut: s.cut,
            replace: s.window.is_some(),
        };
        tracing::info!(target: "ui", chars = info.chars, cut = info.cut, "selection read");
        held.push_back(Held {
            id,
            text: s.text,
            window: s.window,
            at: Instant::now(),
        });
        while held.len() > KEPT {
            held.pop_front();
        }
        Some(info)
    });
    if info.is_none() {
        tracing::debug!(target: "ui", "no selection");
    }
    let _ = app.emit_to(surface::LABEL, "astra://selection", info);
}

/// The whole text of a selection still kept.
pub fn text_of(id: u64) -> Option<String> {
    kept().iter().find(|h| h.id == id).map(|h| h.text.clone())
}

/// Everything kept is dropped (the feature, the chat or the palette went off).
pub fn forget_all() {
    HELD.lock().clear();
}

/// The user put the selection aside in the palette: gone.
#[tauri::command]
pub fn selection_forget(id: u64) {
    kept().retain(|h| h.id != id);
}

/// The chat's last answer, when it is about selection `id`: put on the
/// clipboard and (Windows, when the window it was selected in can be brought
/// back) pasted over it: `"pasted"` or `"copied"`. The page names the
/// selection, never the text: what is pasted is the answer the chat holds.
#[tauri::command]
pub async fn selection_replace(app: AppHandle, id: u64) -> Result<String, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !wanted(&core) {
        return Err("disabled".into());
    }
    let text = crate::chat::answer_about(id).ok_or("gone")?;
    let target = kept().iter().find(|h| h.id == id).map(|h| h.window);
    let Some(target) = target else {
        return Err("gone".into());
    };
    if !crate::input::write_text(&app, text).await? {
        return Err("clipboard".into());
    }
    let Some((window, pid)) = target else {
        return Ok("copied".into());
    };
    let pasted = tauri::async_runtime::spawn_blocking(move || selection::paste_into(window, pid))
        .await
        .unwrap_or(false);
    tracing::info!(target: "ui", pasted, "answer put back over the selection");
    Ok(if pasted { "pasted" } else { "copied" }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_is_one_line_and_short() {
        assert_eq!(preview("  Hola\n\n  mundo\t!  "), "Hola mundo !");
        let long = "palabra ".repeat(100);
        let p = preview(&long);
        assert_eq!(p.chars().count(), PREVIEW_CHARS + 1);
        assert!(p.ends_with('…'));
    }
}
