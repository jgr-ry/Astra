//! ASTRA's platform layer: Windows, and Linux in beta.
//!
//! Everything that calls Win32 (or X11, D-Bus, /sys on Linux) lives here, behind
//! plain functions, so the app and the core never touch an HWND or a Win32
//! struct. Other systems get inert stand-ins so the workspace still type-checks.

pub mod aap;
pub mod account;
pub mod agents;
pub mod apple_music;
pub mod audio;
pub mod audio_watch;
pub mod autostart;
pub mod ble;
pub mod bluetooth;
pub mod call;
pub mod capture;
pub mod certificate;
pub mod desktop;
pub mod dev;
pub mod dynamic_lock;
pub mod filing;
pub mod folders;
pub mod front;
pub mod idle;
pub mod inuse;
pub mod keys;
pub mod lock_keys;
pub mod look;
pub mod media;
pub mod mic;
pub mod mirror;
pub mod network;
pub mod notifications;
pub mod ocr;
pub mod open;
pub mod os;
pub mod phone_presence;
pub mod picture;
pub mod power;
pub mod presentation;
pub mod printer;
pub mod probe;
pub mod record;
pub mod secrets;
pub mod selection;
pub mod speech;
pub mod steam;
pub mod system;
pub mod volume_keys;
pub mod wallpaper;
pub mod window_titles;

/// A raw window handle passed between threads (`HWND` as an integer; unused on Linux).
pub type RawWindow = isize;

/// A picture read from the clipboard: straight RGBA, row after row.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Something changed in Windows that ASTRA reacts to (see `watch_system`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemEvent {
    /// "Animation effects" switched (Settings › Accessibility › Visual effects).
    Animations,
    /// Text size, contrast theme, transparency effects or the accent colour
    /// changed (see `look`).
    Look,
    /// Display language or regional formats changed.
    Locale,
    /// The desktop wallpaper changed (see `wallpaper`).
    Wallpaper,
    /// The PC is going to sleep / came back.
    Suspend,
    Resume,
    /// The session was locked / unlocked.
    Lock,
    Unlock,
    /// Plugged in or unplugged, battery level, or energy saver changed.
    Power,
}

/// What the drop finds under the pointer at the top edge (`edge_hit`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EdgeHit {
    /// A minimise / maximise / close / help button of the window the user sees
    /// there: the drop stays away so it remains clickable.
    pub caption_button: bool,
    /// That window's frame reaches the top edge of its monitor (maximised,
    /// snapped to the top, borderless): its tabs and title bar start right at
    /// the edge, where the drop lives.
    pub flush_top: bool,
}

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
#[cfg(windows)]
mod winrt;

#[cfg(not(windows))]
mod stub;
#[cfg(not(any(windows, target_os = "linux")))]
pub use stub::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

/// Waits for a started program on a thread of its own, so it does not stay
/// behind as a zombie (Linux) once it exits; nothing waits for it here.
pub(crate) fn reap(mut child: std::process::Child) {
    let _ = std::thread::Builder::new().name("astra-reap".into()).spawn(move || {
        let _ = child.wait();
    });
}

/// Runs `cmd` to the end and returns what it wrote, or `None` when it cannot
/// start or has not finished within `limit` (then it is killed): a sound
/// server that takes the connection and never answers (`pactl`) holds no
/// thread up for ever. At most `max` bytes of its output are kept.
#[cfg(unix)]
pub(crate) fn output_within(
    cmd: &mut std::process::Command,
    limit: std::time::Duration,
    max: u64,
) -> Option<(std::process::ExitStatus, Vec<u8>)> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::Builder::new().name("astra-output".into()).spawn(move || {
        let mut bytes = Vec::new();
        let _ = out.take(max).read_to_end(&mut bytes);
        let _ = tx.send(bytes);
    });
    let bytes = reader.ok().and_then(|_| rx.recv_timeout(limit).ok());
    let Some(bytes) = bytes else {
        let _ = child.kill();
        reap(child);
        return None;
    };
    // Its output is closed: it has finished, or is about to.
    let until = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some((status, bytes)),
            Ok(None) if std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                reap(child);
                return None;
            }
        }
    }
}

/// Windows: keeps the process's multithreaded COM apartment alive, so a
/// thread that never set up COM (a Tauri command off the main thread) can
/// still ask WinRT (`ToastNotificationManager`, the notification listener).
pub fn keep_mta() {
    #[cfg(windows)]
    {
        static DONE: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        DONE.get_or_init(|| {
            // SAFETY: plain call; the cookie is kept for the life of the process.
            if let Err(err) = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() } {
                tracing::warn!(target: "windows", %err, "no process-wide COM apartment");
            }
        });
    }
}

/// Can ASTRA follow the pointer anywhere on screen? Always on Windows; on
/// Linux only in an X11 session.
#[cfg(windows)]
pub fn global_pointer() -> bool {
    true
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn global_pointer() -> bool {
    false
}

#[cfg(all(test, unix))]
mod tests {
    use std::process::Command;
    use std::time::{Duration, Instant};

    #[test]
    fn a_program_that_never_answers_is_given_up_on() {
        let started = Instant::now();
        let r = super::output_within(Command::new("sleep").arg("30"), Duration::from_millis(300), 1024);
        assert!(r.is_none());
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        // One that answers in time gives its output and how it ended.
        let (status, out) =
            super::output_within(Command::new("sh").args(["-c", "printf hola"]), Duration::from_secs(5), 1024).unwrap();
        assert!(status.success());
        assert_eq!(out, b"hola");
        assert!(super::output_within(&mut Command::new("/nonexistent/astra-test"), Duration::from_secs(1), 16).is_none());
    }
}
