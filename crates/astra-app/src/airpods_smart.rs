//! AirPods, smarter (Settings › iPhone › AirPods), each on its own switch,
//! all off by default:
//!
//! - **«Cambiar solos al PC»** (`general.airpods_switch`): the user's AirPods
//!   put in an ear while connected to this PC but the sound goes out through
//!   something else, the default output moves to them (the same switch as
//!   «Salida de sonido», `astra_platform::audio::set_output`) with «Sonido en
//!   tus AirPods» in the island; a tap on it within a few seconds undoes it.
//!   Optionally (`airpods_switch_back`), both out for some minutes, back to
//!   where the sound went before. The decisions are `astra_core::
//!   airpods_switch`'s (it does not fight the user's own choice of output).
//! - **«Aviso de volumen alto»** (`general.airpods_loud`): while the sound
//!   goes out through AirPods, the output's volume and peak meter are read
//!   once a second (`astra_platform::audio::output_level`, Windows), the
//!   level at the ear *estimated* and the week's dose added up against the
//!   WHO's limit (`astra_core::hearing`); past it, a warning in the island,
//!   and with `airpods_loud_lower` the volume goes down to about 80 dB. Only
//!   daily totals are kept (state/hearing.json), on this PC.
//! - **«Olvidaste los AirPods»** (`general.airpods_left`): the PC locked and
//!   the user's AirPods still heard next to it, out of the ears; at the
//!   unlock, «Tus AirPods se quedaron junto al PC» in the island, and a line
//!   in «Mientras no estabas» (`astra_core::airpods_left`).
//!
//! The first and the last hear the AirPods through airpods.rs's Bluetooth LE
//! scan (or, on Linux, the AAP link's ear notifications). Nothing leaves the
//! PC; the logs say what was done, never a device's address.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use astra_core::airpods::{self, Model, Reading};
use astra_core::airpods_ear::Worn;
use astra_core::airpods_left::LeftBehind;
use astra_core::airpods_switch::{self, AutoSwitch, Outputs, Switch};
use astra_core::hearing::{self, Dose, Sample};
use astra_platform::audio::{self, OutputKind, SoundOutput};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::quick::{self, Hud};
use crate::AppCore;

const HEARING_FILE: &str = "hearing.json";
/// The outputs are read this often while «Cambiar solos al PC» is on.
const OUTPUTS_EVERY: Duration = Duration::from_secs(2);
/// The output's level is read this often while the AirPods play.
const LEVEL_EVERY: Duration = Duration::from_secs(1);
/// The week's dose is written down this often while it grows.
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// A warning that could not show (Do not disturb, a full-screen app) is
/// tried again this often.
const WARN_AGAIN: Duration = Duration::from_secs(30);
/// The «Sonido en tus AirPods» alert's time on show (ui/src/state/hud.ts).
const ROUTE_ALERT: Duration = Duration::from_millis(6_500);
/// The last minute of levels: what «Bajar el volumen solo» brings to 80 dB.
const RECENT: usize = 60;
/// After the unlock, the island has settled before it says something.
const AFTER_UNLOCK: Duration = Duration::from_millis(1_500);
/// «Hola de nuevo» greets at the same unlock (welcome.rs): its card is on
/// show 6.5 s and takes a moment to leave (ui/src/state/hud.ts); said
/// sooner, this alert would take its place before it is read.
const AFTER_GREETING: Duration = Duration::from_millis(7_000);

/// How long after the unlock «Olvidaste los AirPods» is said.
fn left_alert_after(greeted: bool) -> Duration {
    if greeted {
        AFTER_GREETING
    } else {
        AFTER_UNLOCK
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct SmartWants {
    pub switch: bool,
    pub loud: bool,
    pub left: bool,
}

pub(crate) fn wants(core: &AppCore) -> SmartWants {
    let g = core.general.lock();
    SmartWants {
        switch: g.airpods_switch,
        loud: g.airpods_loud && audio::meter_available(),
        left: g.airpods_left,
    }
}

impl SmartWants {
    /// The Bluetooth LE scan is needed (ears, AirPods near the PC).
    pub fn ble(self) -> bool {
        self.switch || self.left
    }

    pub fn any(self) -> bool {
        self.switch || self.loud || self.left
    }
}

fn mono_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn app() -> Option<&'static AppHandle> {
    crate::airpods::app()
}

/// An output that is the user's AirPods (or Beats): their model's family
/// when known ("AirPods Pro de Jose" for AirPods Pro 2), else any AirPods or
/// Beats by name.
fn is_airpods(o: &SoundOutput, model: Option<&Model>) -> bool {
    if o.kind != OutputKind::Headphones && o.kind != OutputKind::Other {
        return false;
    }
    match model {
        Some(m) => airpods::name_matches(m, &o.name),
        None => airpods::is_apple_audio_name(&o.name),
    }
}

// ── «Cambiar solos al PC» ────────────────────────────────────────────────────

struct Route {
    auto: AutoSwitch,
    /// The outputs as last read, with their names.
    outputs: Outputs,
    names: Vec<(String, String)>,
    /// The user's AirPods' model, once heard.
    model: Option<Model>,
    read_at: Option<Instant>,
}

static ROUTE: Mutex<Option<Route>> = Mutex::new(None);

fn back_after(core: &AppCore) -> Option<u64> {
    let g = core.general.lock();
    g.airpods_switch_back
        .then(|| u64::from(airpods_switch::back_minutes(g.airpods_switch_minutes)) * 60_000)
}

fn name_of(r: &Route, id: &str) -> String {
    r.names
        .iter()
        .find(|(i, _)| i == id)
        .map(|(_, n)| n.clone())
        .unwrap_or_default()
}

/// The outputs now, as the decisions want them.
fn read_outputs(model: Option<&Model>) -> Option<(Outputs, Vec<(String, String)>)> {
    let list = audio::outputs().ok()?;
    let current = list.iter().find(|o| o.current).map(|o| o.id.clone());
    let pods = list.iter().find(|o| is_airpods(o, model)).map(|o| o.id.clone());
    let names = list.iter().map(|o| (o.id.clone(), o.name.clone())).collect();
    Some((
        Outputs {
            current,
            airpods: pods,
            listed: list.into_iter().map(|o| o.id).collect(),
        },
        names,
    ))
}

fn route_tick(now: u64) {
    let model = {
        let r = ROUTE.lock();
        let Some(r) = r.as_ref() else { return };
        if r.read_at.is_some_and(|t| t.elapsed() < OUTPUTS_EVERY) {
            None
        } else {
            Some(r.model)
        }
    };
    // Read off the lock (a COM call of its own).
    let fresh = model.and_then(|m| read_outputs(m.as_ref()));
    let action = {
        let mut r = ROUTE.lock();
        let Some(r) = r.as_mut() else { return };
        if model.is_some() {
            r.read_at = Some(Instant::now());
        }
        if let Some((o, names)) = fresh {
            r.auto.outputs(now, &o);
            r.outputs = o;
            r.names = names;
        }
        let o = r.outputs.clone();
        r.auto.tick(now, &o).map(|s| {
            let name = match &s {
                Switch::ToAirPods { to, .. } | Switch::Back { to } => name_of(r, to),
            };
            (s, name)
        })
    };
    if let Some((s, name)) = action {
        act(s, name);
    }
}

fn act(s: Switch, name: String) {
    let (id, back) = match &s {
        Switch::ToAirPods { to, .. } => (to.clone(), false),
        Switch::Back { to } => (to.clone(), true),
    };
    if let Err(e) = audio::set_output(&id) {
        tracing::info!(target: "bluetooth", error = %e, back, "AirPods: the sound could not be moved");
        if let Some(r) = ROUTE.lock().as_mut() {
            r.auto.failed();
        }
        return;
    }
    // The next read sees the change at once (ASTRA's own).
    if let Some(r) = ROUTE.lock().as_mut() {
        r.read_at = None;
    }
    tracing::info!(target: "bluetooth", back, "AirPods: the sound moved by itself");
    let Some(app) = app() else { return };
    let core = app.state::<Arc<AppCore>>();
    let hud = Hud::AirPodsRoute { name, back, undo: !back };
    if !back {
        crate::surface::over_fullscreen(ROUTE_ALERT);
    }
    quick::show_if(app, &core, hud);
}

/// «Deshacer» on «Sonido en tus AirPods» (a tap on the island while it shows).
#[tauri::command]
pub async fn airpods_route_undo() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let (from, name) = {
            let mut r = ROUTE.lock();
            let Some(r) = r.as_mut() else { return Ok(false) };
            let Some(from) = r.auto.undo(mono_ms()) else {
                return Ok(false);
            };
            r.read_at = None;
            let name = name_of(r, &from);
            (from, name)
        };
        audio::set_output(&from)?;
        tracing::info!(target: "bluetooth", "AirPods: the switch was undone");
        if let Some(app) = app() {
            let core = app.state::<Arc<AppCore>>();
            quick::show_if(
                app,
                &core,
                Hud::AirPodsRoute {
                    name,
                    back: true,
                    undo: false,
                },
            );
        }
        Ok(true)
    })
    .await
    .map_err(|_| "system".to_string())?
}

/// The sound just moved to `name` because ASTRA moved it: its own alert says
/// so, and the plain «Ahora suena por …» is left out.
pub fn said_output(name: &str) -> bool {
    let r = ROUTE.lock();
    let Some(r) = r.as_ref() else { return false };
    let now = mono_ms();
    r.names
        .iter()
        .any(|(id, n)| n.eq_ignore_ascii_case(name.trim()) && r.auto.just_moved_to(now, id))
}

// ── «Aviso de volumen alto» ──────────────────────────────────────────────────

struct Loud {
    dose: Dose,
    recent: VecDeque<f64>,
    read_at: Option<Instant>,
    saved_at: Instant,
    dirty: bool,
    /// The AirPods were the output at the last reading.
    on_airpods: bool,
    /// A warning to say, and the volume it was lowered to; when last tried.
    pending: Option<(u32, Option<u8>, Option<Instant>)>,
}

static LOUD: Mutex<Option<Loud>> = Mutex::new(None);

/// Today, as days from 1970-01-01 in local time.
fn today() -> i64 {
    let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap_or_default();
    chrono::Local::now().date_naive().signed_duration_since(epoch).num_days()
}

fn load_dose(core: &AppCore) -> Dose {
    std::fs::read(core.paths.state.join(HEARING_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_dose(core: &AppCore, dose: &Dose) {
    let Ok(bytes) = serde_json::to_vec(dose) else { return };
    if let Err(e) = astra_core::backup::write_atomic(&core.paths.state.join(HEARING_FILE), &bytes) {
        tracing::warn!(target: "core", error = %e, "cannot keep the week's headphone dose");
    }
}

/// Whether the sound goes out through AirPods now (any the PC has: an
/// AirPods output connected to this PC is the user's).
fn airpods_output() -> bool {
    crate::airpods::output_name().is_some_and(|n| airpods::is_apple_audio_name(&n))
}

/// Lowers the volume so the last minute would have been about 80 dB; the
/// volume after (0–100), if it was lowered.
fn lower(volume_db: f32, recent: &VecDeque<f64>) -> Option<u8> {
    let levels: Vec<f64> = recent.iter().copied().collect();
    let target = hearing::safe_volume_db(volume_db, hearing::leq(&levels)?)?;
    match audio::set_output_volume_db(target) {
        Ok(v) => {
            tracing::info!(target: "bluetooth", volume = v, "loud audio: the volume was lowered");
            Some(v)
        }
        Err(e) => {
            tracing::info!(target: "bluetooth", error = %e, "loud audio: the volume could not be lowered");
            None
        }
    }
}

fn loud_tick(core: &AppCore) {
    let due = LOUD
        .lock()
        .as_ref()
        .is_some_and(|l| l.read_at.is_none_or(|t| t.elapsed() >= LEVEL_EVERY));
    if !due {
        return say_loud(core);
    }
    let here = airpods_output();
    // Read off the lock (a COM call of its own).
    let level = if here { audio::output_level().ok() } else { None };
    let lower_on = core.general.lock().airpods_loud_lower;
    let mut save = None;
    {
        let mut l = LOUD.lock();
        let Some(l) = l.as_mut() else { return };
        let dt = l.read_at.map_or(0.0, |t| t.elapsed().as_secs_f64());
        l.read_at = Some(Instant::now());
        let day = today();
        let newly = here && !l.on_airpods;
        l.on_airpods = here;
        if let Some(level) = level {
            let sample = Sample {
                volume_db: level.volume_db,
                peak: level.peak,
                muted: level.muted,
                meter_after_volume: !level.hardware_volume,
            };
            if let Some(db) = hearing::estimate_db(&sample) {
                l.dose.add(day, db, dt);
                l.dirty = true;
                l.recent.push_back(db);
                while l.recent.len() > RECENT {
                    l.recent.pop_front();
                }
            } else {
                // Silence: the level shown fades instead of staying as it was.
                l.recent.pop_front();
            }
            // As the iPhone: past the limit, the next time they are the
            // output the volume starts lower (it can be turned up again).
            if newly && lower_on && l.dose.percent(day) >= 100.0 && level.volume_db > -20.0 {
                let target = level.volume_db - 6.0;
                if let Ok(v) = audio::set_output_volume_db(target) {
                    tracing::info!(target: "bluetooth", volume = v, "loud audio: started lower, past the week's limit");
                }
            }
            if let Some(percent) = l.dose.check(day) {
                tracing::info!(target: "bluetooth", percent, "loud audio: past the week's limit");
                let lowered = if lower_on { lower(level.volume_db, &l.recent) } else { None };
                l.pending = Some((percent, lowered, None));
                l.dirty = true;
            }
        } else if !here {
            l.recent.clear();
        }
        if l.dirty && l.saved_at.elapsed() >= SAVE_EVERY {
            l.dirty = false;
            l.saved_at = Instant::now();
            save = Some(l.dose.clone());
        }
    }
    if let Some(d) = save {
        save_dose(core, &d);
    }
    say_loud(core);
}

/// The warning waiting, said when it may show.
fn say_loud(core: &AppCore) {
    let ask = {
        let mut l = LOUD.lock();
        let Some(l) = l.as_mut() else { return };
        match l.pending.as_mut() {
            Some((p, lowered, tried)) if tried.is_none_or(|t| t.elapsed() >= WARN_AGAIN) => {
                *tried = Some(Instant::now());
                Some((*p, *lowered))
            }
            _ => None,
        }
    };
    let Some((percent, lowered)) = ask else { return };
    let Some(app) = app() else { return };
    if quick::show_if(app, core, Hud::AirPodsLoud { percent, lowered }) {
        if let Some(l) = LOUD.lock().as_mut() {
            l.pending = None;
        }
    }
}

/// How the week stands, for Settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HearingStatus {
    /// The level can be read here (Windows).
    pub supported: bool,
    pub on: bool,
    /// The last seven days as a share of the WHO's weekly limit (estimated).
    pub percent: f64,
    /// The last minute's level through the AirPods, dB (estimated), while they play.
    pub now_db: Option<f64>,
}

#[tauri::command]
pub fn airpods_hearing(core: tauri::State<'_, Arc<AppCore>>) -> HearingStatus {
    let on = core.general.lock().airpods_loud;
    let (percent, now_db) = match LOUD.lock().as_ref() {
        Some(l) => {
            let recent: Vec<f64> = l.recent.iter().copied().collect();
            (l.dose.percent(today()), hearing::leq(&recent))
        }
        None if on => (load_dose(&core).percent(today()), None),
        None => (0.0, None),
    };
    HearingStatus {
        supported: audio::meter_available(),
        on,
        percent: (percent * 10.0).round() / 10.0,
        now_db: now_db.map(|d| d.round()),
    }
}

// ── «Olvidaste los AirPods» ──────────────────────────────────────────────────

static LEFT: Mutex<Option<LeftBehind>> = Mutex::new(None);

/// The session was locked (true) or unlocked (false): system.rs.
pub fn session_locked(locked: bool) {
    let now = unix_ms();
    let forgot = {
        let mut l = LEFT.lock();
        let Some(l) = l.as_mut() else { return };
        if locked {
            l.away(now);
            None
        } else {
            l.back(now)
        }
    };
    let Some(f) = forgot else { return };
    tracing::info!(
        target: "bluetooth",
        minutes = f.back_at.saturating_sub(f.left_at) / 60_000,
        "AirPods left by the PC while away"
    );
    // system.rs decides the greeting first, at the same unlock.
    let wait = left_alert_after(crate::welcome::greeted_recently());
    let spawned = std::thread::Builder::new().name("astra-airpods-left".into()).spawn(move || {
        std::thread::sleep(wait);
        let Some(app) = app() else { return };
        let core = app.state::<Arc<AppCore>>();
        quick::show_if(
            app,
            &core,
            Hud::AirPodsLeft {
                model: f.model.to_string(),
            },
        );
    });
    if let Err(e) = spawned {
        tracing::warn!(target: "bluetooth", "no thread to say the AirPods were left: {e}");
    }
}

/// For «Mientras no estabas» (away.rs): the model of the AirPods left by the
/// PC in that absence (Unix ms), if they were.
pub fn left_during(since: i64, until: i64) -> Option<String> {
    let (since, until) = (u64::try_from(since).ok()?, u64::try_from(until).ok()?);
    LEFT.lock().as_ref()?.during(since, until).map(|f| f.model.to_string())
}

// ── From airpods.rs ──────────────────────────────────────────────────────────

/// Starts or forgets each one, as Settings asks.
pub(crate) fn apply(core: &AppCore) {
    let w = wants(core);
    {
        let mut r = ROUTE.lock();
        match (w.switch, r.as_mut()) {
            (true, Some(r)) => r.auto.set_back_after(back_after(core)),
            (true, None) => {
                *r = Some(Route {
                    auto: AutoSwitch::new(back_after(core)),
                    outputs: Outputs::default(),
                    names: Vec::new(),
                    model: None,
                    read_at: None,
                })
            }
            (false, _) => *r = None,
        }
    }
    {
        let mut l = LOUD.lock();
        match (w.loud, l.is_some()) {
            (true, false) => {
                *l = Some(Loud {
                    dose: load_dose(core),
                    recent: VecDeque::new(),
                    read_at: None,
                    saved_at: Instant::now(),
                    dirty: false,
                    on_airpods: false,
                    pending: None,
                })
            }
            (false, true) => {
                if let Some(old) = l.take() {
                    if old.dirty {
                        save_dose(core, &old.dose);
                    }
                }
            }
            _ => {}
        }
    }
    let mut left = LEFT.lock();
    match (w.left, left.is_some()) {
        (true, false) => *left = Some(LeftBehind::new()),
        (false, true) => *left = None,
        _ => {}
    }
}

/// Every half second, on airpods.rs's thread.
pub(crate) fn tick(core: &AppCore) {
    route_tick(mono_ms());
    loud_tick(core);
}

/// The user's own AirPods heard (their Proximity Pairing message, strong
/// enough): which buds are in, for the switch; near the PC, for the lock.
pub(crate) fn heard_own(r: &Reading) {
    if r.model.shape.has_case() && r.linked {
        let worn = Worn {
            left: r.left.is_some_and(|b| b.in_ear),
            right: r.right.is_some_and(|b| b.in_ear),
        };
        if let Some(route) = ROUTE.lock().as_mut() {
            route.model = Some(r.model);
            route.auto.worn(mono_ms(), worn);
        }
    }
    if let Some(l) = LEFT.lock().as_mut() {
        l.heard(unix_ms(), r);
    }
}

/// The AAP link's ear notification (Linux): which buds are in.
pub(crate) fn ears(worn: Worn) {
    if let Some(route) = ROUTE.lock().as_mut() {
        route.auto.worn(mono_ms(), worn);
    }
}

/// ASTRA is quitting: the week's dose is written down.
pub(crate) fn stop(core: &AppCore) {
    if let Some(l) = LOUD.lock().as_mut() {
        if l.dirty {
            l.dirty = false;
            save_dose(core, &l.dose);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(name: &str, kind: OutputKind) -> SoundOutput {
        SoundOutput {
            id: name.into(),
            name: name.into(),
            kind,
            current: false,
        }
    }

    #[test]
    fn the_users_airpods_output_is_told_by_its_model() {
        let pro2 = airpods::model(0x2024);
        assert!(is_airpods(&out("AirPods Pro de Jose", OutputKind::Headphones), Some(&pro2)));
        assert!(!is_airpods(&out("AirPods de Ana", OutputKind::Headphones), Some(&pro2)));
        assert!(!is_airpods(
            &out("Altavoces (Realtek(R) Audio)", OutputKind::Speakers),
            Some(&pro2)
        ));
        // Not heard yet (Linux's AAP, or before the first advertisement): by name.
        assert!(is_airpods(&out("AirPods de Ana", OutputKind::Headphones), None));
        assert!(is_airpods(&out("Beats Studio Pro", OutputKind::Other), None));
        assert!(!is_airpods(&out("AirPods Display", OutputKind::Display), None));
    }

    #[test]
    fn the_forgotten_airpods_wait_for_the_greeting_to_be_read() {
        // «Hola de nuevo» shows 6.5 s (ui/src/state/hud.ts `HUD_MS.welcome`)
        // and takes 0.32 s to leave (`HUD_LEAVE_MS`): the AirPods' alert
        // would replace it if it came sooner.
        assert!(left_alert_after(true) >= Duration::from_millis(6_500 + 320));
        assert_eq!(left_alert_after(false), AFTER_UNLOCK);
    }

    #[test]
    fn the_switch_and_the_lock_need_the_scan_the_volume_does_not() {
        let w = SmartWants {
            loud: true,
            ..SmartWants::default()
        };
        assert!(w.any() && !w.ble());
        let w = SmartWants {
            left: true,
            ..SmartWants::default()
        };
        assert!(w.any() && w.ble());
        assert!(!SmartWants::default().any());
    }
}
