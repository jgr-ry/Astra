//! The quick note (ADR 0021): one scrap of text that is always a click away in
//! the drop — a phone number, a thought, something to paste later. Kept in
//! `state/note.json` (so it is there after a restart) and nowhere else: it
//! never goes to the AI unless the user pastes it into the chat themselves.

use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::AppCore;

const FILE: &str = "note.json";
/// Plenty for a scrap, little enough to write on every pause in typing.
pub const MAX_CHARS: usize = 20_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Note {
    pub text: String,
    /// When it was last changed (Unix ms); 0 for an empty note.
    pub updated_at_ms: i64,
}

static NOTE: Mutex<Option<Note>> = Mutex::new(None);

fn load(core: &AppCore) -> Note {
    std::fs::read(core.paths.state.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// The note as it is (read from disk the first time).
pub fn get(core: &AppCore) -> Note {
    let mut n = NOTE.lock();
    n.get_or_insert_with(|| load(core)).clone()
}

/// Replaces the note. An empty note removes the file.
pub fn set(core: &AppCore, text: String) -> Result<Note, String> {
    if text.chars().count() > MAX_CHARS {
        return Err("tooLong".into());
    }
    let note = Note {
        updated_at_ms: if text.is_empty() {
            0
        } else {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as i64)
        },
        text,
    };
    let path = core.paths.state.join(FILE);
    if note.text.is_empty() {
        let _ = std::fs::remove_file(path);
    } else {
        let bytes = serde_json::to_vec(&note).map_err(|_| "write".to_string())?;
        astra_core::backup::write_atomic(&path, &bytes).map_err(|_| "write".to_string())?;
    }
    *NOTE.lock() = Some(note.clone());
    Ok(note)
}

#[tauri::command]
pub fn note_get(core: State<'_, Arc<AppCore>>) -> Note {
    get(&core)
}

#[tauri::command]
pub fn note_set(core: State<'_, Arc<AppCore>>, text: String) -> Result<Note, String> {
    set(&core, text)
}

/// Puts the note, as saved, on the clipboard. The page names no text of its
/// own: it cannot put anything else there through this.
#[tauri::command]
pub async fn note_copy(app: AppHandle) -> Result<bool, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let text = get(&core).text;
    if text.is_empty() {
        return Ok(false);
    }
    crate::input::write_text(&app, text).await
}
