//! How much memory ASTRA's WebView2 may keep (docs/dev/performance.md).
//!
//! A WebView2 that is not being used can be asked to use less: its memory
//! target goes to Low (`ICoreWebView2_19::MemoryUsageTargetLevel`), the
//! browser engine drops caches and may trim what it keeps in RAM, and scripts
//! go on running (the closed drop keeps its music, its timers). Back to Normal
//! the moment it is used again: the pointer near the top edge, the panel open,
//! an alert, Settings in front. Nothing else changes for the user; at worst
//! the first frame after a long rest costs a little more.
//!
//! On Linux (WebKitGTK) there is no such knob: nothing happens.

use std::time::{Duration, Instant};

use tauri::WebviewWindow;

/// The drop idle this long (panel closed, pointer away, no alert) and its
/// WebView2 is asked to use less memory.
pub const DROP_IDLE_AFTER: Duration = Duration::from_secs(30);

/// Asks WebView2 to keep `win`'s memory low (`true`) or as usual (`false`).
/// Best effort: an older WebView2 runtime without the knob is left as it is.
pub fn set_low(win: &WebviewWindow, low: bool) {
    #[cfg(windows)]
    {
        let label = win.label().to_string();
        let asked = win.with_webview(move |pw| {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
            };
            use windows_core::Interface;
            let level = if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            };
            // SAFETY: COM calls on the window's own thread (where `with_webview`
            // runs this), on the live controller Tauri hands over.
            let done = unsafe {
                pw.controller()
                    .CoreWebView2()
                    .and_then(|w| w.cast::<ICoreWebView2_19>())
                    .and_then(|w| w.SetMemoryUsageTargetLevel(level))
            };
            match done {
                Ok(()) => tracing::debug!(target: "windows", window = %label, low, "webview memory target"),
                Err(err) => tracing::debug!(target: "windows", window = %label, %err, "webview memory target not set"),
            }
        });
        if let Err(err) = asked {
            tracing::debug!(target: "windows", %err, "webview memory target not asked");
        }
    }
    #[cfg(not(windows))]
    let _ = (win, low);
}

/// Settings left behind other windows this long goes Low.
pub const UNFOCUSED_AFTER: Duration = Duration::from_secs(20);

/// Settings out of focus for `UNFOCUSED_AFTER` is Low; in front again,
/// Normal at once. (Focus going back and forth in a moment asks nothing.)
pub fn low_when_unfocused(win: &WebviewWindow) {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Arc;
    let w = win.clone();
    // Each focus change gets a number: a wait that is no longer the latest does nothing.
    let seq = Arc::new(AtomicU64::new(0));
    let low = Arc::new(AtomicBool::new(false));
    win.on_window_event(move |e| {
        let tauri::WindowEvent::Focused(focused) = e else { return };
        let n = seq.fetch_add(1, Ordering::SeqCst) + 1;
        if *focused {
            if low.swap(false, Ordering::SeqCst) {
                set_low(&w, false);
            }
            return;
        }
        let (w, seq, low) = (w.clone(), seq.clone(), low.clone());
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(UNFOCUSED_AFTER).await;
            if seq.load(Ordering::SeqCst) == n && !low.swap(true, Ordering::SeqCst) {
                set_low(&w, true);
            }
        });
    });
}

/// When the drop's WebView2 goes Low and back: idle for `idle_after`, it
/// goes Low; used, Normal at once.
#[derive(Debug)]
pub struct Rest {
    idle_after: Duration,
    low: bool,
    used_at: Instant,
}

impl Rest {
    pub fn new(idle_after: Duration, now: Instant) -> Rest {
        Rest {
            idle_after,
            low: false,
            used_at: now,
        }
    }

    /// `busy`: being used right now. The new level when it changes
    /// (`Some(true)`: Low), else `None`.
    pub fn update(&mut self, busy: bool, now: Instant) -> Option<bool> {
        if busy {
            self.used_at = now;
        }
        let low = !busy && now.saturating_duration_since(self.used_at) >= self.idle_after;
        if low == self.low {
            return None;
        }
        self.low = low;
        Some(low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drop_goes_low_only_after_resting_and_back_at_once_when_used() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut r = Rest::new(s(30), t0);
        // Resting, but not long enough yet.
        assert_eq!(r.update(false, t0 + s(29)), None);
        assert_eq!(r.update(false, t0 + s(30)), Some(true));
        // Asked once, not every tick.
        assert_eq!(r.update(false, t0 + s(31)), None);
        // The pointer comes near: Normal right away.
        assert_eq!(r.update(true, t0 + s(40)), Some(false));
        assert_eq!(r.update(true, t0 + s(41)), None);
        // Left again: the 30 s count from the last use.
        assert_eq!(r.update(false, t0 + s(70)), None);
        assert_eq!(r.update(false, t0 + s(71)), Some(true));
    }

    #[test]
    fn every_webview_is_created_with_the_surfaces_browser_arguments() {
        // WebView2 refuses a second window whose arguments differ from the first's.
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(
            conf["app"]["windows"][0]["additionalBrowserArgs"],
            crate::settings::BROWSER_ARGS
        );
        assert!(crate::settings::BROWSER_ARGS.contains("SpareRendererForSitePerProcess"));
    }

    #[test]
    fn a_clock_that_went_back_does_not_panic_or_go_low() {
        let t0 = Instant::now() + Duration::from_secs(100);
        let mut r = Rest::new(Duration::from_secs(30), t0);
        assert_eq!(r.update(false, t0 - Duration::from_secs(50)), None);
    }
}
