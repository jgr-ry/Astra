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
//! reading the cursor, deciding click-through in the same tick (pattern from
//! Coucou's `island.rs`, MIT, © 2026 Louis Raillé), detecting presses (raw input),
//! showing/hiding the window, and hiding while something full-screen is in front.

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
    expanded: bool,
    /// Open the panel by itself; `Some(true)` even over a full-screen app.
    reveal: Option<bool>,
    placement: Option<PlacementPayload>,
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

    pub fn set_shape(&self, shape: Shape) {
        self.req.lock().shape = shape;
        self.notify();
    }

    pub fn set_expanded(&self, expanded: bool) {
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
    /// the previous page reported before it went away.
    pub fn reset(&self) {
        let mut req = self.req.lock();
        req.expanded = false;
        req.shape = Shape::default();
        drop(req);
        self.notify();
    }
}

pub fn surface() -> Option<Arc<Surface>> {
    SURFACE.get().cloned()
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
        tauri::WindowEvent::DragDrop(_) if crate::recent::dragging_out() => {}
        tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Enter { paths, .. }) => {
            crate::chat::preview_drag(&drag_app, paths);
        }
        tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
            tracing::info!(target: "ui", files = paths.len(), "files dropped on the drop");
            crate::chat::allow_files(paths);
        }
        _ => {}
    });
    let _ = HOST.set(host.clone());
    host.prepare(on_display_change, on_press);
    crate::system::init(app);
    astra_platform::watch_system(host.raw(), crate::system::on_event);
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

struct Driver {
    win: WebviewWindow,
    host: Host,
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
    /// Set when the panel was opened by itself: until the UI reports it open,
    /// a full-screen app in front must not hide it again.
    revealed_at: Option<Instant>,
    /// Notch mode: the window stays on the main monitor, always shown.
    notch: bool,
    /// A non-urgent alert arrived over a full-screen app: it opens when that ends.
    held: bool,
    /// Last caption-button check: where, when, and whether one was there.
    caption: Option<(Point, Instant, bool)>,
    /// The resting notch drawn on the other chosen screens, as last shown.
    mirrors: Vec<astra_platform::mirror::Mirror>,
    last_mirror_check: Instant,
    /// The screen the drop just moved to, and when.
    mirror_grace: Option<(usize, Instant)>,
}

impl Driver {
    fn new(win: WebviewWindow, host: Host, core: Arc<AppCore>, surface: Arc<Surface>) -> Driver {
        let monitors = host.monitors();
        *MONITORS.lock() = monitors.clone();
        let global = host.global_pointer();
        tracing::info!(target: "windows", monitors = monitors.len(), global, "drop driver ready");
        Driver {
            win,
            host,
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
            caption: None,
            last_cursor: None,
            last_cursor_sent: None,
            empty_since: None,
            fullscreen: false,
            last_fullscreen_check: Instant::now() - FULLSCREEN_EVERY,
            revealed_at: None,
            notch: false,
            held: false,
            mirrors: Vec::new(),
            last_mirror_check: Instant::now() - MIRROR_EVERY,
            mirror_grace: None,
        }
    }

    /// Where the notch lives: the main monitor, the one under the pointer, or
    /// (chosen screens) the chosen one under the pointer, else where it is.
    fn home(&self) -> Option<usize> {
        let (screen, keys) = {
            let g = self.core.general.lock();
            (g.notch_screen, g.notch_monitors.clone())
        };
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
            NotchScreen::Chosen => bubble::chosen_home(&bubble::chosen_monitors(&self.monitors, &keys), under(), self.active),
        }
    }

    /// The resting notch on each chosen screen that does not hold the drop
    /// (none behind a full-screen app, when the user hides it for those).
    fn wanted_mirrors(&self) -> Vec<astra_platform::mirror::Mirror> {
        if !self.notch || !self.global || !astra_platform::mirror::available() {
            return Vec::new();
        }
        let (screen, keys, hide) = {
            let g = self.core.general.lock();
            (g.notch_screen, g.notch_monitors.clone(), g.hide_in_fullscreen)
        };
        if screen != NotchScreen::Chosen {
            return Vec::new();
        }
        let n = &physics().notch;
        // The screen the drop just moved to keeps its mirror a moment, while
        // the real notch comes out over it (no blink).
        let arriving = self
            .mirror_grace
            .filter(|(_, at)| at.elapsed() < MIRROR_GRACE)
            .map(|(i, _)| i);
        bubble::chosen_monitors(&self.monitors, &keys)
            .into_iter()
            .filter(|&i| Some(i) != self.active || arriving == Some(i))
            .filter(|&i| !(hide && self.host.fullscreen_on(self.monitors[i].bounds)))
            .map(|i| {
                let m = &self.monitors[i];
                let (x, y, width, height) = bubble::mirror_rect(m, n.width, n.height, n.ear);
                astra_platform::mirror::Mirror {
                    x,
                    y,
                    width,
                    height,
                    scale: m.scale,
                    notch_width: n.width,
                    notch_height: n.height,
                    radius: n.radius,
                    ear: n.ear,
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
            (p.y - m.bounds.top()) / m.scale,
        ))
    }

    /// Puts the window across the top of monitor `i` and tells the UI.
    fn activate(&mut self, i: usize) {
        let Some(m) = self.monitors.get(i).cloned() else { return };
        let t = &physics().drop_;
        let width = self.host.place(&m, t.window_height);
        self.active = Some(i);
        let payload = PlacementPayload {
            bounds: Rect::new(0.0, 0.0, m.bounds.width / m.scale, m.bounds.height / m.scale),
            scale: m.scale,
            window_width: width,
            window_height: t.window_height,
        };
        self.surface.req.lock().placement = Some(payload.clone());
        let _ = self.win.emit("astra://placement", payload);
        tracing::debug!(target: "windows", monitor = i, "surface on monitor");
    }

    fn show(&mut self) {
        if !self.visible {
            self.visible = true;
            self.host.show();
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
        if self.ignoring != through {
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
            self.handle_requests();
            if DISPLAY_DIRTY.swap(false, Ordering::Relaxed) {
                self.relayout();
            }
            self.tick();
        }
    }

    fn wait(&self) {
        // The resting notch needs no close watch until the pointer comes near;
        // without a global pointer only the page's reports wake the driver.
        if self.global && self.visible && (self.near || !self.notch) {
            std::thread::sleep(ACTIVE_PERIOD);
        } else {
            let period = if self.global { IDLE_PERIOD } else { FULLSCREEN_EVERY };
            let mut req = self.surface.req.lock();
            if req.reveal.is_none() {
                let _ = self.surface.wake.wait_for(&mut req, period);
            }
        }
    }

    fn handle_requests(&mut self) {
        let reveal = self.surface.req.lock().reveal.take();
        let Some(urgent) = reveal else { return };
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
        if !urgent && self.core.general.lock().hide_in_fullscreen && self.host.fullscreen_on(self.monitors[i].bounds) {
            // News waits: it opens when the game or the video is over.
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
                (Some(m), Some(i)) => fresh[i].bounds == m.bounds && fresh[i].scale == m.scale,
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

    fn fullscreen_on(&mut self, i: usize, now: Instant) -> bool {
        if now.duration_since(self.last_fullscreen_check) < FULLSCREEN_EVERY {
            return self.fullscreen;
        }
        self.last_fullscreen_check = now;
        let hide = self.core.general.lock().hide_in_fullscreen;
        let full = hide && self.monitors.get(i).is_some_and(|m| self.host.fullscreen_on(m.bounds));
        if full != self.fullscreen {
            tracing::info!(target: "windows", full, "full-screen app in front");
            if !full && self.held {
                // The game is over: the news that waited opens now.
                self.held = false;
                self.surface.req.lock().reveal.get_or_insert(false);
            }
            self.core
                .bus
                .publish(topics::FULLSCREEN_CHANGED, Source::Platform, json!({ "fullscreen": full }));
        }
        self.fullscreen = full;
        full
    }

    /// Over a window's minimise / maximise / close button? Asked again only
    /// when the pointer moves or every 150 ms (it is a message to that app).
    fn over_caption_button(&mut self, cursor: Point, now: Instant) -> bool {
        if let Some((p, at, over)) = self.caption {
            if p.distance(cursor) < 1.0 && now.duration_since(at) < Duration::from_millis(150) {
                return over;
            }
        }
        let over = self.host.over_caption_button(cursor);
        if self.caption.is_none_or(|(_, _, was)| was != over) {
            tracing::debug!(target: "ui", over, "caption buttons under the pointer");
        }
        self.caption = Some((cursor, now, over));
        over
    }

    fn inside_shape(&self, local: Point) -> bool {
        let s = self.surface.req.lock().shape;
        let m = physics().drop_.hit_margin;
        !s.is_empty() && local.x >= s.x - m && local.x <= s.x + s.w + m && local.y >= s.y - m && local.y <= s.y + s.h + m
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
        if full && !expanded && !just_revealed {
            self.hide();
        } else {
            self.show();
        }
        let m = physics().drop_.hit_margin;
        let input = if shape.is_empty() {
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
        let Some(cursor) = astra_platform::cursor() else { return };
        let (notch, grab_depth) = {
            let g = self.core.general.lock();
            (g.display_mode == DisplayMode::Notch, f64::from(g.grab_depth))
        };
        if notch != self.notch {
            tracing::info!(target: "ui", notch, "display mode");
            self.notch = notch;
        }
        // News held back by a full-screen app: once a second, see if it is over.
        if self.held && now.duration_since(self.last_fullscreen_check) >= FULLSCREEN_EVERY {
            self.last_fullscreen_check = now;
            let i = bubble::monitor_for(&self.monitors, cursor).or_else(|| self.home());
            let still = i.is_some_and(|i| self.host.fullscreen_on(self.monitors[i].bounds));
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

        // Which top edge is the pointer near? While open, the surface stays put.
        // The notch lives on its home monitor (the main one, or the pointer's).
        let zone = bubble::top_zone(&self.monitors, cursor, t.wake_depth);
        // A maximised window's caption buttons sit at the very top: over them
        // the drop stays in, and clicks go to the button.
        let over_buttons = !notch && !expanded && zone.is_some() && self.over_caption_button(cursor, now);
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
        }
        self.update_mirrors(now, self.active != was);

        let in_zone = zone.is_some() && zone == self.active;
        let full = match self.active {
            Some(i) if notch || in_zone || self.visible => self.fullscreen_on(i, now),
            _ => false,
        };
        let near = !full && (expanded || in_zone);
        if near || (notch && !full) {
            self.show();
        }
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

                // The closed drop only takes the pointer near the edge (Settings ›
                // Drop): lower down, a maximised window's tabs and title bar get the click.
                let at_edge = notch || expanded || local.y <= grab_depth;
                let inside = !over_buttons && at_edge && self.inside_shape(local);
                if pressed_now {
                    if inside && !expanded {
                        tracing::debug!(target: "ui", "tap on the drop");
                        let _ = self.win.emit("astra://tap", json!({ "x": local.x }));
                    } else if !inside && expanded {
                        tracing::debug!(target: "ui", "press outside the panel");
                        let _ = self.win.emit("astra://outside-press", ());
                    }
                }
                // Click-through: the window takes the mouse only over the body —
                // and anywhere near the edge while the button is held, so a file
                // being dragged up from Explorer can find the drop (OLE drag and
                // drop hit-tests windows; a click-through one is invisible to it).
                let dragging = down && in_zone;
                self.set_click_through(!(inside || dragging));
            }

            // Nothing drawn for a while and the pointer has gone: take the window
            // off the screen entirely. Full screen in front: hide at once.
            let just_revealed = self
                .revealed_at
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1));
            if full && !expanded && !just_revealed {
                self.hide();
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
    }
}
