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

#[cfg(target_os = "linux")]
pub use imp::refresh_saver;
pub use imp::{device_kind, power_state, presentation_mode, quiet};

#[cfg(windows)]
mod imp {
    use std::sync::OnceLock;

    use windows::Win32::System::Power::{
        GetPwrCapabilities, GetSystemPowerStatus, PlatformRoleMobile, PlatformRoleSlate, PowerDeterminePlatformRoleEx,
        POWER_PLATFORM_ROLE_V2, SYSTEM_POWER_CAPABILITIES, SYSTEM_POWER_STATUS,
    };
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_APP, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME, QUNS_RUNNING_D3D_FULL_SCREEN,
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

    /// Windows' own presentation mode alone (Mobility Center's "I am giving
    /// a presentation", or an app that asked the shell for it): not a
    /// full-screen game or video (see `quiet`).
    pub fn presentation_mode() -> bool {
        // SAFETY: returns a value; no pointers of ours are kept.
        matches!(unsafe { SHQueryUserNotificationState() }, Ok(QUNS_PRESENTATION_MODE))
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
            // QUNS_APP: a full-screen Store app (a game, Movies & TV) that asked
            // the shell for quiet, the same as a full-screen Direct3D game.
            Ok(QUNS_PRESENTATION_MODE | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_APP) => Some(Quiet::Presenting),
            _ => None,
        }
    }
}

/// Linux: `/sys/class/power_supply` (the kernel's own view of batteries and
/// chargers) and power-profiles-daemon's "power-saver" profile over D-Bus.
/// Desktops have no Do not disturb ASTRA could read, so `quiet` is `None`.
#[cfg(target_os = "linux")]
mod imp {
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;
    use std::time::Duration;

    use super::{DeviceKind, PowerState, Quiet};

    const SUPPLIES: &str = "/sys/class/power_supply";

    fn read(dir: &Path, name: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(name)).ok().map(|s| s.trim().to_string())
    }

    /// System batteries (not a mouse's or a phone's: those are `scope=Device`)
    /// and whether any charger is online.
    fn supplies() -> (Vec<(u8, String)>, Option<bool>) {
        let mut batteries = Vec::new();
        let mut mains: Option<bool> = None;
        let Ok(entries) = std::fs::read_dir(SUPPLIES) else {
            return (batteries, mains);
        };
        for e in entries.flatten() {
            let dir = e.path();
            match read(&dir, "type").as_deref() {
                Some("Battery") if read(&dir, "scope").as_deref() != Some("Device") => {
                    if read(&dir, "present").as_deref() == Some("0") {
                        continue;
                    }
                    if let Some(c) = read(&dir, "capacity").and_then(|c| c.parse::<u8>().ok()) {
                        batteries.push((c.min(100), read(&dir, "status").unwrap_or_default()));
                    }
                }
                Some("Mains") | Some("USB") => {
                    let online = read(&dir, "online").as_deref() == Some("1");
                    mains = Some(mains.unwrap_or(false) || online);
                }
                _ => {}
            }
        }
        (batteries, mains)
    }

    /// Decided once: a system battery means a portable PC.
    pub fn device_kind() -> DeviceKind {
        static KIND: OnceLock<DeviceKind> = OnceLock::new();
        *KIND.get_or_init(|| {
            let kind = if supplies().0.is_empty() {
                DeviceKind::Desktop
            } else {
                DeviceKind::Portable
            };
            tracing::info!(target: "windows", ?kind, "device kind");
            kind
        })
    }

    /// power-profiles-daemon's last answer: 0 no, 1 power-saver. Asked only by
    /// the power watch thread (`refresh_saver`): a D-Bus call can take up to
    /// its timeout (and connecting, longer), and Settings and the System view
    /// read the power state on the UI thread.
    static SAVER: AtomicBool = AtomicBool::new(false);

    fn saver() -> bool {
        SAVER.load(Ordering::Relaxed)
    }

    /// Asks power-profiles-daemon again (the power watch thread, every 30 s).
    pub fn refresh_saver() {
        SAVER.store(ask_saver(), Ordering::Relaxed);
    }

    fn ask_saver() -> bool {
        use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
        let Ok(conn) = dbus::blocking::Connection::new_system() else {
            return false;
        };
        // The legacy name is still served by current versions.
        let proxy = conn.with_proxy(
            "net.hadess.PowerProfiles",
            "/net/hadess/PowerProfiles",
            Duration::from_millis(300),
        );
        proxy
            .get::<String>("net.hadess.PowerProfiles", "ActiveProfile")
            .is_ok_and(|p| p == "power-saver")
    }

    pub fn power_state() -> PowerState {
        let (batteries, mains) = supplies();
        if batteries.is_empty() {
            return PowerState {
                saver: saver(),
                ..PowerState::default()
            };
        }
        let percent = (batteries.iter().map(|(c, _)| u32::from(*c)).sum::<u32>() / batteries.len() as u32) as u8;
        let discharging = batteries.iter().any(|(_, s)| s == "Discharging");
        PowerState {
            battery: Some(percent),
            on_battery: mains.map_or(discharging, |online| !online),
            charging: batteries.iter().any(|(_, s)| s == "Charging"),
            saver: saver(),
        }
    }

    pub fn quiet() -> Option<Quiet> {
        None
    }

    pub fn presentation_mode() -> bool {
        false
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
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
    pub fn presentation_mode() -> bool {
        false
    }
}
