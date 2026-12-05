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
}
