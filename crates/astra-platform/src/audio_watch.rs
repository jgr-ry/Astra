//! Changes to the sound devices, as they happen (M-6, the quick alerts): the
//! default output's volume or mute, the default microphone muted or unmuted,
//! and a Bluetooth audio device connecting or disconnecting.
//!
//! - **Windows**: Core Audio's own notifications — an `IMMNotificationClient`
//!   on the device enumerator (default device changed, a device's state
//!   changed) and an `IAudioEndpointVolumeCallback` on the default output and
//!   input, registered again when the default changes. Nothing is polled: a
//!   thread of its own (COM multithreaded) sleeps on a channel until Windows
//!   calls. A Bluetooth endpoint is one whose enumerator is `BTHENUM` (or
//!   Bluetooth LE's `BTHLEDevice`); only output endpoints count, so a headset
//!   is said once and not again for its microphone.
//! - **Linux**: `pactl subscribe` (PulseAudio or PipeWire's pulse server), a
//!   child process killed when the watch stops; the volume is read again on
//!   each change of a sink or source (bursts read once), and a `bluez_card`
//!   appearing or going is a Bluetooth device.
//!
//! Nothing here is shown or sent anywhere: the app decides (crates/astra-app
//! quick.rs).

use std::time::{Duration, Instant};

/// One change worth a quick alert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoundChange {
    /// The default output's volume (0–100) or mute changed.
    Volume { volume: u8, muted: bool },
    /// The default microphone was muted or unmuted.
    Mic { muted: bool },
    /// A Bluetooth audio device connected or disconnected.
    Bluetooth { name: String, connected: bool },
}

/// Listening; dropping it stops (the thread ends, the child is killed).
pub struct SoundWatch {
    _imp: imp::Watch,
}

/// Starts listening (None: no sound devices to listen to here).
pub fn watch(on: impl Fn(SoundChange) + Send + Sync + 'static) -> Option<SoundWatch> {
    imp::start(Box::new(on)).map(|w| SoundWatch { _imp: w })
}

type Sink = Box<dyn Fn(SoundChange) + Send + Sync>;

/// The same device said twice within this long is said once (a headset's
/// two endpoints, a device that flickers while it pairs).
const SAME_DEVICE: Duration = Duration::from_secs(4);

/// What was last known, so only real changes are passed on.
#[derive(Default)]
pub(crate) struct Tracker {
    out: Option<(u8, bool)>,
    mic: Option<bool>,
    devices: Vec<(String, bool, Instant)>,
}

impl Tracker {
    /// The level as it is now, with nothing to say (start, a new default device).
    pub(crate) fn seed_out(&mut self, volume: u8, muted: bool) {
        self.out = Some((volume.min(100), muted));
    }

    pub(crate) fn seed_mic(&mut self, muted: Option<bool>) {
        self.mic = muted;
    }

    pub(crate) fn out(&mut self, volume: u8, muted: bool) -> Option<SoundChange> {
        let now = (volume.min(100), muted);
        if self.out == Some(now) {
            return None;
        }
        self.out = Some(now);
        Some(SoundChange::Volume { volume: now.0, muted })
    }

    pub(crate) fn mic(&mut self, muted: bool) -> Option<SoundChange> {
        if self.mic == Some(muted) {
            return None;
        }
        // The first reading of a microphone just plugged in is no change.
        let first = self.mic.is_none();
        self.mic = Some(muted);
        (!first).then_some(SoundChange::Mic { muted })
    }

    pub(crate) fn device(&mut self, name: &str, connected: bool, at: Instant) -> Option<SoundChange> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        self.devices
            .retain(|(_, _, t)| at.saturating_duration_since(*t) < SAME_DEVICE);
        if self.devices.iter().any(|(n, c, _)| n == name && *c == connected) {
            return None;
        }
        self.devices.retain(|(n, _, _)| n != name);
        self.devices.push((name.to_string(), connected, at));
        Some(SoundChange::Bluetooth {
            name: name.to_string(),
            connected,
        })
    }
}

/// The name a person knows a device by: "Auriculares (AirPods Pro)" → the
/// part in brackets when Windows wraps it so (its endpoint's name), else all.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn device_name(endpoint: &str) -> String {
    let s = endpoint.trim();
    // The bracket that closes at the end, matched from there: the endpoint's
    // own name may carry brackets too ("Auriculares (estéreo) (AirPods)"),
    // and so may the device's ("Altavoces (Realtek(R) Audio)").
    if let Some(body) = s.strip_suffix(')') {
        let mut depth = 0usize;
        for (i, c) in body.char_indices().rev() {
            match c {
                ')' => depth += 1,
                '(' if depth > 0 => depth -= 1,
                '(' => {
                    let inner = body[i + 1..].trim();
                    if !inner.is_empty() {
                        return inner.to_string();
                    }
                    break;
                }
                _ => {}
            }
        }
    }
    s.to_string()
}

/// A Bluetooth endpoint, from its device's enumerator ("BTHENUM", "BTHLEDevice").
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn bluetooth_enumerator(name: &str) -> bool {
    let n = name.trim().to_ascii_uppercase();
    n == "BTHENUM" || n.starts_with("BTHLE")
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::time::Instant;

    use windows::core::{implement, Interface, PCWSTR, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::{
        PKEY_DeviceInterface_FriendlyName, PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName,
    };
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::Endpoints::{
        IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
    };
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eRender, EDataFlow, ERole, IMMDeviceEnumerator, IMMEndpoint, IMMNotificationClient,
        IMMNotificationClient_Impl, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE,
        DEVICE_STATE_NOTPRESENT, DEVICE_STATE_UNPLUGGED,
    };
    use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };

    use super::{bluetooth_enumerator, device_name, Sink, Tracker};

    enum Msg {
        Level { capture: bool, volume: f32, muted: bool },
        Default { capture: bool },
        State { id: String, state: DEVICE_STATE },
        Stop,
    }

    pub struct Watch {
        tx: Sender<Msg>,
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            let _ = self.tx.send(Msg::Stop);
        }
    }

    #[implement(IMMNotificationClient)]
    struct Devices {
        tx: Sender<Msg>,
    }

    impl IMMNotificationClient_Impl for Devices_Impl {
        fn OnDeviceStateChanged(&self, id: &PCWSTR, state: DEVICE_STATE) -> windows::core::Result<()> {
            if let Some(id) = unsafe { text(*id) } {
                let _ = self.tx.send(Msg::State { id, state });
            }
            Ok(())
        }
        fn OnDeviceAdded(&self, id: &PCWSTR) -> windows::core::Result<()> {
            // A device paired for the first time: said once it is active.
            if let Some(id) = unsafe { text(*id) } {
                let _ = self.tx.send(Msg::State {
                    id,
                    state: DEVICE_STATE(0),
                });
            }
            Ok(())
        }
        fn OnDeviceRemoved(&self, _id: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _id: &PCWSTR) -> windows::core::Result<()> {
            if role == eConsole {
                let _ = self.tx.send(Msg::Default {
                    capture: flow == eCapture,
                });
            }
            Ok(())
        }
        fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &PROPERTYKEY) -> windows::core::Result<()> {
            Ok(())
        }
    }

    #[implement(IAudioEndpointVolumeCallback)]
    struct Level {
        tx: Sender<Msg>,
        capture: bool,
    }

    impl IAudioEndpointVolumeCallback_Impl for Level_Impl {
        fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
            // SAFETY: Windows passes valid data for the length of the call; read, not kept.
            if let Some(d) = unsafe { data.as_ref() } {
                let _ = self.tx.send(Msg::Level {
                    capture: self.capture,
                    volume: d.fMasterVolume,
                    muted: d.bMuted.as_bool(),
                });
            }
            Ok(())
        }
    }

    unsafe fn text(p: PCWSTR) -> Option<String> {
        if p.is_null() {
            return None;
        }
        unsafe { p.to_string() }.ok().filter(|s| !s.is_empty())
    }

    /// One endpoint's volume with our callback on it.
    struct Listening {
        volume: IAudioEndpointVolume,
        callback: IAudioEndpointVolumeCallback,
    }

    impl Listening {
        fn stop(self) {
            // SAFETY: the callback was registered on this endpoint.
            let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.callback) };
        }
    }

    /// Listens to the default endpoint's volume (output or microphone), and
    /// tells the tracker where it is now.
    unsafe fn listen(e: &IMMDeviceEnumerator, tx: &Sender<Msg>, capture: bool, tracker: &mut Tracker) -> Option<Listening> {
        unsafe {
            let flow = if capture { eCapture } else { eRender };
            let Ok(device) = e.GetDefaultAudioEndpoint(flow, eConsole) else {
                if capture {
                    tracker.seed_mic(None);
                }
                return None;
            };
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            let muted = volume.GetMute().map(|b| b.as_bool()).ok();
            if capture {
                tracker.seed_mic(muted);
            } else if let Ok(level) = volume.GetMasterVolumeLevelScalar() {
                tracker.seed_out(percent(level), muted.unwrap_or(false));
            }
            let callback: IAudioEndpointVolumeCallback = Level { tx: tx.clone(), capture }.into();
            volume.RegisterControlChangeNotify(&callback).ok()?;
            Some(Listening { volume, callback })
        }
    }

    fn percent(level: f32) -> u8 {
        (level.clamp(0.0, 1.0) * 100.0).round() as u8
    }

    unsafe fn property(store: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
        unsafe {
            let mut v = store.GetValue(key).ok()?;
            let s = PropVariantToStringAlloc(&v).ok();
            let _ = PropVariantClear(&mut v);
            let p: PWSTR = s?;
            let out = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const c_void));
            out.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        }
    }

    /// A Bluetooth output device came or went: its name and whether it is
    /// connected now (None: not one, or not a change to tell).
    unsafe fn bluetooth(e: &IMMDeviceEnumerator, id: &str, state: DEVICE_STATE) -> Option<(String, bool)> {
        unsafe {
            let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
            let device = e.GetDevice(PCWSTR(wide.as_ptr())).ok()?;
            let state = if state.0 == 0 { device.GetState().ok()? } else { state };
            let connected = if state == DEVICE_STATE_ACTIVE {
                true
            } else if state.0 & (DEVICE_STATE_NOTPRESENT.0 | DEVICE_STATE_UNPLUGGED.0) != 0 {
                false
            } else {
                return None;
            };
            if device.cast::<IMMEndpoint>().ok()?.GetDataFlow().ok()? != eRender {
                return None;
            }
            let store = device.OpenPropertyStore(STGM_READ).ok()?;
            if !bluetooth_enumerator(&property(&store, &PKEY_Device_EnumeratorName)?) {
                return None;
            }
            let name = property(&store, &PKEY_DeviceInterface_FriendlyName)
                .or_else(|| property(&store, &PKEY_Device_FriendlyName).map(|n| device_name(&n)))?;
            Some((name, connected))
        }
    }

    fn run(rx: Receiver<Msg>, tx: Sender<Msg>, on: Sink, ready: Sender<bool>) {
        // SAFETY: COM is initialised and released on this thread only.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let enumerator: Option<IMMDeviceEnumerator> = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
        let Some(e) = enumerator else {
            let _ = ready.send(false);
            if com {
                unsafe { CoUninitialize() };
            }
            return;
        };
        let mut tracker = Tracker::default();
        let devices: IMMNotificationClient = Devices { tx: tx.clone() }.into();
        let registered = unsafe { e.RegisterEndpointNotificationCallback(&devices) }.is_ok();
        let mut out = unsafe { listen(&e, &tx, false, &mut tracker) };
        let mut mic = unsafe { listen(&e, &tx, true, &mut tracker) };
        let _ = ready.send(true);
        tracing::info!(target: "platform", registered, output = out.is_some(), mic = mic.is_some(), "listening to the sound devices");
        // The callbacks hold senders too: the loop ends on Stop (the watch dropped).
        while let Ok(msg) = rx.recv() {
            match msg {
                Msg::Stop => break,
                Msg::Level {
                    capture: false,
                    volume,
                    muted,
                } => {
                    if let Some(c) = tracker.out(percent(volume), muted) {
                        on(c);
                    }
                }
                Msg::Level {
                    capture: true, muted, ..
                } => {
                    if let Some(c) = tracker.mic(muted) {
                        on(c);
                    }
                }
                Msg::Default { capture } => {
                    // Another device is the default now: its volume is listened to.
                    let slot = if capture { &mut mic } else { &mut out };
                    if let Some(l) = slot.take() {
                        l.stop();
                    }
                    *slot = unsafe { listen(&e, &tx, capture, &mut tracker) };
                }
                Msg::State { id, state } => {
                    if let Some((name, connected)) = unsafe { bluetooth(&e, &id, state) } {
                        if let Some(c) = tracker.device(&name, connected, Instant::now()) {
                            on(c);
                        }
                    }
                }
            }
        }
        for l in [out.take(), mic.take()].into_iter().flatten() {
            l.stop();
        }
        if registered {
            let _ = unsafe { e.UnregisterEndpointNotificationCallback(&devices) };
        }
        drop(devices);
        drop(e);
        if com {
            unsafe { CoUninitialize() };
        }
        tracing::info!(target: "platform", "stopped listening to the sound devices");
    }

    pub fn start(on: Sink) -> Option<Watch> {
        let (tx, rx) = channel();
        let (ready_tx, ready_rx) = channel();
        let inner = tx.clone();
        std::thread::Builder::new()
            .name("astra-audio-watch".into())
            .spawn(move || run(rx, inner, on, ready_tx))
            .ok()?;
        ready_rx.recv().ok()?.then_some(Watch { tx })
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::collections::BTreeMap;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::{Sink, Tracker};

    /// Changes in a burst (a slider dragged) read once, this long after the first.
    const BURST: Duration = Duration::from_millis(80);

    pub struct Watch {
        child: Arc<Mutex<Option<Child>>>,
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            if let Some(mut c) = self.child.lock().ok().and_then(|mut g| g.take()) {
                let _ = c.kill();
                crate::reap(c);
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Event {
        Sink,
        Source,
        CardNew(u32),
        CardRemove(u32),
        Server,
    }

    /// One line of `pactl subscribe` (C locale): "Event 'change' on sink #0".
    pub(crate) fn parse_event(line: &str) -> Option<Event> {
        let rest = line.trim().strip_prefix("Event '")?;
        let (what, rest) = rest.split_once("' on ")?;
        let (facility, index) = rest
            .split_once(" #")
            .map_or((rest.trim(), None), |(f, i)| (f.trim(), i.trim().parse::<u32>().ok()));
        match (what, facility) {
            ("change", "sink") => Some(Event::Sink),
            ("change", "source") => Some(Event::Source),
            // The default sink or source changed.
            ("change", "server") => Some(Event::Server),
            ("new", "card") => index.map(Event::CardNew),
            ("remove", "card") => index.map(Event::CardRemove),
            _ => None,
        }
    }

    /// `pactl list cards` → index → (name, description), Bluetooth cards only.
    pub(crate) fn parse_cards(text: &str) -> BTreeMap<u32, String> {
        let mut out = BTreeMap::new();
        let mut cur: Option<(u32, bool, Option<String>)> = None;
        let flush = |c: Option<(u32, bool, Option<String>)>, out: &mut BTreeMap<u32, String>| {
            if let Some((i, true, Some(d))) = c {
                out.insert(i, d);
            }
        };
        for raw in text.lines() {
            let line = raw.trim();
            if let Some(i) = line.strip_prefix("Card #") {
                flush(cur.take(), &mut out);
                cur = i.trim().parse().ok().map(|i| (i, false, None));
                continue;
            }
            let Some(c) = cur.as_mut() else { continue };
            if let Some(n) = line.strip_prefix("Name:") {
                c.1 = n.trim().starts_with("bluez_card.");
            } else if let Some((k, v)) = line.split_once(" = ") {
                if k.trim() == "device.description" {
                    let v = v.trim().trim_matches('"').trim();
                    if !v.is_empty() {
                        c.2 = Some(v.to_string());
                    }
                }
            }
        }
        flush(cur.take(), &mut out);
        out
    }

    fn pactl(args: &[&str]) -> Option<String> {
        let (status, out) = crate::output_within(
            Command::new("pactl").env("LC_ALL", "C").args(args),
            Duration::from_secs(3),
            1 << 20,
        )?;
        status.success().then(|| String::from_utf8_lossy(&out).into_owned())
    }

    fn mic_muted() -> Option<bool> {
        pactl(&["get-source-mute", "@DEFAULT_SOURCE@"]).map(|s| s.contains("yes"))
    }

    fn cards() -> BTreeMap<u32, String> {
        pactl(&["list", "cards"]).map(|t| parse_cards(&t)).unwrap_or_default()
    }

    fn work(rx: Receiver<Event>, on: Sink) {
        let mut tracker = Tracker::default();
        if let Ok((v, m)) = crate::desktop::set_volume(None, None, None) {
            tracker.seed_out(v, m);
        }
        tracker.seed_mic(mic_muted());
        let mut known = cards();
        while let Ok(first) = rx.recv() {
            // The rest of the burst.
            let mut events = vec![first];
            let until = Instant::now() + BURST;
            loop {
                match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(e) => events.push(e),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            let server = events.contains(&Event::Server);
            if server {
                // Another default device: where it is now, with nothing to say.
                if let Ok((v, m)) = crate::desktop::set_volume(None, None, None) {
                    tracker.seed_out(v, m);
                }
                tracker.seed_mic(mic_muted());
            }
            if !server && events.contains(&Event::Sink) {
                if let Ok((v, m)) = crate::desktop::set_volume(None, None, None) {
                    if let Some(c) = tracker.out(v, m) {
                        on(c);
                    }
                }
            }
            if !server && events.contains(&Event::Source) {
                if let Some(c) = mic_muted().and_then(|m| tracker.mic(m)) {
                    on(c);
                }
            }
            let mut now_known = None;
            for e in &events {
                match *e {
                    Event::CardNew(i) => {
                        let list = now_known.get_or_insert_with(cards);
                        if let Some(name) = list.get(&i) {
                            if let Some(c) = tracker.device(name, true, Instant::now()) {
                                on(c);
                            }
                        }
                    }
                    Event::CardRemove(i) => {
                        if let Some(name) = known.get(&i) {
                            if let Some(c) = tracker.device(name, false, Instant::now()) {
                                on(c);
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(list) = now_known {
                known = list;
            } else if events.iter().any(|e| matches!(e, Event::CardRemove(_))) {
                known = cards();
            }
        }
    }

    pub fn start(on: Sink) -> Option<Watch> {
        let mut child = Command::new("pactl")
            .env("LC_ALL", "C")
            .arg("subscribe")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let out = child.stdout.take()?;
        let child = Arc::new(Mutex::new(Some(child)));
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("astra-audio-watch".into())
            .spawn(move || work(rx, on))
            .ok()?;
        let reader = child.clone();
        std::thread::Builder::new()
            .name("astra-pactl-subscribe".into())
            .spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    if let Some(e) = parse_event(&line) {
                        if tx.send(e).is_err() {
                            break;
                        }
                    }
                }
                // The sound server went away (or the watch stopped): the child is done.
                if let Some(mut c) = reader.lock().ok().and_then(|mut g| g.take()) {
                    let _ = c.kill();
                    crate::reap(c);
                }
                tracing::info!(target: "platform", "pactl subscribe ended");
            })
            .ok()?;
        Some(Watch { child })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::Sink;

    pub struct Watch;

    pub fn start(_on: Sink) -> Option<Watch> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_changes_are_told() {
        let mut t = Tracker::default();
        t.seed_out(40, false);
        assert_eq!(t.out(40, false), None, "the same level (a balance change) is no change");
        assert_eq!(
            t.out(45, false),
            Some(SoundChange::Volume {
                volume: 45,
                muted: false
            })
        );
        assert_eq!(t.out(45, true), Some(SoundChange::Volume { volume: 45, muted: true }));
        assert_eq!(
            t.out(200, true),
            Some(SoundChange::Volume {
                volume: 100,
                muted: true
            })
        );
        // The microphone: only mute, and not its first reading.
        t.seed_mic(None);
        assert_eq!(t.mic(false), None);
        assert_eq!(t.mic(true), Some(SoundChange::Mic { muted: true }));
        assert_eq!(t.mic(true), None);
    }

    #[test]
    fn a_device_is_told_once() {
        let mut t = Tracker::default();
        let at = Instant::now();
        let on = Some(SoundChange::Bluetooth {
            name: "AirPods".into(),
            connected: true,
        });
        assert_eq!(t.device("AirPods", true, at), on);
        assert_eq!(
            t.device("AirPods", true, at + Duration::from_millis(300)),
            None,
            "its second endpoint"
        );
        assert!(t.device("AirPods", false, at + Duration::from_secs(1)).is_some());
        assert!(t.device("AirPods", true, at + Duration::from_secs(10)).is_some());
        assert_eq!(t.device("  ", true, at), None);
    }

    #[test]
    fn names_and_enumerators() {
        assert_eq!(device_name("Auriculares (AirPods Pro)"), "AirPods Pro");
        assert_eq!(device_name("WH-1000XM4"), "WH-1000XM4");
        assert_eq!(device_name("()"), "()");
        assert_eq!(device_name("Auriculares (estéreo) (AirPods)"), "AirPods");
        assert_eq!(device_name("Altavoces (Realtek(R) Audio)"), "Realtek(R) Audio");
        assert_eq!(
            device_name("Headset (WH-1000XM4 Hands-Free AG Audio)"),
            "WH-1000XM4 Hands-Free AG Audio"
        );
        assert_eq!(device_name("Unbalanced)"), "Unbalanced)");
        assert!(bluetooth_enumerator("BTHENUM"));
        assert!(bluetooth_enumerator("BTHLEDevice"));
        assert!(!bluetooth_enumerator("USB"));
        assert!(!bluetooth_enumerator("HDAUDIO"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pactl_events_and_cards_are_read() {
        use imp::{parse_cards, parse_event, Event};
        assert_eq!(parse_event("Event 'change' on sink #0"), Some(Event::Sink));
        assert_eq!(parse_event("Event 'change' on source #3"), Some(Event::Source));
        assert_eq!(parse_event("Event 'change' on server"), Some(Event::Server));
        assert_eq!(parse_event("Event 'new' on card #57"), Some(Event::CardNew(57)));
        assert_eq!(parse_event("Event 'remove' on card #57"), Some(Event::CardRemove(57)));
        assert_eq!(parse_event("Event 'new' on sink-input #12"), None);
        assert_eq!(parse_event("garbage"), None);
        let cards = "Card #0\n\tName: alsa_card.pci-0000_00_1f.3\n\tProperties:\n\t\tdevice.description = \"Built-in Audio\"\nCard #57\n\tName: bluez_card.AA_BB_CC_DD_EE_FF\n\tProperties:\n\t\tdevice.description = \"AirPods Pro\"\n";
        let m = parse_cards(cards);
        assert_eq!(m.len(), 1);
        assert_eq!(m.get(&57).map(String::as_str), Some("AirPods Pro"));
    }
}
