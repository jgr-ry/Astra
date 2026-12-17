//! Quick alerts (M-6): a second or two in the closed notch or island when
//! something small happens — the volume or the microphone changed, a
//! Bluetooth audio device came or went, the sound moved to another output,
//! Caps Lock or Num Lock was switched, Do not disturb came on or went off, a
//! screenshot went to Files, text was copied, the internet went or came
//! back, a VPN came up or went down — then back to whatever was
//! showing. Sent to the drop as `astra://hud`; the drop leaves them out while
//! its panel is open, and the newest one replaces the one on show.
//!
//! Each one has its own switch (Settings › Drop › Quick alerts), and none is
//! sent in the drop mode (no closed pill to show it in). How each weighs
//! against quiet (`Weight`):
//! - **the volume** answers a key just pressed: like Windows' own volume
//!   pop-up it shows through Windows' quiet and over a full-screen app (the
//!   window is put above that app for the moment and lets every click
//!   through, surface.rs `over_fullscreen`); only ASTRA's Do not disturb holds
//!   it back, and then Windows' pop-up shows instead (`apply_keys`).
//! - **Do not disturb on or off** is about quiet itself: it shows with Do not
//!   disturb on (that is the news), though not over a full-screen app.
//! - **everything else** waits out Do not disturb, Windows' quiet (when
//!   followed) and a full-screen app in front.
//!
//! The sound devices are listened to only while the volume, Bluetooth or
//! output alert is on in notch or island mode, with the system's own
//! notifications (no polling); the lock lights only while their alert is on
//! (platform `lock_keys`); the network only while its alerts are on
//! (platform `network`: events on Windows, NetworkManager on Linux, the
//! internet said gone only after a few seconds); Windows' Do not disturb is read every
//! `WINDOWS_DND_EVERY` only while its alert is on and ASTRA follows it. Where
//! things are at start is never an alert: only a change is. What was copied
//! is never sent: only that something was.
//!
//! On Windows the volume alert can also replace Windows' own volume pop-up
//! (off unless chosen): then the three volume keys are taken before Windows
//! sees them and the volume is set here (`astra_platform::volume_keys`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_core::config::{GeneralConfig, QuickAlerts};
use astra_platform::audio_watch::{self, SoundChange, SoundWatch};
use astra_platform::lock_keys::{self, LockKey, LockWatch};
use astra_platform::network::{self, NetChange, NetWatch};
use astra_platform::volume_keys::{self, VolumeKeys};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

/// What the drop shows for a moment.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Hud {
    Volume {
        volume: u8,
        muted: bool,
    },
    Mic {
        muted: bool,
    },
    Bluetooth {
        name: String,
        connected: bool,
    },
    /// The sound now goes out through `name` (the default output changed).
    Output {
        name: String,
    },
    /// Caps Lock or Num Lock switched on or off.
    LockKey {
        key: LockKey,
        on: bool,
    },
    /// Do not disturb came on or went off.
    DoNotDisturb {
        on: bool,
    },
    /// The new screenshot's path: the drop has its thumbnail from Files.
    Screenshot {
        path: String,
    },
    Copied,
    /// The internet is gone (for a few seconds already).
    Offline,
    /// The internet is back, through this Wi-Fi when it is one.
    Online {
        wifi: Option<String>,
    },
    /// A VPN came up or went down (its name when known).
    Vpn {
        on: bool,
        name: Option<String>,
    },
    /// A Focus came on or went off on the iPhone, and what ASTRA did for it
    /// (`crate::iphone`; its own switch in Settings › iPhone).
    IphoneFocus {
        focus: String,
        on: bool,
        /// `dnd`, `work`, `game`, `night`, `back` or `nothing` (`FocusDid::id`).
        did: &'static str,
    },
    /// The iPhone's battery: low (under the threshold) or charging.
    IphoneBattery {
        percent: u8,
        charging: bool,
        low: bool,
    },
    /// «Oye Siri» (or the Apple Watch) asked the PC for an action
    /// (`crate::siri`): «Siri: Pausa»; `value` the volume it was set to.
    Siri {
        action: &'static str,
        value: Option<u8>,
    },
    /// «Copiado del iPhone»: the iPhone put text or a picture on the PC's
    /// clipboard (`crate::iphone_sync`).
    IphoneClipboard {
        image: bool,
    },
    /// A note now waits for the iPhone's Notes; `pending` in all.
    IphoneNote {
        pending: usize,
    },
    /// «AirPods conectados»: the user's AirPods connected (or their case
    /// opened nearby), with each bud's and the case's battery (airpods.rs;
    /// its own switch, `general.airpods_pill`).
    #[serde(rename = "airpods")]
    AirPods(AirPodsPill),
    /// «Sonido en tus AirPods» (airpods_smart.rs, «Cambiar solos al PC»):
    /// the sound moved to the AirPods (`name`), a tap undoes it (`undo`);
    /// or it went back to `name` (`back`).
    #[serde(rename = "airpodsRoute")]
    AirPodsRoute {
        name: String,
        back: bool,
        undo: bool,
    },
    /// «Aviso de volumen alto»: the week's estimated dose through the
    /// AirPods is past the WHO's limit (`percent` of it), and the volume
    /// it was lowered to, if it was.
    #[serde(rename = "airpodsLoud")]
    AirPodsLoud {
        percent: u32,
        lowered: Option<u8>,
    },
    /// «Olvidaste los AirPods»: back at the PC, the AirPods (`model`) were
    /// heard next to it while away.
    #[serde(rename = "airpodsLeft")]
    AirPodsLeft {
        model: String,
    },
    /// «Hola de nuevo»: just unlocked after a while away (welcome.rs; its
    /// own switch, `general.welcome_back`).
    Welcome(WelcomeCard),
    /// «Te quedaste en T2E5 · 31:20» (watching.rs; its own switch,
    /// `features.watching`): the same show started again, the player behind
    /// where the user left it.
    #[serde(rename_all = "camelCase")]
    Watching {
        show: String,
        season: Option<u16>,
        episode: Option<u16>,
        position_ms: u64,
    },
    /// «Tu web está en localhost:5173» (dev.rs; its own switch,
    /// `general.dev.servers`): a local development server just came up.
    DevServer {
        name: String,
        port: u16,
        project: Option<String>,
    },
    /// «vite se ha parado (:5173)», in red: it ended by itself with an error code.
    DevServerDown {
        name: String,
        port: u16,
        code: i64,
    },
    /// «✓ Listo en 1:12» / «✗ 3 errores» (dev.rs; `general.dev.builds`).
    #[serde(rename_all = "camelCase")]
    Build {
        label: String,
        state: astra_core::dev::builds::BuildState,
        elapsed_ms: u64,
        errors: u32,
        warnings: u32,
    },
}

/// The samples Settings' «Probar» may ask the island for (each drawn by the
/// page from its own samples, ui/src/state/hud.ts `sampleHud`).
pub const SAMPLES: &[&str] = &[
    "volume",
    "mic",
    "bt",
    "output",
    "caps",
    "dnd",
    "shot",
    "copied",
    "offline",
    "vpn",
    "focus",
    "iphonelow",
    "siri",
    "iphoneclip",
    "iphonenote",
    "airpods",
    "route",
    "loud",
    "left",
    "welcome",
    "watching",
    "dev-server",
    "dev-down",
    "build-ok",
    "mode",
    "achievement",
];

/// Settings' «Probar»: the island shows a sample of one alert, whatever its
/// switch and the quiet (the user asked to see it). Only the names above.
#[tauri::command]
pub fn quick_try(app: AppHandle, sample: String) -> Result<(), String> {
    if !SAMPLES.contains(&sample.as_str()) {
        return Err("unknown".into());
    }
    app.emit_to(surface::LABEL, "astra://hud-try", sample)
        .map_err(|_| "emit".to_string())
}

/// The greeting: whom, how long, and what arrived meanwhile.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WelcomeCard {
    /// The first name (none: just «Hola de nuevo»).
    pub name: Option<String>,
    /// Locked from, to (Unix ms).
    pub since: i64,
    pub until: i64,
    pub summary: astra_core::welcome::Summary,
    /// Nothing new: «todo tranquilo».
    pub quiet: bool,
}

/// The pill's content: the model and the batteries, with their ages.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AirPodsPill {
    #[serde(flatten)]
    pub seen: astra_core::airpods::Seen,
}

/// How an alert weighs against quiet (see the module's notes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Weight {
    /// The answer to a key just pressed (the volume): shows over a full-screen
    /// app and through Windows' quiet; only ASTRA's Do not disturb holds it.
    Answer,
    /// About quiet itself (Do not disturb on or off): shows with Do not
    /// disturb on, not over a full-screen app.
    AboutQuiet,
    /// The rest: not with Do not disturb, Windows' quiet or a full-screen app.
    News,
}

impl Hud {
    fn wanted(&self, q: QuickAlerts) -> bool {
        match self {
            Hud::Volume { .. } | Hud::Mic { .. } => q.sound,
            Hud::Bluetooth { .. } => q.bluetooth,
            Hud::Output { .. } => q.output_device,
            Hud::LockKey { .. } => q.lock_keys,
            Hud::DoNotDisturb { .. } => q.dnd,
            Hud::Screenshot { .. } => q.screenshot,
            Hud::Copied => q.copied,
            Hud::Offline | Hud::Online { .. } => q.network,
            Hud::Vpn { .. } => q.vpn,
            // Each is also behind its own feature's switch (checked before
            // it is sent); this is the island's own switch for it.
            Hud::IphoneFocus { .. } => q.iphone_focus,
            Hud::IphoneBattery { .. } => q.iphone_battery,
            Hud::Siri { .. } => q.siri,
            Hud::IphoneClipboard { .. } => q.iphone_clipboard,
            Hud::IphoneNote { .. } => q.iphone_note,
            Hud::AirPods(_) => q.airpods,
            Hud::Welcome(_) => q.welcome,
            Hud::AirPodsRoute { .. } => q.airpods_route,
            Hud::AirPodsLoud { .. } => q.airpods_loud,
            Hud::AirPodsLeft { .. } => q.airpods_left,
            Hud::Watching { .. } => q.watching,
            Hud::DevServer { .. } => q.dev_server,
            Hud::DevServerDown { .. } => q.dev_server_down,
            Hud::Build { .. } => q.build,
        }
    }

    fn weight(&self) -> Weight {
        match self {
            // The sound just moved off what the user heard: said like the
            // volume, with its «Deshacer», over a full-screen app too.
            Hud::Volume { .. } | Hud::AirPodsRoute { .. } => Weight::Answer,
            // A Focus is about quiet itself; a phone about to die is worth
            // saying through Do not disturb (a moment in the closed pill).
            Hud::DoNotDisturb { .. } | Hud::IphoneFocus { .. } | Hud::IphoneBattery { low: true, .. } => Weight::AboutQuiet,
            // The answer to what the user just asked for (with Siri, from the
            // share sheet, from the palette): through Do not disturb, not
            // over a full-screen app.
            Hud::Siri { .. } | Hud::IphoneClipboard { .. } | Hud::IphoneNote { .. } => Weight::AboutQuiet,
            _ => Weight::News,
        }
    }
}

/// Whether an alert of `weight` may show now, by what asks for quiet:
/// ASTRA's own Do not disturb, Windows' quiet (when followed), a full-screen
/// app in front. The last two are asked only when they matter.
fn passes(weight: Weight, own_dnd: bool, windows_quiet: impl FnOnce() -> bool, fullscreen: impl FnOnce() -> bool) -> bool {
    match weight {
        Weight::Answer => !own_dnd,
        Weight::AboutQuiet => !fullscreen(),
        Weight::News => !own_dnd && !windows_quiet() && !fullscreen(),
    }
}

impl From<NetChange> for Hud {
    fn from(c: NetChange) -> Self {
        match c {
            NetChange::Offline => Hud::Offline,
            NetChange::Online { wifi } => Hud::Online { wifi },
            NetChange::Vpn { on, name } => Hud::Vpn { on, name },
        }
    }
}

impl From<SoundChange> for Hud {
    fn from(c: SoundChange) -> Self {
        match c {
            SoundChange::Volume { volume, muted } => Hud::Volume { volume, muted },
            SoundChange::Mic { muted } => Hud::Mic { muted },
            SoundChange::Bluetooth { name, connected } => Hud::Bluetooth { name, connected },
            SoundChange::Output { name } => Hud::Output { name },
        }
    }
}

static WATCH: Mutex<Option<SoundWatch>> = Mutex::new(None);
/// The lock lights, read while their alert may show.
static LOCKS: Mutex<Option<LockWatch>> = Mutex::new(None);
/// The internet and the VPN, watched while their alerts may show.
static NET: Mutex<Option<NetWatch>> = Mutex::new(None);
/// The volume keys while ASTRA's alert replaces Windows' pop-up (Windows
/// only), with the flag that ends the watch that hands them back to Windows
/// whenever the alert would not show.
static KEYS: Mutex<Option<(VolumeKeys, Arc<AtomicBool>)>> = Mutex::new(None);
/// How often, while the keys are taken, ASTRA looks whether its alert would
/// show (Do not disturb set from anywhere): where it would not, the keys go
/// to Windows and its own pop-up shows.
const HAND_ON_EVERY: Duration = Duration::from_secs(1);
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
/// Windows' quiet (when followed) and a full-screen app in front, each looked
/// at most once a second (a volume slider dragged sends dozens of changes).
static WINDOWS_QUIET: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
static FULLSCREEN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
const QUIET_EVERY: Duration = Duration::from_secs(1);
/// How long the window stays above a full-screen app for one volume alert:
/// the page shows it 1.6 s (ui/src/state/hud.ts), and a little more for it
/// to settle away. Each new change starts it again.
const OVER_FULLSCREEN_FOR: Duration = Duration::from_millis(1900);

/// The last answer in `slot` if younger than `QUIET_EVERY`, else `ask()`
/// (with no lock held meanwhile).
fn cached(slot: &Mutex<Option<(Instant, bool)>>, ask: impl FnOnce() -> bool) -> bool {
    if let Some((at, v)) = *slot.lock() {
        if at.elapsed() < QUIET_EVERY {
            return v;
        }
    }
    let v = ask();
    *slot.lock() = Some((Instant::now(), v));
    v
}

/// Windows asks for quiet (Do not disturb, quiet time, a presentation) and
/// ASTRA follows it.
fn windows_quiet(core: &AppCore) -> bool {
    cached(&WINDOWS_QUIET, || {
        let follow = core.general.lock().follow_windows_quiet;
        follow && astra_platform::power::quiet().is_some()
    })
}

/// A full-screen app is in front (a game, a video, a presentation).
fn fullscreen() -> bool {
    cached(&FULLSCREEN, surface::fullscreen_in_front)
}

/// Whether `hud` would be shown now (the panel aside: the drop decides that).
pub fn would_show(core: &AppCore, hud: &Hud) -> bool {
    let (fixed, own_dnd, wanted) = {
        let g = core.general.lock();
        (g.display_mode.is_fixed(), g.do_not_disturb, hud.wanted(g.quick))
    };
    fixed && wanted && !surface::presenting() && passes(hud.weight(), own_dnd, || windows_quiet(core), fullscreen)
}

/// The Bluetooth device last said connected, and when: the sound moving to
/// it a moment later is not said again (`repeats_bluetooth`).
static LAST_BLUETOOTH: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// The Bluetooth alert on show (2.4 s), the output settling (1 s), and some slack.
const BLUETOOTH_THEN_OUTPUT: Duration = Duration::from_secs(5);

/// The sound moved to `output` right after the Bluetooth alert said that
/// device connected: the output alert would only say it again ("AirPods Pro
/// · Connected", then "Now playing through: AirPods Pro"), so it is left out.
fn repeats_bluetooth(last: Option<&(String, Instant)>, output: &str, now: Instant) -> bool {
    let Some((device, at)) = last else { return false };
    let (a, b) = (device.trim().to_lowercase(), output.trim().to_lowercase());
    now.saturating_duration_since(*at) < BLUETOOTH_THEN_OUTPUT
        && !a.is_empty()
        && !b.is_empty()
        && (a.contains(&b) || b.contains(&a))
}

/// When the iPhone last put text on the PC's clipboard (iphone_sync.rs):
/// the clipboard history hears ASTRA's own write a moment later, and its
/// plain «Copiado» would replace «Copiado del iPhone» (`repeats_iphone_clipboard`).
static LAST_IPHONE_CLIPBOARD: Mutex<Option<Instant>> = Mutex::new(None);
/// «Copiado del iPhone» on show (1.8 s), and some slack.
const IPHONE_CLIPBOARD_THEN_COPIED: Duration = Duration::from_secs(3);

/// The iPhone's text is about to go on the clipboard (before it is written).
pub fn iphone_clipboard_coming() {
    *LAST_IPHONE_CLIPBOARD.lock() = Some(Instant::now());
}

/// «Copiado» right after the iPhone's text landed: the same copy, said already.
fn repeats_iphone_clipboard(last: Option<Instant>, now: Instant) -> bool {
    last.is_some_and(|at| now.saturating_duration_since(at) < IPHONE_CLIPBOARD_THEN_COPIED)
}

/// Shows `hud` for a moment, when it may.
pub fn show(app: &AppHandle, core: &AppCore, hud: Hud) {
    // AirPods that connect get their card (battery of each bud and the
    // case) instead of the plain "Connected", which would say it twice; the
    // sound moving to them is not said either (`repeats_bluetooth`).
    if let Hud::Bluetooth { name, connected: true } = &hud {
        if crate::airpods::instead_of_connected(app, core, name) {
            *LAST_BLUETOOTH.lock() = Some((name.clone(), Instant::now()));
            return;
        }
    }
    if !would_show(core, &hud) {
        return;
    }
    match &hud {
        Hud::Bluetooth { name, connected: true } => *LAST_BLUETOOTH.lock() = Some((name.clone(), Instant::now())),
        Hud::Output { name } if repeats_bluetooth(LAST_BLUETOOTH.lock().as_ref(), name, Instant::now()) => return,
        // ASTRA moved it (to the AirPods, or back): its own alert says so.
        Hud::Output { name } if crate::airpods_smart::said_output(name) => return,
        // The iPhone's text: «Copiado del iPhone» says it.
        Hud::Copied if repeats_iphone_clipboard(*LAST_IPHONE_CLIPBOARD.lock(), Instant::now()) => return,
        _ => {}
    }
    if hud.weight() == Weight::Answer {
        // Over a full-screen app, if one is in front of the drop's screen.
        surface::over_fullscreen(OVER_FULLSCREEN_FOR);
    }
    tracing::debug!(target: "ui", kind = ?std::mem::discriminant(&hud), "quick alert");
    let _ = app.emit_to(surface::LABEL, "astra://hud", &hud);
}

/// «AirPods conectados» (airpods.rs, its switch on): shown if a quick alert
/// may show now (notch or island, nothing asking for quiet); false if not.
pub fn show_airpods(app: &AppHandle, core: &AppCore, seen: astra_core::airpods::Seen) -> bool {
    let hud = Hud::AirPods(AirPodsPill { seen });
    if !would_show(core, &hud) {
        return false;
    }
    tracing::info!(target: "bluetooth", model = seen.reading.model.name, "AirPods pill");
    let _ = app.emit_to(surface::LABEL, "astra://hud", &hud);
    true
}

/// «Hola de nuevo» (welcome.rs, its switch on): shown if a quick alert may
/// show now (notch or island, nothing asking for quiet); false if not.
pub fn show_welcome(app: &AppHandle, core: &AppCore, card: WelcomeCard) -> bool {
    let hud = Hud::Welcome(card);
    if !would_show(core, &hud) {
        return false;
    }
    let _ = app.emit_to(surface::LABEL, "astra://hud", &hud);
    true
}

/// One of the smarter AirPods' alerts (airpods_smart.rs, their switches on):
/// shown if a quick alert may show now; false if not (the caller may try
/// again later).
pub fn show_if(app: &AppHandle, core: &AppCore, hud: Hud) -> bool {
    if !would_show(core, &hud) {
        return false;
    }
    tracing::debug!(target: "ui", kind = ?std::mem::discriminant(&hud), "quick alert");
    let _ = app.emit_to(surface::LABEL, "astra://hud", &hud);
    true
}

/// Text was copied (the clipboard history recorded it): "Copied", never what.
pub fn copied() {
    let Some(app) = APP.get() else { return };
    let core = app.state::<Arc<AppCore>>();
    if core.features.lock().clipboard {
        show(app, &core, Hud::Copied);
    }
}

/// Whether the volume keys are ASTRA's now (Windows' pop-up replaced by the
/// volume alert): chosen, the volume alert on, notch or island mode, and not
/// Do not disturb — where the alert would not show, Windows keeps its keys
/// and its pop-up, so a volume change is never without any sign. A
/// full-screen app in front no longer hands them back: ASTRA's alert shows
/// over it (see the module's notes; an exclusive full-screen game shows
/// neither ASTRA's nor Windows' pop-up). While presenting, ASTRA draws
/// nothing, so `would_show` says no and the watch hands them on: Windows'
/// pop-up shows then.
fn wants_volume_keys(g: &GeneralConfig) -> bool {
    cfg!(windows) && g.display_mode.is_fixed() && !g.do_not_disturb && g.quick.takes_volume_keys()
}

/// The volume alert, as `would_show` asks about it.
const SOME_VOLUME: Hud = Hud::Volume { volume: 0, muted: false };

/// Takes or hands back the volume keys, as the settings now ask. While they
/// are taken, a watch hands them on to Windows whenever ASTRA's alert would
/// not show (Do not disturb set from anywhere): a volume change always has a
/// sign, ASTRA's or Windows'.
fn apply_keys(core: &Arc<AppCore>) {
    let wanted = wants_volume_keys(&core.general.lock());
    let mut keys = KEYS.lock();
    if wanted == keys.is_some() {
        return;
    }
    if let Some((_, stop)) = keys.take() {
        // Dropping the keys hands them back to Windows.
        stop.store(true, Ordering::Relaxed);
    }
    volume_keys::hand_on(false);
    if !wanted {
        return;
    }
    volume_keys::hand_on(!would_show(core, &SOME_VOLUME));
    let Some(taken) = volume_keys::take() else { return };
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, core) = (stop.clone(), core.clone());
    let watching = std::thread::Builder::new().name("astra-volume-quiet".into()).spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            volume_keys::hand_on(!would_show(&core, &SOME_VOLUME));
            std::thread::sleep(HAND_ON_EVERY);
        }
    });
    if watching.is_err() {
        // Without the watch the keys could go silent: Windows keeps them.
        tracing::warn!(target: "core", "volume keys: no thread to watch for quiet; Windows keeps its pop-up");
        return;
    }
    *keys = Some((taken, stop));
}

// ── Do not disturb on or off ─────────────────────────────────────────────────

/// A switch's state as it changes: the first value (where things are at
/// start, or when its watch starts) is said nothing; then only a change.
#[derive(Debug, Default)]
struct Edge {
    last: Option<bool>,
}

impl Edge {
    const fn new() -> Self {
        Edge { last: None }
    }

    /// `now` is the state: `Some(now)` when that is a change.
    fn next(&mut self, now: bool) -> Option<bool> {
        match self.last.replace(now) {
            Some(before) if before != now => Some(now),
            _ => None,
        }
    }

    /// Where things are, with nothing to say.
    fn seed(&mut self, now: bool) {
        self.last = Some(now);
    }
}

/// Whether ASTRA keeps quiet: its own Do not disturb, or Windows' when ASTRA
/// follows it. Its change is the Do-not-disturb alert (ASTRA's switch on
/// while Windows' is already on changes nothing: nothing to say).
fn dnd_now(g: &GeneralConfig, windows_dnd: bool) -> bool {
    g.do_not_disturb || (g.follow_windows_quiet && windows_dnd)
}

static DND: Mutex<Edge> = Mutex::new(Edge::new());
/// Windows' own Do not disturb as last read; false while it is not watched.
static WINDOWS_DND: AtomicBool = AtomicBool::new(false);
/// Ends the watch on Windows' Do not disturb.
static DND_WATCH: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// How often Windows' Do not disturb is read (Windows sends no word of it).
const WINDOWS_DND_EVERY: Duration = Duration::from_secs(2);

/// Do not disturb as it is now, said if it changed. Locks `DND`, then
/// `general` (never the other way round).
fn check_dnd(app: &AppHandle, core: &AppCore) {
    let change = {
        let mut edge = DND.lock();
        let now = dnd_now(&core.general.lock(), WINDOWS_DND.load(Ordering::Relaxed));
        edge.next(now)
    };
    if let Some(on) = change {
        show(app, core, Hud::DoNotDisturb { on });
    }
}

/// Where Do not disturb is now, said nothing (a watch started or stopped).
fn seed_dnd(core: &AppCore) {
    let mut edge = DND.lock();
    edge.seed(dnd_now(&core.general.lock(), WINDOWS_DND.load(Ordering::Relaxed)));
}

/// Windows' Do not disturb is watched where it can be said: Windows, the
/// alert on in notch or island mode, and ASTRA following Windows' quiet.
fn wants_windows_dnd(g: &GeneralConfig) -> bool {
    cfg!(windows) && g.display_mode.is_fixed() && g.quick.dnd && g.follow_windows_quiet
}

fn windows_dnd_on() -> bool {
    astra_platform::power::quiet() == Some(astra_platform::power::Quiet::DoNotDisturb)
}

/// Starts or stops the watch on Windows' Do not disturb (Windows sends no
/// word of it: read every `WINDOWS_DND_EVERY`, off the main thread). Its
/// first reading is where Windows is, said nothing.
fn apply_windows_dnd(app: &AppHandle, core: &Arc<AppCore>) {
    let wanted = wants_windows_dnd(&core.general.lock());
    let mut watch = DND_WATCH.lock();
    if wanted == watch.is_some() {
        return;
    }
    if let Some(stop) = watch.take() {
        stop.store(true, Ordering::Relaxed);
        // Not watched: Windows' state is unknown from now on, and counts as off.
        WINDOWS_DND.store(false, Ordering::Relaxed);
        seed_dnd(core);
    }
    if !wanted {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, app, core) = (stop.clone(), app.clone(), core.clone());
    let spawned = std::thread::Builder::new().name("astra-windows-dnd".into()).spawn(move || {
        WINDOWS_DND.store(windows_dnd_on(), Ordering::Relaxed);
        seed_dnd(&core);
        while !flag.load(Ordering::Relaxed) {
            std::thread::sleep(WINDOWS_DND_EVERY);
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let on = windows_dnd_on();
            if WINDOWS_DND.swap(on, Ordering::Relaxed) != on {
                check_dnd(&app, &core);
            }
        }
    });
    match spawned {
        Ok(_) => *watch = Some(stop),
        Err(e) => tracing::warn!(target: "core", "no thread to watch Windows' Do not disturb: {e}"),
    }
}

// ── Start, change, stop ──────────────────────────────────────────────────────

/// Do not disturb changed outside Settings (the tray, an automation, the
/// chat): the volume keys follow at once, as they do from Settings, and the
/// Do-not-disturb alert shows.
pub fn refresh(app: &AppHandle) {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    apply(app, &core);
}

/// Starts or stops listening to the sound devices and the lock lights, as
/// the settings now ask, and says a change of Do not disturb.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let _ = APP.set(app.clone());
    apply_keys(core);
    apply_windows_dnd(app, core);
    check_dnd(app, core);
    let (audio, locks, net) = {
        let g = core.general.lock();
        let fixed = g.display_mode.is_fixed();
        (
            // «AirPods conectados» hears AirPods connect through the same watch.
            fixed && (g.quick.wants_audio() || g.airpods_pill),
            fixed && g.quick.lock_keys,
            fixed && (g.quick.network || g.quick.vpn),
        )
    };
    {
        let mut watch = NET.lock();
        if net != watch.is_some() {
            *watch = if net {
                let (a, c) = (app.clone(), core.clone());
                network::watch(move |change| show(&a, &c, Hud::from(change)))
            } else {
                None
            };
        }
    }
    {
        let mut watch = LOCKS.lock();
        if locks != watch.is_some() {
            *watch = if locks {
                let (a, c) = (app.clone(), core.clone());
                lock_keys::watch(move |key, on| show(&a, &c, Hud::LockKey { key, on }))
            } else {
                None
            };
        }
    }
    let mut watch = WATCH.lock();
    if audio == watch.is_some() {
        return;
    }
    if !audio {
        *watch = None;
        return;
    }
    let (a, c) = (app.clone(), core.clone());
    *watch = audio_watch::watch(move |change| show(&a, &c, Hud::from(change)));
    if watch.is_none() {
        tracing::info!(target: "core", "no sound devices to listen to for the quick alerts");
    }
}

/// ASTRA is quitting: the listeners go (their threads, the `pactl` child),
/// and the volume keys go back to Windows.
pub fn stop() {
    if let Some((_, stop)) = KEYS.lock().take() {
        stop.store(true, Ordering::Relaxed);
    }
    if let Some(stop) = DND_WATCH.lock().take() {
        stop.store(true, Ordering::Relaxed);
    }
    LOCKS.lock().take();
    NET.lock().take();
    WATCH.lock().take();
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFF: QuickAlerts = QuickAlerts {
        sound: false,
        bluetooth: false,
        screenshot: false,
        copied: false,
        replace_windows_osd: false,
        lock_keys: false,
        dnd: false,
        output_device: false,
        network: false,
        vpn: false,
        iphone_focus: false,
        iphone_battery: false,
        siri: false,
        iphone_clipboard: false,
        iphone_note: false,
        airpods: false,
        airpods_route: false,
        airpods_loud: false,
        airpods_left: false,
        welcome: false,
        watching: false,
        dev_server: false,
        dev_server_down: false,
        build: false,
        mode: false,
        achievement: false,
    };

    /// The alerts asked for by other parts of ASTRA, each with the island's
    /// own switch that alone lets it through.
    fn the_others() -> Vec<(Hud, QuickAlerts)> {
        vec![
            (
                Hud::IphoneFocus {
                    focus: "Trabajo".into(),
                    on: true,
                    did: "work",
                },
                QuickAlerts {
                    iphone_focus: true,
                    ..OFF
                },
            ),
            (
                Hud::IphoneBattery {
                    percent: 9,
                    charging: false,
                    low: true,
                },
                QuickAlerts {
                    iphone_battery: true,
                    ..OFF
                },
            ),
            (
                Hud::Siri {
                    action: "pause",
                    value: None,
                },
                QuickAlerts { siri: true, ..OFF },
            ),
            (
                Hud::IphoneClipboard { image: false },
                QuickAlerts {
                    iphone_clipboard: true,
                    ..OFF
                },
            ),
            (
                Hud::IphoneNote { pending: 1 },
                QuickAlerts {
                    iphone_note: true,
                    ..OFF
                },
            ),
            (
                Hud::AirPodsRoute {
                    name: "AirPods".into(),
                    back: false,
                    undo: true,
                },
                QuickAlerts {
                    airpods_route: true,
                    ..OFF
                },
            ),
            (
                Hud::AirPodsLoud {
                    percent: 120,
                    lowered: None,
                },
                QuickAlerts {
                    airpods_loud: true,
                    ..OFF
                },
            ),
            (
                Hud::AirPodsLeft {
                    model: "AirPods Pro".into(),
                },
                QuickAlerts {
                    airpods_left: true,
                    ..OFF
                },
            ),
            (
                Hud::Watching {
                    show: "Dark".into(),
                    season: Some(2),
                    episode: Some(5),
                    position_ms: 60_000,
                },
                QuickAlerts { watching: true, ..OFF },
            ),
            (
                Hud::DevServer {
                    name: "vite".into(),
                    port: 5173,
                    project: None,
                },
                QuickAlerts { dev_server: true, ..OFF },
            ),
            (
                Hud::DevServerDown {
                    name: "vite".into(),
                    port: 5173,
                    code: 1,
                },
                QuickAlerts {
                    dev_server_down: true,
                    ..OFF
                },
            ),
            (
                Hud::Build {
                    label: "cargo".into(),
                    state: astra_core::dev::builds::BuildState::Ok,
                    elapsed_ms: 1000,
                    errors: 0,
                    warnings: 0,
                },
                QuickAlerts { build: true, ..OFF },
            ),
        ]
    }

    #[test]
    fn every_other_alert_has_its_own_switch_on_the_island_too() {
        let others = the_others();
        for (h, only) in &others {
            assert!(h.wanted(QuickAlerts::default()), "{h:?}");
            assert!(!h.wanted(OFF), "{h:?}");
            assert!(h.wanted(*only), "{h:?}");
            // No other alert's switch lets it through.
            for (_, other) in others.iter().filter(|(_, o)| o != only) {
                assert!(!h.wanted(*other), "{h:?}");
            }
        }
    }

    fn every_alert() -> Vec<Hud> {
        vec![
            Hud::Volume {
                volume: 40,
                muted: false,
            },
            Hud::Mic { muted: true },
            Hud::Bluetooth {
                name: "AirPods".into(),
                connected: true,
            },
            Hud::Output {
                name: "AirPods Pro".into(),
            },
            Hud::LockKey {
                key: LockKey::Caps,
                on: true,
            },
            Hud::DoNotDisturb { on: true },
            Hud::Screenshot { path: "a.png".into() },
            Hud::Copied,
            Hud::Offline,
            Hud::Online {
                wifi: Some("Casa".into()),
            },
            Hud::Vpn {
                on: true,
                name: Some("Trabajo".into()),
            },
        ]
    }

    #[test]
    fn each_alert_has_its_switch() {
        let all = QuickAlerts::default();
        let huds = every_alert();
        for h in &huds {
            assert!(h.wanted(all), "{h:?}");
            assert!(!h.wanted(OFF), "{h:?}");
        }
        let only_sound = QuickAlerts { sound: true, ..OFF };
        assert!(huds[0].wanted(only_sound) && huds[1].wanted(only_sound));
        assert!(!huds[2].wanted(only_sound));
        // The three new ones, each on its own switch.
        assert!(huds[3].wanted(QuickAlerts {
            output_device: true,
            ..OFF
        }));
        assert!(!huds[3].wanted(QuickAlerts { bluetooth: true, ..OFF }));
        assert!(huds[4].wanted(QuickAlerts { lock_keys: true, ..OFF }));
        assert!(huds[5].wanted(QuickAlerts { dnd: true, ..OFF }));
        assert!(!huds[5].wanted(QuickAlerts { lock_keys: true, ..OFF }));
        // The internet (gone and back) on one switch, the VPN on its own.
        let network = QuickAlerts { network: true, ..OFF };
        assert!(huds[8].wanted(network) && huds[9].wanted(network) && !huds[10].wanted(network));
        assert!(huds[10].wanted(QuickAlerts { vpn: true, ..OFF }));
    }

    #[test]
    fn the_volume_shows_over_full_screen_and_windows_quiet_but_not_with_do_not_disturb() {
        let never = || -> bool { panic!("not asked for the volume") };
        let w = SOME_VOLUME.weight();
        assert_eq!(w, Weight::Answer);
        // A game in front, Windows quiet: still shows (asked about neither).
        assert!(passes(w, false, never, never));
        // ASTRA's own Do not disturb: Windows' pop-up shows instead.
        assert!(!passes(w, true, never, never));
        // The microphone and the rest keep waiting out every kind of quiet.
        let news = Hud::Mic { muted: true }.weight();
        assert_eq!(news, Weight::News);
        assert!(passes(news, false, || false, || false));
        assert!(!passes(news, true, || false, || false));
        assert!(!passes(news, false, || true, || false));
        assert!(!passes(news, false, || false, || true));
        for h in every_alert() {
            if !matches!(h, Hud::Volume { .. } | Hud::DoNotDisturb { .. }) {
                assert_eq!(h.weight(), Weight::News, "{h:?}");
            }
        }
    }

    #[test]
    fn the_smarter_airpods_alerts_have_their_own_switches_and_names() {
        let route = Hud::AirPodsRoute {
            name: "AirPods Pro de Jose".into(),
            back: false,
            undo: true,
        };
        let loud = Hud::AirPodsLoud {
            percent: 104,
            lowered: Some(38),
        };
        let left = Hud::AirPodsLeft {
            model: "AirPods Pro 2".into(),
        };
        // Asked for on their own switches (Settings › iPhone y AirPods), and
        // each also has the island's own (Settings › Arriba).
        for h in [&route, &loud, &left] {
            assert!(h.wanted(QuickAlerts::default()), "{h:?}");
            assert!(!h.wanted(OFF), "{h:?}");
        }
        // Moving the sound is said like the volume (with its «Deshacer»);
        // the other two wait out quiet like any news.
        assert_eq!(route.weight(), Weight::Answer);
        assert_eq!(loud.weight(), Weight::News);
        assert_eq!(left.weight(), Weight::News);
        let json = serde_json::to_value(&route).unwrap();
        assert_eq!(json["kind"], "airpodsRoute");
        assert_eq!(json["undo"], true);
        assert_eq!(serde_json::to_value(&loud).unwrap()["kind"], "airpodsLoud");
        assert_eq!(serde_json::to_value(&loud).unwrap()["lowered"], 38);
        assert_eq!(serde_json::to_value(&left).unwrap()["model"], "AirPods Pro 2");
    }

    #[test]
    fn do_not_disturb_is_said_with_do_not_disturb_on_but_not_over_full_screen() {
        let w = Hud::DoNotDisturb { on: true }.weight();
        assert_eq!(w, Weight::AboutQuiet);
        let never = || -> bool { panic!("Windows' quiet is not asked for this one") };
        assert!(passes(w, true, never, || false), "its own news");
        assert!(passes(w, false, never, || false));
        assert!(!passes(w, true, never, || true), "not over a game");
    }

    #[test]
    fn do_not_disturb_is_said_only_when_it_changes() {
        let mut e = Edge::new();
        // Start: where it is, nothing said (on or off).
        assert_eq!(e.next(true), None);
        assert_eq!(e.next(true), None);
        assert_eq!(e.next(false), Some(false));
        assert_eq!(e.next(true), Some(true));
        // A watch starting re-reads where things are, said nothing.
        e.seed(false);
        assert_eq!(e.next(false), None);
        assert_eq!(e.next(true), Some(true));
    }

    #[test]
    fn do_not_disturb_is_astras_own_or_windows_when_followed() {
        let mut g = GeneralConfig::default();
        assert!(!dnd_now(&g, false));
        // Windows' Do not disturb counts only while ASTRA follows it.
        assert!(g.follow_windows_quiet && dnd_now(&g, true));
        g.follow_windows_quiet = false;
        assert!(!dnd_now(&g, true));
        g.do_not_disturb = true;
        assert!(dnd_now(&g, false));
        // ASTRA's switched on while Windows' is already followed and on: no change.
        let mut e = Edge::new();
        let mut g = GeneralConfig::default();
        e.seed(dnd_now(&g, true));
        g.do_not_disturb = true;
        assert_eq!(e.next(dnd_now(&g, true)), None);
    }

    #[test]
    fn windows_do_not_disturb_is_watched_only_where_its_alert_shows() {
        use astra_core::config::DisplayMode;
        let g = GeneralConfig {
            display_mode: DisplayMode::Island,
            ..GeneralConfig::default()
        };
        assert_eq!(wants_windows_dnd(&g), cfg!(windows));
        let mut off = g.clone();
        off.quick.dnd = false;
        assert!(!wants_windows_dnd(&off));
        let unfollowed = GeneralConfig {
            follow_windows_quiet: false,
            ..g.clone()
        };
        assert!(!wants_windows_dnd(&unfollowed));
        let drop = GeneralConfig {
            display_mode: DisplayMode::Bubble,
            ..g
        };
        assert!(!wants_windows_dnd(&drop));
    }

    #[test]
    fn the_output_alert_does_not_repeat_the_bluetooth_one() {
        let t = Instant::now();
        let last = ("AirPods Pro".to_string(), t);
        assert!(repeats_bluetooth(Some(&last), "AirPods Pro", t + Duration::from_millis(1500)));
        // Its hands-free endpoint, or the name in another case: the same device.
        assert!(repeats_bluetooth(
            Some(&last),
            "AirPods Pro Hands-Free AG Audio",
            t + Duration::from_secs(2)
        ));
        assert!(repeats_bluetooth(Some(&last), "airpods pro", t));
        // Another device, a while later, or no Bluetooth alert at all: told.
        assert!(!repeats_bluetooth(Some(&last), "Altavoces (Realtek(R) Audio)", t));
        assert!(!repeats_bluetooth(Some(&last), "AirPods Pro", t + Duration::from_secs(30)));
        assert!(!repeats_bluetooth(None, "AirPods Pro", t));
        assert!(!repeats_bluetooth(Some(&(" ".into(), t)), "AirPods Pro", t));
    }

    #[test]
    fn copied_is_not_said_over_copied_from_the_iphone() {
        // The iPhone's text lands on the clipboard: the clipboard history
        // hears ASTRA's own write a moment later and would say «Copiado»
        // over «Copiado del iPhone».
        let t = Instant::now();
        assert!(repeats_iphone_clipboard(Some(t), t + Duration::from_millis(300)));
        assert!(repeats_iphone_clipboard(Some(t), t + Duration::from_millis(1500)));
        // Something the user copies later, or no iPhone text at all: said.
        assert!(!repeats_iphone_clipboard(Some(t), t + Duration::from_secs(10)));
        assert!(!repeats_iphone_clipboard(None, t));
    }

    #[test]
    fn the_iphones_alerts_reach_the_drop_as_hud_ts_reads_them() {
        assert_eq!(
            serde_json::to_value(Hud::IphoneFocus {
                focus: "Trabajo".into(),
                on: true,
                did: "work"
            })
            .unwrap(),
            serde_json::json!({ "kind": "iphoneFocus", "focus": "Trabajo", "on": true, "did": "work" })
        );
        assert_eq!(
            serde_json::to_value(Hud::IphoneBattery {
                percent: 18,
                charging: false,
                low: true
            })
            .unwrap(),
            serde_json::json!({ "kind": "iphoneBattery", "percent": 18, "charging": false, "low": true })
        );
        assert_eq!(
            serde_json::to_value(Hud::Siri {
                action: "volumeSet",
                value: Some(40)
            })
            .unwrap(),
            serde_json::json!({ "kind": "siri", "action": "volumeSet", "value": 40 })
        );
        assert_eq!(
            serde_json::to_value(Hud::IphoneClipboard { image: true }).unwrap(),
            serde_json::json!({ "kind": "iphoneClipboard", "image": true })
        );
        assert_eq!(
            serde_json::to_value(Hud::IphoneNote { pending: 2 }).unwrap(),
            serde_json::json!({ "kind": "iphoneNote", "pending": 2 })
        );
        let welcome = serde_json::to_value(Hud::Welcome(WelcomeCard {
            name: None,
            since: 1,
            until: 2,
            summary: astra_core::welcome::Summary::default(),
            quiet: true,
        }))
        .unwrap();
        assert_eq!(welcome["kind"], "welcome");
        assert_eq!(welcome["name"], serde_json::Value::Null);
        assert_eq!(welcome["summary"]["missedCalls"], 0);
        assert_eq!(welcome["quiet"], true);
    }

    #[test]
    fn the_volume_keys_are_taken_only_where_the_alert_shows() {
        use astra_core::config::DisplayMode;
        let mut g = GeneralConfig {
            display_mode: DisplayMode::Island,
            ..GeneralConfig::default()
        };
        // Off unless chosen.
        assert!(!wants_volume_keys(&g));
        g.quick.replace_windows_osd = true;
        // Only Windows has a pop-up to replace.
        assert_eq!(wants_volume_keys(&g), cfg!(windows));
        g.display_mode = DisplayMode::Notch;
        assert_eq!(wants_volume_keys(&g), cfg!(windows));
        // No closed pill to show the alert in, the alert off, or Do not
        // disturb: Windows keeps its keys and its pop-up.
        let drop = GeneralConfig {
            display_mode: DisplayMode::Bubble,
            ..g.clone()
        };
        assert!(!wants_volume_keys(&drop));
        let mut no_alert = g.clone();
        no_alert.quick.sound = false;
        assert!(!wants_volume_keys(&no_alert));
        let quiet = GeneralConfig {
            do_not_disturb: true,
            ..g
        };
        assert!(!wants_volume_keys(&quiet));
    }

    #[test]
    fn the_drop_reads_it_by_kind_and_never_gets_the_copied_text() {
        let v = serde_json::to_value(Hud::Volume { volume: 30, muted: true }).unwrap();
        assert_eq!(v, serde_json::json!({ "kind": "volume", "volume": 30, "muted": true }));
        let v = serde_json::to_value(Hud::Bluetooth {
            name: "AirPods".into(),
            connected: false,
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({ "kind": "bluetooth", "name": "AirPods", "connected": false })
        );
        assert_eq!(
            serde_json::to_value(Hud::Copied).unwrap(),
            serde_json::json!({ "kind": "copied" })
        );
        let v = serde_json::to_value(Hud::Screenshot { path: "C:/a.png".into() }).unwrap();
        assert_eq!(v["kind"], "screenshot");
        // The three new ones, as ui/src/shared/bridge.ts `HudEvent` reads them.
        assert_eq!(
            serde_json::to_value(Hud::LockKey {
                key: LockKey::Num,
                on: false
            })
            .unwrap(),
            serde_json::json!({ "kind": "lockKey", "key": "num", "on": false })
        );
        assert_eq!(
            serde_json::to_value(Hud::LockKey {
                key: LockKey::Caps,
                on: true
            })
            .unwrap()["key"],
            "caps"
        );
        assert_eq!(
            serde_json::to_value(Hud::DoNotDisturb { on: true }).unwrap(),
            serde_json::json!({ "kind": "doNotDisturb", "on": true })
        );
        assert_eq!(
            serde_json::to_value(Hud::Output { name: "AirPods".into() }).unwrap(),
            serde_json::json!({ "kind": "output", "name": "AirPods" })
        );
        assert_eq!(
            serde_json::to_value(Hud::Offline).unwrap(),
            serde_json::json!({ "kind": "offline" })
        );
        assert_eq!(
            serde_json::to_value(Hud::Online { wifi: None }).unwrap(),
            serde_json::json!({ "kind": "online", "wifi": null })
        );
        assert_eq!(
            serde_json::to_value(Hud::Vpn {
                on: false,
                name: Some("Trabajo".into())
            })
            .unwrap(),
            serde_json::json!({ "kind": "vpn", "on": false, "name": "Trabajo" })
        );
    }
}
