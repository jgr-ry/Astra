//! A snapshot of the machine: CPU, memory, battery, system disk. Read on demand
//! (the panel asks once a second while the System view is open), never polled
//! in the background.

use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemSample {
    /// 0–100 since the previous sample (None on the first one).
    pub cpu: Option<f32>,
    pub memory_used: u64,
    pub memory_total: u64,
    /// None on a desktop without a battery.
    pub battery: Option<u8>,
    pub charging: bool,
    pub disk_free: u64,
    pub disk_total: u64,
}

pub use imp::{power, sample};

#[cfg(windows)]
mod imp {
    use std::sync::Mutex;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetSystemTimes;

    use super::SystemSample;

    /// (idle, kernel, user) CPU times at the previous sample.
    static LAST: Mutex<Option<(u64, u64, u64)>> = Mutex::new(None);

    fn ticks(t: FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }

    /// Battery percentage (None without a battery) and whether it is charging.
    pub fn power() -> (Option<u8>, bool) {
        let mut power = SYSTEM_POWER_STATUS::default();
        // SAFETY: out-parameter into a struct we own.
        if unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.BatteryFlag & 128 == 0 && power.BatteryLifePercent <= 100
        {
            (Some(power.BatteryLifePercent), power.ACLineStatus == 1)
        } else {
            (None, false)
        }
    }

    pub fn sample() -> SystemSample {
        let mut out = SystemSample::default();
        // SAFETY: plain out-parameter calls into structs we own.
        unsafe {
            let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
                let now = (ticks(idle), ticks(kernel), ticks(user));
                let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
                if let Some((i0, k0, u0)) = *last {
                    // Kernel time includes idle time.
                    let total = now.1.saturating_sub(k0) + now.2.saturating_sub(u0);
                    let busy = total.saturating_sub(now.0.saturating_sub(i0));
                    if total > 0 {
                        out.cpu = Some((busy as f64 * 100.0 / total as f64) as f32);
                    }
                }
                *last = Some(now);
            }
            let mut mem = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut mem).is_ok() {
                out.memory_total = mem.ullTotalPhys;
                out.memory_used = mem.ullTotalPhys - mem.ullAvailPhys;
            }
            // BatteryFlag 128: no system battery; percent 255: unknown.
            (out.battery, out.charging) = power();
            // The drive Windows lives on, which is not always C:.
            let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            let root: Vec<u16> = format!("{drive}\\").encode_utf16().chain(Some(0)).collect();
            let (mut free, mut total) = (0u64, 0u64);
            if GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), Some(&mut free), Some(&mut total), None).is_ok() {
                out.disk_free = free;
                out.disk_total = total;
            }
        }
        out
    }
}

#[cfg(not(windows))]
mod imp {
    use super::SystemSample;
    pub fn sample() -> SystemSample {
        SystemSample::default()
    }
    pub fn power() -> (Option<u8>, bool) {
        (None, false)
    }
}
