//! The sound page (ADR 0015): each app's volume and the microphone.
//!
//! - **Windows**: Core Audio's audio sessions of the default output device
//!   (`IAudioSessionManager2` → `IAudioSessionControl2` → `ISimpleAudioVolume`,
//!   as the volume mixer and EarTrumpet do), grouped by program; the default
//!   input device's `IAudioEndpointVolume` for the microphone. Read on demand
//!   (the page asks while it is open), on a thread of its own with COM set up.
//! - **Linux**: PulseAudio's (or PipeWire's) `pactl`: the sink inputs and the
//!   default source, when installed.
//!
//! And where the sound goes out ("Salida"): the active output devices, and
//! choosing another one as the default.
//!
//! - **Windows**: the active render endpoints (`IMMDeviceEnumerator::
//!   EnumAudioEndpoints`); a new default is set through `IPolicyConfig`,
//!   the COM interface Windows' own sound settings use (not documented, but
//!   the same since Windows 7, as EarTrumpet and SoundSwitch call it), for
//!   all three roles (console, multimedia, communications).
//! - **Linux**: `pactl list sinks` and `pactl set-default-sink`.
//!
//! And how loud it plays (`output_level`, Windows only): the default
//! output's volume in dB (`IAudioEndpointVolume`) and its peak meter
//! (`IAudioMeterInformation::GetPeakValue`, the loudest sample of the last
//! metering period), read once a second while «Aviso de volumen alto» is on
//! and the AirPods are the output. No sound is recorded: only that number.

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

/// One device the sound can go out through (an active output).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundOutput {
    /// The system's own id for it (Windows' endpoint id, the sink's name on
    /// Linux): what `set_output` takes.
    pub id: String,
    /// The name a person knows it by, as the quick alert says it: a
    /// Bluetooth device by its own name ("AirPods Pro"), else the whole name
    /// the system's sound settings show ("Altavoces (Realtek(R) Audio)").
    pub name: String,
    /// What it is, for its glyph.
    pub kind: OutputKind,
    /// The sound goes out through it now (the default output).
    pub current: bool,
}

/// What an output is, as far as the system says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OutputKind {
    Speakers,
    /// Headphones, a headset, earbuds (a Bluetooth audio device).
    Headphones,
    /// A screen's speakers (HDMI, DisplayPort).
    Display,
    Other,
}

/// The active outputs, in the order the system lists them.
pub fn outputs() -> Result<Vec<SoundOutput>, String> {
    imp::outputs()
}

/// One microphone (an active input), for the one a screen recording takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundInput {
    /// Windows' endpoint id.
    pub id: String,
    /// The name Windows' sound settings show ("Micrófono (Realtek(R) Audio)").
    pub name: String,
    /// It is Windows' default microphone now.
    pub current: bool,
}

/// The active microphones, in the order the system lists them (Windows;
/// elsewhere none: screen recording is Windows only).
pub fn inputs() -> Result<Vec<SoundInput>, String> {
    #[cfg(windows)]
    {
        imp::inputs()
    }
    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

/// Makes `id` (one of `outputs`) the default output: the sound goes out
/// through it from now on.
pub fn set_output(id: &str) -> Result<(), String> {
    if id.trim().is_empty() {
        return Err("gone".into());
    }
    imp::set_output(id)
}

/// The default output's volume and the loudest it played lately, for the
/// estimate of «Aviso de volumen alto» (`astra_core::hearing`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputLevel {
    /// The volume in dB (0 at full, negative below), as Windows sets it.
    pub volume_db: f32,
    /// The lowest the volume goes, dB.
    pub min_db: f32,
    /// The volume as Windows' slider shows it, 0–100.
    pub volume: u8,
    pub muted: bool,
    /// The peak meter: the loudest sample sent to the device in the last
    /// metering period, 0–1 of full scale.
    pub peak: f32,
    /// The device does its own volume (a Bluetooth headset with absolute
    /// volume): the samples are metered before it.
    pub hardware_volume: bool,
}

/// The output's level can be read here (Windows' Core Audio meter; Linux's
/// sound server has no endpoint meter to ask without recording the sound).
pub fn meter_available() -> bool {
    cfg!(windows)
}

/// The default output's volume and peak meter now (Windows).
pub fn output_level() -> Result<OutputLevel, String> {
    #[cfg(windows)]
    {
        imp::output_level()
    }
    #[cfg(not(windows))]
    {
        Err("unsupported".into())
    }
}

/// Sets the default output's volume in dB (kept within its range); the
/// volume after, 0–100 as Windows' slider shows it (Windows).
pub fn set_output_volume_db(db: f32) -> Result<u8, String> {
    if !db.is_finite() {
        return Err("invalid".into());
    }
    #[cfg(windows)]
    {
        imp::set_output_volume_db(db)
    }
    #[cfg(not(windows))]
    {
        Err("unsupported".into())
    }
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

/// Mutes or unmutes (`set`) the microphone for one program only: its own
/// capture sessions, on every active input device (a call app may use the
/// communications device rather than the default one). Returns whether they
/// are muted after (with `set: None`, only reads it); `None` when the program
/// has no capture session that can be found (Linux: never looked for), so the
/// caller can fall back to the whole microphone.
pub fn app_capture_muted(target: &astra_core::call_controls::Target, set: Option<bool>) -> Result<Option<bool>, String> {
    if !target.is_known() {
        return Ok(None);
    }
    imp::app_capture_muted(target.clone(), set)
}

/// Whether the default microphone is muted (`None`: no microphone).
pub fn mic_muted() -> Option<bool> {
    imp::mic_muted()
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

    use windows::core::{Interface, GUID, PCWSTR, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::{
        PKEY_DeviceInterface_FriendlyName, PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName,
    };
    use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY, S_OK};
    use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateActive, AudioSessionStateExpired,
        DigitalAudioDisplayDevice, EndpointFormFactor, Handset, Headphones, Headset, IAudioSessionControl, IAudioSessionControl2,
        IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
        PKEY_AudioEndpoint_FormFactor, Speakers, DEVICE_STATE_ACTIVE, ENDPOINT_HARDWARE_SUPPORT_VOLUME,
    };
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc, PropVariantToUInt32};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

    use super::{name_from_path, AppSound, Mixer, OutputKind, SoundOutput};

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
            sessions_on(&device)
        }
    }

    /// The live sessions of one device.
    unsafe fn sessions_on(device: &IMMDevice) -> Result<Vec<Session>, String> {
        unsafe {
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

    pub fn mic_muted() -> Option<bool> {
        com(|| unsafe { Ok(endpoint(true).ok().and_then(|m| m.GetMute().ok()).map(|b| b.as_bool())) })
            .ok()
            .flatten()
    }

    /// The program's capture sessions on every active input device: muted
    /// (`set`) or only read. `None`: it has none.
    pub fn app_capture_muted(target: astra_core::call_controls::Target, set: Option<bool>) -> Result<Option<bool>, String> {
        com(move || unsafe {
            let list = enumerator()?
                .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
                .map_err(no_audio)?;
            let mut found = false;
            let mut all_muted = true;
            for i in 0..list.GetCount().map_err(no_audio)? {
                let Ok(device) = list.Item(i) else { continue };
                let Ok(sessions) = sessions_on(&device) else { continue };
                for s in sessions {
                    if s.system || !s.exe.as_deref().is_some_and(|e| target.matches(e)) {
                        continue;
                    }
                    found = true;
                    if let Some(m) = set {
                        s.volume.SetMute(m, std::ptr::null()).map_err(no_audio)?;
                    }
                    all_muted &= s.volume.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                }
            }
            Ok(found.then_some(all_muted))
        })
    }

    // ── Where the sound goes out ────────────────────────────────────────────

    /// `PolicyConfigClient`: what Windows' sound settings use to choose the
    /// default device.
    const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    /// `IPolicyConfig` (Windows 7 and later, unchanged since): not in the SDK,
    /// so declared here. Only `SetDefaultEndpoint` is called; the methods
    /// before it are declared (with opaque pointers) to keep the table's order.
    #[allow(non_snake_case, dead_code)]
    mod policy {
        use std::ffi::c_void;

        use windows::core::{interface, IUnknown, IUnknown_Vtbl, HRESULT, PCWSTR};
        use windows::Win32::Foundation::PROPERTYKEY;
        use windows::Win32::Media::Audio::ERole;

        #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
        pub(super) unsafe trait IPolicyConfig: IUnknown {
            fn GetMixFormat(&self, device: PCWSTR, format: *mut *mut c_void) -> HRESULT;
            fn GetDeviceFormat(&self, device: PCWSTR, default: i32, format: *mut *mut c_void) -> HRESULT;
            fn ResetDeviceFormat(&self, device: PCWSTR) -> HRESULT;
            fn SetDeviceFormat(&self, device: PCWSTR, endpoint: *mut c_void, mix: *mut c_void) -> HRESULT;
            fn GetProcessingPeriod(&self, device: PCWSTR, default: i32, period: *mut i64, minimum: *mut i64) -> HRESULT;
            fn SetProcessingPeriod(&self, device: PCWSTR, period: *mut i64) -> HRESULT;
            fn GetShareMode(&self, device: PCWSTR, mode: *mut c_void) -> HRESULT;
            fn SetShareMode(&self, device: PCWSTR, mode: *mut c_void) -> HRESULT;
            fn GetPropertyValue(&self, device: PCWSTR, key: *const PROPERTYKEY, value: *mut c_void) -> HRESULT;
            fn SetPropertyValue(&self, device: PCWSTR, key: *const PROPERTYKEY, value: *mut c_void) -> HRESULT;
            pub fn SetDefaultEndpoint(&self, device: PCWSTR, role: ERole) -> HRESULT;
            fn SetEndpointVisibility(&self, device: PCWSTR, visible: i32) -> HRESULT;
        }
    }
    use policy::IPolicyConfig;

    unsafe fn text_property(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
        unsafe {
            let mut v = store.GetValue(key).ok()?;
            let s = PropVariantToStringAlloc(&v).ok();
            let _ = PropVariantClear(&mut v);
            take(s?).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        }
    }

    unsafe fn number_property(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<u32> {
        unsafe {
            let mut v = store.GetValue(key).ok()?;
            let n = PropVariantToUInt32(&v).ok();
            let _ = PropVariantClear(&mut v);
            n
        }
    }

    unsafe fn device_id(device: &IMMDevice) -> Option<String> {
        unsafe { take(device.GetId().ok()?) }
    }

    /// Its name (as the quick alert says it) and what it is.
    unsafe fn describe(device: &IMMDevice) -> (String, OutputKind) {
        unsafe {
            let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
                return (String::new(), OutputKind::Other);
            };
            let friendly = text_property(&store, &PKEY_Device_FriendlyName).unwrap_or_default();
            let bluetooth = text_property(&store, &PKEY_Device_EnumeratorName)
                .is_some_and(|n| crate::audio_watch::bluetooth_enumerator(&n))
                .then(|| text_property(&store, &PKEY_DeviceInterface_FriendlyName).unwrap_or_default());
            let form = number_property(&store, &PKEY_AudioEndpoint_FormFactor).map(|f| EndpointFormFactor(f as i32));
            let kind = match form {
                Some(f) if f == Speakers => OutputKind::Speakers,
                Some(f) if f == Headphones || f == Headset || f == Handset => OutputKind::Headphones,
                Some(f) if f == DigitalAudioDisplayDevice => OutputKind::Display,
                _ if bluetooth.is_some() => OutputKind::Headphones,
                _ => OutputKind::Other,
            };
            (crate::audio_watch::output_name(&friendly, bluetooth.as_deref()), kind)
        }
    }

    pub fn outputs() -> Result<Vec<SoundOutput>, String> {
        com(|| unsafe {
            let e = enumerator()?;
            let current = e.GetDefaultAudioEndpoint(eRender, eConsole).ok().and_then(|d| device_id(&d));
            let list = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(no_audio)?;
            let mut out = Vec::new();
            for i in 0..list.GetCount().map_err(no_audio)? {
                let Ok(device) = list.Item(i) else { continue };
                let Some(id) = device_id(&device) else { continue };
                let (name, kind) = describe(&device);
                if name.is_empty() {
                    continue;
                }
                out.push(SoundOutput {
                    current: current.as_deref() == Some(id.as_str()),
                    id,
                    name,
                    kind,
                });
            }
            Ok(out)
        })
    }

    pub fn inputs() -> Result<Vec<super::SoundInput>, String> {
        com(|| unsafe {
            let e = enumerator()?;
            let current = e.GetDefaultAudioEndpoint(eCapture, eConsole).ok().and_then(|d| device_id(&d));
            let list = e.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE).map_err(no_audio)?;
            let mut out = Vec::new();
            for i in 0..list.GetCount().map_err(no_audio)? {
                let Ok(device) = list.Item(i) else { continue };
                let Some(id) = device_id(&device) else { continue };
                let (name, _) = describe(&device);
                if name.is_empty() {
                    continue;
                }
                out.push(super::SoundInput {
                    current: current.as_deref() == Some(id.as_str()),
                    id,
                    name,
                });
            }
            Ok(out)
        })
    }

    // ── How loud (the default output's meter) ──────────────────────────────

    unsafe fn render_device() -> Result<IMMDevice, String> {
        unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eConsole).map_err(no_audio) }
    }

    pub fn output_level() -> Result<super::OutputLevel, String> {
        com(|| unsafe {
            let device = render_device()?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).map_err(no_audio)?;
            let meter: IAudioMeterInformation = device.Activate(CLSCTX_ALL, None).map_err(no_audio)?;
            let (mut min_db, mut max_db, mut step) = (0f32, 0f32, 0f32);
            let _ = volume.GetVolumeRange(&mut min_db, &mut max_db, &mut step);
            // Relative to the top of the range (some devices top out above 0 dB).
            let level = volume.GetMasterVolumeLevel().map_err(no_audio)?;
            let volume_db = (level - max_db).min(0.0);
            let hardware = volume.QueryHardwareSupport().unwrap_or(0) & ENDPOINT_HARDWARE_SUPPORT_VOLUME != 0;
            Ok(super::OutputLevel {
                volume_db,
                min_db: (min_db - max_db).min(0.0),
                volume: (volume.GetMasterVolumeLevelScalar().unwrap_or(0.0) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u8,
                muted: volume.GetMute().map(|b| b.as_bool()).unwrap_or(false),
                peak: meter.GetPeakValue().unwrap_or(0.0).clamp(0.0, 1.0),
                hardware_volume: hardware,
            })
        })
    }

    pub fn set_output_volume_db(db: f32) -> Result<u8, String> {
        com(move || unsafe {
            let volume: IAudioEndpointVolume = render_device()?.Activate(CLSCTX_ALL, None).map_err(no_audio)?;
            let (mut min_db, mut max_db, mut step) = (0f32, 0f32, 0f32);
            volume.GetVolumeRange(&mut min_db, &mut max_db, &mut step).map_err(no_audio)?;
            let target = (max_db + db).clamp(min_db, max_db);
            volume.SetMasterVolumeLevel(target, std::ptr::null()).map_err(no_audio)?;
            Ok((volume.GetMasterVolumeLevelScalar().unwrap_or(0.0) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8)
        })
    }

    pub fn set_output(id: &str) -> Result<(), String> {
        let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        com(move || unsafe {
            let policy: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL).map_err(no_audio)?;
            let device = PCWSTR(wide.as_ptr());
            // The console role is what "the default device" means; the other
            // two follow, as Windows' own settings do (calls, players).
            for role in [eConsole, eMultimedia, eCommunications] {
                policy.SetDefaultEndpoint(device, role).ok().map_err(no_audio)?;
            }
            Ok(())
        })
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::process::Command;

    use super::{name_from_path, AppSound, Mixer, OutputKind, SoundOutput};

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

    pub fn mic_muted() -> Option<bool> {
        mixer().ok()?.mic_muted
    }

    /// Not looked for here: the caller mutes the whole microphone.
    pub fn app_capture_muted(_target: astra_core::call_controls::Target, _set: Option<bool>) -> Result<Option<bool>, String> {
        Ok(None)
    }

    /// `pactl info` (C locale) → the default sink's name.
    pub(super) fn parse_default_sink(info: &str) -> Option<String> {
        info.lines()
            .find_map(|l| l.trim().strip_prefix("Default Sink:"))
            .map(str::trim)
            .filter(|n| !n.is_empty() && *n != "@DEFAULT_SINK@")
            .map(str::to_string)
    }

    /// `pactl list sinks` (C locale) → the outputs, `current` the one named
    /// `default`. PulseAudio's stand-in when there is no device
    /// (`auto_null`) is not one.
    pub(super) fn parse_sinks(list: &str, default: Option<&str>) -> Vec<SoundOutput> {
        struct Sink {
            name: String,
            description: String,
            bluetooth: bool,
            form: String,
        }
        let mut sinks: Vec<Sink> = Vec::new();
        for raw in list.lines() {
            let line = raw.trim();
            if line.starts_with("Sink #") {
                sinks.push(Sink {
                    name: String::new(),
                    description: String::new(),
                    bluetooth: false,
                    form: String::new(),
                });
                continue;
            }
            let Some(s) = sinks.last_mut() else { continue };
            if let Some(n) = line.strip_prefix("Name:") {
                s.name = n.trim().to_string();
            } else if let Some(d) = line.strip_prefix("Description:") {
                s.description = d.trim().to_string();
            } else if let Some((k, v)) = line.split_once(" = ") {
                let v = v.trim().trim_matches('"').trim();
                match k.trim() {
                    "device.bus" => s.bluetooth |= v == "bluetooth",
                    "device.api" => s.bluetooth |= v.starts_with("bluez"),
                    "device.form_factor" => s.form = v.to_string(),
                    _ => {}
                }
            }
        }
        sinks
            .into_iter()
            .filter(|s| !s.name.is_empty() && s.name != "auto_null")
            .map(|s| {
                let lower = s.name.to_ascii_lowercase();
                let kind = match s.form.as_str() {
                    "headphone" | "headset" | "handset" | "hands-free" => OutputKind::Headphones,
                    "speaker" | "internal" => OutputKind::Speakers,
                    "tv" | "monitor" => OutputKind::Display,
                    _ if s.bluetooth || lower.starts_with("bluez_") => OutputKind::Headphones,
                    _ if lower.contains("hdmi") || lower.contains("displayport") => OutputKind::Display,
                    _ => OutputKind::Speakers,
                };
                SoundOutput {
                    current: default == Some(s.name.as_str()),
                    name: if s.description.is_empty() {
                        s.name.clone()
                    } else {
                        s.description
                    },
                    id: s.name,
                    kind,
                }
            })
            .collect()
    }

    pub fn outputs() -> Result<Vec<SoundOutput>, String> {
        let default = pactl(&["info"]).ok().and_then(|i| parse_default_sink(&i));
        Ok(parse_sinks(&pactl(&["list", "sinks"])?, default.as_deref()))
    }

    pub fn set_output(id: &str) -> Result<(), String> {
        // A sink's name, never an option or anything else for pactl to read.
        if id.starts_with('-') || id.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("gone".into());
        }
        pactl(&["set-default-sink", id]).map(|_| ())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::{Mixer, SoundOutput};

    pub fn available() -> bool {
        false
    }
    pub fn outputs() -> Result<Vec<SoundOutput>, String> {
        Err("unsupported".into())
    }
    pub fn set_output(_id: &str) -> Result<(), String> {
        Err("unsupported".into())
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
    pub fn mic_muted() -> Option<bool> {
        None
    }
    pub fn app_capture_muted(_target: astra_core::call_controls::Target, _set: Option<bool>) -> Result<Option<bool>, String> {
        Ok(None)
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

    #[cfg(target_os = "linux")]
    #[test]
    fn sinks_are_the_outputs() {
        let info = "Server Name: PulseAudio (on PipeWire 1.0.5)\nDefault Sink: bluez_output.AC_90_85_00_11_22.1\nDefault Source: alsa_input.pci-0000_00_1f.3.analog-stereo\n";
        let default = imp::parse_default_sink(info);
        assert_eq!(default.as_deref(), Some("bluez_output.AC_90_85_00_11_22.1"));
        assert_eq!(imp::parse_default_sink("Default Sink: @DEFAULT_SINK@\n"), None);
        let list = "Sink #50\n\tState: SUSPENDED\n\tName: alsa_output.pci-0000_00_1f.3.analog-stereo\n\tDescription: Built-in Audio Analog Stereo\n\tProperties:\n\t\tdevice.bus = \"pci\"\n\t\tdevice.form_factor = \"internal\"\nSink #51\n\tName: alsa_output.pci-0000_01_00.1.hdmi-stereo\n\tDescription: HDA NVidia Digital Stereo (HDMI)\nSink #77\n\tState: RUNNING\n\tName: bluez_output.AC_90_85_00_11_22.1\n\tDescription: AirPods Pro\n\tProperties:\n\t\tdevice.api = \"bluez5\"\n\t\tdevice.bus = \"bluetooth\"\n\t\tdevice.form_factor = \"headphone\"\nSink #0\n\tName: auto_null\n\tDescription: Dummy Output\n";
        let outs = imp::parse_sinks(list, default.as_deref());
        let seen: Vec<_> = outs.iter().map(|o| (o.name.as_str(), o.kind, o.current)).collect();
        assert_eq!(
            seen,
            vec![
                ("Built-in Audio Analog Stereo", OutputKind::Speakers, false),
                ("HDA NVidia Digital Stereo (HDMI)", OutputKind::Display, false),
                ("AirPods Pro", OutputKind::Headphones, true),
            ]
        );
        assert_eq!(outs[2].id, "bluez_output.AC_90_85_00_11_22.1");
        assert!(imp::parse_sinks("", None).is_empty());
    }

    #[test]
    fn an_empty_output_is_never_set() {
        assert_eq!(set_output("  ").unwrap_err(), "gone");
    }
}
