//! The surface window and the drop's driver (ADR 0004).
//!
//! The drop follows the pointer along the top edge of whichever monitor it is
//! near and opens where it is clicked. The surface window spans that monitor's
//! full width, hangs from its top edge, and the drop moves *inside* it (CSS, in
//! step with the display) — the window itself only moves when the pointer reaches
//! another monitor's top edge. When nothing is drawn the window is hidden
//! altogether: at rest ASTRA has no window on screen at all, so nothing is
//! composited over games or video.
//!
//! In Notch mode the same window rests on the main monitor instead, with the
//! notch always drawn at its top centre (hidden only under a full-screen app);
//! the cursor is then only watched closely while it is near the top edge.
//!
//! Where no app may read the pointer (Linux on Wayland) the notch is the only
//! mode: the window's input region is the drawn shape, and the page's own mouse
//! events tell the UI where the pointer is (see `host.rs`).
//!
//! One thread owns everything time-critical, so no decision waits on IPC:
//! reading the cursor, deciding click-through in the same tick, detecting
//! presses (raw input), showing/hiding the window, and hiding while something
//! full-screen is in front.
//!
//! One thing shows over a full-screen app: the volume alert (quick.rs), as
//! Windows' own volume pop-up does. For its moment (`over_fullscreen`) the
//! window is shown in notch or island mode, put above the app in front (it
//! may keep itself on top too) and lets every click through, so the game or
//! the video keeps the keyboard and the mouse; then it goes back under that
//! app (and hides, when the user hides the drop for full screen). A game in
//! *exclusive* full screen (not borderless) owns the display: no window can
//! be drawn over it, Windows' pop-up included.
//!
//! While the user presents or shares the screen (presentation.rs,
//! `set_presenting`) the drop hides as it does under a full-screen app,
//! whatever the full-screen setting says, and nothing shows over it: news
//! waits, the volume alert stays away, the notch leaves the other screens.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use astra_core::bubble::{self, Monitor};
use astra_core::bus::topics;
use astra_core::config::{DisplayMode, NotchScreen};
use astra_core::geometry::{Point, Rect};
use astra_core::tokens::physics;
use astra_core::Source;
use parking_lot::{Condvar, Mutex};
use serde::Serialize;
use serde_json::json;
use tauri::{Emitter, Manager, WebviewWindow};

use crate::host::{Host, Input};
use crate::AppCore;

pub const LABEL: &str = "surface";

/// Hidden: a cheap cursor check ~20 times a second.
const IDLE_PERIOD: Duration = Duration::from_millis(50);
/// Visible: follow the cursor smoothly.
const ACTIVE_PERIOD: Duration = Duration::from_millis(8);
/// The page hears the pointer at most this often (~66 Hz): its springs smooth
/// the rest, and every event is work on the window's thread.
const CURSOR_EVERY: Duration = Duration::from_millis(15);
/// How often full-screen apps are checked for while the surface is up.
const FULLSCREEN_EVERY: Duration = Duration::from_millis(1000);
/// How often the notch on the other chosen screens is looked at (a full-screen
/// app may have come or gone there).
const MIRROR_EVERY: Duration = Duration::from_millis(500);
const MIRROR_GRACE: Duration = Duration::from_millis(350);
/// The page reports its shape every couple of seconds while it lives (a
/// heartbeat when nothing changes). Longer than this without a word while the
/// window is up and the page is taken for dead (its renderer crashed, a script
/// hung): the shape it last reported no longer takes the mouse, so a drop it
/// can no longer draw does not keep catching clicks.
const PAGE_SILENCE: Duration = Duration::from_secs(12);
/// Silent this long and the page is reloaded (`surface_boot` starts it over
/// with nothing drawn). Well above a minute: a page the browser engine
/// throttles hard (occluded for minutes behind a full-screen app) wakes its
/// timers about once a minute, and that is not death.
const PAGE_RELOAD_AFTER: Duration = Duration::from_secs(150);
/// A page reloaded is given this long before its silence counts again.
const PAGE_GRACE: Duration = Duration::from_secs(120);
/// After the panel closes, the shape reported is the panel shrinking away for
/// about this long: it takes nothing, so a click there (on what the panel was
/// covering) reaches the app and does not open the drop again.
const COLLAPSE_LINGER: Duration = Duration::from_millis(400);
/// While an alert shows over a full-screen app: how often that app is looked
/// for again, and how often the window is put back above it (a game may put
/// itself back on top).
const OVER_CHECK_EVERY: Duration = Duration::from_millis(500);
const RAISE_AGAIN: Duration = Duration::from_millis(500);

/// The body's shape in window-logical pixels, pushed by the UI.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Shape {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Shape {
    fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlacementPayload {
    /// The monitor in window-logical pixels (the window spans its width).
    pub bounds: Rect,
    pub scale: f64,
    pub window_width: f64,
    pub window_height: f64,
    /// This placement's number: the page sends it back with the shapes it
    /// draws for it (`surface_set_shape`).
    pub seq: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CursorPayload {
    x: f64,
    y: f64,
    far: bool,
}

#[derive(Default)]
struct Requests {
    shape: Shape,
    /// The page that reported `shape` and its report number: shape reports
    /// are asynchronous commands and can overtake one another, so an older
    /// one never replaces a newer, and a page that is gone cannot speak for
    /// the one that replaced it.
    shape_page: u64,
    shape_seq: u64,
    /// When the page last reported anything (it repeats its shape every few
    /// seconds as a heartbeat).
    alive: Option<Instant>,
    /// The placement the page is drawing for (`activate` hands out the next
    /// one): a shape drawn for the previous monitor or scale is not this one's.
    placement_seq: u64,
    expanded: bool,
    /// Open the panel by itself; `Some(true)` even over a full-screen app.
    reveal: Option<bool>,
    placement: Option<PlacementPayload>,
    /// Until when an alert on show asks to be seen over a full-screen app
    /// (`over_fullscreen`).
    over_until: Option<Instant>,
}

pub struct Surface {
    req: Mutex<Requests>,
    wake: Condvar,
}

static SURFACE: OnceLock<Arc<Surface>> = OnceLock::new();
static HOST: OnceLock<Host> = OnceLock::new();
/// The monitor layout the driver last read (refreshed on display changes), so
/// other services never query the display configuration themselves.
static MONITORS: Mutex<Vec<Monitor>> = Mutex::new(Vec::new());

/// A screen as Settings lists it (Settings › Drop › Screens).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    /// How the choice is remembered (`bubble::monitor_key`).
    pub key: String,
    /// The monitor's own name, when the system gives it.
    pub name: Option<String>,
    pub primary: bool,
    /// Its resolution (physical pixels).
    pub width: u32,
    pub height: u32,
}

/// The screens connected now, left to right.
pub fn screens() -> Vec<Screen> {
    let mut list: Vec<Monitor> = MONITORS.lock().clone();
    list.sort_by(|a, b| {
        a.bounds
            .left()
            .total_cmp(&b.bounds.left())
            .then(a.bounds.top().total_cmp(&b.bounds.top()))
    });
    list.iter()
        .map(|m| Screen {
            key: bubble::monitor_key(m),
            name: m.name.clone(),
            primary: m.primary,
            width: m.bounds.width.round() as u32,
            height: m.bounds.height.round() as u32,
        })
        .collect()
}

/// Is a full-screen app (game, video, presentation) in front on the monitor the
/// user is on? The foreground window is checked now; the layout is cached.
pub fn fullscreen_in_front() -> bool {
    let monitors = MONITORS.lock().clone();
    let i = astra_platform::cursor()
        .and_then(|p| bubble::monitor_for(&monitors, p))
        .or_else(|| monitors.iter().position(|m| m.primary));
    match (i, HOST.get()) {
        (Some(i), Some(host)) => host.fullscreen_on(monitors[i].bounds),
        _ => false,
    }
}

/// The user presents or shares the screen (presentation.rs): the drop hides
/// as under a full-screen app.
static PRESENTING: AtomicBool = AtomicBool::new(false);

/// Presentation mode started (`true`) or ended: the driver hides the drop, or
/// brings it back, on its next tick.
pub fn set_presenting(on: bool) {
    if PRESENTING.swap(on, Ordering::Relaxed) != on {
        if let Some(s) = SURFACE.get() {
            s.notify();
        }
    }
}

/// Whether presentation mode has the drop hidden now: no alert is drawn,
/// so the volume keys go back to Windows (quick.rs `would_show`).
pub fn presenting() -> bool {
    PRESENTING.load(Ordering::Relaxed)
}

/// Monitors changed (or the PC woke up): the driver lays itself out again.
pub fn display_changed() {
    on_display_change();
}

/// The same physical monitor in two layouts.
fn same_monitor(a: &Monitor, b: &Monitor) -> bool {
    match (&a.device_path, &b.device_path) {
        (Some(x), Some(y)) => x == y,
        _ => a.gdi_name == b.gdi_name,
    }
}
static DISPLAY_DIRTY: AtomicBool = AtomicBool::new(false);

fn on_press() {
    if let Some(s) = SURFACE.get() {
        s.wake.notify_all();
    }
}

fn on_display_change() {
    DISPLAY_DIRTY.store(true, Ordering::Relaxed);
    if let Some(s) = SURFACE.get() {
        s.wake.notify_all();
    }
}

impl Surface {
    fn notify(&self) {
        self.wake.notify_all();
    }

    /// A shape report from page `page` (the number `surface_boot` gave it),
    /// its `seq`-th, drawn for placement `placement`. Reports from another
    /// page, or older than one already applied, are ignored; one drawn for an
    /// earlier placement (the window just moved to another monitor) counts as
    /// a sign of life but not as a shape.
    pub fn set_shape(&self, shape: Shape, page: u64, seq: u64, placement: u64) {
        let mut req = self.req.lock();
        if page != PAGE.load(Ordering::Relaxed) {
            return;
        }
        if req.shape_page == page && seq <= req.shape_seq {
            return;
        }
        req.shape_page = page;
        req.shape_seq = seq;
        req.alive = Some(Instant::now());
        if placement == req.placement_seq {
            req.shape = shape;
        }
        drop(req);
        self.notify();
    }

    /// The page `page` opened or closed its panel. A page that is gone (the
    /// window reloaded) cannot speak for the one that replaced it.
    pub fn set_expanded(&self, expanded: bool, page: u64) {
        if page != PAGE.load(Ordering::Relaxed) {
            return;
        }
        self.req.lock().expanded = expanded;
        self.notify();
    }

    /// Tray "Show", a second launch or an alert: open the panel, centred on the
    /// monitor under the pointer.
    pub fn reveal(&self) {
        self.req.lock().reveal = Some(true);
        self.notify();
    }

    /// An agent wants attention. `urgent` (a permission request, a question)
    /// opens even over a full-screen app; news waits.
    pub fn alert(&self, urgent: bool) {
        let mut req = self.req.lock();
        req.reveal = Some(req.reveal.unwrap_or(false) || urgent);
        drop(req);
        self.notify();
    }

    pub fn placement(&self) -> Option<PlacementPayload> {
        self.req.lock().placement.clone()
    }

    /// The UI (re)started: nothing is drawn and nothing is open yet, whatever
    /// the previous page reported before it went away. Returns the new page's
    /// number, which it sends back with every shape report.
    pub fn reset(&self) -> u64 {
        let page = PAGE.fetch_add(1, Ordering::Relaxed) + 1;
        let mut req = self.req.lock();
        req.expanded = false;
        req.shape = Shape::default();
        req.shape_page = page;
        req.shape_seq = 0;
        req.alive = Some(Instant::now());
        drop(req);
        self.notify();
        page
    }
}

/// The number of the page living in the surface window now (each load gets
/// the next one).
static PAGE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn surface() -> Option<Arc<Surface>> {
    SURFACE.get().cloned()
}

/// The volume alert is on show (quick.rs): for `for_` from now, the window
/// goes above a full-screen app in front of the drop's screen, if there is
/// one, letting every click through. Where none is in front nothing changes.
pub fn over_fullscreen(for_: Duration) {
    if let Some(s) = SURFACE.get() {
        s.req.lock().over_until = Some(Instant::now() + for_);
        s.notify();
    }
}

/// The window goes above the full-screen app in front for an alert: one asks
/// (`asked`), the drop rests in the notch or the island (`fixed`: no closed
/// pill in drop mode), and a full-screen app is in front of its screen
/// (`front`, whether or not the user hides the drop for full screen).
fn over_wanted(asked: bool, fixed: bool, front: bool) -> bool {
    asked && fixed && front
}

/// Whether a full-screen app in front hides the window this tick: the user
/// hides the drop for full screen (`full`), and nothing keeps it — the panel
/// open, opened by itself a moment ago, or an alert shown over the app.
fn hides_for_fullscreen(full: bool, expanded: bool, just_revealed: bool, over: bool) -> bool {
    full && !expanded && !just_revealed && !over
}

/// How long the drop takes to fade out before a full-screen app (the page's
/// `stage[data-fading]`, bubble.css): the window hides after it.
const FADE_OUT: Duration = Duration::from_millis(280);

/// Whether a fade that began at `since` is over by `now`.
fn fade_done(since: Instant, now: Instant) -> bool {
    now.duration_since(since) >= FADE_OUT
}

/// What the window's place among the always-on-top windows needs this tick,
/// from whether it was over a full-screen app and whether it is now:
/// `Some(true)` above that app (again, every `RAISE_AGAIN`), `Some(false)`
/// back under it, `None` nothing.
fn restack(was: bool, over: bool, raised_at: Option<Instant>, now: Instant) -> Option<bool> {
    match (was, over) {
        (false, true) => Some(true),
        (true, false) => Some(false),
        (true, true) if raised_at.is_none_or(|t| now.duration_since(t) >= RAISE_AGAIN) => Some(true),
        _ => None,
    }
}

/// Notes for the user (`astra://notice`) said before the drop's page first
/// asked for its boot info — a reminder whose time came while ASTRA was
/// closed is said a millisecond after start-up, long before any page listens.
/// They wait here and go with the boot info; `None` once the page has them.
static EARLY_NOTICES: Mutex<Option<Vec<serde_json::Value>>> = Mutex::new(Some(Vec::new()));
/// More than the drop ever shows at once (it keeps five).
const MAX_EARLY_NOTICES: usize = 16;

/// Says a note in the drop (an automation's, a reminder, an update…), or keeps
/// it for the page while that is still loading. `false`: kept — the page
/// opens the drop on it by itself when it starts, so there is nothing to
/// reveal yet.
pub fn notice(app: &tauri::AppHandle, notice: serde_json::Value) -> bool {
    {
        let mut early = EARLY_NOTICES.lock();
        if let Some(list) = early.as_mut() {
            list.push(notice);
            let extra = list.len().saturating_sub(MAX_EARLY_NOTICES);
            list.drain(..extra);
            return false;
        }
    }
    let _ = app.emit_to(LABEL, "astra://notice", notice);
    true
}

/// The notes kept for the page (`surface_boot`); from now on they are sent
/// to it as they come.
pub fn take_early_notices() -> Vec<serde_json::Value> {
    EARLY_NOTICES.lock().take().unwrap_or_default()
}

/// Prepares the window and starts the driver. Runs on the main thread (setup).
pub fn start(app: &tauri::AppHandle, core: Arc<AppCore>) {
    let Some(win) = app.get_webview_window(LABEL) else {
        tracing::error!(target: "ui", "surface window missing");
        return;
    };
    let Some(host) = Host::new(&win) else {
        tracing::error!(target: "windows", "surface window has no HWND");
        return;
    };
    // Files dragged over the drop are described (what they are, whether they
    // can go) before they land; only files dropped may be read for the chat.
    let drag_app = app.clone();
    win.on_window_event(move |event| match event {
        // A file being dragged out of the drop (Files page) passes over it: not
        // something arriving for the chat.
        tauri::WindowEvent::DragDrop(e) if crate::recent::dragging_out() => {
            if matches!(e, tauri::DragDropEvent::Drop { .. }) {
                crate::recent::dropped_on_itself();
            }
        }
        tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Enter { paths, .. }) => {
            crate::chat::preview_drag(&drag_app, paths);
        }
        tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
            tracing::info!(target: "ui", files = paths.len(), "files dropped on the drop");
            crate::chat::allow_files(paths);
            crate::phone::allow_dropped(paths);
            crate::library::allow_dropped(paths);
        }
        _ => {}
    });
    let _ = HOST.set(host.clone());
    host.prepare(on_display_change, on_press);
    crate::system::init(app);
    astra_platform::watch_system(host.raw(), crate::system::on_event);
    astra_platform::look::watch_look(crate::system::on_look);
    // Nothing is drawn yet: nothing may take the mouse.
    host.set_input(Input::Nothing);

    let surface = Arc::new(Surface {
        req: Mutex::new(Requests::default()),
        wake: Condvar::new(),
    });
    let _ = SURFACE.set(surface.clone());

    let spawned = std::thread::Builder::new().name("astra-drop".into()).spawn(move || {
        let mut driver = Driver::new(win, host, core, surface);
        driver.run();
    });
    if let Err(e) = spawned {
        tracing::error!(target: "ui", "cannot start the drop driver: {e}");
    }
}

/// What the driver reads from Settings › General, copied once per round with
/// `try_lock`: a setting being saved (written and synced to disk under its
/// lock, so disk and memory agree) must not hold the tick up — the window
/// would keep whatever it had, solid or not, for the length of a disk write.
#[derive(Clone, Default)]
struct Knobs {
    /// Fixed in one place (the notch or the island), not following the pointer.
    notch: bool,
    /// Island mode: the fixed shape is a pill floating below the edge.
    island: bool,
    grab_depth: f64,
    hide_in_fullscreen: bool,
    notch_screen: NotchScreen,
    notch_monitors: Vec<String>,
    /// The resting notch on the other screens is white (Appearance › Drop colour).
    light: bool,
}

impl Knobs {
    fn from(g: &astra_core::config::GeneralConfig, light: bool) -> Knobs {
        Knobs {
            notch: g.display_mode.is_fixed(),
            island: g.display_mode == DisplayMode::Island,
            grab_depth: f64::from(g.grab_depth),
            hide_in_fullscreen: g.hide_in_fullscreen,
            notch_screen: g.notch_screen,
            notch_monitors: g.notch_monitors.clone(),
            light,
        }
    }
}

/// The drop is white: chosen so, or "like the theme" with a light theme
/// (ASTRA's, or Windows' apps theme when ASTRA follows it). The same rule as
/// the page's (ui/src/main.tsx `tone`), for the mirrors Rust paints.
fn light_drop(core: &AppCore) -> bool {
    use astra_core::config::{DropTone, Theme};
    let Some(a) = core.appearance.try_lock() else { return false };
    match a.drop_tone {
        DropTone::Dark => false,
        DropTone::Light => true,
        DropTone::System => match a.theme {
            Theme::Light => true,
            Theme::Dark => false,
            Theme::System => core.system_look.try_lock().map(|l| l.light_theme).unwrap_or(false),
        },
    }
}

struct Driver {
    win: WebviewWindow,
    host: Host,
    /// Settings as last read (see [`Knobs`]).
    knobs: Knobs,
    /// The pointer is known everywhere (Windows, X11), not only over the page.
    global: bool,
    /// Page pointer: the input region last set (the drawn shape).
    input: Input,
    core: Arc<AppCore>,
    surface: Arc<Surface>,
    monitors: Vec<Monitor>,
    /// The monitor the window is on, once it has been placed.
    active: Option<usize>,
    visible: bool,
    ignoring: bool,
    button_was_down: bool,
    presses_seen: u64,
    /// Raw mouse input asked for (whether or not Windows gave it).
    button_events: bool,
    near: bool,
    last_cursor: Option<Point>,
    last_cursor_sent: Option<Instant>,
    empty_since: Option<Instant>,
    fullscreen: bool,
    last_fullscreen_check: Instant,
    /// Presentation mode as the driver last saw it (`set_presenting`).
    presenting: bool,
    /// Set when the panel was opened by itself: until the UI reports it open,
    /// a full-screen app in front must not hide it again.
    revealed_at: Option<Instant>,
    /// A full-screen app came to the front: the drop was asked to fade out
    /// (`astra://fade`) at this moment, and the window hides once it has.
    fading_since: Option<Instant>,
    /// The page was told to fade out and not yet to come back.
    faded: bool,
    /// Notch mode: the window stays on the main monitor, always shown.
    notch: bool,
    /// A non-urgent alert arrived over a full-screen app: it opens when that ends.
    held: bool,
    /// Last look at what is under the pointer at the edge: where, when, what.
    edge: Option<(Point, Instant, astra_platform::EdgeHit)>,
    /// The primary button as of the last tick, and whether the press it is
    /// holding began away from every top edge (a drag coming up from below:
    /// a file for the drop) rather than up here (a click on a tab).
    pressed: bool,
    press_from_below: bool,
    /// The press being held began while the window was taking the mouse (on
    /// the drop or its panel): that press is ASTRA's. One that began while
    /// the window let the mouse through is the app's underneath, release
    /// included, however the pointer moves meanwhile.
    press_on_us: bool,
    /// A press on the closed drop while it takes swipes (music on show): its
    /// x and y; it is a tap or a swipe once released (`swipe_of`).
    pending_tap: Option<Point>,
    /// When the panel last closed: for a moment after, the shape still
    /// reported is the panel shrinking away, and takes nothing.
    collapsed_at: Option<Instant>,
    was_expanded: bool,
    /// Since when the pointer has rested (within a few px) at the edge over
    /// the closed drop, and where: over a window whose tabs reach the edge, the
    /// drop takes a click only once it has rested a moment (ADR 0019).
    rested: Option<(Point, Instant)>,
    /// When the window was last shown, and when the page was last reloaded
    /// for staying silent.
    shown_at: Option<Instant>,
    reloaded_at: Option<Instant>,
    /// The page is taken for dead right now (logged on change).
    page_silent: bool,
    last_tick: Instant,
    /// The resting notch drawn on the other chosen screens, as last shown.
    mirrors: Vec<astra_platform::mirror::Mirror>,
    last_mirror_check: Instant,
    /// The screen the drop just moved to, and when.
    mirror_grace: Option<(usize, Instant)>,
    /// Above a full-screen app for an alert right now (`over_fullscreen`),
    /// since when it was last put there, and whether a full-screen app is in
    /// front of its screen as last looked (and when).
    over: bool,
    raised_at: Option<Instant>,
    over_front: Option<(Instant, bool)>,
    /// The WebView2's memory target: Low while the drop rests (memory.rs).
    rest: crate::memory::Rest,
}

impl Driver {
    fn new(win: WebviewWindow, host: Host, core: Arc<AppCore>, surface: Arc<Surface>) -> Driver {
        let monitors = host.monitors();
        *MONITORS.lock() = monitors.clone();
        let global = host.global_pointer();
        tracing::info!(target: "windows", monitors = monitors.len(), global, "drop driver ready");
        let knobs = Knobs::from(&core.general.lock(), light_drop(&core));
        Driver {
            win,
            host,
            knobs,
            global,
            input: Input::Nothing,
            core,
            surface,
            monitors,
            active: None,
            visible: false,
            ignoring: true,
            button_was_down: false,
            presses_seen: astra_platform::primary_presses(),
            button_events: false,
            near: false,
            edge: None,
            pressed: false,
            press_from_below: false,
            press_on_us: false,
            pending_tap: None,
            collapsed_at: None,
            was_expanded: false,
            rested: None,
            shown_at: None,
            reloaded_at: None,
            page_silent: false,
            last_tick: Instant::now(),
            last_cursor: None,
            last_cursor_sent: None,
            empty_since: None,
            fullscreen: false,
            last_fullscreen_check: Instant::now() - FULLSCREEN_EVERY,
            presenting: false,
            revealed_at: None,
            fading_since: None,
            faded: false,
            notch: false,
            held: false,
            mirrors: Vec::new(),
            last_mirror_check: Instant::now() - MIRROR_EVERY,
            mirror_grace: None,
            over: false,
            raised_at: None,
            over_front: None,
            rest: crate::memory::Rest::new(crate::memory::DROP_IDLE_AFTER, Instant::now()),
        }
    }

    /// Whether the window goes above a full-screen app now for an alert
    /// (`over_wanted`). The app in front is looked for again every
    /// `OVER_CHECK_EVERY` while an alert asks, and not at all otherwise.
    fn over_fullscreen(&mut self, now: Instant) -> bool {
        let asked = self.surface.req.lock().over_until.is_some_and(|t| now < t);
        // Nothing over what is being presented or shared.
        if !asked || !self.notch || presenting() {
            self.over_front = None;
            return false;
        }
        let front = match self.over_front {
            Some((at, front)) if now.duration_since(at) < OVER_CHECK_EVERY => front,
            _ => {
                let front = self
                    .active
                    .and_then(|i| self.monitors.get(i))
                    .is_some_and(|m| self.host.fullscreen_on(m.bounds));
                self.over_front = Some((now, front));
                front
            }
        };
        over_wanted(asked, self.notch, front)
    }

    /// Puts the window above the full-screen app in front, or back under it,
    /// as `over` now says (`restack`). Never activates it.
    fn set_over(&mut self, over: bool, now: Instant) {
        match restack(self.over, over, self.raised_at, now) {
            Some(true) => {
                if !self.over {
                    tracing::debug!(target: "windows", "alert over a full-screen app");
                }
                self.host.raise_over_fullscreen(true);
                self.raised_at = Some(now);
            }
            Some(false) => {
                self.host.raise_over_fullscreen(false);
                self.raised_at = None;
            }
            None => {}
        }
        self.over = over;
    }

    /// Where the notch lives: the main monitor, the one under the pointer, or
    /// (chosen screens) the chosen one under the pointer, else where it is.
    fn home(&self) -> Option<usize> {
        let (screen, keys) = (self.knobs.notch_screen, &self.knobs.notch_monitors);
        let under = || astra_platform::cursor().and_then(|p| bubble::monitor_for(&self.monitors, p));
        let primary = || {
            self.monitors
                .iter()
                .position(|m| m.primary)
                .or((!self.monitors.is_empty()).then_some(0))
        };
        match screen {
            NotchScreen::Primary => primary(),
            NotchScreen::Cursor => under().or_else(primary),
            NotchScreen::Chosen => bubble::chosen_home(&bubble::chosen_monitors(&self.monitors, keys), under(), self.active),
        }
    }

    /// The resting notch on each chosen screen that does not hold the drop
    /// (none behind a full-screen app, when the user hides it for those).
    fn wanted_mirrors(&self) -> Vec<astra_platform::mirror::Mirror> {
        if !self.notch || !self.global || presenting() || !astra_platform::mirror::available() {
            return Vec::new();
        }
        let (screen, keys, hide) = (
            self.knobs.notch_screen,
            &self.knobs.notch_monitors,
            self.knobs.hide_in_fullscreen,
        );
        if screen != NotchScreen::Chosen {
            return Vec::new();
        }
        // The resting notch, or the island's pill (floating `gap` below the edge).
        let (n, island) = (&physics().notch, &physics().island);
        let (width, height, radius, ear, gap) = if self.knobs.island {
            (island.width, island.height, island.height / 2.0, 0.0, island.gap)
        } else {
            (n.width, n.height, n.radius, n.ear, 0.0)
        };
        // The screen the drop just moved to keeps its mirror a moment, while
        // the real notch comes out over it (no blink).
        let arriving = self
            .mirror_grace
            .filter(|(_, at)| at.elapsed() < MIRROR_GRACE)
            .map(|(i, _)| i);
        bubble::chosen_monitors(&self.monitors, keys)
            .into_iter()
            .filter(|&i| Some(i) != self.active || arriving == Some(i))
            .filter(|&i| !(hide && self.host.fullscreen_on(self.monitors[i].bounds)))
            .map(|i| {
                let m = &self.monitors[i];
                let (x, y, w, h) = bubble::mirror_rect(m, width, height + gap, ear);
                astra_platform::mirror::Mirror {
                    x,
                    y,
                    width: w,
                    height: h,
                    scale: m.scale,
                    notch_width: width,
                    notch_height: height,
                    radius,
                    ear,
                    gap,
                    light: self.knobs.light,
                }
            })
            .collect()
    }

    /// Shows the mirrors wanted now (looked at twice a second, or at once when
    /// the drop moved); drawn on the UI thread, which owns their windows.
    fn update_mirrors(&mut self, now: Instant, force: bool) {
        if !force && now.duration_since(self.last_mirror_check) < MIRROR_EVERY {
            return;
        }
        self.last_mirror_check = now;
        if force {
            self.mirror_grace = self.active.map(|i| (i, now));
        }
        let want = self.wanted_mirrors();
        if want != self.mirrors {
            tracing::debug!(target: "windows", count = want.len(), "notch on other screens");
            self.mirrors = want.clone();
            let _ = self.win.run_on_main_thread(move || astra_platform::mirror::set(&want));
        }
    }

    fn monitor(&self) -> Option<&Monitor> {
        self.active.and_then(|i| self.monitors.get(i))
    }

    /// Physical screen point → window-logical point.
    fn to_window(&self, p: Point) -> Option<Point> {
        let m = self.monitor()?;
        Some(Point::new(
            (p.x - m.bounds.left()) / m.scale,
            (p.y - bubble::edge_top(m)) / m.scale,
        ))
    }

    /// Puts the window across the top of monitor `i` and tells the UI.
    fn activate(&mut self, i: usize) {
        let Some(m) = self.monitors.get(i).cloned() else { return };
        let t = &physics().drop_;
        let width = self.host.place(&m, t.window_height);
        self.active = Some(i);
        // Whatever the page drew was for the previous placement: until it
        // draws for this one, nothing takes the mouse (a shape centred on a
        // wider monitor would sit over the wrong part of this one).
        let seq = {
            let mut req = self.surface.req.lock();
            req.placement_seq += 1;
            req.shape = Shape::default();
            req.placement_seq
        };
        let payload = PlacementPayload {
            bounds: Rect::new(0.0, 0.0, m.bounds.width / m.scale, m.bounds.height / m.scale),
            scale: m.scale,
            window_width: width,
            window_height: t.window_height,
            seq,
        };
        self.surface.req.lock().placement = Some(payload.clone());
        let _ = self.win.emit("astra://placement", payload);
        tracing::debug!(target: "windows", monitor = i, "surface on monitor");
    }

    fn show(&mut self) {
        // Back from full screen (or a fade cut short): the drop comes in again.
        self.fading_since = None;
        if self.faded {
            self.faded = false;
            let _ = self.win.emit("astra://fade", false);
        }
        if !self.visible {
            self.visible = true;
            self.shown_at = Some(Instant::now());
            self.host.show();
        }
    }

    /// A full-screen app in front: the drop fades out (`astra://fade`, the
    /// page animates it for [`FADE_OUT`]) and only then does the window hide,
    /// instead of vanishing from one frame to the next. Clicks already go to
    /// the app.
    fn hide_for_fullscreen(&mut self, now: Instant) {
        if !self.visible {
            return;
        }
        match self.fading_since {
            None => {
                self.fading_since = Some(now);
                self.faded = true;
                let _ = self.win.emit("astra://fade", true);
                self.set_click_through(true);
            }
            Some(t) if fade_done(t, now) => {
                self.fading_since = None;
                self.hide();
            }
            Some(_) => self.set_click_through(true),
        }
    }

    fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.host.hide();
            self.set_click_through(true);
            self.set_button_events(false);
        }
    }

    fn set_click_through(&mut self, through: bool) {
        // What was asked for last time is normally still in place. Checked all
        // the same, every tick: a style changed behind the driver's back, or a
        // keyboard wish that arrived since (`set_focusable`), is put right
        // rather than trusted — a window left solid would catch every click
        // across the top of the screen.
        if self.ignoring != through || (self.global && !astra_platform::input_style_in_place(self.host.raw(), through)) {
            self.ignoring = through;
            self.host.set_input(if through { Input::Nothing } else { Input::All });
        }
    }

    /// Raw mouse input only while the surface is up (Windows; elsewhere the
    /// button is polled). Asked once per change, even when it fails.
    fn set_button_events(&mut self, on: bool) {
        if self.button_events != on {
            self.button_events = on;
            let ok = cfg!(windows) && astra_platform::set_button_events(self.host.raw(), on);
            if on && !ok && cfg!(windows) {
                tracing::warn!(target: "windows", "raw mouse input unavailable; using polling only");
            }
            self.presses_seen = astra_platform::primary_presses();
        }
    }

    fn run(&mut self) {
        self.core
            .bus
            .publish(topics::APP_STARTED, Source::Core, json!({ "surface": LABEL }));
        loop {
            self.wait();
            // A fault in one tick must not end the thread: a window left where
            // it was, still catching the mouse across the top of the screen,
            // would be worse than a skipped tick. The window lets everything
            // through and the next tick starts over.
            let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // Settings, if nobody is saving them this instant (else last round's).
                if let Some(g) = self.core.general.try_lock() {
                    self.knobs = Knobs::from(&g, light_drop(&self.core));
                }
                // Screens first: a "Show" right after a change must not place
                // the window on a monitor that is no longer there.
                if DISPLAY_DIRTY.swap(false, Ordering::Relaxed) {
                    self.relayout();
                }
                self.handle_requests();
                self.tick();
            }));
            if step.is_err() {
                tracing::error!(target: "ui", "the drop's driver faulted; letting the mouse through and carrying on");
                self.ignoring = false;
                self.set_click_through(true);
                self.input = Input::Nothing;
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }

    fn wait(&self) {
        // The resting notch needs no close watch until the pointer comes near;
        // without a global pointer only the page's reports wake the driver.
        if self.global && self.visible && (self.near || !self.notch) {
            std::thread::sleep(ACTIVE_PERIOD);
        } else {
            let mut period = if self.global { IDLE_PERIOD } else { FULLSCREEN_EVERY };
            let mut req = self.surface.req.lock();
            // An alert over a full-screen app ends on time, not up to a period late.
            if let Some(left) = req.over_until.and_then(|t| t.checked_duration_since(Instant::now())) {
                period = period.min(left + Duration::from_millis(10));
            }
            if req.reveal.is_none() {
                let _ = self.surface.wake.wait_for(&mut req, period);
            }
        }
    }

    fn handle_requests(&mut self) {
        let reveal = self.surface.req.lock().reveal.take();
        let Some(urgent) = reveal else { return };
        // The mode as set now (the tick has not necessarily seen a change yet).
        self.notch = self.knobs.notch;
        // Where the user is looking: the monitor under the pointer, else the
        // primary. The notch opens where it lives.
        let target = if self.notch {
            self.home()
        } else {
            astra_platform::cursor()
                .and_then(|p| bubble::monitor_for(&self.monitors, p))
                .or_else(|| self.home())
        };
        let Some(i) = target else { return };
        if !urgent && (presenting() || (self.knobs.hide_in_fullscreen && self.host.fullscreen_on(self.monitors[i].bounds))) {
            // News waits: it opens when the game, the video or the presentation is over.
            tracing::debug!(target: "ui", "alert held: full-screen app in front");
            self.held = true;
            return;
        }
        self.held = false;
        if self.active != Some(i) || !self.visible {
            self.hide();
            self.activate(i);
        }
        self.show();
        self.revealed_at = Some(Instant::now());
        let x = self.monitors[i].bounds.width / self.monitors[i].scale / 2.0;
        let _ = self.win.emit("astra://reveal", json!({ "x": x }));
    }

    fn relayout(&mut self) {
        let old = self.active.and_then(|i| self.monitors.get(i).cloned());
        let fresh = self.host.monitors();
        let again = old.as_ref().and_then(|m| fresh.iter().position(|n| same_monitor(m, n)));
        let unchanged = fresh.len() == self.monitors.len()
            && match (&old, again) {
                (Some(m), Some(i)) => fresh[i].bounds == m.bounds && fresh[i].scale == m.scale && fresh[i].work == m.work,
                (None, _) => true,
                _ => false,
            };
        self.monitors = fresh;
        *MONITORS.lock() = self.monitors.clone();
        if unchanged {
            // Same screens, same place, same scale (a DPI message about our own
            // move, a work-area tweak): nothing to redo.
            self.active = again.or(self.active);
            return;
        }
        tracing::info!(target: "windows", monitors = self.monitors.len(), "display layout changed");
        // `active` indexes the new list from here on (or nothing, if that
        // monitor went away): `home()` below reads it.
        self.active = again;
        let expanded = self.surface.req.lock().expanded;
        if expanded || self.notch {
            // Something is open (an approval, a chat) or the notch is out: keep
            // it on screen, placed again on its monitor (or where the user is).
            let target = again
                .or_else(|| astra_platform::cursor().and_then(|p| bubble::monitor_for(&self.monitors, p)))
                .or_else(|| self.home());
            match target {
                Some(i) => self.activate(i),
                None => {
                    self.hide();
                    self.active = None;
                }
            }
        } else {
            // Nothing drawn: start over on the next approach.
            self.hide();
            self.active = None;
        }
        self.core.bus.publish(
            topics::DISPLAY_CHANGED,
            Source::Platform,
            json!({ "monitors": self.monitors.len() }),
        );
    }

    /// Whether the drop hides as under a full-screen app on monitor `i`: one
    /// is in front (looked at once every `FULLSCREEN_EVERY`, when the user
    /// hides the drop for those), or the user presents (`set_presenting`, at
    /// once).
    fn fullscreen_on(&mut self, i: usize, now: Instant) -> bool {
        let presenting = presenting();
        if presenting == self.presenting && now.duration_since(self.last_fullscreen_check) < FULLSCREEN_EVERY {
            return self.fullscreen || self.presenting;
        }
        self.last_fullscreen_check = now;
        let hide = self.knobs.hide_in_fullscreen;
        let full = hide && self.monitors.get(i).is_some_and(|m| self.host.fullscreen_on(m.bounds));
        if full != self.fullscreen {
            tracing::info!(target: "windows", full, "full-screen app in front");
            self.core
                .bus
                .publish(topics::FULLSCREEN_CHANGED, Source::Platform, json!({ "fullscreen": full }));
        }
        if presenting != self.presenting {
            tracing::info!(target: "ui", presenting, "presentation mode on the drop");
        }
        let (was, now_hidden) = (self.fullscreen || self.presenting, full || presenting);
        if was && !now_hidden && self.held {
            // The game or the presentation is over: the news that waited opens now.
            self.held = false;
            self.surface.req.lock().reveal.get_or_insert(false);
        }
        self.fullscreen = full;
        self.presenting = presenting;
        now_hidden
    }

    /// What is under the pointer at the edge of monitor `i`: a window's
    /// minimise / maximise / close button, a window whose frame reaches the
    /// edge. Asked again only when the pointer moves or every 150 ms (it is a
    /// message to that app).
    fn edge_hit(&mut self, i: usize, cursor: Point, now: Instant) -> astra_platform::EdgeHit {
        // Asked again when the pointer has moved a few px or 150 ms later (it
        // is a message to that app, which may take its time answering).
        if let Some((p, at, hit)) = self.edge {
            if p.distance(cursor) < 4.0 && now.duration_since(at) < Duration::from_millis(150) {
                return hit;
            }
        }
        let top = self.monitors.get(i).map_or(0.0, bubble::edge_top);
        let hit = self.host.edge_hit(cursor, top);
        if self.edge.is_none_or(|(_, _, was)| was != hit) {
            tracing::debug!(target: "ui", caption_button = hit.caption_button, flush_top = hit.flush_top, "under the pointer at the edge");
        }
        self.edge = Some((cursor, now, hit));
        hit
    }

    /// How long the page has been silent while its window is up, once that
    /// silence can mean anything: not in the first seconds after the window
    /// was shown or the PC woke (timers were not running), nor right after a
    /// reload. `None` while the page speaks, or while silence proves nothing.
    fn page_silence(&self, now: Instant) -> Option<Duration> {
        if !self.visible {
            return None;
        }
        let settled = self.shown_at.is_some_and(|t| now.duration_since(t) > Duration::from_secs(4))
            && now.duration_since(self.last_tick) < Duration::from_secs(2);
        if !settled || self.reloaded_at.is_some_and(|t| now.duration_since(t) < PAGE_GRACE) {
            return None;
        }
        let since = self.surface.req.lock().alive?;
        let silence = now.duration_since(since);
        (silence > PAGE_SILENCE).then_some(silence)
    }

    /// The page has said nothing for minutes while its window is up: its
    /// renderer is gone or its script is stuck (the shape it last reported
    /// stopped taking the mouse long ago, see `page_silence`). Reloaded, at
    /// most once every `PAGE_GRACE`; `surface_boot` then starts it over.
    fn check_page(&mut self, now: Instant) {
        if self.page_silence(now).is_none_or(|s| s < PAGE_RELOAD_AFTER) {
            return;
        }
        tracing::warn!(target: "ui", "the drop's page has gone quiet; reloading it");
        self.reloaded_at = Some(now);
        self.surface.reset();
        let win = self.win.clone();
        let _ = self.win.run_on_main_thread(move || {
            if let Err(e) = win.reload() {
                tracing::warn!(target: "ui", "cannot reload the drop's page: {e}");
            }
        });
    }

    /// Has the pointer rested (within `rest_move`) on the closed drop for
    /// `rest_ms`? Only counted while `applies`; otherwise the clock is dropped
    /// and the answer is yes.
    fn rested(&mut self, cursor: Point, now: Instant, applies: bool) -> bool {
        if !applies {
            self.rested = None;
            return true;
        }
        let t = &physics().drop_;
        let reach = t.rest_move * self.monitor().map_or(1.0, |m| m.scale);
        match self.rested {
            Some((p, since)) if p.distance(cursor) <= reach => now.duration_since(since).as_secs_f64() * 1000.0 >= t.rest_ms,
            _ => {
                self.rested = Some((cursor, now));
                false
            }
        }
    }

    /// Without a global pointer: the notch rests on its monitor and only its
    /// drawn shape takes the mouse; the page reports the pointer and the taps.
    fn tick_page(&mut self) {
        let now = Instant::now();
        if !self.notch {
            tracing::info!(target: "ui", "no global pointer: notch mode");
            self.notch = true;
        }
        let (expanded, shape) = {
            let r = self.surface.req.lock();
            (r.expanded, r.shape)
        };
        if let Some(h) = self.home() {
            if self.active != Some(h) && (!expanded || self.active.is_none()) {
                self.hide();
                self.activate(h);
            }
        }
        let full = self.active.is_some_and(|i| self.fullscreen_on(i, now));
        let just_revealed = self
            .revealed_at
            .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1));
        let over = self.over_fullscreen(now);
        if hides_for_fullscreen(full, expanded, just_revealed, over) {
            self.hide_for_fullscreen(now);
        } else {
            self.show();
        }
        self.set_over(over, now);
        let m = physics().drop_.hit_margin;
        // Over a full-screen app every click goes to that app.
        let input = if over || shape.is_empty() {
            Input::Nothing
        } else {
            Input::Rect(Rect::new(shape.x - m, shape.y - m, shape.w + 2.0 * m, shape.h + 2.0 * m))
        };
        if input != self.input {
            self.input = input;
            self.host.set_input(input);
        }
    }

    fn tick(&mut self) {
        if !self.global {
            return self.tick_page();
        }
        let t = &physics().drop_;
        let now = Instant::now();
        // Ticks stopped for a while (the PC slept, the thread was held up): the
        // page's timers did too, so its silence starts over from here.
        if now.duration_since(self.last_tick) > Duration::from_secs(2) && self.shown_at.is_some() {
            self.shown_at = Some(now);
        }
        // A window on screen that the driver believes hidden (shown by
        // something other than the driver, or a hide still on its way) is not
        // watched by the rules below: off it goes, letting the mouse through.
        if !self.visible && self.host.shown() {
            tracing::debug!(target: "windows", "surface shown behind the driver's back; hiding it");
            self.host.hide();
            self.ignoring = false;
            self.set_click_through(true);
        }
        let Some(cursor) = astra_platform::cursor() else { return };
        let (notch, grab_depth) = (self.knobs.notch, self.knobs.grab_depth);
        if notch != self.notch {
            tracing::info!(target: "ui", notch, "display mode");
            self.notch = notch;
        }
        // News held back by a full-screen app: once a second, see if it is over.
        if self.held && now.duration_since(self.last_fullscreen_check) >= FULLSCREEN_EVERY {
            self.last_fullscreen_check = now;
            let i = bubble::monitor_for(&self.monitors, cursor).or_else(|| self.home());
            let still = presenting() || i.is_some_and(|i| self.host.fullscreen_on(self.monitors[i].bounds));
            if !still {
                self.held = false;
                self.surface.req.lock().reveal.get_or_insert(false);
            }
        }

        // Presses: raw input counts every one (touchpad taps included); polling
        // the button is the fallback. A counted press is "down" until the poll
        // has seen it released, so the same press is never counted twice.
        let (down, pressed_since) = astra_platform::primary_button();
        if down && !self.button_was_down && self.visible && (self.near || !notch) {
            // A drag may be starting: make sure WebView2 is not swallowing drops.
            let raw = self.host.raw();
            let _ = self
                .win
                .run_on_main_thread(move || astra_platform::unblock_webview_drops(raw));
        }
        let presses = astra_platform::primary_presses();
        let press_event = presses != self.presses_seen;
        self.presses_seen = presses;
        let pressed_now = press_event || (!self.button_was_down && (down || pressed_since));
        self.button_was_down = down || press_event;

        let (expanded, shape_empty) = {
            let r = self.surface.req.lock();
            (r.expanded, r.shape.is_empty())
        };
        if self.was_expanded && !expanded {
            self.collapsed_at = Some(now);
        }
        self.was_expanded = expanded;

        // Which top edge is the pointer near? While open, the surface stays put.
        // The notch lives on its home monitor (the main one, or the pointer's).
        let zone = bubble::top_zone(&self.monitors, cursor, t.wake_depth);
        // Whose press is this? Windows gave the button-down to whatever was
        // under the pointer at that instant: ASTRA if its window was solid
        // then (as of the last tick), the app underneath if not. A press that
        // began away from every top edge and is still held up here is
        // something being dragged up (a file for the drop).
        let was_solid = !self.ignoring;
        if (down && !self.pressed) || pressed_now {
            self.press_from_below = zone.is_none();
            self.press_on_us = was_solid;
        }
        if !down {
            self.press_from_below = false;
        }
        self.pressed = down;
        // A maximised window's caption buttons sit at the very top: over them
        // the drop stays in, and clicks go to the button. A window whose frame
        // reaches the edge (maximised, snapped up) has its tabs there too.
        let hit = match zone {
            Some(i) if !notch && !expanded => self.edge_hit(i, cursor, now),
            _ => astra_platform::EdgeHit::default(),
        };
        let over_buttons = hit.caption_button;
        let zone = if over_buttons { None } else { zone };
        let was = self.active;
        if notch {
            // "Where the pointer is": the notch follows to another screen, but
            // never while it is open (the panel would vanish under the user).
            if let Some(h) = self.home() {
                if self.active != Some(h) && (!expanded || self.active.is_none()) {
                    self.hide();
                    self.activate(h);
                }
            }
        } else if !expanded {
            if let Some(i) = zone {
                if self.active != Some(i) {
                    // Moving to another monitor: only while nothing is drawn there.
                    if shape_empty || !self.visible {
                        self.hide();
                        self.activate(i);
                    }
                }
            }
        } else if self.active.is_none() {
            // The page opened the panel by itself (a note at start-up) before
            // the window was ever placed: it goes where the user is, not where
            // the toolkit left it.
            if let Some(i) = bubble::monitor_for(&self.monitors, cursor).or_else(|| self.home()) {
                self.activate(i);
            }
        }
        self.update_mirrors(now, self.active != was);

        let in_zone = zone.is_some() && zone == self.active;
        let full = match self.active {
            Some(i) if notch || in_zone || self.visible => self.fullscreen_on(i, now),
            _ => false,
        };
        let over = self.over_fullscreen(now);
        let near = !full && (expanded || in_zone);
        if near || (notch && !full) || over {
            self.show();
        }
        self.set_over(over, now);
        // Raw input reports every mouse movement: only while it can matter.
        self.set_button_events(self.visible && (near || !notch));

        if self.visible {
            if let Some(local) = self.to_window(cursor) {
                if near {
                    // The latest position, never more often than CURSOR_EVERY;
                    // a move held back goes out on a later tick.
                    let moved = self.last_cursor.is_none_or(|p| p.distance(cursor) >= 0.5);
                    let due = self.last_cursor_sent.is_none_or(|t| now.duration_since(t) >= CURSOR_EVERY);
                    if (moved && due) || !self.near {
                        self.last_cursor = Some(cursor);
                        self.last_cursor_sent = Some(now);
                        let _ = self.win.emit(
                            "astra://cursor",
                            CursorPayload {
                                x: local.x,
                                y: local.y,
                                far: false,
                            },
                        );
                    }
                } else if self.near {
                    self.last_cursor = None;
                    let _ = self.win.emit(
                        "astra://cursor",
                        CursorPayload {
                            x: local.x,
                            y: local.y,
                            far: true,
                        },
                    );
                }

                // A page that has stopped speaking cannot be drawing what it
                // last reported: nothing of it takes the mouse.
                let silent = self.page_silence(now).is_some();
                if silent != self.page_silent {
                    tracing::warn!(target: "ui", silent, "the drop's page has gone quiet");
                    self.page_silent = silent;
                }
                let shape = if silent {
                    Shape::default()
                } else {
                    self.surface.req.lock().shape
                };
                let mouse = Mouse {
                    notch,
                    expanded,
                    local,
                    grab_depth,
                    shape,
                    hit_margin: t.hit_margin,
                    hit,
                    rested: true,
                    down,
                    press_from_below: self.press_from_below,
                    press_on_us: self.press_on_us,
                    collapsing: !expanded && self.collapsed_at.is_some_and(|t| now.duration_since(t) < COLLAPSE_LINGER),
                    in_zone,
                };
                // Over a window whose tabs reach the edge, the closed drop takes
                // the click only once the pointer has rested on it a moment (the
                // drop has swelled by then): the mouse thrown to the top and
                // clicked at once is after the tab underneath (ADR 0019).
                let rested = self.rested(cursor, now, mouse.rest_applies());
                let v = verdict(&Mouse { rested, ..mouse });
                // A press held on the closed drop that takes swipes: released,
                // it is a swipe (sideways far enough) or the tap it waited to be.
                if let Some(start) = self.pending_tap {
                    if !down && !press_event {
                        self.pending_tap = None;
                        match swipe_of(start, local) {
                            Some(dir) => {
                                tracing::debug!(target: "ui", dir, "swipe on the drop");
                                let _ = self.win.emit("astra://swipe", json!({ "dir": dir }));
                            }
                            None if !expanded => {
                                tracing::debug!(target: "ui", "tap on the drop");
                                let _ = self.win.emit("astra://tap", json!({ "x": start.x }));
                            }
                            None => {}
                        }
                    }
                }
                if pressed_now {
                    // A tap is a press Windows gave to ASTRA: the window was
                    // solid when the button went down. One it gave to the app
                    // underneath (the drop had not yet taken the mouse there)
                    // is that app's alone — never both.
                    if v.inside && !expanded && was_solid && !over {
                        if SWIPEABLE.load(Ordering::Relaxed) && down {
                            // Wait for the release: a tap, or a swipe.
                            self.pending_tap = Some(local);
                        } else {
                            tracing::debug!(target: "ui", "tap on the drop");
                            let _ = self.win.emit("astra://tap", json!({ "x": local.x }));
                        }
                    } else if !v.inside && expanded {
                        tracing::debug!(target: "ui", "press outside the panel");
                        let _ = self.win.emit("astra://outside-press", ());
                    }
                }
                // Over a full-screen app every click goes to that app.
                self.set_click_through(over || !v.takes_mouse);
            }

            // Nothing drawn for a while and the pointer has gone: take the window
            // off the screen entirely. Full screen in front: hide at once.
            let just_revealed = self
                .revealed_at
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1));
            if hides_for_fullscreen(full, expanded, just_revealed, over) {
                self.hide_for_fullscreen(now);
            } else if !notch && !near && shape_empty {
                let since = *self.empty_since.get_or_insert(now);
                if now.duration_since(since).as_secs_f64() >= t.hide_after {
                    self.hide();
                }
            } else {
                self.empty_since = None;
            }
        }
        if near != self.near {
            tracing::debug!(target: "ui", near, "top edge");
        }
        self.near = near;
        // In use: the pointer at the edge, the panel open, an alert on show or
        // just revealed. Otherwise, after a while, WebView2 keeps less in memory.
        let alerting = over
            || self
                .revealed_at
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(5));
        if let Some(low) = self.rest.update(near || expanded || alerting, now) {
            crate::memory::set_low(&self.win, low);
        }
        self.check_page(now);
        self.last_tick = now;
    }
}

/// Whether `local` (window-logical) is on `shape`, `margin` px around it.
fn on_shape(s: &Shape, margin: f64, local: Point) -> bool {
    !s.is_empty()
        && local.x >= s.x - margin
        && local.x <= s.x + s.w + margin
        && local.y >= s.y - margin
        && local.y <= s.y + s.h + margin
}

/// Everything the mouse decision needs this tick (pure, so the rules below
/// are tested without a window).
#[derive(Debug, Clone, Copy)]
struct Mouse {
    notch: bool,
    expanded: bool,
    /// Pointer in window-logical px.
    local: Point,
    /// Closed, the drop takes a click this close to the edge (Settings › Drop).
    grab_depth: f64,
    /// What the page drew, and how far around it still counts.
    shape: Shape,
    hit_margin: f64,
    /// What is under the pointer at the edge (a caption button, a window whose
    /// frame reaches the edge).
    hit: astra_platform::EdgeHit,
    /// The pointer has rested on the closed drop long enough (only asked over
    /// a window whose frame reaches the edge, see `rest_applies`).
    rested: bool,
    /// The primary button is held; that press began away from every top edge
    /// (something dragged up from below); that press began while the window
    /// was taking the mouse (it is ASTRA's).
    down: bool,
    press_from_below: bool,
    press_on_us: bool,
    /// The panel closed a moment ago: the shape is the panel shrinking away.
    collapsing: bool,
    /// The pointer is in the surface's own top zone.
    in_zone: bool,
}

/// What the surface does with the mouse this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Verdict {
    /// On the drop (closed) or the panel (open): a press here is a tap, or the
    /// panel's own business.
    inside: bool,
    /// The window stops letting clicks through.
    takes_mouse: bool,
}

impl Mouse {
    /// Over a window whose tabs reach the edge, the closed drop waits for the
    /// pointer to rest on it before a click counts (ADR 0019). The notch stays
    /// where it is and the open panel is plainly there: no wait for those.
    fn rest_applies(&self) -> bool {
        !self.notch && !self.expanded && self.hit.flush_top && self.on_body()
    }

    /// On the drawn body, close enough to the edge for a closed drop. Lower
    /// down, a maximised window's tabs and title bar get the click (ADR 0008).
    fn on_body(&self) -> bool {
        let at_edge = self.notch || self.expanded || self.local.y <= self.grab_depth;
        at_edge && on_shape(&self.shape, self.hit_margin, self.local)
    }
}

/// Whether the closed drop takes sideways swipes now (the page says so while
/// the music is on show): its presses then wait for the release.
static SWIPEABLE: AtomicBool = AtomicBool::new(false);

pub fn set_swipeable(on: bool) {
    SWIPEABLE.store(on, Ordering::Relaxed);
}

/// How far sideways (px) a press must travel to be a swipe, not a tap.
const SWIPE_MIN: f64 = 36.0;

/// A press from `start` released at `end`: a swipe (1 right, -1 left) when it
/// went sideways far enough and more sideways than down; else none (a tap).
fn swipe_of(start: Point, end: Point) -> Option<i32> {
    let (dx, dy) = (end.x - start.x, end.y - start.y);
    (dx.abs() >= SWIPE_MIN && dx.abs() > dy.abs() * 1.5).then_some(if dx > 0.0 { 1 } else { -1 })
}

/// The rules (ADR 0004, 0008, 0019):
/// - the closed drop is clickable on its body near the edge, never over a
///   window's caption buttons, over a window whose frame reaches the edge only
///   once the pointer has rested on it, and not while the panel it just closed
///   is still shrinking away;
/// - the window takes the mouse there, and over the body while something
///   pressed down below is dragged up to it (a file from Explorer: OLE drag
///   and drop hit-tests windows, and a click-through one is invisible to it);
/// - never during a press that began while the window let the mouse through:
///   the app under the pointer took that press and must get its release too,
///   which not every app captures (Firefox, windows with their own title bar)
///   — a tab or a minimise button would otherwise stop working whenever the
///   drop is near. A press that began on ASTRA stays ASTRA's.
fn verdict(m: &Mouse) -> Verdict {
    let theirs = m.down && !m.press_on_us;
    let inside = !m.hit.caption_button && !m.collapsing && m.on_body() && m.rested && !theirs;
    let drag_target = m.down && m.press_from_below && m.in_zone && on_shape(&m.shape, m.hit_margin, m.local);
    Verdict {
        inside,
        takes_mouse: inside || drag_target,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_platform::EdgeHit;

    /// A closed drop at the edge around x = 500, 30 px deep; grab 14 px.
    fn closed() -> Mouse {
        Mouse {
            notch: false,
            expanded: false,
            local: Point::new(500.0, 6.0),
            grab_depth: 14.0,
            shape: Shape {
                x: 480.0,
                y: 0.0,
                w: 40.0,
                h: 30.0,
            },
            hit_margin: 8.0,
            hit: EdgeHit::default(),
            rested: true,
            down: false,
            press_from_below: false,
            press_on_us: false,
            collapsing: false,
            in_zone: true,
        }
    }

    #[test]
    fn a_press_moved_sideways_is_a_swipe_else_a_tap() {
        let p = Point::new;
        assert_eq!(swipe_of(p(500.0, 6.0), p(560.0, 10.0)), Some(1));
        assert_eq!(swipe_of(p(500.0, 6.0), p(450.0, 2.0)), Some(-1));
        // A wobble, or a drag down: a tap.
        assert_eq!(swipe_of(p(500.0, 6.0), p(510.0, 6.0)), None);
        assert_eq!(swipe_of(p(500.0, 6.0), p(540.0, 60.0)), None);
    }

    #[test]
    fn a_click_on_the_drop_opens_it_and_the_window_takes_the_mouse() {
        let v = verdict(&closed());
        assert_eq!(
            v,
            Verdict {
                inside: true,
                takes_mouse: true
            }
        );
        // Lower down, even on the body, the click is the window's underneath.
        let low = Mouse {
            local: Point::new(500.0, 20.0),
            ..closed()
        };
        assert!(!verdict(&low).takes_mouse);
        // Beside the body: through.
        let beside = Mouse {
            local: Point::new(600.0, 6.0),
            ..closed()
        };
        assert!(!verdict(&beside).takes_mouse);
    }

    #[test]
    fn a_press_the_app_underneath_got_never_makes_the_window_take_the_mouse() {
        // The user pressed a tab beside the drop and holds the button (a
        // click lasts ~100 ms; a tab drag longer): the window stays out of the
        // way so the release reaches the app, captured or not.
        let click = Mouse {
            local: Point::new(600.0, 6.0),
            down: true,
            press_from_below: false,
            ..closed()
        };
        assert!(!verdict(&click).takes_mouse);
        // Even with the pointer right on the drop's body during that press.
        let over = Mouse { down: true, ..closed() };
        assert!(!verdict(&over).takes_mouse);
        // A press that began on the drop (the window was solid) stays ASTRA's.
        let ours = Mouse {
            down: true,
            press_on_us: true,
            ..closed()
        };
        assert!(verdict(&ours).inside);
    }

    #[test]
    fn the_panel_shrinking_away_takes_nothing() {
        let closing = Mouse {
            collapsing: true,
            ..closed()
        };
        assert_eq!(
            verdict(&closing),
            Verdict {
                inside: false,
                takes_mouse: false
            }
        );
    }

    #[test]
    fn a_file_dragged_up_from_below_finds_the_drop() {
        let drag = Mouse {
            local: Point::new(500.0, 20.0),
            down: true,
            press_from_below: true,
            ..closed()
        };
        let v = verdict(&drag);
        assert!(v.takes_mouse && !v.inside, "the drop target, not a tap");
        // Not until it is over the drop itself: the rest of the zone stays
        // the app's (a link dragged to the browser's tab strip).
        let away = Mouse {
            local: Point::new(900.0, 20.0),
            ..drag
        };
        assert!(!verdict(&away).takes_mouse);
        let gone = Mouse { in_zone: false, ..drag };
        assert!(!verdict(&gone).takes_mouse);
    }

    #[test]
    fn over_a_window_whose_tabs_reach_the_edge_the_drop_waits_to_be_rested_on() {
        let flush = Mouse {
            hit: EdgeHit {
                caption_button: false,
                flush_top: true,
            },
            ..closed()
        };
        assert!(flush.rest_applies());
        // Thrown to the top and clicked at once: the tab underneath.
        let at_once = Mouse { rested: false, ..flush };
        assert_eq!(
            verdict(&at_once),
            Verdict {
                inside: false,
                takes_mouse: false
            }
        );
        // Rested a moment (the drop has swelled): the drop.
        assert!(verdict(&flush).inside);
        // Over the desktop or a window lower down there is nothing to wait for.
        assert!(!closed().rest_applies());
        // The notch and the open panel never wait.
        assert!(!Mouse { notch: true, ..flush }.rest_applies());
        assert!(!Mouse { expanded: true, ..flush }.rest_applies());
        // Nor does the wait apply off the body (no clock runs there).
        assert!(!Mouse {
            local: Point::new(600.0, 6.0),
            ..flush
        }
        .rest_applies());
    }

    #[test]
    fn caption_buttons_are_always_the_windows() {
        let over_button = Mouse {
            hit: EdgeHit {
                caption_button: true,
                flush_top: true,
            },
            ..closed()
        };
        assert!(!verdict(&over_button).takes_mouse);
    }

    #[test]
    fn the_open_panel_and_the_notch_take_the_mouse_on_their_whole_body() {
        let panel = Mouse {
            expanded: true,
            local: Point::new(500.0, 200.0),
            shape: Shape {
                x: 300.0,
                y: 0.0,
                w: 400.0,
                h: 300.0,
            },
            hit: EdgeHit {
                caption_button: false,
                flush_top: true,
            },
            ..closed()
        };
        assert!(verdict(&panel).inside);
        let outside = Mouse {
            local: Point::new(100.0, 200.0),
            ..panel
        };
        assert!(!verdict(&outside).inside);
        let notch = Mouse {
            notch: true,
            local: Point::new(500.0, 20.0),
            ..closed()
        };
        assert!(verdict(&notch).inside);
    }

    #[test]
    fn nothing_drawn_takes_nothing() {
        let empty = Mouse {
            shape: Shape::default(),
            down: true,
            press_from_below: true,
            ..closed()
        };
        assert!(!verdict(&empty).takes_mouse);
    }

    #[test]
    fn a_full_screen_app_fades_the_drop_out_before_the_window_hides() {
        let t = Instant::now();
        assert!(!fade_done(t, t));
        assert!(!fade_done(t, t + Duration::from_millis(200)));
        assert!(fade_done(t, t + FADE_OUT));
    }

    #[test]
    fn the_volume_alert_shows_over_a_full_screen_app_only_while_it_asks() {
        // Asked, notch or island, a full-screen app in front: over it.
        assert!(over_wanted(true, true, true));
        // Nothing in front: nothing changes (the window is already on top).
        assert!(!over_wanted(true, true, false));
        // Drop mode has no closed pill to show it in; nothing asks: never.
        assert!(!over_wanted(true, false, true));
        assert!(!over_wanted(false, true, true));
        // A full-screen app hides the drop (when chosen) unless the alert is on show…
        assert!(hides_for_fullscreen(true, false, false, false));
        assert!(!hides_for_fullscreen(true, false, false, true));
        // …and the panel open or just opened by itself still keep it, as before.
        assert!(!hides_for_fullscreen(true, true, false, false));
        assert!(!hides_for_fullscreen(true, false, true, false));
        assert!(!hides_for_fullscreen(false, false, false, false));
    }

    #[test]
    fn over_a_full_screen_app_the_window_is_raised_then_put_back_under_it() {
        let t = Instant::now();
        // The alert starts: above the app.
        assert_eq!(restack(false, true, None, t), Some(true));
        // Still on show: raised again now and then (a game may put itself on top again).
        assert_eq!(restack(true, true, Some(t), t + Duration::from_millis(100)), None);
        assert_eq!(restack(true, true, Some(t), t + RAISE_AGAIN), Some(true));
        // It ends: back under the app, once.
        assert_eq!(restack(true, false, Some(t), t + Duration::from_secs(2)), Some(false));
        assert_eq!(restack(false, false, None, t + Duration::from_secs(3)), None);
    }
}
