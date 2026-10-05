//! The surface window and the Bubble's motion driver.
//!
//! The Bubble is a drop hanging from the top edge of a monitor (ADR 0003). One
//! thread owns everything time-critical about it, so no decision ever waits on an
//! IPC round trip:
//! * reading the cursor and deciding click-through in the same tick (the pattern
//!   comes from Coucou's `island.rs`, MIT, © 2026 Louis Raillé);
//! * dragging along the top edge: the window follows the cursor, moved straight
//!   from this thread at the display's refresh rate;
//! * release: velocity → inertia → settle point (astra-core) → spring;
//! * hiding while something full-screen is in front.
//!
//! The UI only renders and animates the body. It receives placement, cursor, drag
//! and tap events and reports the body's shape for hit-testing.
//!
//! The window hangs from the top edge, horizontally centred on the anchor, so the
//! anchor is always at the top-centre of the page and never moves inside it.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use astra_core::bubble::{self, Monitor, Placement};
use astra_core::bus::topics;
use astra_core::config::{self, SurfaceState};
use astra_core::geometry::{Point, Rect};
use astra_core::motion::Spring;
use astra_core::tokens::physics;
use astra_core::Source;
use astra_platform::RawWindow;
use parking_lot::{Condvar, Mutex};
use serde::Serialize;
use serde_json::json;
use tauri::{Emitter, Manager, PhysicalSize, WebviewWindow};

use crate::AppCore;

pub const LABEL: &str = "surface";

/// Idle: the cursor is far away. A cheap position check ~12 times a second.
const IDLE_PERIOD: Duration = Duration::from_millis(80);
/// Near / hovering / open: follow the cursor smoothly.
const NEAR_PERIOD: Duration = Duration::from_millis(8);
/// How often full-screen apps are checked for.
const FULLSCREEN_EVERY: Duration = Duration::from_millis(1000);
/// Minimum spacing of UI events while dragging (the window itself moves at vsync).
const UI_EVENT_SPACING: Duration = Duration::from_millis(12);
/// Cursor events are sent while within this many approach zones.
const NEAR_FACTOR: f64 = 1.4;

/// The body's shape in window-logical pixels, pushed by the UI.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Shape {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlacementPayload {
    /// The monitor's bounds in window-logical pixels (the window is clipped to it).
    pub bounds: Rect,
    pub scale: f64,
    pub window_width: f64,
    pub window_height: f64,
    /// True while the window is moving (drag or glide).
    pub moving: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CursorPayload {
    x: f64,
    y: f64,
    far: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DragPayload {
    phase: &'static str,
    /// Logical px/s.
    vx: f64,
    vy: f64,
    /// How far below the press point the pointer is (logical px): the drop stretches.
    pull: f64,
}

#[derive(Default)]
struct Requests {
    shape: Shape,
    expanded: bool,
    press: bool,
    reset: bool,
    reveal: bool,
    reduced_motion: bool,
    placement: Option<PlacementPayload>,
}

pub struct Surface {
    req: Mutex<Requests>,
    wake: Condvar,
}

static SURFACE: OnceLock<Arc<Surface>> = OnceLock::new();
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

    pub fn press(&self) {
        self.req.lock().press = true;
        self.notify();
    }

    pub fn reset_position(&self) {
        self.req.lock().reset = true;
        self.notify();
    }

    pub fn reveal(&self) {
        self.req.lock().reveal = true;
        self.notify();
    }

    pub fn placement(&self) -> Option<PlacementPayload> {
        self.req.lock().placement.clone()
    }
}

pub fn surface() -> Option<Arc<Surface>> {
    SURFACE.get().cloned()
}

fn raw_window(win: &WebviewWindow) -> Option<RawWindow> {
    win.hwnd().ok().map(|h| h.0 as RawWindow)
}

/// Prepares the window and starts the driver. Runs on the main thread (setup).
pub fn start(app: &tauri::AppHandle, core: Arc<AppCore>, reduced_motion: bool) {
    let Some(win) = app.get_webview_window(LABEL) else {
        tracing::error!(target: "ui", "surface window missing");
        return;
    };
    let Some(raw) = raw_window(&win) else {
        tracing::error!(target: "windows", "surface window has no HWND");
        return;
    };
    astra_platform::make_non_activating(raw);
    astra_platform::watch_window(raw, on_display_change, on_press);
    // Nothing is drawn yet: nothing may take the mouse.
    astra_platform::set_click_through(raw, true);

    let surface = Arc::new(Surface {
        req: Mutex::new(Requests {
            reduced_motion,
            ..Default::default()
        }),
        wake: Condvar::new(),
    });
    let _ = SURFACE.set(surface.clone());

    let spawned = std::thread::Builder::new().name("astra-bubble".into()).spawn(move || {
        let mut driver = Driver::new(win, raw, core, surface);
        driver.run();
    });
    if let Err(e) = spawned {
        tracing::error!(target: "ui", "cannot start the Bubble driver: {e}");
    }
}

enum Phase {
    Idle,
    Near,
    Pressed {
        start_cursor: Point,
        start_x: f64,
    },
    Dragging {
        offset_x: f64,
        press_y: f64,
        history: VecDeque<(Instant, Point)>,
    },
    Gliding {
        spring: Spring,
        target: Placement,
    },
}

struct Driver {
    win: WebviewWindow,
    raw: RawWindow,
    core: Arc<AppCore>,
    surface: Arc<Surface>,
    monitors: Vec<Monitor>,
    placement: Placement,
    phase: Phase,
    applied_size: (i32, i32),
    ignoring: bool,
    button_was_down: bool,
    /// Raw-input press counter seen so far, and whether raw input is on.
    presses_seen: u64,
    button_events: bool,
    last_cursor: Option<Point>,
    was_near: bool,
    hidden_fullscreen: bool,
    last_fullscreen_check: Instant,
    last_ui_event: Instant,
    last_tick: Instant,
}

impl Driver {
    fn new(win: WebviewWindow, raw: RawWindow, core: Arc<AppCore>, surface: Arc<Surface>) -> Driver {
        let t = physics();
        let monitors = astra_platform::monitors();
        let saved = config::load::<SurfaceState>(&core.paths.state).value.bubble;
        let placement = bubble::restore(&monitors, saved.as_ref(), t).unwrap_or(Placement {
            monitor_index: 0,
            x: 960.0,
        });
        tracing::info!(target: "windows", monitors = monitors.len(), ?placement, "bubble placed");
        let now = Instant::now();
        Driver {
            win,
            raw,
            core,
            surface,
            monitors,
            placement,
            phase: Phase::Idle,
            applied_size: (0, 0),
            ignoring: true,
            button_was_down: false,
            presses_seen: astra_platform::primary_presses(),
            button_events: false,
            last_cursor: None,
            was_near: false,
            hidden_fullscreen: false,
            last_fullscreen_check: now - FULLSCREEN_EVERY,
            last_ui_event: now,
            last_tick: now,
        }
    }

    fn monitor(&self) -> Option<&Monitor> {
        self.monitors.get(self.placement.monitor_index)
    }

    fn scale(&self) -> f64 {
        self.monitor().map(|m| m.scale).unwrap_or(1.0)
    }

    fn anchor(&self) -> Point {
        self.placement.anchor(&self.monitors)
    }

    fn window_px(&self) -> (i32, i32) {
        let b = &physics().bubble;
        let s = self.scale();
        ((b.window_width * s).round() as i32, (b.window_height * s).round() as i32)
    }

    fn origin(&self) -> (i32, i32) {
        let a = self.anchor();
        let (w, _) = self.window_px();
        ((a.x - w as f64 / 2.0).round() as i32, a.y.round() as i32)
    }

    /// Physical screen point → window-logical point.
    fn to_window(&self, p: Point) -> Point {
        let (ox, oy) = self.origin();
        let s = self.scale();
        Point::new((p.x - ox as f64) / s, (p.y - oy as f64) / s)
    }

    fn rect_to_window(&self, r: Rect) -> Rect {
        let tl = self.to_window(Point::new(r.x, r.y));
        let s = self.scale();
        Rect::new(tl.x, tl.y, r.width / s, r.height / s)
    }

    fn place_window(&mut self) {
        let size = self.window_px();
        if size != self.applied_size {
            let _ = self.win.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
            self.applied_size = size;
        }
        let (x, y) = self.origin();
        astra_platform::move_window(self.raw, x, y);
    }

    fn publish_placement(&mut self, moving: bool) {
        let Some(m) = self.monitor().cloned() else { return };
        let b = &physics().bubble;
        let payload = PlacementPayload {
            bounds: self.rect_to_window(m.bounds),
            scale: m.scale,
            window_width: b.window_width,
            window_height: b.window_height,
            moving,
        };
        self.surface.req.lock().placement = Some(payload.clone());
        let _ = self.win.emit("astra://placement", payload);
    }

    fn persist(&self) {
        let t = physics();
        let Some(saved) = bubble::save(&self.monitors, &self.placement, t) else {
            return;
        };
        let state = SurfaceState { bubble: Some(saved) };
        if let Err(e) = config::save(&self.core.paths.state, &state) {
            tracing::warn!(target: "core", "cannot save the Bubble position: {e}");
        }
        self.core.bus.publish(
            topics::BUBBLE_PLACED,
            Source::Ui(LABEL.into()),
            json!({ "monitor": self.placement.monitor_index, "x": self.placement.x }),
        );
    }

    fn set_ignore(&mut self, ignore: bool) {
        if self.ignoring != ignore {
            self.ignoring = ignore;
            astra_platform::set_click_through(self.raw, ignore);
        }
    }

    /// Raw mouse input only while the drop is near the pointer or open.
    fn set_button_events(&mut self, on: bool) {
        if self.button_events != on {
            let ok = astra_platform::set_button_events(self.raw, on);
            self.button_events = on && ok;
            if on && !ok {
                tracing::warn!(target: "windows", "raw mouse input unavailable; using polling only");
            }
            self.presses_seen = astra_platform::primary_presses();
        }
    }

    fn reduced(&self) -> bool {
        self.surface.req.lock().reduced_motion
    }

    fn run(&mut self) {
        self.place_window();
        self.publish_placement(false);
        astra_platform::show_window(self.raw);
        self.core
            .bus
            .publish(topics::APP_STARTED, Source::Core, json!({ "surface": LABEL }));

        loop {
            self.wait();
            let now = Instant::now();
            let dt = now.duration_since(self.last_tick).as_secs_f64();
            self.last_tick = now;

            self.handle_requests();
            if DISPLAY_DIRTY.swap(false, Ordering::Relaxed) {
                self.relayout();
            }
            if now.duration_since(self.last_fullscreen_check) >= FULLSCREEN_EVERY && !self.moving() {
                self.last_fullscreen_check = now;
                self.check_fullscreen();
            }
            if self.hidden_fullscreen {
                self.phase = Phase::Idle;
                self.set_button_events(false);
                continue;
            }
            self.tick(now, dt);
        }
    }

    fn moving(&self) -> bool {
        matches!(self.phase, Phase::Dragging { .. } | Phase::Gliding { .. })
    }

    /// Sleeps until the next tick. Moving: one tick per display refresh.
    fn wait(&self) {
        match self.phase {
            Phase::Dragging { .. } | Phase::Gliding { .. } => {
                let started = Instant::now();
                if !astra_platform::wait_for_vblank() || started.elapsed() < Duration::from_millis(1) {
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
            Phase::Near | Phase::Pressed { .. } => std::thread::sleep(NEAR_PERIOD),
            Phase::Idle => {
                let mut req = self.surface.req.lock();
                if !(req.press || req.reset || req.reveal) {
                    let _ = self.surface.wake.wait_for(&mut req, IDLE_PERIOD);
                }
            }
        }
    }

    fn handle_requests(&mut self) {
        let (press, reset, reveal) = {
            let mut r = self.surface.req.lock();
            let out = (r.press, r.reset, r.reveal);
            r.press = false;
            r.reset = false;
            r.reveal = false;
            out
        };
        if reset {
            self.monitors = astra_platform::monitors();
            let primary = self
                .monitors
                .iter()
                .position(|m| m.primary)
                .or(if self.monitors.is_empty() { None } else { Some(0) });
            if let Some(i) = primary {
                self.placement = bubble::default_placement(&self.monitors, i, physics());
                self.phase = Phase::Idle;
                self.applied_size = (0, 0);
                self.place_window();
                self.publish_placement(false);
                self.persist();
            }
        }
        if reveal {
            let _ = self.win.emit("astra://reveal", ());
        }
        if press {
            match (astra_platform::cursor(), astra_platform::primary_button_down()) {
                (Some(c), true) => {
                    // A press interrupts a glide in flight: the drop is caught mid-way.
                    if let Phase::Gliding { spring, .. } = &self.phase {
                        self.placement.x = spring.value;
                    }
                    self.phase = Phase::Pressed {
                        start_cursor: c,
                        start_x: self.placement.x,
                    };
                }
                // Released before we looked: it was a quick click.
                _ => {
                    let _ = self.win.emit("astra://tap", ());
                }
            }
        }
    }

    fn relayout(&mut self) {
        let t = physics();
        let fresh = astra_platform::monitors();
        if fresh.is_empty() {
            return;
        }
        let saved = bubble::save(&self.monitors, &self.placement, t);
        let restored = bubble::restore(&fresh, saved.as_ref(), t);
        tracing::info!(target: "windows", before = self.monitors.len(), after = fresh.len(), "display layout changed");
        self.monitors = fresh;
        if let Some(p) = restored {
            self.placement = p;
        }
        self.phase = Phase::Idle;
        self.applied_size = (0, 0); // the scale may have changed
        self.place_window();
        self.publish_placement(false);
        self.core.bus.publish(
            topics::DISPLAY_CHANGED,
            Source::Platform,
            json!({ "monitors": self.monitors.len() }),
        );
    }

    fn check_fullscreen(&mut self) {
        if !self.core.general.lock().hide_in_fullscreen {
            if self.hidden_fullscreen {
                self.hidden_fullscreen = false;
                astra_platform::show_window(self.raw);
            }
            return;
        }
        let Some(m) = self.monitor() else { return };
        let full = astra_platform::fullscreen_on(m.bounds, self.raw);
        if full != self.hidden_fullscreen {
            self.hidden_fullscreen = full;
            if full {
                astra_platform::hide_window(self.raw);
            } else {
                astra_platform::show_window(self.raw);
            }
            tracing::info!(target: "windows", full, "full-screen app in front");
            self.core
                .bus
                .publish(topics::FULLSCREEN_CHANGED, Source::Platform, json!({ "fullscreen": full }));
        }
    }

    fn emit_ui<S: Serialize + Clone>(&mut self, name: &str, payload: S, now: Instant, force: bool) {
        if force || now.duration_since(self.last_ui_event) >= UI_EVENT_SPACING {
            self.last_ui_event = now;
            let _ = self.win.emit(name, payload);
        }
    }

    fn tick(&mut self, now: Instant, dt: f64) {
        let t = physics();
        let Some(cursor) = astra_platform::cursor() else { return };
        let scale = self.scale();
        let (down, pressed_since) = astra_platform::primary_button();
        // A press since the last tick, even one shorter than the tick itself: raw
        // input counts every press (touchpad taps included); polling is the fallback.
        let presses = astra_platform::primary_presses();
        let press_event = presses != self.presses_seen;
        self.presses_seen = presses;
        let pressed_now = press_event || (!self.button_was_down && (down || pressed_since));
        // A counted press is "down" until the poll has seen it released, so the
        // same press is never counted twice.
        self.button_was_down = down || press_event;

        let phase = std::mem::replace(&mut self.phase, Phase::Idle);
        self.phase = match phase {
            Phase::Pressed { start_cursor, start_x } => {
                if !down {
                    let _ = self.win.emit("astra://tap", ());
                    Phase::Near
                } else if cursor.distance(start_cursor) / scale >= t.drag.threshold {
                    let mut history = VecDeque::new();
                    history.push_back((now, cursor));
                    self.publish_placement(true);
                    self.emit_ui(
                        "astra://drag",
                        DragPayload {
                            phase: "start",
                            vx: 0.0,
                            vy: 0.0,
                            pull: 0.0,
                        },
                        now,
                        true,
                    );
                    self.core
                        .bus
                        .publish(topics::BUBBLE_DRAG_STARTED, Source::Ui(LABEL.into()), json!({}));
                    Phase::Dragging {
                        offset_x: start_x - start_cursor.x,
                        press_y: start_cursor.y,
                        history,
                    }
                } else {
                    Phase::Pressed { start_cursor, start_x }
                }
            }
            Phase::Dragging {
                offset_x,
                press_y,
                mut history,
            } => {
                history.push_back((now, cursor));
                while history.len() > 2 && now.duration_since(history[0].0).as_secs_f64() > t.drag.velocity_window {
                    history.pop_front();
                }
                let velocity = velocity_of(&history);
                // The drop rides the top edge of whichever monitor the pointer is on.
                if let Some(i) = bubble::monitor_for(&self.monitors, cursor) {
                    let (l, r) = bubble::track(&self.monitors[i], t);
                    self.placement = Placement {
                        monitor_index: i,
                        x: (cursor.x + offset_x).clamp(l, r),
                    };
                }
                self.place_window();
                let s = self.scale();
                if down {
                    let pull = ((cursor.y - press_y) / s).max(0.0);
                    self.emit_ui(
                        "astra://drag",
                        DragPayload {
                            phase: "move",
                            vx: velocity.x / s,
                            vy: velocity.y / s,
                            pull,
                        },
                        now,
                        false,
                    );
                    Phase::Dragging {
                        offset_x,
                        press_y,
                        history,
                    }
                } else {
                    self.release(velocity, now)
                }
            }
            Phase::Gliding { mut spring, target } => {
                spring.step(dt);
                let done = spring.settled(0.5 * scale);
                self.placement.x = if done { target.x } else { spring.value };
                self.place_window();
                if done {
                    self.placement = target;
                    self.place_window();
                    self.publish_placement(false);
                    self.emit_ui(
                        "astra://drag",
                        DragPayload {
                            phase: "settled",
                            vx: 0.0,
                            vy: 0.0,
                            pull: 0.0,
                        },
                        now,
                        true,
                    );
                    self.persist();
                    Phase::Near
                } else {
                    let v = spring.velocity / scale;
                    self.emit_ui(
                        "astra://drag",
                        DragPayload {
                            phase: "glide",
                            vx: v,
                            vy: 0.0,
                            pull: 0.0,
                        },
                        now,
                        false,
                    );
                    Phase::Gliding { spring, target }
                }
            }
            Phase::Idle | Phase::Near => self.hover_tick(cursor, pressed_now, now),
        };

        // Click-through: the window takes the mouse only over the body (or while
        // the drop is held). Decided here, in the same tick as the cursor read.
        let local = self.to_window(cursor);
        let inside = self.inside_shape(local);
        let held = matches!(self.phase, Phase::Pressed { .. } | Phase::Dragging { .. });
        self.set_ignore(!(inside || held));
    }

    fn inside_shape(&self, local: Point) -> bool {
        let s = self.surface.req.lock().shape;
        let m = physics().bubble.hit_margin;
        s.w > 0.0 && local.x >= s.x - m && local.x <= s.x + s.w + m && local.y >= s.y - m && local.y <= s.y + s.h + m
    }

    /// True when the cursor is in (a generous version of) the approach zone below
    /// the anchor, on the same monitor.
    fn in_zone(&self, cursor: Point) -> bool {
        let b = &physics().bubble;
        let Some(m) = self.monitor() else { return false };
        if !m.bounds.contains(cursor) {
            return false;
        }
        let a = self.anchor();
        let s = self.scale();
        let dx = (cursor.x - a.x).abs() / s;
        let dy = (cursor.y - a.y) / s;
        dx < b.proximity_width * NEAR_FACTOR && dy < b.proximity_depth * NEAR_FACTOR
    }

    fn hover_tick(&mut self, cursor: Point, pressed_now: bool, now: Instant) -> Phase {
        let expanded = self.surface.req.lock().expanded;
        let near = expanded || self.in_zone(cursor);
        let local = self.to_window(cursor);

        if near {
            let moved = self.last_cursor.is_none_or(|p| p.distance(cursor) >= 1.0);
            if moved || !self.was_near {
                self.last_cursor = Some(cursor);
                self.emit_ui(
                    "astra://cursor",
                    CursorPayload {
                        x: local.x,
                        y: local.y,
                        far: false,
                    },
                    now,
                    !self.was_near,
                );
            }
            if pressed_now {
                if !self.inside_shape(local) {
                    if expanded {
                        tracing::debug!(target: "ui", "press outside the panel");
                        let _ = self.win.emit("astra://outside-press", ());
                    }
                } else if !expanded {
                    // A press on the drop: the next ticks decide tap or drag. The
                    // panel's own content handles clicks once it is open.
                    tracing::debug!(target: "ui", "press on the drop");
                    self.was_near = true;
                    return Phase::Pressed {
                        start_cursor: cursor,
                        start_x: self.placement.x,
                    };
                }
            }
        } else if self.was_near {
            self.last_cursor = None;
            self.emit_ui(
                "astra://cursor",
                CursorPayload {
                    x: local.x,
                    y: local.y,
                    far: true,
                },
                now,
                true,
            );
        }
        if near != self.was_near {
            tracing::debug!(target: "ui", near, "cursor zone");
        }
        self.set_button_events(near);
        self.was_near = near;
        if near {
            Phase::Near
        } else {
            Phase::Idle
        }
    }

    fn release(&mut self, velocity: Point, now: Instant) -> Phase {
        let t = physics();
        let reduced = self.reduced();
        let vx = if reduced { 0.0 } else { velocity.x };
        let Some(target) = bubble::snap_target(&self.monitors, self.placement.monitor_index, self.placement.x, vx, t) else {
            return Phase::Near;
        };
        let s = self.scale();
        let token = if reduced { t.springs.reduced } else { t.springs.snap };
        let mut spring = Spring::new(self.placement.x, token);
        spring.velocity = bubble::cap_speed(vx, t.drag.max_release_speed * s);
        spring.target = target.x;
        // Crossing to another monitor: the glide happens on the target's top edge.
        self.placement.monitor_index = target.monitor_index;
        self.emit_ui(
            "astra://drag",
            DragPayload {
                phase: "release",
                vx: spring.velocity / s,
                vy: 0.0,
                pull: 0.0,
            },
            now,
            true,
        );
        tracing::debug!(target: "ui", ?target, "bubble released");
        Phase::Gliding { spring, target }
    }
}

/// Pointer velocity (physical px/s) over the recorded history.
fn velocity_of(history: &VecDeque<(Instant, Point)>) -> Point {
    let (Some((t0, p0)), Some((t1, p1))) = (history.front(), history.back()) else {
        return Point::default();
    };
    let dt = t1.duration_since(*t0).as_secs_f64();
    if dt < 0.004 {
        return Point::default();
    }
    Point::new((p1.x - p0.x) / dt, (p1.y - p0.y) / dt)
}
