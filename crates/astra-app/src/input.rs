//! Global shortcuts and the clipboard history.
//!
//! Both hang off the surface window's message loop (WM_HOTKEY,
//! WM_CLIPBOARDUPDATE), so they cost nothing until something happens. The
//! clipboard history lives in memory only and is gone when ASTRA quits; items
//! that apps mark as private (password managers) are never recorded.

use std::collections::VecDeque;
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

const PALETTE: i32 = 1;
const MEDIA: i32 = 2;
const NOTE: i32 = 3;
const SCREEN: i32 = 4;
const MAX_ITEMS: usize = 30;
const MAX_ITEM_BYTES: usize = 100_000;
/// When the default palette shortcut is taken by another app, these are tried
/// in turn (none of them types a character on common layouts).
const PALETTE_FALLBACKS: &[&str] = &["Alt+Shift+Space", "Ctrl+Alt+K"];

/// What a shortcut asked for and what Windows actually gave.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub requested: Option<String>,
    /// None while `requested` is set: another app has it.
    pub active: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutsStatus {
    pub palette: HotkeyStatus,
    pub media: HotkeyStatus,
    pub note: HotkeyStatus,
    pub screen: HotkeyStatus,
}

static STATUS: Mutex<Option<ShortcutsStatus>> = Mutex::new(None);

/// What is registered right now, for Settings.
pub fn status() -> ShortcutsStatus {
    STATUS.lock().clone().unwrap_or_default()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipItem {
    pub id: u64,
    pub text: String,
    pub copied_at_ms: i64,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static HISTORY: Mutex<VecDeque<ClipItem>> = Mutex::new(VecDeque::new());
static NEXT_ID: Mutex<u64> = Mutex::new(1);

fn raw(app: &AppHandle) -> Option<astra_platform::RawWindow> {
    crate::host::raw_of(&app.get_webview_window(surface::LABEL)?)
}

/// The drop opens on the palette.
fn open_palette(app: &AppHandle) {
    let _ = app.emit_to(surface::LABEL, "astra://hotkey", json!({ "action": "palette" }));
    if let Some(s) = surface::surface() {
        s.reveal();
    }
}

/// The palette's shortcut, or `astra --palette` (a shortcut of the desktop's
/// own, where ASTRA has none: Linux): the text selected in the app in front is
/// read first (selection.rs), before the drop takes the keyboard.
pub fn palette(app: &AppHandle) {
    let on = app.state::<Arc<AppCore>>().features.lock().palette;
    if on {
        crate::selection::capture_then(app, open_palette);
    } else if let Some(s) = surface::surface() {
        s.reveal();
    }
}

fn on_hotkey(id: i32) {
    let Some(app) = APP.get() else { return };
    match id {
        PALETTE => {
            tracing::debug!(target: "ui", "palette shortcut");
            palette(app);
        }
        MEDIA => crate::media::command(astra_core::media::MediaCommand::TogglePlayPause),
        NOTE => {
            tracing::debug!(target: "ui", "note shortcut");
            let _ = app.emit_to(surface::LABEL, "astra://hotkey", json!({ "action": "note" }));
            if let Some(s) = surface::surface() {
                s.reveal();
            }
        }
        SCREEN => {
            tracing::debug!(target: "ui", "screen shortcut");
            // The page takes the picture (it may have to hide itself first).
            let _ = app.emit_to(surface::LABEL, "astra://hotkey", json!({ "action": "screen" }));
        }
        _ => {}
    }
}

fn on_clipboard(text: String) {
    if text.len() > MAX_ITEM_BYTES {
        return;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default();
    let mut h = HISTORY.lock();
    // Copying something again moves it to the top instead of repeating it.
    h.retain(|i| i.text != text);
    let id = {
        let mut n = NEXT_ID.lock();
        *n += 1;
        *n
    };
    h.push_front(ClipItem {
        id,
        text,
        copied_at_ms: now,
    });
    h.truncate(MAX_ITEMS);
    drop(h);
    // A brief "Copied" in the notch (never what was copied).
    crate::quick::copied();
}

/// (Re)applies shortcuts and the clipboard switch from the current settings.
/// Hotkeys and clipboard listeners belong to the window's thread: this hops
/// onto it.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let _ = APP.set(app.clone());
    let shortcuts = core.shortcuts.lock().clone();
    let (clipboard, palette, selection, screen) = {
        let f = core.features.lock();
        (f.clipboard, f.palette, f.selection && f.chat, f.screen_look && f.chat)
    };
    // Screenshots on the clipboard (Win+Shift+S): their thumbnail and actions.
    let shots = crate::shots::wants_clipboard(core);
    // The selection is read at the palette's shortcut: ready before the first press.
    if palette && selection {
        astra_platform::selection::prepare();
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(w) = raw(&handle) else { return };
        let default_palette = astra_core::config::ShortcutsConfig::default().palette;
        let mut status = ShortcutsStatus::default();
        // Where the system has no global shortcuts for ASTRA (Linux beta),
        // nothing is tried: Settings says why instead of "taken".
        let hotkeys = crate::settings::platform().hotkeys;
        for (id, combo) in [
            (PALETTE, &shortcuts.palette),
            (MEDIA, &shortcuts.media),
            (NOTE, &shortcuts.note),
            (SCREEN, &shortcuts.screen),
        ] {
            astra_platform::unregister_hotkey(w, id);
            // The palette's shortcut goes with the palette feature, the
            // screen's with «¿Qué hay en pantalla?».
            if (id == PALETTE && !palette) || (id == SCREEN && !screen) || !hotkeys {
                continue;
            }
            let Some(c) = combo else { continue };
            // The default may be taken (another app got there first): then the
            // next free one, and Settings says so.
            let mut tries = vec![c.as_str()];
            if id == PALETTE && combo == &default_palette {
                tries.extend_from_slice(PALETTE_FALLBACKS);
            }
            let active = tries.into_iter().find(|t| {
                let ok = astra_platform::register_hotkey(w, id, t, on_hotkey);
                tracing::info!(target: "ui", id, combo = %t, ok, "global shortcut");
                ok
            });
            let s = HotkeyStatus {
                requested: Some(c.clone()),
                active: active.map(str::to_string),
            };
            match id {
                PALETTE => status.palette = s,
                MEDIA => status.media = s,
                SCREEN => status.screen = s,
                _ => status.note = s,
            }
        }
        *STATUS.lock() = Some(status);
        let _ = handle.emit_to(crate::settings::LABEL, "astra://settings-changed", ());
        astra_platform::unwatch_clipboard(w);
        if clipboard {
            let ok = astra_platform::watch_clipboard(w, on_clipboard);
            tracing::info!(target: "ui", ok, "clipboard history on");
        } else {
            HISTORY.lock().clear();
        }
        if shots {
            let ok = astra_platform::watch_clipboard_images(w, crate::shots::on_clip_image);
            tracing::info!(target: "ui", ok, "screenshots on the clipboard watched");
        }
    });
}

#[tauri::command]
pub fn clipboard_items() -> Vec<ClipItem> {
    HISTORY.lock().iter().cloned().collect()
}

/// Puts a history item back on the clipboard.
/// (async: it waits for the window's thread, which a sync command would block.)
#[tauri::command]
pub async fn clipboard_copy(app: AppHandle, id: u64) -> Result<bool, String> {
    let Some(text) = HISTORY.lock().iter().find(|i| i.id == id).map(|i| i.text.clone()) else {
        return Ok(false);
    };
    write_text(&app, text).await
}

/// Puts text on the clipboard: through ASTRA's window on Windows (the
/// clipboard needs an owner), the session's clipboard tool on Linux.
pub async fn write_text(app: &AppHandle, text: String) -> Result<bool, String> {
    #[cfg(not(windows))]
    let written = {
        let _ = app;
        tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::set_clipboard(&text).is_ok())
            .await
            .map_err(|e| e.to_string())
    };
    #[cfg(windows)]
    let written = write_with_window(app, text).await;
    written
}

/// Puts a secret (a one-time code) on the clipboard, kept out of clipboard
/// histories — ASTRA's (it skips what is marked private), Windows' Win+V and
/// its cloud clipboard (platform `write_clipboard_private`) — and, with
/// `clear_after`, taken off the clipboard then unless something else was
/// copied meanwhile (Windows: its clipboard counts each change; Linux has no
/// history of ASTRA's and nothing is cleared there). The text is never logged.
pub async fn write_secret(app: &AppHandle, text: String, clear_after: Option<std::time::Duration>) -> Result<bool, String> {
    remember_secret(&text);
    #[cfg(not(windows))]
    {
        let _ = clear_after;
        write_text(app, text).await
    }
    #[cfg(windows)]
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || {
            let sequence = raw(&handle).and_then(|w| astra_platform::write_clipboard_private(w, &text));
            let _ = tx.send(sequence);
        })
        .map_err(|e| e.to_string())?;
        let Some(sequence) = rx.await.ok().flatten() else {
            return Ok(false);
        };
        if let Some(after) = clear_after {
            let handle = app.clone();
            let spawned = std::thread::Builder::new().name("astra-clear-secret".into()).spawn(move || {
                std::thread::sleep(after);
                let h = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    if let Some(w) = raw(&h) {
                        let cleared = astra_platform::clear_clipboard_if(w, sequence);
                        tracing::debug!(target: "ui", cleared, "copied code taken off the clipboard");
                    }
                });
            });
            if let Err(e) = spawned {
                tracing::warn!(target: "ui", "the copied code will stay on the clipboard: {e}");
            }
        }
        Ok(true)
    }
}

/// The last secret ASTRA put on the clipboard, as a SHA-256 (never the
/// text): what goes to the iPhone checks it is not that, where the system
/// cannot mark a copy private (Linux) or a copy lost its mark.
static LAST_SECRET: Mutex<Option<[u8; 32]>> = Mutex::new(None);

fn fingerprint(text: &str) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(text.trim().as_bytes()).into()
}

fn remember_secret(text: &str) {
    *LAST_SECRET.lock() = Some(fingerprint(text));
}

/// Whether `text` is the last secret (a one-time code) ASTRA copied.
pub fn is_secret(text: &str) -> bool {
    LAST_SECRET.lock().is_some_and(|f| f == fingerprint(text))
}

#[cfg(windows)]
async fn write_with_window(app: &AppHandle, text: String) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let ok = raw(&handle).is_some_and(|w| astra_platform::write_clipboard(w, &text));
        let _ = tx.send(ok);
    })
    .map_err(|e| e.to_string())?;
    Ok(rx.await.unwrap_or(false))
}

/// Puts a picture (RGBA) on the clipboard through ASTRA's window (Windows);
/// false where that cannot be done (Linux).
pub async fn write_image(app: &AppHandle, width: u32, height: u32, rgba: Vec<u8>) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || {
            let ok = raw(&handle).is_some_and(|w| astra_platform::write_clipboard_image(w, width, height, &rgba));
            let _ = tx.send(ok);
        })
        .map_err(|e| e.to_string())?;
        Ok(rx.await.unwrap_or(false))
    }
    #[cfg(not(windows))]
    {
        let _ = (app, width, height, rgba);
        Ok(false)
    }
}

#[tauri::command]
pub fn clipboard_clear() {
    HISTORY.lock().clear();
}
