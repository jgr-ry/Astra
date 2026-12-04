//! ASTRA's volume alert instead of Windows' own (Settings › Drop › Quick
//! alerts, off unless chosen).
//!
//! Windows has no setting or API to turn off its volume pop-up. Hiding its
//! window (the old "HideVolumeOSD" trick, which looks for the Windows 10
//! flyout's window) is not something Windows 11 22H2 and later can be relied
//! on for: the pop-up was redone there and the trick is undocumented either
//! way. What does work everywhere is the way AutoHotkey remaps a key: a
//! low-level keyboard hook (`WH_KEYBOARD_LL`) that takes the three volume
//! keys before Windows does, so Windows never sees them (no pop-up), and sets
//! the volume itself through Core Audio (`IAudioEndpointVolume`) in Windows'
//! own steps of 2 %. ASTRA's quick alert then shows the change, as for any
//! other one.
//!
//! **Only the three volume keys.** The hook looks at the virtual-key code of
//! each key and nothing else; any key that is not Volume up, Volume down or
//! Mute is handed on at once, untouched and unrecorded (`key_of` is the whole
//! test). Play/pause, next and previous are not among them and keep working.
//! The hook does almost nothing on the keyboard's path (a hand-off to a
//! channel), well inside Windows' `LowLevelHooksTimeout`, and is removed when
//! the switch goes off or ASTRA quits.

/// One of the three keys taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeKey {
    Up,
    Down,
    Mute,
}

/// `VK_VOLUME_MUTE`, `VK_VOLUME_DOWN`, `VK_VOLUME_UP`.
pub const VK_VOLUME_MUTE: u32 = 0xAD;
pub const VK_VOLUME_DOWN: u32 = 0xAE;
pub const VK_VOLUME_UP: u32 = 0xAF;

/// Windows' own step for the volume keys: 2 (of 100).
pub const STEP: u8 = 2;

/// While set, the hook hands the volume keys on to Windows (its own pop-up
/// shows) even though they are taken: ASTRA's alert would not show right now
/// (ASTRA's Do not disturb), and a volume change must never go without any
/// sign. A full-screen app in front is no reason: ASTRA's alert shows over
/// it, as Windows' pop-up does. The app keeps it up to date.
static HAND_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether Windows gets the volume keys back for now (see `HAND_ON`).
pub fn hand_on(on: bool) {
    HAND_ON.store(on, std::sync::atomic::Ordering::Relaxed);
}

#[cfg_attr(not(windows), allow(dead_code))]
fn handing_on() -> bool {
    HAND_ON.load(std::sync::atomic::Ordering::Relaxed)
}

/// What the hook does with one of the three keys: a press is kept (ASTRA
/// sets the volume) unless it is handed on; a release goes the same way its
/// press went, so Windows never sees half a key press — nor misses the
/// release of a press it got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Keep,
    HandOn,
}

/// The hook's decision for one event of `key`: `down` (a press or its
/// repeat) or not (the release); `pass` whether the keys go to Windows now;
/// `downs` remembers, per key, whether its last press was handed on.
pub fn verdict(key: VolumeKey, down: bool, pass: bool, downs: &[std::sync::atomic::AtomicBool; 3]) -> Verdict {
    use std::sync::atomic::Ordering;
    let slot = &downs[key as usize];
    if down {
        slot.store(pass, Ordering::Relaxed);
        if pass {
            Verdict::HandOn
        } else {
            Verdict::Keep
        }
    } else if slot.load(Ordering::Relaxed) {
        Verdict::HandOn
    } else {
        Verdict::Keep
    }
}

/// The only keys the hook keeps; every other key returns `None` and goes on
/// to Windows and the apps as if ASTRA were not there.
pub fn key_of(vk: u32) -> Option<VolumeKey> {
    match vk {
        VK_VOLUME_UP => Some(VolumeKey::Up),
        VK_VOLUME_DOWN => Some(VolumeKey::Down),
        VK_VOLUME_MUTE => Some(VolumeKey::Mute),
        _ => None,
    }
}

/// What a key press does to the output: the new volume (0–100) and whether
/// it is muted after, from the volume (0–100) and mute before — as Windows
/// does it: up and down move by `STEP` and unmute, Mute switches.
pub fn after(volume: u8, muted: bool, key: VolumeKey) -> (u8, bool) {
    let volume = volume.min(100);
    match key {
        VolumeKey::Up => (volume.saturating_add(STEP).min(100), false),
        VolumeKey::Down => (volume.saturating_sub(STEP), false),
        VolumeKey::Mute => (volume, !muted),
    }
}

/// The volume keys taken while this lives; dropping it hands them back to
/// Windows (the hook is removed and its threads end).
pub struct VolumeKeys(#[allow(dead_code)] imp::Taken);

/// Takes the three volume keys (Windows); `None` where that cannot be done
/// (another system, or Windows refused the hook): Windows' own pop-up stays.
pub fn take() -> Option<VolumeKeys> {
    imp::take().map(VolumeKeys)
}

#[cfg(windows)]
mod imp {
    use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
    use std::thread::JoinHandle;

    use parking_lot::Mutex;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION,
        KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
    };

    use std::sync::atomic::AtomicBool;

    use super::{after, handing_on, key_of, verdict, Verdict, VolumeKey};

    /// Where the hook hands a key press while the keys are taken; `None`
    /// otherwise (then the hook, if still there for a moment, passes every
    /// key on).
    static SINK: Mutex<Option<SyncSender<VolumeKey>>> = Mutex::new(None);
    /// Per key (up, down, mute): whether its last press went on to Windows.
    static DOWNS: [AtomicBool; 3] = [AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false)];

    /// Runs for every key on the PC while the keys are taken: it must be
    /// quick (Windows drops a hook that is slow) and leaves alone every key
    /// that is not one of the three volume keys.
    unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, `lparam` points to a
            // KBDLLHOOKSTRUCT valid for this call; only its key code is read.
            let vk = unsafe { (*(lparam.0 as *const KBDLLHOOKSTRUCT)).vkCode };
            if let Some(key) = key_of(vk) {
                // Never waits: if the sink is being changed, the key goes on.
                let sink: Option<SyncSender<VolumeKey>> = SINK.try_lock().and_then(|s| s.clone());
                let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                // Handed on while ASTRA's alert would not show (and with no
                // sink); a release goes where its press went.
                let pass = sink.is_none() || handing_on();
                if verdict(key, down, pass, &DOWNS) == Verdict::Keep {
                    let Some(sink) = sink else { return LRESULT(1) };
                    if !down {
                        return LRESULT(1);
                    }
                    match sink.try_send(key) {
                        // Handled, or too many presses queued (a key held down):
                        // that one is dropped, Windows still never sees it.
                        Ok(()) | Err(TrySendError::Full(_)) => return LRESULT(1),
                        Err(TrySendError::Disconnected(_)) => {}
                    }
                }
            }
        }
        // SAFETY: passing the key on, as every hook must.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    /// Sets the default output's volume as each press asks, on a thread with
    /// COM of its own (Core Audio is never called from the hook).
    fn apply(rx: Receiver<VolumeKey>) {
        // SAFETY: COM is set up and released on this thread only.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        while let Ok(key) = rx.recv() {
            // The default device is looked up each time: it can change.
            // SAFETY: COM calls on this thread's apartment.
            let r = unsafe {
                (|| -> windows::core::Result<()> {
                    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                    let volume: IAudioEndpointVolume = devices
                        .GetDefaultAudioEndpoint(eRender, eConsole)?
                        .Activate(CLSCTX_ALL, None)?;
                    let level = (volume.GetMasterVolumeLevelScalar()? * 100.0).round().clamp(0.0, 100.0) as u8;
                    let muted = volume.GetMute()?.as_bool();
                    let (next, mute) = after(level, muted, key);
                    if next != level {
                        volume.SetMasterVolumeLevelScalar(f32::from(next) / 100.0, std::ptr::null())?;
                    }
                    if mute != muted {
                        volume.SetMute(mute, std::ptr::null())?;
                    }
                    Ok(())
                })()
            };
            if let Err(e) = r {
                tracing::debug!(target: "core", error = %e, "volume key: no output device to change");
            }
        }
        if com {
            // SAFETY: matches the CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
    }

    pub struct Taken {
        thread_id: u32,
        hook_thread: Option<JoinHandle<()>>,
    }

    impl Drop for Taken {
        fn drop(&mut self) {
            // First the sink: from now on every key goes on to Windows, and
            // the volume thread ends once it has nothing left to do.
            SINK.lock().take();
            // SAFETY: a thread message to the hook's own thread; it unhooks and ends.
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if let Some(t) = self.hook_thread.take() {
                let _ = t.join();
            }
        }
    }

    pub fn take() -> Option<Taken> {
        let mut sink = SINK.lock();
        if sink.is_some() {
            return None;
        }
        // A few presses at most wait (a key held down repeats ~30 times a second).
        let (tx, rx) = sync_channel::<VolumeKey>(8);
        std::thread::Builder::new()
            .name("astra-volume-keys".into())
            .spawn(move || apply(rx))
            .ok()?;
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Option<u32>>();
        let hook_thread = std::thread::Builder::new()
            .name("astra-volume-hook".into())
            .spawn(move || {
                // SAFETY: the hook is set and removed on this thread, which
                // runs the message loop a low-level hook needs.
                unsafe {
                    let mut msg = MSG::default();
                    // This thread's message queue, before anyone posts to it.
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    let module = GetModuleHandleW(None).ok();
                    let Ok(hhook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module.map(Into::into), 0) else {
                        let _ = ready_tx.send(None);
                        return;
                    };
                    let _ = ready_tx.send(Some(GetCurrentThreadId()));
                    // Until WM_QUIT (0) or an error (-1).
                    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
                    let _ = UnhookWindowsHookEx(hhook);
                }
            })
            .ok()?;
        match ready_rx.recv() {
            Ok(Some(thread_id)) => {
                *sink = Some(tx);
                tracing::info!(target: "core", "volume keys: ASTRA's alert instead of Windows' pop-up");
                Some(Taken {
                    thread_id,
                    hook_thread: Some(hook_thread),
                })
            }
            _ => {
                let _ = hook_thread.join();
                tracing::warn!(target: "core", "volume keys: Windows refused the keyboard hook; its own pop-up stays");
                None
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Taken;

    pub fn take() -> Option<Taken> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_three_volume_keys_are_taken() {
        assert_eq!(key_of(VK_VOLUME_UP), Some(VolumeKey::Up));
        assert_eq!(key_of(VK_VOLUME_DOWN), Some(VolumeKey::Down));
        assert_eq!(key_of(VK_VOLUME_MUTE), Some(VolumeKey::Mute));
        // Every other key goes on untouched: letters, Enter, media keys
        // (next 0xB0, previous 0xB1, stop 0xB2, play/pause 0xB3), anything.
        for vk in (0u32..=0xFF).filter(|vk| !(0xAD..=0xAF).contains(vk)) {
            assert_eq!(key_of(vk), None, "{vk:#x}");
        }
    }

    #[test]
    fn a_release_goes_where_its_press_went() {
        use std::sync::atomic::AtomicBool;
        let downs = [AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false)];
        // Taken: press and release stay with ASTRA.
        assert_eq!(verdict(VolumeKey::Up, true, false, &downs), Verdict::Keep);
        assert_eq!(verdict(VolumeKey::Up, false, false, &downs), Verdict::Keep);
        // Do not disturb (or a game) starts while the key is held: its
        // release is still ASTRA's, so Windows sees no release without a press.
        assert_eq!(verdict(VolumeKey::Down, true, false, &downs), Verdict::Keep);
        assert_eq!(verdict(VolumeKey::Down, false, true, &downs), Verdict::Keep);
        // Handed on: Windows gets the press (its pop-up shows) and its release,
        // even if the keys are ASTRA's again by then.
        assert_eq!(verdict(VolumeKey::Mute, true, true, &downs), Verdict::HandOn);
        assert_eq!(verdict(VolumeKey::Mute, false, false, &downs), Verdict::HandOn);
        // Each key on its own.
        assert_eq!(verdict(VolumeKey::Up, true, true, &downs), Verdict::HandOn);
        assert_eq!(verdict(VolumeKey::Down, false, false, &downs), Verdict::Keep);
    }

    #[test]
    fn keys_step_like_windows() {
        assert_eq!(after(40, false, VolumeKey::Up), (42, false));
        assert_eq!(after(40, false, VolumeKey::Down), (38, false));
        assert_eq!(after(99, false, VolumeKey::Up), (100, false));
        assert_eq!(after(100, false, VolumeKey::Up), (100, false));
        assert_eq!(after(1, false, VolumeKey::Down), (0, false));
        assert_eq!(after(0, false, VolumeKey::Down), (0, false));
        // Up or down while muted: unmuted, as Windows does.
        assert_eq!(after(30, true, VolumeKey::Up), (32, false));
        assert_eq!(after(30, true, VolumeKey::Down), (28, false));
        // Mute switches and leaves the level alone.
        assert_eq!(after(30, false, VolumeKey::Mute), (30, true));
        assert_eq!(after(30, true, VolumeKey::Mute), (30, false));
    }
}
