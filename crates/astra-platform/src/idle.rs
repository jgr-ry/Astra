//! How long since the user last touched the keyboard or the mouse, for
//! «Mientras no estabas» and «Buenos días» (ADR 0022). Only the time: never
//! which keys, never where.
//!
//! - **Windows**: `GetLastInputInfo`, for the whole session (the lock screen
//!   counts too).
//! - **Linux**: on Wayland, GNOME's (`org.gnome.Mutter.IdleMonitor`) or KDE's
//!   (`org.freedesktop.ScreenSaver`) idle time; on X11, the screen saver
//!   extension.

use std::time::Duration;

/// Reads the idle time again and again (keeps open what it reads it from).
pub struct IdleClock {
    inner: imp::Clock,
}

impl Default for IdleClock {
    fn default() -> Self {
        Self::new()
    }
}

impl IdleClock {
    pub fn new() -> Self {
        Self {
            inner: imp::Clock::new(),
        }
    }

    /// Time since the last key or mouse movement; `None` when this system
    /// does not say.
    pub fn idle(&mut self) -> Option<Duration> {
        self.inner.idle()
    }
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    pub struct Clock;

    impl Clock {
        pub fn new() -> Self {
            Clock
        }

        pub fn idle(&mut self) -> Option<Duration> {
            let mut info = LASTINPUTINFO {
                cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            // SAFETY: a plain query into a struct that says its own size.
            if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
                return None;
            }
            // SAFETY: a plain query. Both counts wrap every 49.7 days together.
            let now = unsafe { GetTickCount() };
            Some(Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime))))
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::time::Duration;

    use dbus::blocking::Connection;
    use x11rb::connection::Connection as _;
    use x11rb::protocol::screensaver::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;

    const TIMEOUT: Duration = Duration::from_millis(500);

    /// Where the idle time comes from, once one has answered.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Source {
        Gnome,
        Kde,
        X11,
    }

    pub struct Clock {
        from: Option<Source>,
        bus: Option<Connection>,
        x: Option<(RustConnection, u32)>,
        /// Nothing answered: the system does not say (asked again now and then).
        tries: u32,
    }

    impl Clock {
        pub fn new() -> Self {
            Clock {
                from: None,
                bus: None,
                x: None,
                tries: 0,
            }
        }

        fn bus(&mut self) -> Option<&Connection> {
            if self.bus.is_none() {
                self.bus = Connection::new_session().ok();
            }
            self.bus.as_ref()
        }

        fn gnome(&mut self) -> Option<Duration> {
            let proxy = self
                .bus()?
                .with_proxy("org.gnome.Mutter.IdleMonitor", "/org/gnome/Mutter/IdleMonitor/Core", TIMEOUT);
            let (ms,): (u64,) = proxy.method_call("org.gnome.Mutter.IdleMonitor", "GetIdletime", ()).ok()?;
            Some(Duration::from_millis(ms))
        }

        fn kde(&mut self) -> Option<Duration> {
            let proxy = self.bus()?.with_proxy("org.freedesktop.ScreenSaver", "/ScreenSaver", TIMEOUT);
            let (secs,): (u32,) = proxy
                .method_call("org.freedesktop.ScreenSaver", "GetSessionIdleTime", ())
                .ok()?;
            Some(Duration::from_secs(u64::from(secs)))
        }

        fn x11(&mut self) -> Option<Duration> {
            std::env::var_os("DISPLAY")?;
            if self.x.is_none() {
                let (conn, screen) = RustConnection::connect(None).ok()?;
                let root = conn.setup().roots.get(screen)?.root;
                self.x = Some((conn, root));
            }
            let (conn, root) = self.x.as_ref()?;
            match conn.screensaver_query_info(*root).ok().and_then(|c| c.reply().ok()) {
                Some(r) => Some(Duration::from_millis(u64::from(r.ms_since_user_input))),
                None => {
                    // The connection may have gone (the session restarted): a new one next time.
                    self.x = None;
                    None
                }
            }
        }

        fn ask(&mut self, from: Source) -> Option<Duration> {
            match from {
                Source::Gnome => self.gnome(),
                Source::Kde => self.kde(),
                Source::X11 => self.x11(),
            }
        }

        pub fn idle(&mut self) -> Option<Duration> {
            if let Some(from) = self.from {
                if let Some(d) = self.ask(from) {
                    return Some(d);
                }
                self.from = None;
            }
            // Asked of everything at most once a minute or so while nothing answers.
            if self.tries > 0 {
                self.tries -= 1;
                return None;
            }
            // On Wayland the X server (XWayland) only sees input to its own
            // windows: its count would make up absences while the user types
            // in Wayland apps. There, the compositor's own count or nothing.
            let order: &[Source] = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                &[Source::Gnome, Source::Kde]
            } else {
                &[Source::X11, Source::Gnome, Source::Kde]
            };
            for &from in order {
                if let Some(d) = self.ask(from) {
                    self.from = Some(from);
                    return Some(d);
                }
            }
            self.tries = 3;
            None
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::time::Duration;

    pub struct Clock;

    impl Clock {
        pub fn new() -> Self {
            Clock
        }

        pub fn idle(&mut self) -> Option<Duration> {
            None
        }
    }
}
