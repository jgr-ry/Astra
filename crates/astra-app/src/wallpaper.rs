//! The wallpaper's colour and how bright its top is (Settings › Appearance),
//! read only while something wants them — the «Wallpaper» accent, or the
//! glass (its tint gets stronger over a bright wallpaper so the text keeps
//! reading) — and again whenever the wallpaper changes: Windows says so
//! (`SystemEvent::Wallpaper`, from WM_SETTINGCHANGE), and a look every few
//! minutes catches what it does not announce (a slideshow's next picture).
//! That look reads only the file's name, size and time; the picture is
//! decoded (shrunk to 96 px by Windows) only when they changed, and the
//! colour picked by astra-core `wallpaper`. Every window then gets the new
//! snapshot and the colour cross-fades in (ui/src/shared/look.ts).

use std::sync::OnceLock;
use std::time::Duration;

use astra_core::config::{AccentSource, AppearanceConfig};
use parking_lot::{Condvar, Mutex};
use serde::Serialize;
use tauri::{AppHandle, Manager};

/// How often the wallpaper's file is looked at while wanted.
const POLL: Duration = Duration::from_secs(180);
/// Windows announces a new wallpaper before its own copy is written: wait a little.
const SETTLE: Duration = Duration::from_millis(1200);
/// The picture's longer side once shrunk: plenty for its main colours.
const SIDE: u32 = 96;

/// What the windows get (`SettingsSnapshot::wallpaper`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperInfo {
    /// `#rrggbb`; none for a wallpaper without colour (greys, black and white).
    pub accent: Option<String>,
    /// 0 (black) – 1 (white): the top fifth of the wallpaper, behind the island.
    pub top_luminance: f64,
}

#[derive(Default)]
struct State {
    wanted: bool,
    started: bool,
    /// Read now (`Some(true)`: after letting Windows settle).
    poke: Option<bool>,
    signature: Option<String>,
    info: Option<WallpaperInfo>,
}

static STATE: Mutex<State> = Mutex::new(State {
    wanted: false,
    started: false,
    poke: None,
    signature: None,
    info: None,
});
static WAKE: Condvar = Condvar::new();
static APP: OnceLock<AppHandle> = OnceLock::new();

/// The wallpaper as last read, while something wants it.
pub fn current() -> Option<WallpaperInfo> {
    let s = STATE.lock();
    if s.wanted {
        s.info.clone()
    } else {
        None
    }
}

/// Whether these settings want the wallpaper read.
fn wanted(a: &AppearanceConfig) -> bool {
    a.glass || a.accent == AccentSource::Wallpaper
}

/// Starts or stops following the wallpaper as Appearance asks.
pub fn apply(app: &AppHandle, a: &AppearanceConfig) {
    let _ = APP.set(app.clone());
    let want = wanted(a);
    let start = {
        let mut s = STATE.lock();
        let was = s.wanted;
        s.wanted = want;
        if want && !was {
            s.poke = Some(false);
        }
        let start = want && !s.started;
        s.started |= start;
        start
    };
    WAKE.notify_all();
    if start {
        let spawned = std::thread::Builder::new().name("astra-wallpaper".into()).spawn(run);
        if let Err(err) = spawned {
            tracing::warn!(target: "windows", %err, "cannot follow the wallpaper");
            STATE.lock().started = false;
        }
    }
}

/// Windows said the wallpaper changed.
pub fn changed() {
    let mut s = STATE.lock();
    if s.wanted {
        s.poke = Some(true);
        WAKE.notify_all();
    }
}

fn run() {
    loop {
        let (settle, known) = {
            let mut s = STATE.lock();
            if !s.wanted {
                WAKE.wait(&mut s);
                continue;
            }
            if s.poke.is_none() {
                let _ = WAKE.wait_for(&mut s, POLL);
            }
            if !s.wanted {
                continue;
            }
            (s.poke.take().unwrap_or(false), s.signature.clone())
        };
        if crate::system::suspended() {
            continue;
        }
        if settle {
            std::thread::sleep(SETTLE);
        }
        let signature = astra_platform::wallpaper::signature();
        if signature.is_some() && signature == known {
            continue;
        }
        let info = read();
        let changed = {
            let mut s = STATE.lock();
            s.signature = signature;
            let changed = s.info != info;
            s.info = info;
            changed
        };
        if changed {
            tracing::info!(target: "windows", wallpaper = ?current(), "wallpaper read");
            if let Some(app) = APP.get() {
                let core = app.state::<std::sync::Arc<crate::AppCore>>();
                crate::settings::broadcast(app, &core);
            }
        }
    }
}

fn read() -> Option<WallpaperInfo> {
    let picture = astra_platform::wallpaper::picture(SIDE)?;
    let look = astra_core::wallpaper::analyse(&picture.pixels, picture.width)?;
    Some(WallpaperInfo {
        accent: look.accent.map(astra_core::wallpaper::hex),
        top_luminance: (look.top_luminance * 1000.0).round() / 1000.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_glass_or_the_wallpaper_accent_read_the_wallpaper() {
        let mut a = AppearanceConfig::default();
        assert!(!wanted(&a), "the default reads nothing");
        a.glass = true;
        assert!(wanted(&a));
        a.glass = false;
        a.accent = AccentSource::Wallpaper;
        assert!(wanted(&a));
        a.accent = AccentSource::Astra;
        assert!(!wanted(&a));
    }
}
