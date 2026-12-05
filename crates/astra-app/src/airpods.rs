//! AirPods (and Beats) as on the iPhone: when their case opens near the PC,
//! or they connect, the island shows a card with the model and the battery of
//! each bud and of the case (`astra://airpods`).
//!
//! Listens to Apple's Bluetooth LE advertisements (astra-platform `ble`,
//! passive: nothing is sent), reads them with `astra_core::airpods` and lets
//! its `Tracker` decide: one card per opening of the lid (or connection), for
//! the strongest device closer than −60 dBm, the user's paired model first.
//! Nothing is stored or logged but that a card was shown. Off: no scan.
//!
//! The Bluetooth "Connected" quick alert (quick.rs) asks `instead_of_connected`
//! first: when a card says it, the plain alert is left out.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use astra_core::airpods::{self, Heard, Reading, Tell, Tracker};
use astra_platform::ble::{self, BleWatch};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

/// What the island shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AirPodsCard {
    /// The same for a card and its updates; a new card, a new id.
    pub id: u64,
    /// An update of the card on show (no new entrance).
    pub update: bool,
    #[serde(flatten)]
    pub reading: Reading,
}

struct Running {
    /// The scan (none while Bluetooth is off: tried again every minute).
    watch: Mutex<Option<BleWatch>>,
    stop: Arc<AtomicBool>,
}

static RUN: Mutex<Option<Arc<Running>>> = Mutex::new(None);
static TRACKER: Mutex<Option<Tracker>> = Mutex::new(None);
/// The paired devices' names, read now and then (off the scan's thread).
static PAIRED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static IDS: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();

/// The paired devices are read again this often.
const PAIRED_EVERY: Duration = Duration::from_secs(300);
/// A scan that could not start (Bluetooth off) is tried again this often.
const RETRY_EVERY: Duration = Duration::from_secs(60);

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Starts or stops listening, as Settings › Features asks.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let _ = APP.set(app.clone());
    let on = core.features.lock().airpods;
    let mut run = RUN.lock();
    if on == run.is_some() {
        return;
    }
    if let Some(r) = run.take() {
        r.stop.store(true, Ordering::Relaxed);
        r.watch.lock().take();
        TRACKER.lock().take();
        tracing::info!(target: "bluetooth", "AirPods card off");
        return;
    }
    let running = Arc::new(Running {
        watch: Mutex::new(None),
        stop: Arc::new(AtomicBool::new(false)),
    });
    *TRACKER.lock() = Some(Tracker::new());
    *run = Some(running.clone());
    drop(run);
    let spawned = std::thread::Builder::new().name("astra-airpods".into()).spawn(move || {
        let mut paired_at: Option<Instant> = None;
        let mut tried_at: Option<Instant> = None;
        while !running.stop.load(Ordering::Relaxed) {
            if paired_at.is_none_or(|t| t.elapsed() >= PAIRED_EVERY) {
                *PAIRED.lock() = astra_platform::bluetooth::paired_names()
                    .into_iter()
                    .filter(|n| airpods::is_apple_audio_name(n))
                    .collect();
                paired_at = Some(Instant::now());
            }
            if running.watch.lock().is_none() && tried_at.is_none_or(|t| t.elapsed() >= RETRY_EVERY) {
                tried_at = Some(Instant::now());
                let w = ble::watch_apple(on_ad);
                // Switched off while it started: it goes with this.
                if !running.stop.load(Ordering::Relaxed) {
                    *running.watch.lock() = w;
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(target: "bluetooth", "no thread for the AirPods card: {e}");
    }
}

/// ASTRA is quitting: the scan stops.
pub fn stop() {
    if let Some(r) = RUN.lock().take() {
        r.stop.store(true, Ordering::Relaxed);
        r.watch.lock().take();
    }
}

/// An advertisement heard (on Windows' thread: quick, no waiting).
fn on_ad(ad: ble::AppleAd) {
    if ad.rssi < airpods::MIN_RSSI {
        return;
    }
    let Some(reading) = airpods::decode(&ad.data) else { return };
    let heard = Heard {
        at_ms: now_ms(),
        rssi: ad.rssi,
        address: ad.address,
        reading,
    };
    let tell = {
        let paired = PAIRED.lock().clone();
        let mut t = TRACKER.lock();
        let Some(t) = t.as_mut() else { return };
        t.feed(heard, &paired)
    };
    if let Some(tell) = tell {
        tell_page(tell);
    }
}

fn tell_page(tell: Tell) {
    let Some(app) = APP.get() else { return };
    let core = app.state::<Arc<AppCore>>();
    let (update, reading) = match tell {
        Tell::Show(r) => (false, r),
        Tell::Update(r) => (true, r),
    };
    let id = if update {
        IDS.load(Ordering::Relaxed)
    } else {
        IDS.fetch_add(1, Ordering::Relaxed) + 1
    };
    let _ = app.emit_to(surface::LABEL, "astra://airpods", &AirPodsCard { id, update, reading });
    if !update {
        tracing::info!(target: "bluetooth", model = reading.model.name, "AirPods card");
        // Like an arrival: the drop comes out, unless something asks for quiet.
        if !crate::notifications::quiet(&core) && !surface::fullscreen_in_front() {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
    }
}

/// A Bluetooth audio device connected (quick.rs, before its alert): true
/// when the AirPods card says it instead (or just did), so the plain
/// "Connected" alert is left out.
pub fn instead_of_connected(core: &AppCore, name: &str) -> bool {
    if !core.features.lock().airpods {
        return false;
    }
    let answer = {
        let mut t = TRACKER.lock();
        let Some(t) = t.as_mut() else { return false };
        t.connected(now_ms(), name)
    };
    match answer {
        None => false,
        Some(None) => true,
        Some(Some(reading)) => {
            tell_page(Tell::Show(reading));
            true
        }
    }
}
