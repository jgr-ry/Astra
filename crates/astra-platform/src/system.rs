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

/// Linux: `/proc/stat`, `/proc/meminfo`, `statvfs("/")` and the batteries
/// under `/sys`.
#[cfg(target_os = "linux")]
mod imp {
    use std::sync::Mutex;

    use super::SystemSample;

    /// (idle, total) jiffies at the previous sample.
    static LAST: Mutex<Option<(u64, u64)>> = Mutex::new(None);

    pub fn power() -> (Option<u8>, bool) {
        let p = crate::power::power_state();
        (p.battery, p.charging)
    }

    /// "cpu  user nice system idle iowait irq softirq steal …" → (idle, total).
    pub(super) fn cpu_times(stat: &str) -> Option<(u64, u64)> {
        let line = stat.lines().find(|l| l.starts_with("cpu "))?;
        let v: Vec<u64> = line.split_whitespace().skip(1).filter_map(|n| n.parse().ok()).collect();
        if v.len() < 4 {
            return None;
        }
        // Guest time is already counted in user/nice: only the first 8 fields.
        let total = v.iter().take(8).sum();
        let idle = v[3] + v.get(4).copied().unwrap_or(0);
        Some((idle, total))
    }

    /// (total, available) in bytes.
    pub(super) fn memory(meminfo: &str) -> Option<(u64, u64)> {
        let field = |name: &str| -> Option<u64> {
            let line = meminfo.lines().find(|l| l.starts_with(name))?;
            Some(line.split_whitespace().nth(1)?.parse::<u64>().ok()? * 1024)
        };
        Some((field("MemTotal:")?, field("MemAvailable:")?))
    }

    pub fn sample() -> SystemSample {
        let mut out = SystemSample::default();
        if let Some(now) = std::fs::read_to_string("/proc/stat").ok().as_deref().and_then(cpu_times) {
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((i0, t0)) = *last {
                let total = now.1.saturating_sub(t0);
                let busy = total.saturating_sub(now.0.saturating_sub(i0));
                if total > 0 {
                    out.cpu = Some((busy as f64 * 100.0 / total as f64) as f32);
                }
            }
            *last = Some(now);
        }
        if let Some((total, avail)) = std::fs::read_to_string("/proc/meminfo").ok().as_deref().and_then(memory) {
            out.memory_total = total;
            out.memory_used = total.saturating_sub(avail);
        }
        (out.battery, out.charging) = power();
        // SAFETY: statvfs fills a struct we own; the path is a valid C string.
        unsafe {
            let mut st: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c"/".as_ptr(), &mut st) == 0 {
                let unit = st.f_frsize as u64;
                out.disk_free = st.f_bavail as u64 * unit;
                out.disk_total = st.f_blocks as u64 * unit;
            }
        }
        out
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn proc_files_are_read() {
        let stat = "cpu  100 5 50 800 20 1 2 0 7 0\ncpu0 1 2 3 4\n";
        assert_eq!(super::imp::cpu_times(stat), Some((820, 978)));
        let mem = "MemTotal:       16000000 kB\nMemFree:  1 kB\nMemAvailable:    8000000 kB\n";
        assert_eq!(super::imp::memory(mem), Some((16_000_000 * 1024, 8_000_000 * 1024)));
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::SystemSample;
    pub fn sample() -> SystemSample {
        SystemSample::default()
    }
    pub fn power() -> (Option<u8>, bool) {
        (None, false)
    }
}
