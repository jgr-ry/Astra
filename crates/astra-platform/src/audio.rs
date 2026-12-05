//! The sound page (ADR 0015): each app's volume and the microphone.
//!
//! - **Windows**: Core Audio's audio sessions of the default output device
//!   (`IAudioSessionManager2` → `IAudioSessionControl2` → `ISimpleAudioVolume`,
//!   as the volume mixer and EarTrumpet do), grouped by program; the default
//!   input device's `IAudioEndpointVolume` for the microphone. Read on demand
//!   (the page asks while it is open), on a thread of its own with COM set up.
//! - **Linux**: PulseAudio's (or PipeWire's) `pactl`: the sink inputs and the
//!   default source, when installed.

use serde::Serialize;

/// One program that makes sound (all its sessions together).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSound {
    /// Stable while the program runs: its file (Windows) or the stream's index (Linux).
    pub id: String,
    pub pid: u32,
    /// What to call it: the program's own description ("Spotify"), else its file name.
    pub name: String,
    /// The program's file, for its icon.
    pub exe: Option<String>,
    /// Windows' own sounds (named by the page, in the user's language).
    pub system: bool,
    pub volume: u8,
    pub muted: bool,
    /// Making sound now.
    pub active: bool,
}

/// The whole mixer as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mixer {
    pub volume: u8,
    pub muted: bool,
    /// The microphone is muted (`None`: no microphone).
    pub mic_muted: Option<bool>,
    pub apps: Vec<AppSound>,
}

/// Each app's volume can be read and changed here.
pub fn available() -> bool {
    imp::available()
}

pub fn mixer() -> Result<Mixer, String> {
    imp::mixer()
}

/// Sets one app's volume (0–100) and/or mute.
pub fn set_app(id: &str, volume: Option<u8>, muted: Option<bool>) -> Result<(), String> {
    imp::set_app(id, volume.map(|v| v.min(100)), muted)
}

/// Mutes or unmutes the default microphone; returns whether it is muted after.
pub fn set_mic_muted(muted: bool) -> Result<bool, String> {
    imp::set_mic_muted(muted)
}

/// What to call a program from its file: its own description ("Discord"),
/// else its file name.
#[cfg(windows)]
pub(crate) fn program_name(exe: &str) -> String {
    imp::description(exe).unwrap_or_else(|| name_from_path(exe))
}

/// The programs with an audio session on the default microphone (Windows):
/// each one's file and whether it is recording now. For the probe: it tells
/// a call that holds the microphone from what Windows' privacy record says.
#[cfg(windows)]
pub fn recording() -> Result<Vec<(String, bool)>, String> {
    imp::recording()
}

/// The file of the program with this process id (Windows).
#[cfg(windows)]
pub(crate) use imp::exe_of;

/// The program's own description ("Spotify"), when its file has one (Windows).
#[cfg(windows)]
pub(crate) fn description(exe: &str) -> Option<String> {
    imp::description(exe)
}

/// The name of a program from its file: its file name without the extension.
pub fn name_from_path(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    stem.to_string()
}

#[cfg(windows)]
mod imp {
    use std::collections::BTreeMap;
    use std::ffi::c_void;

    use windows::core::{Interface, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, S_OK};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eRender, AudioSessionStateActive, AudioSessionStateExpired, IAudioSessionControl,
        IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    use super::{name_from_path, AppSound, Mixer};

    /// Runs `f` on a thread of its own with COM (multithreaded, as Core Audio
    /// prefers off the UI thread).
    fn com<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
        std::thread::Builder::new()
            .name("astra-audio".into())
            .spawn(move || {
                // SAFETY: COM is initialised and released on this thread only.
                let ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                let r = f();
                if ok {
                    unsafe { CoUninitialize() };
                }
                r
            })
            .map_err(|_| "system".to_string())?
            .join()
            .map_err(|_| "system".to_string())?
    }

    fn no_audio<E>(_: E) -> String {
        "noAudio".into()
    }

    unsafe fn enumerator() -> Result<IMMDeviceEnumerator, String> {
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(no_audio)
    }

    unsafe fn endpoint(capture: bool) -> Result<IAudioEndpointVolume, String> {
        unsafe {
            let device = enumerator()?
                .GetDefaultAudioEndpoint(if capture { eCapture } else { eRender }, eConsole)
                .map_err(no_audio)?;
            device.Activate(CLSCTX_ALL, None).map_err(no_audio)
        }
    }

    unsafe fn take(p: PWSTR) -> Option<String> {
        if p.is_null() {
            return None;
        }
        let s = unsafe { p.to_string() }.ok();
        unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
        s.filter(|s| !s.is_empty())
    }

    /// The program's file.
    pub(crate) fn exe_of(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(h);
            ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    /// Descriptions read before (the page asks every second while open).
    static NAMES: std::sync::Mutex<Vec<(String, Option<String>)>> = std::sync::Mutex::new(Vec::new());

    /// The program's own description ("Spotify", "Google Chrome"), once per program.
    pub(super) fn description(exe: &str) -> Option<String> {
        if let Some((_, d)) = NAMES.lock().ok()?.iter().find(|(e, _)| e == exe) {
            return d.clone();
        }
        let d = read_description(exe);
        let mut names = NAMES.lock().ok()?;
        if names.len() > 200 {
            names.clear();
        }
        names.push((exe.to_string(), d.clone()));
        d
    }

    fn read_description(exe: &str) -> Option<String> {
        let wide: Vec<u16> = exe.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
            if size == 0 || size > 4 * 1024 * 1024 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            GetFileVersionInfoW(PCWSTR(wide.as_ptr()), None, size, data.as_mut_ptr() as *mut c_void).ok()?;
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let mut len = 0u32;
            let key: Vec<u16> = "\\VarFileInfo\\Translation".encode_utf16().chain(Some(0)).collect();
            if !VerQueryValueW(data.as_ptr() as *const c_void, PCWSTR(key.as_ptr()), &mut ptr, &mut len).as_bool() || len < 4 {
                return None;
            }
            let lang = *(ptr as *const u16);
            let page = *((ptr as *const u16).add(1));
            let key: Vec<u16> = format!("\\StringFileInfo\\{lang:04x}{page:04x}\\FileDescription")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            if !VerQueryValueW(data.as_ptr() as *const c_void, PCWSTR(key.as_ptr()), &mut ptr, &mut len).as_bool() || len == 0 {
                return None;
            }
            let chars = std::slice::from_raw_parts(ptr as *const u16, len as usize);
            // Up to the first NUL: some programs leave other bytes after it.
            let end = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
            let s = String::from_utf16_lossy(&chars[..end]).trim().to_string();
            (!s.is_empty()).then_some(s)
        }
    }

    struct Session {
        key: String,
        pid: u32,
        exe: Option<String>,
        system: bool,
        active: bool,
        volume: ISimpleAudioVolume,
    }

    /// The live sessions of the default output device (or, `capture`, of the
    /// default microphone).
    unsafe fn sessions_of(capture: bool) -> Result<Vec<Session>, String> {
        unsafe {
            let flow = if capture { eCapture } else { eRender };
            let device = enumerator()?.GetDefaultAudioEndpoint(flow, eConsole).map_err(no_audio)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None).map_err(no_audio)?;
            let list = manager.GetSessionEnumerator().map_err(no_audio)?;
            let mut out = Vec::new();
            for i in 0..list.GetCount().map_err(no_audio)? {
                let Ok(control) = list.GetSession(i) else { continue };
                let control: IAudioSessionControl = control;
                let Ok(state) = control.GetState() else { continue };
                if state == AudioSessionStateExpired {
                    continue;
                }
                let Ok(c2) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
                    continue;
                };
                let system = c2.IsSystemSoundsSession() == S_OK;
                let pid = c2.GetProcessId().unwrap_or(0);
                let exe = if system { None } else { exe_of(pid) };
                let key = match (&exe, system) {
                    (_, true) => "system".to_string(),
                    (Some(e), _) => e.to_lowercase(),
                    (None, _) => {
                        take(c2.GetSessionInstanceIdentifier().unwrap_or(PWSTR::null())).unwrap_or_else(|| format!("pid:{pid}"))
                    }
                };
                out.push(Session {
                    key,
                    pid,
                    exe,
                    system,
                    active: state == AudioSessionStateActive,
                    volume,
                });
            }
            Ok(out)
        }
    }

    unsafe fn sessions() -> Result<Vec<Session>, String> {
        unsafe { sessions_of(false) }
    }

    /// The programs with a session on the default microphone: their file and
    /// whether it is recording now (for the probe).
    pub fn recording() -> Result<Vec<(String, bool)>, String> {
        com(|| unsafe {
            Ok(sessions_of(true)?
                .into_iter()
                .filter(|s| !s.system)
                .map(|s| (s.exe.unwrap_or_else(|| format!("pid {}", s.pid)), s.active))
                .collect())
        })
    }

    pub fn available() -> bool {
        true
    }

    pub fn mixer() -> Result<Mixer, String> {
        com(|| unsafe {
            let main = endpoint(false)?;
            let volume = (main.GetMasterVolumeLevelScalar().map_err(no_audio)? * 100.0).round() as u8;
            let muted = main.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let mic_muted = endpoint(true).ok().and_then(|m| m.GetMute().ok()).map(|b| b.as_bool());
            // One row per program, in the order Windows lists them.
            let mut rows: BTreeMap<String, (usize, AppSound)> = BTreeMap::new();
            for (order, s) in sessions()?.into_iter().enumerate() {
                let level = (s.volume.GetMasterVolume().unwrap_or(1.0) * 100.0).round() as u8;
                let mute = s.volume.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                rows.entry(s.key.clone())
                    .and_modify(|(_, r)| {
                        r.active |= s.active;
                        r.volume = r.volume.max(level);
                        r.muted &= mute;
                    })
                    .or_insert_with(|| {
                        let name = match &s.exe {
                            Some(e) => description(e).unwrap_or_else(|| name_from_path(e)),
                            None => String::new(),
                        };
                        (
                            order,
                            AppSound {
                                id: s.key.clone(),
                                pid: s.pid,
                                name,
                                exe: s.exe.clone(),
                                system: s.system,
                                volume: level,
                                muted: mute,
                                active: s.active,
                            },
                        )
                    });
            }
            let mut apps: Vec<(usize, AppSound)> = rows.into_values().collect();
            apps.sort_by_key(|(o, _)| *o);
            Ok(Mixer {
                volume,
                muted,
                mic_muted,
                apps: apps.into_iter().map(|(_, a)| a).collect(),
            })
        })
    }

    pub fn set_app(id: &str, volume: Option<u8>, muted: Option<bool>) -> Result<(), String> {
        let id = id.to_string();
        com(move || unsafe {
            let mut found = false;
            for s in sessions()?.into_iter().filter(|s| s.key == id) {
                found = true;
                if let Some(v) = volume {
                    s.volume
                        .SetMasterVolume(f32::from(v) / 100.0, std::ptr::null())
                        .map_err(no_audio)?;
                }
                if let Some(m) = muted {
                    s.volume.SetMute(m, std::ptr::null()).map_err(no_audio)?;
                }
            }
            if found {
                Ok(())
            } else {
                Err("gone".into())
            }
        })
    }

    pub fn set_mic_muted(muted: bool) -> Result<bool, String> {
        com(move || unsafe {
            let mic = endpoint(true).map_err(|_| "noMic".to_string())?;
            mic.SetMute(muted, std::ptr::null()).map_err(no_audio)?;
            Ok(mic.GetMute().map(|b| b.as_bool()).unwrap_or(muted))
        })
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::process::Command;

    use super::{name_from_path, AppSound, Mixer};

    fn pactl(args: &[&str]) -> Result<String, String> {
        // pactl translates its output ("Sink Input #", "Mute: yes" → "sí" in
        // Spanish): read it in the C locale, which is what the parser expects.
        // Never waited on for ever: `available()` is asked on the window's
        // thread at start, where a sound server that does not answer would
        // keep ASTRA from opening.
        let (status, out) = crate::output_within(
            Command::new("pactl").env("LC_ALL", "C").args(args),
            std::time::Duration::from_secs(3),
            4 << 20,
        )
        .ok_or_else(|| "noAudio".to_string())?;
        if !status.success() {
            return Err("noAudio".into());
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    pub fn available() -> bool {
        pactl(&["info"]).is_ok()
    }

    /// "Volume: front-left: 32768 /  50% / -18.06 dB, …" → 50.
    fn percent(line: &str) -> Option<u8> {
        let p = line.split('/').nth(1)?.trim().trim_end_matches('%').trim();
        p.parse::<u32>().ok().map(|v| v.min(100) as u8)
    }

    /// `pactl list sink-inputs` as rows (the plain format: every pactl has it).
    pub(super) fn parse_sink_inputs(text: &str) -> Vec<AppSound> {
        let mut out = Vec::new();
        let mut cur: Option<AppSound> = None;
        for raw in text.lines() {
            let line = raw.trim();
            if let Some(idx) = line.strip_prefix("Sink Input #") {
                out.extend(cur.take());
                cur = Some(AppSound {
                    id: idx.trim().to_string(),
                    pid: 0,
                    name: String::new(),
                    exe: None,
                    system: false,
                    volume: 100,
                    muted: false,
                    active: true,
                });
                continue;
            }
            let Some(c) = cur.as_mut() else { continue };
            if let Some(v) = line.strip_prefix("Mute:") {
                c.muted = v.trim() == "yes";
            } else if line.starts_with("Volume:") {
                c.volume = percent(line).unwrap_or(c.volume);
            } else if let Some(v) = line.strip_prefix("Corked:") {
                c.active = v.trim() != "yes";
            } else if let Some((k, v)) = line.split_once(" = ") {
                let v = v.trim().trim_matches('"').to_string();
                match k.trim() {
                    "application.name" if c.name.is_empty() => c.name = v,
                    "application.process.id" => c.pid = v.parse().unwrap_or(0),
                    "application.process.binary" => {
                        if c.name.is_empty() {
                            c.name = name_from_path(&v);
                        }
                        c.exe = Some(v);
                    }
                    _ => {}
                }
            }
        }
        out.extend(cur);
        out
    }

    pub fn mixer() -> Result<Mixer, String> {
        let (volume, muted) = crate::desktop::set_volume(None, None, None)?;
        let mic_muted = pactl(&["get-source-mute", "@DEFAULT_SOURCE@"])
            .ok()
            .map(|s| s.contains("yes"));
        let apps = parse_sink_inputs(&pactl(&["list", "sink-inputs"])?);
        Ok(Mixer {
            volume,
            muted,
            mic_muted,
            apps,
        })
    }

    pub fn set_app(id: &str, volume: Option<u8>, muted: Option<bool>) -> Result<(), String> {
        if !id.chars().all(|c| c.is_ascii_digit()) {
            return Err("gone".into());
        }
        if let Some(v) = volume {
            pactl(&["set-sink-input-volume", id, &format!("{v}%")])?;
        }
        if let Some(m) = muted {
            pactl(&["set-sink-input-mute", id, if m { "1" } else { "0" }])?;
        }
        Ok(())
    }

    pub fn set_mic_muted(muted: bool) -> Result<bool, String> {
        pactl(&["set-source-mute", "@DEFAULT_SOURCE@", if muted { "1" } else { "0" }]).map_err(|_| "noMic".to_string())?;
        Ok(pactl(&["get-source-mute", "@DEFAULT_SOURCE@"])
            .map(|s| s.contains("yes"))
            .unwrap_or(muted))
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::Mixer;

    pub fn available() -> bool {
        false
    }
    pub fn mixer() -> Result<Mixer, String> {
        Err("unsupported".into())
    }
    pub fn set_app(_id: &str, _volume: Option<u8>, _muted: Option<bool>) -> Result<(), String> {
        Err("unsupported".into())
    }
    pub fn set_mic_muted(_muted: bool) -> Result<bool, String> {
        Err("unsupported".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_file() {
        assert_eq!(name_from_path(r"C:\Users\x\AppData\Roaming\Spotify\Spotify.exe"), "Spotify");
        assert_eq!(name_from_path("/usr/bin/firefox"), "firefox");
        assert_eq!(name_from_path("game"), "game");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sink_inputs_are_read() {
        let text = "Sink Input #42\n\tDriver: protocol-native.c\n\tCorked: no\n\tMute: no\n\tVolume: front-left: 32768 /  50% / -18.06 dB,   front-right: 32768 /  50% / -18.06 dB\n\tProperties:\n\t\tapplication.name = \"Firefox\"\n\t\tapplication.process.id = \"1234\"\n\t\tapplication.process.binary = \"firefox\"\nSink Input #43\n\tCorked: yes\n\tMute: yes\n\tVolume: mono: 65536 / 100% / 0.00 dB\n\tProperties:\n\t\tapplication.process.binary = \"spotify\"\n";
        let rows = imp::parse_sink_inputs(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "42");
        assert_eq!(rows[0].name, "Firefox");
        assert_eq!(rows[0].pid, 1234);
        assert_eq!(rows[0].volume, 50);
        assert!(rows[0].active && !rows[0].muted);
        assert_eq!(rows[1].name, "spotify");
        assert!(rows[1].muted && !rows[1].active);
        assert_eq!(rows[1].volume, 100);
    }
}
