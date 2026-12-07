//! Whether a paired phone is in Bluetooth range now, for «Bloquear al
//! alejarte» (astra-core `proximity` decides; astra-app `proximity` asks),
//! and locking the session.
//!
//! **Windows**: the phone paired in Settings › Bluetooth (classic BR/EDR,
//! known by its address). Connected now → near. Otherwise Windows is asked
//! for its RFCOMM services *without its cache*
//! (`GetRfcommServicesWithCacheModeAsync(Uncached)`): that makes it page the
//! phone and run a service discovery (SDP), which only a phone in range
//! answers — out of range it fails (`DeviceNotConnected`) or takes too long.
//! Nothing is exchanged but that query: no pairing, no data, no connection
//! that stays. An answer that says nothing about the phone (the PC's
//! Bluetooth off, Windows refusing) is `Unknown`, never "away".
//!
//! An unpaired iPhone cannot be followed: its Bluetooth LE advertisements
//! carry no stable identifier (the address rotates every few minutes).
//!
//! **Waking the screen** («Encender la pantalla al volver», `wake_display`):
//! the screen turned off by the power plan comes back on with user input.
//! ASTRA resets the display's idle timer (`SetThreadExecutionState` with
//! `ES_DISPLAY_REQUIRED`, which Microsoft documents as "Forces the display
//! to be on by resetting the display idle timer") and sends a mouse movement
//! of zero pixels (`SendInput`): no key, no click, the pointer does not move,
//! nothing is typed into the lock screen. The first alone does not turn on a
//! screen that is already off on every PC (it is meant to keep one on); the
//! second is input as the mouse gives it. While the PC is locked the input
//! desktop is Windows' sign-in desktop, where input sent from the user's
//! desktop may be ignored without an error (Microsoft's support blog,
//! "SendInput doesn't work but it doesn't return an error"): what works is
//! to be checked on each PC. Never unlocks: Windows does not let an app
//! sign the user in (only a credential provider, a sign-in component Windows
//! loads itself, takes part in signing in), and ASTRA touches no PIN or
//! password. On PCs with Modern Standby the system may sleep when the screen
//! turns off, and then ASTRA does not run until something wakes it.
//!
//! Elsewhere: `Unknown` (not done), and no lock.

use std::time::Duration;

use astra_core::proximity::Seen;

/// Whether the paired device with this address answers within `limit`.
/// Blocks (up to about twice `limit`): call it off the UI threads.
pub fn check(address: u64, limit: Duration) -> Seen {
    imp::check(address, limit)
}

/// Whether this system can look for the phone at all.
pub fn supported() -> bool {
    cfg!(windows)
}

/// Locks the session now (Win+L). Fails off Windows.
pub fn lock_session() -> Result<(), String> {
    imp::lock_session()
}

/// Turns the screen on if it went off (see the module's notes): never a
/// key, never a click, never unlocks. Fails off Windows.
pub fn wake_display() -> Result<(), String> {
    imp::wake_display()
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use astra_core::proximity::Seen;
    use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice, BluetoothError};
    use windows::Win32::Foundation::E_ABORT;
    use windows::Win32::System::Shutdown::LockWorkStation;

    use crate::winrt::join_within;

    pub fn check(address: u64, limit: Duration) -> Seen {
        // No device object (not paired, no Bluetooth at all): nothing to tell.
        let device = match BluetoothDevice::FromBluetoothAddressAsync(address).and_then(|op| join_within(op, limit)) {
            Ok(d) => d,
            Err(_) => return Seen::Unknown,
        };
        let seen = ask(&device, limit);
        // Lets Windows drop the link it made for the query.
        let _ = device.Close();
        seen
    }

    fn ask(device: &BluetoothDevice, limit: Duration) -> Seen {
        if device.ConnectionStatus().ok() == Some(BluetoothConnectionStatus::Connected) {
            return Seen::Near;
        }
        let services = match device
            .GetRfcommServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .and_then(|op| join_within(op, limit))
        {
            Ok(r) => r,
            // Past the deadline (cancelled): it did not answer in time.
            Err(e) if e.code() == E_ABORT => return Seen::Away,
            Err(_) => return Seen::Unknown,
        };
        match services.Error() {
            Ok(BluetoothError::Success) => Seen::Near,
            Ok(BluetoothError::DeviceNotConnected) => Seen::Away,
            // OtherError is what a page that times out gives on some adapters.
            Ok(BluetoothError::OtherError) => Seen::Away,
            // RadioNotAvailable, DisabledByUser, DisabledByPolicy, ConsentRequired…
            _ => Seen::Unknown,
        }
    }

    pub fn lock_session() -> Result<(), String> {
        // SAFETY: no arguments; asks Windows to show the lock screen.
        unsafe { LockWorkStation() }.map_err(|e| e.message())
    }

    pub fn wake_display() -> Result<(), String> {
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_DISPLAY_REQUIRED};
        use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT};
        // SAFETY: a flag only; without ES_CONTINUOUS it resets the display's
        // idle timer once and keeps nothing on.
        let timer = unsafe { SetThreadExecutionState(ES_DISPLAY_REQUIRED) };
        // A movement of zero pixels: input, with nothing moved or pressed.
        let still = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        // SAFETY: one well-formed INPUT, its size as Windows asks.
        let sent = unsafe { SendInput(&[still], std::mem::size_of::<INPUT>() as i32) };
        if timer.0 == 0 && sent == 0 {
            return Err(windows::core::Error::from_thread().message());
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::time::Duration;

    use astra_core::proximity::Seen;

    pub fn check(_address: u64, _limit: Duration) -> Seen {
        Seen::Unknown
    }

    pub fn lock_session() -> Result<(), String> {
        Err("unsupported".into())
    }

    pub fn wake_display() -> Result<(), String> {
        Err("unsupported".into())
    }
}
