//! What kind of PC this is, how it is powered, and whether Windows wants quiet.
//!
//! - **Laptop or desktop**: the platform role the firmware reports
//!   (`PowerDeterminePlatformRoleEx`: mobile/slate = portable) or a real system
//!   battery (`GetPwrCapabilities`, not a short-term UPS battery).
//! - **Power**: `GetSystemPowerStatus` (plugged in, percentage, and Windows'
//!   battery/energy saver flag, `SystemStatusFlag`). Changes arrive as
//!   `SystemEvent::Power` (see `watch_system`), so nothing is polled.
//! - **Quiet**: Windows' own Do not disturb / Focus. `ToastNotificationManager`'s
//!   `NotificationMode` (Windows 11 build 23504+) says whether only priority or
//!   alarms may show; `SHQueryUserNotificationState` covers quiet time,
//!   presentations and full-screen apps on every build.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    /// Laptop, tablet or 2-in-1: runs on a battery.
    Portable,
    Desktop,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerState {
    /// 0–100, None without a battery (or while unknown).
    pub battery: Option<u8>,
    /// Running on the battery (unplugged).
    pub on_battery: bool,
    pub charging: bool,
    /// Windows' battery saver / energy saver is on.
    pub saver: bool,
}

/// Why Windows wants notifications held back right now, if it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Quiet {
    /// Do not disturb / Focus (only priority notifications, or alarms).
    DoNotDisturb,
    /// Quiet time (first hour after an upgrade, or scheduled quiet hours).
    QuietTime,
    /// A presentation (Windows presentation mode) or a full-screen app or game.
    Presenting,
}

pub use imp::{device_kind, power_state, quiet};

#[cfg(windows)]
mod imp {
    use std::sync::OnceLock;

    use windows::Win32::System::Power::{
        GetPwrCapabilities, GetSystemPowerStatus, PlatformRoleMobile, PlatformRoleSlate, PowerDeterminePlatformRoleEx,
        POWER_PLATFORM_ROLE_V2, SYSTEM_POWER_CAPABILITIES, SYSTEM_POWER_STATUS,
    };
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME, QUNS_RUNNING_D3D_FULL_SCREEN,
    };

    use super::{DeviceKind, PowerState, Quiet};

    /// Decided once: the hardware does not change while ASTRA runs.
    pub fn device_kind() -> DeviceKind {
        static KIND: OnceLock<DeviceKind> = OnceLock::new();
        *KIND.get_or_init(|| {
            // SAFETY: plain calls with out-parameters we own.
            let role = unsafe { PowerDeterminePlatformRoleEx(POWER_PLATFORM_ROLE_V2) };
            let mut caps = SYSTEM_POWER_CAPABILITIES::default();
            let battery = unsafe { GetPwrCapabilities(&mut caps) }
                && caps.SystemBatteriesPresent
                // A UPS reports a short-term battery: still a desktop.
                && !caps.BatteriesAreShortTerm;
            let kind = if role == PlatformRoleMobile || role == PlatformRoleSlate || battery {
                DeviceKind::Portable
            } else {
                DeviceKind::Desktop
            };
            tracing::info!(target: "windows", ?kind, role = role.0, battery, "device kind");
            kind
        })
    }

    pub fn power_state() -> PowerState {
        let mut s = SYSTEM_POWER_STATUS::default();
        // SAFETY: out-parameter into a struct we own.
        if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
            return PowerState::default();
        }
        // BatteryFlag 128 = no system battery; 255 = unknown. Percent 255 = unknown.
        let has_battery = s.BatteryFlag != 128 && s.BatteryFlag != 255;
        PowerState {
            battery: (has_battery && s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent),
            on_battery: has_battery && s.ACLineStatus == 0,
            charging: has_battery && s.BatteryFlag & 8 != 0,
            saver: s.SystemStatusFlag == 1,
        }
    }

    /// Windows' Do not disturb (Windows 11 build 23504+), via WinRT. None when
    /// the API is not there or does not answer (older builds).
    fn notification_mode_quiet() -> Option<bool> {
        use windows::UI::Notifications::{ToastNotificationManager, ToastNotificationMode};
        let manager = ToastNotificationManager::GetDefault().ok()?;
        let mode = manager.NotificationMode().ok()?;
        Some(mode != ToastNotificationMode::Unrestricted)
    }

    pub fn quiet() -> Option<Quiet> {
        if notification_mode_quiet() == Some(true) {
            return Some(Quiet::DoNotDisturb);
        }
        // SAFETY: returns a value; no pointers of ours are kept.
        match unsafe { SHQueryUserNotificationState() } {
            Ok(QUNS_QUIET_TIME) => Some(Quiet::QuietTime),
            // Not QUNS_BUSY: the shell also reports it for any maximised window
            // while the taskbar hides itself, which is not a request for quiet.
            Ok(QUNS_PRESENTATION_MODE | QUNS_RUNNING_D3D_FULL_SCREEN) => Some(Quiet::Presenting),
            _ => None,
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{DeviceKind, PowerState, Quiet};

    pub fn device_kind() -> DeviceKind {
        DeviceKind::Desktop
    }
    pub fn power_state() -> PowerState {
        PowerState::default()
    }
    pub fn quiet() -> Option<Quiet> {
        None
    }
}
