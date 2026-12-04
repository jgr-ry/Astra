//! The surface window as the system sees it.
//!
//! - **Windows**: an HWND, driven through `astra_platform` from the drop's
//!   driver thread (Win32 window calls are thread-safe).
//! - **Linux (beta)**: Tauri's GTK window. Moving, sizing and showing go through
//!   Tauri, which hops to the GTK thread itself; the input region, layer-shell
//!   and keyboard focus are done on the GTK thread here.
//!
//! Linux click-through is the window's *input region*: only that rectangle takes
//! the mouse, and the compositor (or X server) sends every other click to the
//! window underneath. On Wayland, where no app may read the pointer, the
//! surface is a layer-shell overlay on the top edge when the compositor offers
//! it (KDE, wlroots, COSMIC… not GNOME), and the page's own mouse events stand
//! in for the global pointer.

use astra_core::bubble::Monitor;
use astra_core::geometry::{Point, Rect};
use astra_platform::RawWindow;
use tauri::WebviewWindow;

/// What takes the mouse, in window-logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    /// Nothing: every click goes through.
    Nothing,
    /// The whole window.
    All,
    /// Only this rectangle (Linux; Windows treats it as `All`).
    Rect(Rect),
}

#[derive(Clone)]
pub struct Host {
    /// Linux drives the window through Tauri; Windows through `raw`.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    win: WebviewWindow,
    raw: RawWindow,
}

/// The raw window handle where there is one (Windows' HWND); 0 elsewhere.
pub fn raw_of(win: &WebviewWindow) -> Option<RawWindow> {
    #[cfg(windows)]
    {
        win.hwnd().ok().map(|h| h.0 as RawWindow)
    }
    #[cfg(not(windows))]
    {
        let _ = win;
        Some(0)
    }
}

impl Host {
    pub fn new(win: &WebviewWindow) -> Option<Host> {
        Some(Host {
            raw: raw_of(win)?,
            win: win.clone(),
        })
    }

    pub fn raw(&self) -> RawWindow {
        self.raw
    }

    /// Can ASTRA see the pointer anywhere (Windows, X11), or only over its own
    /// shape through the page (Wayland)?
    pub fn global_pointer(&self) -> bool {
        astra_platform::global_pointer()
    }

    pub fn fullscreen_on(&self, monitor: Rect) -> bool {
        astra_platform::fullscreen_on(monitor, self.raw)
    }

    /// What is under `p` at the top edge of a monitor whose top is `monitor_top`.
    pub fn edge_hit(&self, p: Point, monitor_top: f64) -> astra_platform::EdgeHit {
        astra_platform::edge_hit(self.raw, p, monitor_top)
    }
}

// ── Windows ──────────────────────────────────────────────────────────────────

#[cfg(not(target_os = "linux"))]
impl Host {
    /// Before the window is first shown: never activates, and reports display
    /// changes and presses.
    pub fn prepare(&self, on_display_change: fn(), on_press: fn()) {
        astra_platform::make_non_activating(self.raw);
        astra_platform::watch_window(self.raw, on_display_change, on_press);
    }

    pub fn monitors(&self) -> Vec<Monitor> {
        astra_platform::monitors()
    }

    /// Hangs the window across the top of `m`, `height` logical pixels tall.
    /// Returns the window's width in logical pixels.
    pub fn place(&self, m: &Monitor, height: f64) -> f64 {
        let (x, y, w, h) = astra_core::bubble::surface_rect(m, height);
        astra_platform::place_window(self.raw, x, y, w, h);
        m.bounds.width / m.scale
    }

    pub fn show(&self) {
        astra_platform::show_window(self.raw);
    }

    pub fn hide(&self) {
        astra_platform::hide_window(self.raw);
    }

    /// Shown right now, as the system has it (the driver's own idea of it
    /// can be wrong for a moment: showing and hiding are asynchronous).
    pub fn shown(&self) -> bool {
        astra_platform::window_shown(self.raw)
    }

    pub fn set_input(&self, input: Input) {
        astra_platform::set_click_through(self.raw, input == Input::Nothing);
    }

    /// Above the full-screen app in front for an alert, or back under it
    /// (`astra_platform::raise_over_fullscreen`; never activates).
    pub fn raise_over_fullscreen(&self, on: bool) {
        astra_platform::raise_over_fullscreen(self.raw, on);
    }
}

/// Lets the window take the keyboard (typing a question) or gives it back.
#[cfg(not(target_os = "linux"))]
pub fn set_focusable(win: &WebviewWindow, focusable: bool) {
    if let Some(raw) = raw_of(win) {
        astra_platform::set_focusable(raw, focusable);
    }
}

// ── Linux ────────────────────────────────────────────────────────────────────

#[cfg(target_os = "linux")]
pub use linux::set_focusable;

#[cfg(target_os = "linux")]
impl Host {
    pub fn prepare(&self, on_display_change: fn(), _on_press: fn()) {
        linux::prepare(&self.win, on_display_change);
    }

    pub fn monitors(&self) -> Vec<Monitor> {
        linux::monitors(&self.win)
    }

    pub fn place(&self, m: &Monitor, height: f64) -> f64 {
        linux::place(&self.win, m, height)
    }

    pub fn show(&self) {
        let _ = self.win.show();
    }

    pub fn hide(&self) {
        let _ = self.win.hide();
    }

    /// Shown right now, as Tauri has it.
    pub fn shown(&self) -> bool {
        self.win.is_visible().unwrap_or(false)
    }

    pub fn set_input(&self, input: Input) {
        linux::set_input(&self.win, input);
    }

    /// Above full-screen windows for an alert, or back (layer-shell only).
    pub fn raise_over_fullscreen(&self, on: bool) {
        linux::raise_over_fullscreen(&self.win, on);
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::{c_char, c_int, c_void, CStr};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;

    use astra_core::bubble::Monitor;
    use astra_core::geometry::Rect;
    use gtk::glib::translate::ToGlibPtr;
    use gtk::prelude::*;
    use parking_lot::Mutex;
    use tauri::{LogicalSize, PhysicalPosition, PhysicalSize, WebviewWindow};

    use super::Input;

    /// A layer surface is centred on its output by the compositor: wide enough
    /// for every panel, no wider.
    const LAYER_WIDTH: f64 = 720.0;

    /// The few gtk-layer-shell functions ASTRA needs, loaded at run time so the
    /// app still starts where the library is not installed.
    struct LayerShell {
        is_supported: unsafe extern "C" fn() -> c_int,
        init_for_window: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow),
        set_namespace: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, *const c_char),
        set_layer: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, c_int),
        set_anchor: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, c_int, c_int),
        set_exclusive_zone: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, c_int),
        set_keyboard_mode: unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, c_int),
    }

    // gtk-layer-shell's enums (gtk-layer-shell.h).
    /// Above normal windows, below full-screen ones: a film or a game covers it.
    const LAYER_TOP: c_int = 2;
    /// Above full-screen windows too: only for an alert's moment.
    const LAYER_OVERLAY: c_int = 3;
    const EDGE_TOP: c_int = 2;
    const KEYBOARD_NONE: c_int = 0;
    const KEYBOARD_ON_DEMAND: c_int = 2;

    fn layer_shell() -> Option<&'static LayerShell> {
        static LIB: OnceLock<Option<LayerShell>> = OnceLock::new();
        LIB.get_or_init(|| {
            // SAFETY: dlopen/dlsym with NUL-terminated names; each symbol is
            // cast to its documented C signature. The library is never closed.
            unsafe {
                let lib = libc::dlopen(c"libgtk-layer-shell.so.0".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
                if lib.is_null() {
                    return None;
                }
                let sym = |name: &CStr| -> Option<*mut c_void> {
                    let p = libc::dlsym(lib, name.as_ptr());
                    (!p.is_null()).then_some(p)
                };
                Some(LayerShell {
                    is_supported: std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> c_int>(sym(
                        c"gtk_layer_is_supported",
                    )?),
                    init_for_window: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut gtk::ffi::GtkWindow)>(sym(
                        c"gtk_layer_init_for_window",
                    )?),
                    set_namespace: std::mem::transmute::<
                        *mut c_void,
                        unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, *const c_char),
                    >(sym(c"gtk_layer_set_namespace")?),
                    set_layer: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, c_int)>(sym(
                        c"gtk_layer_set_layer",
                    )?),
                    set_anchor: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, c_int, c_int)>(
                        sym(c"gtk_layer_set_anchor")?,
                    ),
                    set_exclusive_zone: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, c_int)>(
                        sym(c"gtk_layer_set_exclusive_zone")?,
                    ),
                    set_keyboard_mode: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut gtk::ffi::GtkWindow, c_int)>(
                        sym(c"gtk_layer_set_keyboard_mode")?,
                    ),
                })
            }
        })
        .as_ref()
    }

    /// True once the surface window is a layer-shell surface.
    static LAYER: AtomicBool = AtomicBool::new(false);
    /// The input region last asked for, re-applied on every map (GTK resets it
    /// to the whole window). Nothing until the page reports a shape.
    static INPUT: Mutex<Input> = Mutex::new(Input::Nothing);

    fn window_ptr(gw: &gtk::ApplicationWindow) -> *mut gtk::ffi::GtkWindow {
        let w: &gtk::Window = gw.upcast_ref();
        w.to_glib_none().0
    }

    fn on_wayland() -> bool {
        gtk::gdk::Display::default().is_some_and(|d| d.type_().name() == "GdkWaylandDisplay")
    }

    /// GNOME's compositor has no layer-shell: there, ASTRA runs through
    /// XWayland so it can at least put its window at the top edge itself.
    /// Must run before GTK starts (first thing in `main`).
    pub fn prepare_environment() {
        let gnome = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case("gnome")));
        let off = std::env::var("ASTRA_LAYER_SHELL").is_ok_and(|v| v == "0");
        if astra_platform::wayland_session() && (gnome || off) && std::env::var_os("GDK_BACKEND").is_none() {
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }

    /// Runs on the GTK thread during setup, before the window is first shown
    /// (a layer surface cannot be made from a window the compositor knows).
    pub fn prepare(win: &WebviewWindow, on_display_change: fn()) {
        let Ok(gw) = win.gtk_window() else { return };
        gw.set_accept_focus(false);
        gw.set_skip_pager_hint(true);
        gw.set_keep_above(true);
        // On every workspace, like the top edge it lives on.
        gw.stick();
        if let Some(screen) = gtk::prelude::GtkWindowExt::screen(&gw) {
            screen.connect_monitors_changed(move |_| on_display_change());
        }

        let wanted = std::env::var("ASTRA_LAYER_SHELL").map(|v| v != "0").unwrap_or(true);
        let shell = (wanted && on_wayland() && !gw.is_realized())
            .then(layer_shell)
            .flatten()
            // SAFETY: a plain query of the running compositor.
            .filter(|ls| unsafe { (ls.is_supported)() } != 0);
        if let Some(ls) = shell {
            // tao gives undecorated Wayland windows an empty title bar to force
            // client-side decorations; a decorated window recomputes its own
            // input region on every map, over ours.
            gw.set_titlebar(None::<&gtk::Widget>);
            let ptr = window_ptr(&gw);
            // SAFETY: `ptr` is the live GtkWindow; called before it is mapped.
            unsafe {
                (ls.init_for_window)(ptr);
                (ls.set_namespace)(ptr, c"astra".as_ptr());
                (ls.set_layer)(ptr, LAYER_TOP);
                // Top edge only: the compositor centres the surface.
                (ls.set_anchor)(ptr, EDGE_TOP, 1);
                // -1: right against the screen edge, whatever panels reserve.
                (ls.set_exclusive_zone)(ptr, -1);
                (ls.set_keyboard_mode)(ptr, KEYBOARD_NONE);
            }
            LAYER.store(true, Ordering::Relaxed);
            tracing::info!(target: "windows", "surface is a layer-shell surface on the top edge");
        } else {
            tracing::info!(target: "windows", wayland = on_wayland(), "surface is a regular always-on-top window");
        }

        // WebKitGTK in a freshly mapped layer surface may never paint its first
        // frame; unmapping and mapping once right after the first map gets it
        // drawing (seen on COSMIC). Every map also resets the input
        // region: apply ours again.
        let remapped = std::cell::Cell::new(!LAYER.load(Ordering::Relaxed));
        gw.connect_map_event(move |w, _| {
            apply(w, *INPUT.lock());
            if !remapped.replace(true) {
                let w = w.clone();
                gtk::glib::idle_add_local_once(move || {
                    w.hide();
                    w.show_all();
                    apply(&w, *INPUT.lock());
                });
            }
            gtk::glib::Propagation::Proceed
        });
    }

    pub fn monitors(win: &WebviewWindow) -> Vec<Monitor> {
        let primary = win.primary_monitor().ok().flatten().map(|m| *m.position());
        let list = win.available_monitors().unwrap_or_default();
        let mut out: Vec<Monitor> = list
            .iter()
            .map(|m| {
                let (p, s, wa) = (m.position(), m.size(), m.work_area());
                Monitor {
                    device_path: None,
                    gdi_name: m.name().cloned().unwrap_or_default(),
                    // GDK names outputs by connector ("HDMI-1"): readable enough.
                    name: m.name().cloned(),
                    primary: primary == Some(*p),
                    bounds: Rect::new(f64::from(p.x), f64::from(p.y), f64::from(s.width), f64::from(s.height)),
                    work: Rect::new(
                        f64::from(wa.position.x),
                        f64::from(wa.position.y),
                        f64::from(wa.size.width),
                        f64::from(wa.size.height),
                    ),
                    scale: m.scale_factor(),
                }
            })
            .collect();
        // Wayland names no primary monitor: the first one is.
        if !out.iter().any(|m| m.primary) {
            if let Some(m) = out.first_mut() {
                m.primary = true;
            }
        }
        out
    }

    pub fn place(win: &WebviewWindow, m: &Monitor, height: f64) -> f64 {
        // GTK re-applies `resizable: false` after the first configure and then
        // refuses the new size; undecorated, nothing offers a resize handle.
        let _ = win.set_resizable(true);
        if LAYER.load(Ordering::Relaxed) {
            // The compositor puts it on the top edge, centred.
            let _ = win.set_size(LogicalSize::new(LAYER_WIDTH, height));
            return LAYER_WIDTH;
        }
        let (x, y, w, h) = astra_core::bubble::surface_rect(m, height);
        let size = PhysicalSize::new(w.max(1) as u32, h.max(1) as u32);
        let _ = win.set_size(size);
        let _ = win.set_position(PhysicalPosition::new(x, y));
        // Moving to another monitor can rescale the window: size it again.
        let _ = win.set_size(size);
        m.bounds.width / m.scale
    }

    pub fn set_input(win: &WebviewWindow, input: Input) {
        *INPUT.lock() = input;
        let w = win.clone();
        let _ = win.run_on_main_thread(move || {
            if let Ok(gw) = w.gtk_window() {
                apply(&gw, input);
            }
        });
    }

    fn apply(gw: &impl IsA<gtk::Widget>, input: Input) {
        let Some(gdk_window) = gw.window() else { return };
        let rect = match input {
            Input::All => {
                // NULL unsets the shape: the whole window takes the mouse again
                // (gdk_window_input_shape_combine_region; the Rust binding
                // only takes a region).
                // SAFETY: a live GdkWindow on the GTK thread; NULL is allowed.
                unsafe {
                    gtk::gdk::ffi::gdk_window_input_shape_combine_region(gdk_window.to_glib_none().0, std::ptr::null_mut(), 0, 0)
                };
                return;
            }
            Input::Nothing => gtk::cairo::RectangleInt::new(0, 0, 0, 0),
            Input::Rect(r) => gtk::cairo::RectangleInt::new(
                r.x.floor() as i32,
                r.y.floor() as i32,
                r.width.ceil().max(0.0) as i32,
                r.height.ceil().max(0.0) as i32,
            ),
        };
        let region = gtk::cairo::Region::create_rectangle(&rect);
        gdk_window.input_shape_combine_region(&region, 0, 0);
    }

    /// The layer surface's layer as last asked: the overlay one (true) or the top one.
    static OVERLAY: AtomicBool = AtomicBool::new(false);

    /// For an alert's moment the layer surface goes to the overlay layer,
    /// above full-screen windows, and then back to the top layer. A plain
    /// window kept above (X11, GNOME through XWayland) stays under a
    /// full-screen one, as the window manager stacks them: nothing to do.
    pub fn raise_over_fullscreen(win: &WebviewWindow, on: bool) {
        if !LAYER.load(Ordering::Relaxed) || OVERLAY.swap(on, Ordering::Relaxed) == on {
            return;
        }
        let w = win.clone();
        let _ = win.run_on_main_thread(move || {
            let (Ok(gw), Some(ls)) = (w.gtk_window(), layer_shell()) else {
                return;
            };
            // SAFETY: the live GtkWindow, on the GTK thread.
            unsafe { (ls.set_layer)(window_ptr(&gw), if on { LAYER_OVERLAY } else { LAYER_TOP }) };
        });
    }

    /// Lets the window take the keyboard (typing a question) or gives it back.
    pub fn set_focusable(win: &WebviewWindow, focusable: bool) {
        let w = win.clone();
        let _ = win.run_on_main_thread(move || {
            let Ok(gw) = w.gtk_window() else { return };
            gw.set_accept_focus(focusable);
            if LAYER.load(Ordering::Relaxed) {
                if let Some(ls) = layer_shell() {
                    let mode = if focusable { KEYBOARD_ON_DEMAND } else { KEYBOARD_NONE };
                    // SAFETY: the live GtkWindow, on the GTK thread.
                    unsafe { (ls.set_keyboard_mode)(window_ptr(&gw), mode) };
                }
            }
        });
    }
}

#[cfg(target_os = "linux")]
pub use linux::prepare_environment;

/// Nothing to prepare outside Linux.
#[cfg(not(target_os = "linux"))]
pub fn prepare_environment() {}
