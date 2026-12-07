//! AirPods (and Beats) as on the iPhone:
//!
//! - **the card** (Settings › Features «AirPods»): when their case opens near
//!   the PC, or they connect, the island shows the model and the battery of
//!   each bud and of the case (`astra://airpods`);
//! - **«AirPods conectados»** (`general.airpods_pill`): when the user's
//!   AirPods connect (or their case opens nearby), a pill in the island with
//!   the model and the three batteries, as a quick alert (quick.rs `Hud::AirPods`);
//! - **ear detection** (`general.airpods_ear`): taken out of an ear, what
//!   plays pauses; put back within a few minutes, it plays on — only what
//!   ASTRA paused (`astra_core::airpods_ear`), only with the AirPods connected
//!   to this PC (the sound goes out through them);
//! - **noise control** (`general.airpods_noise`, experimental): the listening
//!   mode over AAP (`astra_core::aap`) where the platform can open the link
//!   (`astra_platform::aap`: Linux; Windows has no L2CAP for apps);
//! - **smarter** (airpods_smart.rs): «Cambiar solos al PC», «Aviso de volumen
//!   alto» and «Olvidaste los AirPods», which hear the AirPods through this
//!   scan too (the volume warning needs no scan: only the output's meter).
//!
//! The first three listen to Apple's Bluetooth LE advertisements (astra-platform
//! `ble`, passive: nothing is sent), read with `astra_core::airpods` and
//! followed by its `Tracker`: the user's paired model first, one connected
//! to something before one that is not, the strongest closer than −60 dBm;
//! the batteries it leaves out are kept a while with their age. Nothing is
//! stored or logged but that a card or pill was shown, or that ASTRA paused.
//! All off: no scan, no link.
//!
//! The Bluetooth "Connected" quick alert (quick.rs) asks `instead_of_connected`
//! first: when a card or the pill says it, the plain alert is left out.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use astra_core::aap::{self, NoiseMode, Packet, Session};
use astra_core::airpods::{self, Heard, Seen, Tell, Tracker};
use astra_core::airpods_ear::{EarDetector, EarEvent, Worn};
use astra_core::media::MediaCommand;
use astra_platform::aap::{AapError, AapLink};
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
    pub seen: Seen,
}

/// What is on, of the four (and the smarter three).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wants {
    card: bool,
    pill: bool,
    ear: bool,
    noise: bool,
    smart: crate::airpods_smart::SmartWants,
}

fn wants(core: &AppCore) -> Wants {
    let card = core.features.lock().airpods;
    let smart = crate::airpods_smart::wants(core);
    let g = core.general.lock();
    Wants {
        card,
        pill: g.airpods_pill,
        ear: g.airpods_ear,
        noise: g.airpods_noise,
        smart,
    }
}

impl Wants {
    /// The Bluetooth LE scan is needed.
    fn ble(self) -> bool {
        self.card || self.pill || self.ear || self.smart.ble()
    }
}

/// The app, once `apply` ran (airpods_smart.rs).
pub(crate) fn app() -> Option<&'static AppHandle> {
    APP.get()
}

/// The name of the output the sound goes out through, as last read.
pub(crate) fn output_name() -> Option<String> {
    OUTPUT.lock().clone()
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
/// Where the sound goes is read again this often while ear detection is on.
const OUTPUT_EVERY: Duration = Duration::from_secs(5);
/// After pausing, media still said playing this soon is the pause on its way.
const PAUSE_SETTLES: Duration = Duration::from_secs(3);

fn now_ms() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

// ── Ear detection ────────────────────────────────────────────────────────────

struct Ear {
    detector: EarDetector,
    /// When ASTRA paused (to tell its own pause from the user's play).
    paused_at: Option<Instant>,
}

static EAR: Mutex<Option<Ear>> = Mutex::new(None);
/// The name of the output the sound goes out through now (ear detection
/// acts only with the AirPods connected to this PC and in use).
static OUTPUT: Mutex<Option<String>> = Mutex::new(None);

fn playing() -> bool {
    crate::media::snapshot().info.is_some_and(|i| i.playing)
}

/// What the buds' change asks for, done (off any lock of `EAR`'s).
fn ear_event(event: Option<EarEvent>) {
    match event {
        Some(EarEvent::Pause) if playing() => {
            crate::media::command(MediaCommand::Pause);
            if let Some(e) = EAR.lock().as_mut() {
                e.detector.paused();
                e.paused_at = Some(Instant::now());
            }
            tracing::info!(target: "bluetooth", "AirPods out of the ear: paused");
        }
        Some(EarEvent::Resume) => {
            crate::media::command(MediaCommand::Play);
            if let Some(e) = EAR.lock().as_mut() {
                e.paused_at = None;
            }
            tracing::info!(target: "bluetooth", "AirPods back in the ear: playing again");
        }
        _ => {}
    }
}

/// The buds as heard, for the user's AirPods connected here.
fn ear_observe(worn: Worn) {
    let event = {
        let mut ear = EAR.lock();
        let Some(e) = ear.as_mut() else { return };
        e.detector.observe(now_ms(), worn)
    };
    ear_event(event);
}

/// Time passes for ear detection, and media playing by other means is
/// noticed (a pause of ASTRA's is then forgotten).
fn ear_tick() {
    let remembers = EAR.lock().as_ref().is_some_and(|e| e.detector.remembers_pause());
    let played_meanwhile = remembers && playing();
    let event = {
        let mut ear = EAR.lock();
        let Some(e) = ear.as_mut() else { return };
        if played_meanwhile && e.paused_at.is_none_or(|t| t.elapsed() >= PAUSE_SETTLES) {
            e.detector.media_playing();
            e.paused_at = None;
        }
        e.detector.tick(now_ms())
    };
    ear_event(event);
}

/// Whether the sound goes out through these AirPods now.
fn in_use_here(model: &airpods::Model) -> bool {
    OUTPUT.lock().as_deref().is_some_and(|n| airpods::name_matches(model, n))
}

fn read_output() {
    let name = astra_platform::audio::outputs()
        .ok()
        .and_then(|l| l.into_iter().find(|o| o.current))
        .map(|o| o.name);
    *OUTPUT.lock() = name;
}

// ── Start and stop ───────────────────────────────────────────────────────────

/// Starts or stops listening, as Settings asks (Features «AirPods»,
/// Settings › iPhone's AirPods switches).
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let _ = APP.set(app.clone());
    let w = wants(core);
    {
        let mut ear = EAR.lock();
        match (w.ear, ear.as_mut()) {
            (true, Some(e)) => e.detector.set_when(core.general.lock().airpods_ear_when),
            (true, None) => {
                *ear = Some(Ear {
                    detector: EarDetector::new(core.general.lock().airpods_ear_when),
                    paused_at: None,
                })
            }
            (false, _) => *ear = None,
        }
    }
    crate::airpods_smart::apply(core);
    apply_noise(app, w);
    let on = w.ble() || w.smart.any();
    let mut run = RUN.lock();
    if on == run.is_some() {
        return;
    }
    if let Some(r) = run.take() {
        r.stop.store(true, Ordering::Relaxed);
        r.watch.lock().take();
        TRACKER.lock().take();
        tracing::info!(target: "bluetooth", "AirPods off");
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
        let mut output_at: Option<Instant> = None;
        while !running.stop.load(Ordering::Relaxed) {
            if paired_at.is_none_or(|t| t.elapsed() >= PAIRED_EVERY) {
                *PAIRED.lock() = astra_platform::bluetooth::paired_names()
                    .into_iter()
                    .filter(|n| airpods::is_apple_audio_name(n))
                    .collect();
                paired_at = Some(Instant::now());
            }
            let now = APP.get().map(|a| {
                let core = a.state::<Arc<AppCore>>().inner().clone();
                (wants(&core), core)
            });
            let ble = now.as_ref().is_some_and(|(w, _)| w.ble());
            if !ble {
                // Only the volume warning is on: no scan.
                running.watch.lock().take();
            } else if running.watch.lock().is_none() && tried_at.is_none_or(|t| t.elapsed() >= RETRY_EVERY) {
                tried_at = Some(Instant::now());
                let w = ble::watch_apple(on_ad);
                // Switched off while it started: it goes with this.
                if !running.stop.load(Ordering::Relaxed) {
                    *running.watch.lock() = w;
                }
            }
            let loud = now.as_ref().is_some_and(|(w, _)| w.smart.loud);
            if EAR.lock().is_some() || loud {
                if output_at.is_none_or(|t| t.elapsed() >= OUTPUT_EVERY) {
                    read_output();
                    output_at = Some(Instant::now());
                }
                ear_tick();
            }
            if let Some((_, core)) = &now {
                crate::airpods_smart::tick(core);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(target: "bluetooth", "no thread for AirPods: {e}");
    }
}

/// ASTRA is quitting: the scan and the link stop.
pub fn stop() {
    if let Some(app) = APP.get() {
        crate::airpods_smart::stop(&app.state::<Arc<AppCore>>());
    }
    if let Some(r) = RUN.lock().take() {
        r.stop.store(true, Ordering::Relaxed);
        r.watch.lock().take();
    }
    if let Some(n) = NOISE.lock().take() {
        n.stop.store(true, Ordering::Relaxed);
    }
}

/// An advertisement heard (on Windows' thread: quick, no waiting).
fn on_ad(ad: ble::AppleAd) {
    if ad.rssi < airpods::MIN_RSSI {
        return;
    }
    let Some(reading) = airpods::decode(&ad.data) else { return };
    let now = now_ms();
    let heard = Heard {
        at_ms: now,
        rssi: ad.rssi,
        address: ad.address,
        reading,
    };
    let (tell, own) = {
        let paired = PAIRED.lock().clone();
        let mut t = TRACKER.lock();
        let Some(t) = t.as_mut() else { return };
        let tell = t.feed(heard, &paired);
        // The user's own AirPods, as this very message says.
        let own = t.follows(ad.address).then(|| t.own(now)).flatten();
        (tell, own)
    };
    if let Some(tell) = tell {
        tell_page(tell, own.is_some());
    }
    // Ear detection: the user's AirPods, connected here and in use.
    if let Some(s) = own {
        let r = s.reading;
        // The smarter ones (the switch, left by the PC) take what this very
        // message says, not the batteries filled in from earlier ones.
        crate::airpods_smart::heard_own(&reading);
        if r.model.shape.has_case() && r.linked && in_use_here(&r.model) {
            let (l, rt) = (r.left.is_some_and(|b| b.in_ear), r.right.is_some_and(|b| b.in_ear));
            ear_observe(Worn { left: l, right: rt });
        }
    }
}

/// A card (or the pill) to show, or the card on show updated. `own`: the
/// device is of the user's paired model.
fn tell_page(tell: Tell, own: bool) {
    let Some(app) = APP.get() else { return };
    let core = app.state::<Arc<AppCore>>();
    let w = wants(&core);
    match tell {
        Tell::Show(seen) if !w.card => {
            // The case opened nearby: with the card off, the pill — for the
            // user's own AirPods only.
            let shown = w.pill && own && crate::quick::show_airpods(app, &core, seen);
            if !shown {
                if let Some(t) = TRACKER.lock().as_mut() {
                    t.not_shown();
                }
            }
        }
        Tell::Update(_) if !w.card => {}
        Tell::Show(seen) => emit_card(app, &core, seen, false),
        Tell::Update(seen) => emit_card(app, &core, seen, true),
    }
}

fn emit_card(app: &AppHandle, core: &AppCore, seen: Seen, update: bool) {
    let id = if update {
        IDS.load(Ordering::Relaxed)
    } else {
        IDS.fetch_add(1, Ordering::Relaxed) + 1
    };
    let _ = app.emit_to(surface::LABEL, "astra://airpods", &AirPodsCard { id, update, seen });
    if !update {
        tracing::info!(target: "bluetooth", model = seen.reading.model.name, "AirPods card");
        // Like an arrival: the drop comes out, unless something asks for quiet.
        if !crate::notifications::quiet(core) && !surface::fullscreen_in_front() {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
    }
}

/// A Bluetooth audio device connected (quick.rs, before its alert): true
/// when the pill or the card says it instead (or just did), so the plain
/// "Connected" alert is left out.
pub fn instead_of_connected(app: &AppHandle, core: &AppCore, name: &str) -> bool {
    let w = wants(core);
    // Ear detection (and the volume warning) follow where the sound goes:
    // read it again soon.
    if w.ear || w.smart.loud {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(2));
            read_output();
        });
    }
    if !w.card && !w.pill {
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
        Some(Some(seen)) => {
            if w.pill && crate::quick::show_airpods(app, core, seen) {
                return true;
            }
            if w.card {
                emit_card(app, core, seen, false);
                return true;
            }
            if let Some(t) = TRACKER.lock().as_mut() {
                t.not_shown();
            }
            false
        }
    }
}

// ── Noise control (AAP) ──────────────────────────────────────────────────────

/// The listening mode as the Sound page, the palette and Settings see it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoiseStatus {
    /// This system can open the link at all (Linux; never on Windows).
    pub supported: bool,
    /// The switch is on.
    pub on: bool,
    /// The AirPods talked to now (their name), if any.
    pub device: Option<String>,
    /// Their mode now, once they said it.
    pub mode: Option<NoiseMode>,
    /// The modes they take (empty until they said their mode).
    pub modes: Vec<NoiseMode>,
}

struct NoiseRun {
    stop: Arc<AtomicBool>,
    asks: mpsc::Sender<NoiseMode>,
}

static NOISE: Mutex<Option<NoiseRun>> = Mutex::new(None);
static NOISE_STATE: Mutex<Option<NoiseStatus>> = Mutex::new(None);
/// Connected AirPods are looked for this often while there is no link.
const LOOK_EVERY: Duration = Duration::from_secs(10);

fn noise_status(on: bool) -> NoiseStatus {
    let mut s = NOISE_STATE.lock().clone().unwrap_or_default();
    s.supported = astra_platform::aap::supported();
    s.on = on;
    if !on {
        s = NoiseStatus {
            supported: s.supported,
            ..NoiseStatus::default()
        };
    }
    s
}

fn noise_changed(f: impl FnOnce(&mut NoiseStatus)) {
    f(NOISE_STATE.lock().get_or_insert_with(NoiseStatus::default));
    if let Some(app) = APP.get() {
        let on = app.state::<Arc<AppCore>>().general.lock().airpods_noise;
        let _ = app.emit("astra://airpods-noise", noise_status(on));
    }
}

/// The modes offered once the AirPods said theirs: all but what they refused.
fn offered(refused: &[NoiseMode]) -> Vec<NoiseMode> {
    NoiseMode::ALL.into_iter().filter(|m| !refused.contains(m)).collect()
}

/// Opens or closes the AAP link: with noise control on (or, on Linux, ear
/// detection, which then hears the AirPods' own ear notifications), where
/// the platform has a link at all.
fn apply_noise(app: &AppHandle, w: Wants) {
    let wanted = astra_platform::aap::supported() && (w.noise || w.ear || w.smart.switch);
    let mut run = NOISE.lock();
    if wanted == run.is_some() {
        return;
    }
    if let Some(r) = run.take() {
        r.stop.store(true, Ordering::Relaxed);
        *NOISE_STATE.lock() = None;
        let _ = app.emit("astra://airpods-noise", noise_status(false));
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<NoiseMode>();
    let flag = stop.clone();
    let spawned = std::thread::Builder::new()
        .name("astra-airpods-aap".into())
        .spawn(move || noise_loop(&flag, &rx));
    match spawned {
        Ok(_) => *run = Some(NoiseRun { stop, asks: tx }),
        Err(e) => tracing::warn!(target: "bluetooth", "no thread for the AirPods link: {e}"),
    }
}

fn noise_loop(stop: &AtomicBool, asks: &mpsc::Receiver<NoiseMode>) {
    let mut link: Option<(AapLink, Session)> = None;
    let mut looked: Option<Instant> = None;
    let mut refused: Vec<NoiseMode> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let Some((l, session)) = link.as_mut() else {
            // Asks while there is no link: dropped (the page shows no choice then).
            while asks.try_recv().is_ok() {}
            if looked.is_some_and(|t| t.elapsed() < LOOK_EVERY) {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
            looked = Some(Instant::now());
            let Some(target) = astra_platform::aap::connected_airpods() else {
                continue;
            };
            match open_link(target.address) {
                Ok(l) => {
                    tracing::info!(target: "bluetooth", "AirPods link open");
                    refused.clear();
                    noise_changed(|s| {
                        s.device = Some(target.name.clone());
                        s.mode = None;
                        s.modes = Vec::new();
                    });
                    link = Some((l, Session::new()));
                }
                Err(e) => tracing::debug!(target: "bluetooth", %e, "AirPods link not opened"),
            }
            continue;
        };
        let now = now_ms();
        for mode in asks.try_iter() {
            if let Err(e) = l.send(&session.ask(mode, now)) {
                tracing::debug!(target: "bluetooth", %e, "AirPods mode not sent");
            }
        }
        if let Some(mode) = session.expire(now) {
            // Not echoed: not this model's (Adaptive on AirPods Pro 1…).
            if !refused.contains(&mode) && session.mode != Some(mode) {
                refused.push(mode);
            }
            let (current, modes) = (session.mode, offered(&refused));
            noise_changed(|s| {
                s.mode = current;
                s.modes = modes;
            });
        }
        match l.recv(Duration::from_millis(500)) {
            Ok(Some(bytes)) => {
                let Some(p) = aap::parse(&bytes) else { continue };
                if let Some(mode) = session.received(&p) {
                    let modes = offered(&refused);
                    noise_changed(|s| {
                        s.mode = Some(mode);
                        s.modes = modes;
                    });
                }
                if let Packet::Ears { primary, secondary } = p {
                    // Which bud is the primary is not said here: taken as the
                    // right one (only which buds are in counts).
                    let worn = aap::worn(primary, secondary, false);
                    ear_observe(worn);
                    crate::airpods_smart::ears(worn);
                }
            }
            Ok(None) => {
                ear_tick();
            }
            Err(e) => {
                tracing::info!(target: "bluetooth", %e, "AirPods link closed");
                link = None;
                looked = Some(Instant::now());
                if let Some(ear) = EAR.lock().as_mut() {
                    ear.detector.forget();
                }
                noise_changed(|s| {
                    s.device = None;
                    s.mode = None;
                    s.modes = Vec::new();
                });
            }
        }
    }
}

fn open_link(address: u64) -> Result<AapLink, AapError> {
    let l = AapLink::open(address)?;
    for p in aap::OPENING {
        l.send(p)?;
    }
    Ok(l)
}

#[tauri::command]
pub fn airpods_noise(core: tauri::State<'_, Arc<AppCore>>) -> NoiseStatus {
    noise_status(core.general.lock().airpods_noise)
}

/// Sets the listening mode; the answer comes as `astra://airpods-noise`
/// once the AirPods echo it.
#[tauri::command]
pub fn airpods_noise_set(core: tauri::State<'_, Arc<AppCore>>, mode: String) -> Result<NoiseStatus, String> {
    let mode = NoiseMode::parse(&mode).ok_or("invalid")?;
    let on = core.general.lock().airpods_noise;
    if !on {
        return Err("off".into());
    }
    if !astra_platform::aap::supported() {
        return Err("unsupported".into());
    }
    let status = noise_status(true);
    if status.device.is_none() || !status.modes.contains(&mode) {
        return Err("notConnected".into());
    }
    let run = NOISE.lock();
    let Some(r) = run.as_ref() else {
        return Err("notConnected".into());
    };
    r.asks.send(mode).map_err(|_| "notConnected".to_string())?;
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_offered_leave_out_the_refused() {
        assert_eq!(offered(&[]), NoiseMode::ALL.to_vec());
        assert_eq!(
            offered(&[NoiseMode::Adaptive]),
            vec![NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency]
        );
    }

    #[test]
    fn noise_status_is_empty_while_off() {
        *NOISE_STATE.lock() = Some(NoiseStatus {
            device: Some("AirPods Pro".into()),
            mode: Some(NoiseMode::Anc),
            modes: NoiseMode::ALL.to_vec(),
            ..NoiseStatus::default()
        });
        let off = noise_status(false);
        assert!(!off.on && off.device.is_none() && off.modes.is_empty());
        let on = noise_status(true);
        assert!(on.on && on.mode == Some(NoiseMode::Anc));
        assert_eq!(on.supported, cfg!(target_os = "linux"));
        *NOISE_STATE.lock() = None;
    }
}
