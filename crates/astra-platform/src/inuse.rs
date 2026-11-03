//! Which apps are using the camera or the microphone right now (ADR 0022),
//! for the dot in the notch and the island (green: camera; yellow: mic).
//!
//! - **Windows** has no API for it; it keeps the record its own privacy
//!   indicator reads, per user: `HKCU\Software\Microsoft\Windows\CurrentVersion\
//!   CapabilityAccessManager\ConsentStore\{webcam,microphone}` — one key per
//!   Store app (its package family name) and, under `NonPackaged`, one per
//!   desktop program (its path, `\` written `#`). `LastUsedTimeStop` is 0
//!   (or not written yet, the first time an app uses it) while the app is
//!   using the device. A desktop program whose file is gone (an old Discord
//!   `app-1.0.x` folder after an update) is not using anything, whatever its
//!   entry was left saying. `RegNotifyChangeKeyValue` on the whole tree says
//!   when any of it changes: no polling.
//! - **Linux**: PulseAudio's recording streams (`pactl`) and the processes
//!   with a `/dev/video*` open, looked at every few seconds.
//!
//! Only names are read; nothing is recorded, nothing leaves the PC.

use std::sync::atomic::AtomicBool;

use serde::Serialize;

/// One app using a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsedBy {
    /// What to call it: the program's own description, else its file name.
    pub name: String,
    /// A desktop program's file (Windows), for its icon.
    pub exe: Option<String>,
    /// A Store app's package family name (Windows): the app layer names it
    /// from the Start menu.
    pub package: Option<String>,
    /// When it started using the device (Unix ms), from Windows' record
    /// (`LastUsedTimeStart`); `None` where nothing says (Linux): the drop
    /// counts from when it first saw it.
    pub since_ms: Option<u64>,
    /// ASTRA itself (its own dictation): the dot shows it, a call never is it.
    /// Set by the app layer.
    pub own: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InUse {
    pub camera: Vec<UsedBy>,
    pub microphone: Vec<UsedBy>,
}

/// What uses the camera and the microphone now.
pub fn read() -> InUse {
    imp::read()
}

/// Calls `changed` at once and whenever that may have changed after, until
/// `stop` is set (blocks: run it on a thread of its own).
pub fn watch(stop: &AtomicBool, changed: &mut dyn FnMut()) {
    imp::watch(stop, changed)
}

/// How many apps Windows' record knows for the camera and the microphone,
/// in use or not; `None` when it cannot be read (or, off Windows, there is
/// none). For the probe: tells "nothing in use" from "nothing readable".
pub fn known() -> Option<(usize, usize)> {
    imp::known()
}

/// One desktop program in Windows' record for a device, in use or not: for
/// the probe (what Windows wrote during a call).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    /// The program's path (the probe writes only its file name).
    pub exe: String,
    /// `LastUsedTimeStart` / `LastUsedTimeStop` as written (FILETIME);
    /// `None` when the value is not there.
    pub start: Option<u64>,
    pub stop: Option<u64>,
    /// The program's file is still there.
    pub exists: bool,
}

/// Every desktop program (`NonPackaged`) Windows recorded for the camera
/// and for the microphone, in use or not (Windows; empty elsewhere).
pub fn recorded() -> (Vec<Recorded>, Vec<Recorded>) {
    imp::recorded()
}

/// Whether an entry with these `LastUsedTimeStart` / `LastUsedTimeStop`
/// says "in use now": `Some` with when it started (Unix ms, `None` inside
/// when that is not a real time). A start and no stop (0, or not written
/// yet) is in use; no start is not.
pub fn using(start: Option<u64>, stop: Option<u64>) -> Option<Option<u64>> {
    match (start, stop) {
        (Some(start), None | Some(0)) if start > 0 => Some(filetime_to_unix_ms(start)),
        _ => None,
    }
}

/// A program's path for the probe's file: the drive, how many folders, a
/// version folder (`app-1.0.9213`, Discord's) and the file name — never a
/// folder that could hold the user's name.
pub fn probe_path(path: &str) -> String {
    let parts: Vec<&str> = path.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    let Some((file, rest)) = parts.split_last() else {
        return String::new();
    };
    let drive = rest.first().filter(|d| d.len() == 2 && d.ends_with(':')).copied();
    let folders = rest.len() - usize::from(drive.is_some());
    let version = rest.last().filter(|f| {
        f.strip_prefix("app-")
            .is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
    });
    let mut out = String::new();
    if let Some(d) = drive {
        out.push_str(d);
        out.push('\\');
    }
    out.push_str(&format!("…({folders})\\"));
    if let Some(v) = version {
        out.push_str(v);
        out.push('\\');
    }
    out.push_str(file);
    out
}

/// A desktop program's key name back to its path (`C:#Program Files#x.exe`).
pub fn path_of_key(key: &str) -> String {
    key.replace('#', "\\")
}

/// Windows' FILETIME (100 ns steps since 1601) as Unix ms; `None` for 0 or
/// a time before 1970 (no real start).
pub fn filetime_to_unix_ms(ft: u64) -> Option<u64> {
    const UNIX_EPOCH_AS_FILETIME_MS: u64 = 11_644_473_600_000;
    (ft / 10_000).checked_sub(UNIX_EPOCH_AS_FILETIME_MS).filter(|&ms| ms > 0)
}

/// A Store app's package family name, readable when nothing better is known:
/// `Microsoft.WindowsCamera_8wekyb3d8bbwe` → `WindowsCamera`.
pub fn package_short_name(family: &str) -> String {
    let name = family.split('_').next().unwrap_or(family);
    name.rsplit('.').next().unwrap_or(name).to_string()
}

/// `pactl list source-outputs` (C locale): who is recording, by app name.
/// pavucontrol's level meters (one stream per source) are not recording.
pub fn parse_source_outputs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for block in text.split("Source Output #").skip(1) {
        let prop = |key: &str| {
            block.lines().find_map(|l| {
                let l = l.trim();
                let v = l.strip_prefix(key)?.trim_start().strip_prefix('=')?.trim();
                Some(v.trim_matches('"').to_string())
            })
        };
        let id = prop("application.id").unwrap_or_default();
        let media = prop("media.name").unwrap_or_default();
        if id == "org.PulseAudio.pavucontrol" || media.eq_ignore_ascii_case("Peak detect") {
            continue;
        }
        // Discord's voice engine names itself "WEBRTC VoiceEngine": its
        // program ("Discord") says more.
        let name = prop("application.name")
            .filter(|n| !n.eq_ignore_ascii_case("WEBRTC VoiceEngine"))
            .or_else(|| prop("application.process.binary"))
            .or_else(|| prop("application.name"))
            .unwrap_or_default();
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows::core::{w, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, WAIT_OBJECT_0};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY,
        KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, RRF_RT_REG_QWORD,
    };
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    use super::{package_short_name, path_of_key, using, InUse, Recorded, UsedBy};

    const STORE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore");

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: a key this module opened, closed once.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn open(parent: HKEY, path: PCWSTR, access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<Key> {
        let mut key = HKEY::default();
        // SAFETY: `key` is written by the call and owned (closed) by `Key`.
        let r = unsafe { RegOpenKeyExW(parent, path, Some(0), access, &mut key) };
        (r == ERROR_SUCCESS).then_some(Key(key))
    }

    fn subkeys(key: &Key) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0..4096u32 {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            // SAFETY: `buf` holds `len` UTF-16 units; the call writes at most that.
            let r = unsafe { RegEnumKeyExW(key.0, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) };
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        out
    }

    /// The app behind `sub` is using the device now: `Some` with when it
    /// started (Unix ms, `None` inside when unreadable).
    fn in_use(key: &Key, sub: &str) -> Option<Option<u64>> {
        let (start, stop) = times(key, sub);
        using(start, stop)
    }

    /// `LastUsedTimeStart` and `LastUsedTimeStop` of `sub`, as written.
    fn times(key: &Key, sub: &str) -> (Option<u64>, Option<u64>) {
        let wide: Vec<u16> = sub.encode_utf16().chain(Some(0)).collect();
        let read = |value: PCWSTR| {
            let mut v: u64 = 0;
            let mut size = 8u32;
            // SAFETY: a REG_QWORD read into 8 bytes.
            let r = unsafe {
                RegGetValueW(
                    key.0,
                    PCWSTR(wide.as_ptr()),
                    value,
                    RRF_RT_REG_QWORD,
                    None,
                    Some(&mut v as *mut u64 as *mut core::ffi::c_void),
                    Some(&mut size),
                )
            };
            (r == ERROR_SUCCESS).then_some(v)
        };
        (read(w!("LastUsedTimeStart")), read(w!("LastUsedTimeStop")))
    }

    fn device(store: &Key, name: PCWSTR) -> Vec<UsedBy> {
        let Some(key) = open(store.0, name, KEY_READ) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for sub in subkeys(&key) {
            if sub == "NonPackaged" {
                let Some(np) = open(key.0, w!("NonPackaged"), KEY_READ) else {
                    continue;
                };
                for program in subkeys(&np) {
                    if let Some(since_ms) = in_use(&np, &program) {
                        let exe = path_of_key(&program);
                        // Left "in use" by a program that has since gone
                        // (updated to another folder, uninstalled, crashed
                        // mid-call before an update): not a call.
                        if !std::path::Path::new(&exe).exists() {
                            continue;
                        }
                        let name = crate::audio::program_name(&exe);
                        out.push(UsedBy {
                            name,
                            exe: Some(exe),
                            package: None,
                            since_ms,
                            own: false,
                        });
                    }
                }
            } else if let Some(since_ms) = in_use(&key, &sub) {
                out.push(UsedBy {
                    name: package_short_name(&sub),
                    exe: None,
                    package: Some(sub),
                    since_ms,
                    own: false,
                });
            }
        }
        out
    }

    pub fn recorded() -> (Vec<Recorded>, Vec<Recorded>) {
        let Some(store) = open(HKEY_CURRENT_USER, STORE, KEY_READ) else {
            return (Vec::new(), Vec::new());
        };
        let list = |name: PCWSTR| -> Vec<Recorded> {
            let Some(np) = open(store.0, name, KEY_READ).and_then(|k| open(k.0, w!("NonPackaged"), KEY_READ)) else {
                return Vec::new();
            };
            subkeys(&np)
                .into_iter()
                .map(|program| {
                    let (start, stop) = times(&np, &program);
                    let exe = path_of_key(&program);
                    let exists = std::path::Path::new(&exe).exists();
                    Recorded {
                        exe,
                        start,
                        stop,
                        exists,
                    }
                })
                .collect()
        };
        (list(w!("webcam")), list(w!("microphone")))
    }

    pub fn known() -> Option<(usize, usize)> {
        let store = open(HKEY_CURRENT_USER, STORE, KEY_READ)?;
        let count = |name: PCWSTR| -> usize {
            let Some(key) = open(store.0, name, KEY_READ) else {
                return 0;
            };
            subkeys(&key)
                .iter()
                .map(|sub| match sub.as_str() {
                    "NonPackaged" => open(key.0, w!("NonPackaged"), KEY_READ).map_or(0, |np| subkeys(&np).len()),
                    _ => 1,
                })
                .sum()
        };
        Some((count(w!("webcam")), count(w!("microphone"))))
    }

    pub fn read() -> InUse {
        let Some(store) = open(HKEY_CURRENT_USER, STORE, KEY_READ) else {
            return InUse::default();
        };
        InUse {
            camera: device(&store, w!("webcam")),
            microphone: device(&store, w!("microphone")),
        }
    }

    pub fn watch(stop: &AtomicBool, changed: &mut dyn FnMut()) {
        let Some(store) = open(HKEY_CURRENT_USER, STORE, KEY_READ | KEY_NOTIFY) else {
            return;
        };
        // SAFETY: an auto-reset event owned by this function, closed at the end.
        let Ok(event) = (unsafe { CreateEventW(None, false, false, None) }) else {
            return;
        };
        while !stop.load(Ordering::SeqCst) {
            // Armed before reading: a change while it is read (the camera and
            // the microphone stop a few ms apart) wakes the next wait instead
            // of being missed. One notification per call.
            // SAFETY: `store` and `event` live for the whole loop.
            let armed = unsafe {
                RegNotifyChangeKeyValue(
                    store.0,
                    true,
                    REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                    Some(event),
                    true,
                )
            };
            if armed != ERROR_SUCCESS {
                break;
            }
            changed();
            // Woken by a change, or every second to see whether to stop.
            loop {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                // SAFETY: waiting on the event created above.
                if unsafe { WaitForSingleObject(event, 1000) } == WAIT_OBJECT_0 {
                    break;
                }
            }
        }
        // The key first: closing it ends the request that would signal the event.
        drop(store);
        // SAFETY: the event created above, closed once.
        unsafe {
            let _ = CloseHandle(event);
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use super::{parse_source_outputs, InUse, UsedBy};

    fn microphone() -> Vec<UsedBy> {
        // A sound server that never answers would hold this thread for ever:
        // switching the dot off could not stop it, and on again would start
        // another one stuck the same way.
        let Some((_, out)) = crate::output_within(
            Command::new("pactl").env("LC_ALL", "C").args(["list", "source-outputs"]),
            Duration::from_secs(2),
            1 << 20,
        ) else {
            return Vec::new();
        };
        parse_source_outputs(&String::from_utf8_lossy(&out))
            .into_iter()
            .map(|name| UsedBy {
                name,
                exe: None,
                package: None,
                since_ms: None,
                own: false,
            })
            .collect()
    }

    /// Processes with a video device open (`/proc/*/fd`), by their command
    /// name; without a camera at all, nothing to look through.
    fn camera() -> Vec<UsedBy> {
        let me = std::process::id().to_string();
        let mut out: Vec<UsedBy> = Vec::new();
        let any_camera = std::fs::read_dir("/dev")
            .map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("video")))
            .unwrap_or(false);
        if !any_camera {
            return out;
        }
        let Ok(procs) = std::fs::read_dir("/proc") else {
            return out;
        };
        for p in procs.flatten() {
            let pid = p.file_name().to_string_lossy().to_string();
            if !pid.bytes().all(|b| b.is_ascii_digit()) || pid == me {
                continue;
            }
            let Ok(fds) = std::fs::read_dir(p.path().join("fd")) else {
                continue;
            };
            let video = fds
                .flatten()
                .filter_map(|fd| std::fs::read_link(fd.path()).ok())
                .any(|t| t.to_string_lossy().starts_with("/dev/video"));
            if video {
                let name = std::fs::read_to_string(p.path().join("comm"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if !name.is_empty() && !out.iter().any(|u| u.name == name) {
                    out.push(UsedBy {
                        name,
                        exe: None,
                        package: None,
                        since_ms: None,
                        own: false,
                    });
                }
            }
        }
        out
    }

    pub fn read() -> InUse {
        InUse {
            camera: camera(),
            microphone: microphone(),
        }
    }

    pub fn known() -> Option<(usize, usize)> {
        None
    }

    pub fn recorded() -> (Vec<super::Recorded>, Vec<super::Recorded>) {
        (Vec::new(), Vec::new())
    }

    pub fn watch(stop: &AtomicBool, changed: &mut dyn FnMut()) {
        changed();
        while !stop.load(Ordering::SeqCst) {
            for _ in 0..3 {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            changed();
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::sync::atomic::AtomicBool;

    use super::InUse;

    pub fn read() -> InUse {
        InUse::default()
    }

    pub fn known() -> Option<(usize, usize)> {
        None
    }

    pub fn recorded() -> (Vec<super::Recorded>, Vec<super::Recorded>) {
        (Vec::new(), Vec::new())
    }

    pub fn watch(_stop: &AtomicBool, _changed: &mut dyn FnMut()) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_keys_are_read_back_to_names() {
        assert_eq!(
            path_of_key("C:#Program Files#Discord#app-1.0.9#Discord.exe"),
            "C:\\Program Files\\Discord\\app-1.0.9\\Discord.exe"
        );
        assert_eq!(package_short_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"), "WindowsCamera");
        assert_eq!(package_short_name("Zoom"), "Zoom");
    }

    #[test]
    fn filetimes_become_unix_ms() {
        // 2026-11-03 10:00:00 UTC = 1_793_786_400_000 ms.
        let ms = 1_793_786_400_000u64;
        let ft = (ms + 11_644_473_600_000) * 10_000 + 1234;
        assert_eq!(filetime_to_unix_ms(ft), Some(ms));
        assert_eq!(filetime_to_unix_ms(0), None);
        assert_eq!(filetime_to_unix_ms(11_644_473_600_000 * 10_000), None);
        assert_eq!(filetime_to_unix_ms(1), None);
    }

    #[test]
    fn an_entry_with_a_start_and_no_stop_is_in_use() {
        let ms = 1_793_786_400_000u64;
        let ft = (ms + 11_644_473_600_000) * 10_000;
        assert_eq!(using(Some(ft), Some(0)), Some(Some(ms)));
        // The first use ever: Windows has not written a stop yet.
        assert_eq!(using(Some(ft), None), Some(Some(ms)));
        // Stopped, never started, or a start that is no time at all.
        assert_eq!(using(Some(ft), Some(ft + 1)), None);
        assert_eq!(using(None, Some(0)), None);
        assert_eq!(using(None, None), None);
        assert_eq!(using(Some(0), Some(0)), None);
        assert_eq!(using(Some(1), Some(0)), Some(None));
    }

    #[test]
    fn the_probe_writes_a_path_without_the_user_name() {
        assert_eq!(
            probe_path("C:\\Users\\Jose\\AppData\\Local\\Discord\\app-1.0.9213\\Discord.exe"),
            "C:\\…(6)\\app-1.0.9213\\Discord.exe"
        );
        assert_eq!(probe_path("C:\\Program Files\\Zoom\\bin\\Zoom.exe"), "C:\\…(3)\\Zoom.exe");
        assert!(!probe_path("C:\\Users\\Jose\\x.exe").contains("Jose"));
        assert_eq!(probe_path("Discord.exe"), "…(0)\\Discord.exe");
        assert_eq!(probe_path(""), "");
        // A folder named like a version but not one stays hidden.
        assert_eq!(probe_path("D:\\app-Jose\\a.exe"), "D:\\…(1)\\a.exe");
    }

    #[test]
    fn recording_streams_name_their_apps_but_not_level_meters() {
        let text = r#"Source Output #12
	Driver: protocol-native.c
	Source: 3
	Properties:
		media.name = "RecordStream"
		application.name = "Firefox"
		application.process.binary = "firefox"
Source Output #13
	Source: 2
	Properties:
		media.name = "Peak detect"
		application.name = "Volume Control"
		application.id = "org.PulseAudio.pavucontrol"
Source Output #14
	Properties:
		application.process.binary = "obs"
Source Output #15
	Properties:
		application.name = "Firefox"
Source Output #16
	Properties:
		media.name = "recStream"
		application.name = "WEBRTC VoiceEngine"
		application.process.binary = "Discord"
Source Output #17
	Properties:
		application.name = "WEBRTC VoiceEngine"
"#;
        assert_eq!(
            parse_source_outputs(text),
            ["Firefox", "obs", "Discord", "WEBRTC VoiceEngine"]
        );
        assert!(parse_source_outputs("").is_empty());
    }
}
