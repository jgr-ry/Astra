//! Snipping (round K; ADR 0021): a part of the screen, chosen by dragging,
//! saved where the system keeps screenshots — so it lands in Files like any
//! other, with its text, ready to drag or to ask about.
//!
//! The Windows snipping link (`ms-screenclip:`) is deprecated and its
//! replacement answers only packaged (MSIX) apps, so ASTRA does it itself: a
//! clear window over the monitor the drop is on, where the user drags a
//! rectangle (Enter: the whole screen; Esc: nothing), then that rectangle of
//! the screen is copied the way the chat's capture is (`capture::screen`,
//! ASTRA left out). Only when the user asks; nothing leaves the PC.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use astra_core::screenshot;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::window::Color;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::oneshot;

use crate::{surface, AppCore};

pub const LABEL: &str = "snip";
/// The user has this long to choose; then it is as if they pressed Esc.
const WAIT: Duration = Duration::from_secs(120);
/// The clear window has left the screen by then (one or two frames of the
/// compositor), where it could not be kept out of the copy.
const SETTLE: Duration = Duration::from_millis(180);
/// Kept out of the copy (Windows): only so the user no longer sees it.
const SETTLE_KEPT_OUT: Duration = Duration::from_millis(40);
/// A rectangle smaller than this is a click, not a choice.
const MIN_EDGE: u32 = 4;

/// The rectangle chosen, in physical pixels from the monitor's top-left.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct SnipRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The snip waiting for its answer, by number: a window that goes away late
/// (the last one's) never answers for the next.
static PENDING: Mutex<Option<(u64, oneshot::Sender<Option<SnipRect>>)>> = Mutex::new(None);
static SEQ: AtomicU64 = AtomicU64::new(0);
/// One snip at a time (two quick clicks open one layer).
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Hands the answer to the snip waiting (`seq`: only to that one).
fn answer(seq: Option<u64>, rect: Option<SnipRect>) {
    let mut pending = PENDING.lock();
    if pending.as_ref().is_some_and(|(s, _)| seq.is_none_or(|q| q == *s)) {
        if let Some((_, tx)) = pending.take() {
            let _ = tx.send(rect);
        }
    }
}

/// Lets the next snip start however this one ends.
struct Active;

impl Drop for Active {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::SeqCst);
    }
}

/// The rectangle inside a monitor of `w`×`h`: clamped, or nothing when it is a click.
pub fn clamp_rect(r: SnipRect, w: u32, h: u32) -> Option<(i32, i32, u32, u32)> {
    let x0 = r.x.clamp(0, w as i32);
    let y0 = r.y.clamp(0, h as i32);
    let x1 = (r.x.saturating_add(r.width.min(i32::MAX as u32) as i32)).clamp(0, w as i32);
    let y1 = (r.y.saturating_add(r.height.min(i32::MAX as u32) as i32)).clamp(0, h as i32);
    let (cw, ch) = ((x1 - x0) as u32, (y1 - y0) as u32);
    (cw >= MIN_EDGE && ch >= MIN_EDGE).then_some((x0, y0, cw, ch))
}

/// A name that is not taken in `dir`: `base.png`, then `base (2).png`…
fn unique(dir: &Path, base: &str) -> PathBuf {
    let first = dir.join(format!("{base}.png"));
    if !first.exists() {
        return first;
    }
    (2..1000)
        .map(|n| dir.join(format!("{base} ({n}).png")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Chooses a part of the screen and saves it with the screenshots. `None`:
/// the user let it go. The drop's page hides itself first where the system
/// cannot leave it out (`capture` = "hide").
#[tauri::command]
pub async fn snip_start(app: AppHandle) -> Result<Option<String>, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    if !core.features.lock().screenshots {
        return Err("disabled".into());
    }
    if astra_platform::capture::method().is_none() {
        return Err("capture".into());
    }
    if ACTIVE.swap(true, Ordering::SeqCst) {
        if let Some(open) = app.get_webview_window(LABEL) {
            let _ = open.set_focus();
        }
        return Err("busy".into());
    }
    let _active = Active;
    let surface = app.get_webview_window(surface::LABEL).ok_or("capture")?;
    let monitor = surface.current_monitor().ok().flatten().ok_or("capture")?;
    let (pos, size) = (*monitor.position(), *monitor.size());
    let exclude = crate::host::raw_of(&surface).unwrap_or(0);

    let (tx, rx) = oneshot::channel();
    let seq = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    *PENDING.lock() = Some((seq, tx));
    let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("snip.html".into()))
        .title("ASTRA")
        .decorations(false)
        .transparent(true)
        .background_color(Color(0, 0, 0, 0))
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .visible(false)
        .focused(true)
        .additional_browser_args(crate::settings::BROWSER_ARGS)
        .build();
    let window = match built {
        Ok(w) => w,
        Err(err) => {
            PENDING.lock().take();
            tracing::error!(target: "ui", %err, "cannot open the snipping window");
            return Err("capture".into());
        }
    };
    // Closed without an answer (Alt+F4, the system): as if Esc, at once —
    // not two minutes of "busy".
    window.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Destroyed) {
            answer(Some(seq), None);
        }
    });
    // Over the whole monitor, in its own pixels; never in a copy of the screen
    // where the system can leave it out (it may still be fading as it goes).
    let _ = window.set_position(tauri::PhysicalPosition::new(pos.x, pos.y));
    let _ = window.set_size(tauri::PhysicalSize::new(size.width, size.height));
    let kept_out = astra_platform::capture::keep_out(crate::host::raw_of(&window).unwrap_or(0));
    let _ = window.show();
    let _ = window.set_focus();
    tracing::info!(target: "ui", kept_out, "snipping");

    let chosen = tokio::time::timeout(WAIT, rx).await.ok().and_then(Result::ok).flatten();
    PENDING.lock().take();
    let rect = chosen.and_then(|r| clamp_rect(r, size.width, size.height));
    let Some(rect) = rect else {
        let _ = window.destroy();
        tracing::info!(target: "ui", "snipping let go");
        return Ok(None);
    };
    if kept_out {
        let _ = window.hide();
        tokio::time::sleep(SETTLE_KEPT_OUT).await;
    } else {
        let _ = window.destroy();
        tokio::time::sleep(SETTLE).await;
    }

    let name = {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S").to_string();
        core.catalog.lock().t("snip.fileName", &[("stamp", &stamp)])
    };
    let path = tauri::async_runtime::spawn_blocking(move || {
        let (x, y, w, h) = rect;
        let shot = astra_platform::capture::screen(pos.x + x, pos.y + y, w, h, exclude)?;
        let png = screenshot::png(&shot)?;
        let dir = astra_platform::folders::screenshots().ok_or("folder")?;
        std::fs::create_dir_all(&dir).map_err(|_| "folder".to_string())?;
        let path = unique(&dir, &name);
        astra_core::backup::write_atomic(&path, &png).map_err(|_| "folder".to_string())?;
        Ok::<_, String>(path)
    })
    .await
    .map_err(|_| "capture".to_string());
    // Gone in any case once the screen is copied.
    let _ = window.destroy();
    let path = path??;
    tracing::info!(target: "ui", "snip saved");
    Ok(Some(path.display().to_string()))
}

/// The clear window's answer: the rectangle, or nothing (Esc, a right click).
#[tauri::command]
pub fn snip_done(rect: Option<SnipRect>) {
    answer(None, rect);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnipInfo {
    pub language: String,
}

/// What the clear window needs to speak the user's language.
#[tauri::command]
pub fn snip_info(app: AppHandle) -> SnipInfo {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let language = core.catalog.lock().tag.clone();
    SnipInfo { language }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, width: u32, height: u32) -> SnipRect {
        SnipRect { x, y, width, height }
    }

    #[test]
    fn the_rectangle_stays_on_the_monitor_and_a_click_is_nothing() {
        assert_eq!(clamp_rect(r(10, 20, 300, 200), 1920, 1080), Some((10, 20, 300, 200)));
        // Past the edges: cut to the monitor.
        assert_eq!(clamp_rect(r(-50, -10, 300, 200), 1920, 1080), Some((0, 0, 250, 190)));
        assert_eq!(clamp_rect(r(1800, 1000, 300, 200), 1920, 1080), Some((1800, 1000, 120, 80)));
        // A click, or a line.
        assert_eq!(clamp_rect(r(10, 10, 2, 2), 1920, 1080), None);
        assert_eq!(clamp_rect(r(10, 10, 300, 1), 1920, 1080), None);
        // Wholly off the monitor.
        assert_eq!(clamp_rect(r(3000, 10, 300, 300), 1920, 1080), None);
        // Huge numbers do not overflow.
        assert_eq!(clamp_rect(r(i32::MAX - 1, 0, u32::MAX, 10), 1920, 1080), None);
        assert_eq!(clamp_rect(r(0, 0, u32::MAX, u32::MAX), 1920, 1080), Some((0, 0, 1920, 1080)));
    }

    #[test]
    fn a_window_gone_late_never_answers_for_the_next_snip() {
        let (tx, mut rx) = oneshot::channel();
        *PENDING.lock() = Some((7, tx));
        // The last snip's window, destroyed only now.
        answer(Some(6), None);
        assert!(rx.try_recv().is_err(), "still waiting");
        // This snip's window closed without an answer.
        answer(Some(7), None);
        assert_eq!(rx.try_recv().ok().map(|r| r.is_none()), Some(true));
        assert!(PENDING.lock().is_none());
        // The page's answer goes to whichever snip waits.
        let (tx, mut rx) = oneshot::channel();
        *PENDING.lock() = Some((8, tx));
        answer(None, Some(r(1, 2, 30, 40)));
        assert_eq!(rx.try_recv().ok().flatten().map(|r| (r.x, r.width)), Some((1, 30)));
    }

    #[test]
    fn a_name_is_never_taken_twice() {
        let dir = std::env::temp_dir().join(format!("astra-snip-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = unique(&dir, "Captura 2026-10-30 142503");
        assert!(a.ends_with("Captura 2026-10-30 142503.png"));
        std::fs::write(&a, b"x").unwrap();
        let b = unique(&dir, "Captura 2026-10-30 142503");
        assert!(b.ends_with("Captura 2026-10-30 142503 (2).png"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
