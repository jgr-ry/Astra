//! «Para programar»: the processes, listening ports and exit codes the
//! developer features need, from the system's own tables — never another
//! process's memory.
//!
//! Windows: `CreateToolhelp32Snapshot` for the process list,
//! `GetExtendedTcpTable(TCP_TABLE_OWNER_PID_LISTENER)` for who listens where,
//! `QueryFullProcessImageNameW` and `NtQueryInformationProcess(
//! ProcessCommandLineInformation)` for a process's program and command line
//! (the kernel copies it out; ASTRA reads nothing of the process itself), a
//! handle opened with `SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION` to
//! learn when a build ends and `GetExitCodeProcess` for how. Only processes
//! in the user's own session (services live in session 0).
//!
//! Linux: `/proc/<pid>/{stat,cmdline,exe,cwd,fd}` and `/proc/net/tcp{,6}`,
//! for the user's own processes only. Another process's exit code is only
//! ever given to its parent (wait(2)), so an end is "unknown" here.

use astra_core::dev::servers::Bind;
use astra_core::dev::Ended;

/// One process in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    /// The program's file name, lower case ("node.exe", "cargo").
    pub name: String,
}

/// What a process is, when it is the user's and can be asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    /// The program, full path.
    pub exe: String,
    /// Its command line, argv[0] first.
    pub args: Vec<String>,
    /// The folder it runs in (Linux; Windows does not say without reading
    /// the process's memory).
    pub cwd: Option<String>,
    /// When it started, the system's own count (with the pid, one process).
    pub started: u64,
    /// The same as ms since the epoch.
    pub started_ms: u64,
}

/// A listening TCP socket and who owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listener {
    pub pid: u32,
    pub port: u16,
    pub bind: Bind,
}

pub use imp::{add_to_user_path, detail, dynamic_port_start, listeners, processes, terminate, user_path_has, Watch};

/// Whether `ip` is this PC only, every interface, or one in particular.
pub fn bind_of(ip: std::net::IpAddr) -> Bind {
    if ip.is_loopback() {
        Bind::Loopback
    } else if ip.is_unspecified() {
        Bind::Any
    } else {
        Bind::Other
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, LPARAM, WAIT_OBJECT_0, WPARAM};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, GetExitCodeProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
        WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    /// A process handle, closed when dropped.
    struct Owned(HANDLE);
    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    // SAFETY: a process handle can be used from any thread.
    unsafe impl Send for Owned {}
    unsafe impl Sync for Owned {}

    fn open(pid: u32, rights: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS) -> Option<Owned> {
        // SAFETY: plain call; the handle is owned by `Owned`.
        unsafe { OpenProcess(rights, false, pid) }.ok().map(Owned)
    }

    fn created(h: &Owned) -> Option<u64> {
        let (mut c, mut e, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: valid handle and out-params.
        unsafe { GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) }.ok()?;
        Some((u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime))
    }

    /// FILETIME (100 ns since 1601) → ms since 1970.
    fn filetime_ms(ft: u64) -> u64 {
        (ft / 10_000).saturating_sub(11_644_473_600_000)
    }

    fn session(pid: u32) -> Option<u32> {
        let mut s = 0u32;
        // SAFETY: out-param is ours.
        unsafe { ProcessIdToSessionId(pid, &mut s) }.ok().map(|_| s)
    }

    pub fn processes() -> Vec<Proc> {
        let mut out = Vec::new();
        // SAFETY: plain snapshot walk; the snapshot handle is closed before returning.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return out;
            };
            let mut e = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                    out.push(Proc {
                        pid: e.th32ProcessID,
                        ppid: e.th32ParentProcessID,
                        name: String::from_utf16_lossy(&e.szExeFile[..len]).to_ascii_lowercase(),
                    });
                    if Process32NextW(snap, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    windows_core::link!("ntdll.dll" "system" fn NtQueryInformationProcess(process: HANDLE, class: u32, info: *mut core::ffi::c_void, length: u32, returned: *mut u32) -> i32);

    /// `ProcessCommandLineInformation` (Windows 8.1+): the kernel copies the
    /// command line into our buffer as a UNICODE_STRING followed by its text.
    /// Needs only PROCESS_QUERY_LIMITED_INFORMATION. Used by Process Explorer
    /// and Chromium alike; not in the SDK's documented enum list.
    const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;
    const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;

    fn command_line(h: &Owned) -> Option<String> {
        let mut size = 4096u32;
        for _ in 0..3 {
            // u64s: the UNICODE_STRING at its start holds a pointer.
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let mut needed = 0u32;
            // SAFETY: the buffer is `size` bytes and ours.
            let status = unsafe {
                NtQueryInformationProcess(
                    h.0,
                    PROCESS_COMMAND_LINE_INFORMATION,
                    buf.as_mut_ptr().cast(),
                    size,
                    &mut needed,
                )
            };
            if status == STATUS_INFO_LENGTH_MISMATCH && needed > size && needed < 1 << 20 {
                size = needed;
                continue;
            }
            if status < 0 {
                return None;
            }
            // UNICODE_STRING { Length: u16 (bytes), MaximumLength: u16, Buffer: *const u16 }.
            let bytes = buf.as_ptr() as *const u8;
            // SAFETY: the kernel filled the header; Buffer points inside our buffer.
            unsafe {
                let len = *(bytes as *const u16) as usize / 2;
                let ptr = *(bytes.add(8) as *const *const u16);
                let start = bytes as usize;
                let end = start + size as usize;
                let p = ptr as usize;
                if ptr.is_null() || p < start || p + len * 2 > end {
                    return None;
                }
                let text = std::slice::from_raw_parts(ptr, len);
                return Some(String::from_utf16_lossy(text));
            }
        }
        None
    }

    fn image(h: &Owned) -> Option<String> {
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: the buffer is ours.
        unsafe { QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) }.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    pub fn detail(pid: u32) -> Option<Detail> {
        // SAFETY: no preconditions.
        let me = unsafe { GetCurrentProcessId() };
        if pid == 0 || pid == 4 || pid == me || session(pid)? != session(me)? {
            return None;
        }
        let h = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        let exe = image(&h)?;
        let args = command_line(&h)
            .map(|l| astra_core::dev::cmdline::split_windows(&l))
            .unwrap_or_default();
        let started = created(&h)?;
        Some(Detail {
            exe,
            args,
            cwd: None,
            started,
            started_ms: filetime_ms(started),
        })
    }

    pub fn listeners() -> Vec<Listener> {
        let mut out = Vec::new();
        for family in [2u32, 23] {
            let mut size = 0u32;
            // SAFETY: first call sizes the buffer.
            unsafe { GetExtendedTcpTable(None, &mut size, false, family, TCP_TABLE_OWNER_PID_LISTENER, 0) };
            if size == 0 || size > 16 << 20 {
                continue;
            }
            // A little room: the table may grow between the two calls.
            size += 4096;
            let mut buf = vec![0u32; (size as usize).div_ceil(4)];
            // SAFETY: the buffer is `size` bytes, u32-aligned like the table.
            let r = unsafe {
                GetExtendedTcpTable(
                    Some(buf.as_mut_ptr().cast()),
                    &mut size,
                    false,
                    family,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            if r != 0 {
                continue;
            }
            let count = buf[0] as usize;
            let rows = buf.as_ptr().wrapping_add(1) as *const u8;
            let avail = buf.len() * 4 - 4;
            if family == 2 {
                let n = count.min(avail / std::mem::size_of::<MIB_TCPROW_OWNER_PID>());
                // SAFETY: `n` rows fit in the buffer the call filled.
                let rows = unsafe { std::slice::from_raw_parts(rows as *const MIB_TCPROW_OWNER_PID, n) };
                for r in rows {
                    let ip = IpAddr::V4(Ipv4Addr::from(r.dwLocalAddr.to_ne_bytes()));
                    out.push(Listener {
                        pid: r.dwOwningPid,
                        port: u16::from_be(r.dwLocalPort as u16),
                        bind: bind_of(ip),
                    });
                }
            } else {
                let n = count.min(avail / std::mem::size_of::<MIB_TCP6ROW_OWNER_PID>());
                // SAFETY: as above.
                let rows = unsafe { std::slice::from_raw_parts(rows as *const MIB_TCP6ROW_OWNER_PID, n) };
                for r in rows {
                    let ip = IpAddr::V6(Ipv6Addr::from(r.ucLocalAddr));
                    out.push(Listener {
                        pid: r.dwOwningPid,
                        port: u16::from_be(r.dwLocalPort as u16),
                        bind: bind_of(ip),
                    });
                }
            }
        }
        out
    }

    /// Windows' range for "any free port" starts at 49152 since Vista (IANA's
    /// dynamic range; `netsh int ipv4 show dynamicport tcp`). A PC set up
    /// otherwise shows a few more ports, never fewer servers.
    pub fn dynamic_port_start() -> u16 {
        49152
    }

    /// A handle kept on a build or a server, to learn how it ended.
    pub struct Watch {
        handle: Owned,
    }

    impl Watch {
        /// Opened while the process (`pid` started at `started`) still runs.
        pub fn open(pid: u32, started: u64) -> Option<Watch> {
            let handle = open(pid, PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION)?;
            (created(&handle)? == started).then_some(Watch { handle })
        }

        pub fn ended(&self) -> Ended {
            // SAFETY: valid handle; a zero timeout only asks.
            if unsafe { WaitForSingleObject(self.handle.0, 0) } != WAIT_OBJECT_0 {
                return Ended::Running;
            }
            let mut code = 0u32;
            // SAFETY: as above.
            match unsafe { GetExitCodeProcess(self.handle.0, &mut code) } {
                Ok(()) => Ended::Exited(i64::from(code)),
                Err(_) => Ended::Unknown,
            }
        }
    }

    /// Ends the process `pid` started at `started` (never another that got
    /// its pid since), as Task Manager's "End task" does.
    pub fn terminate(pid: u32, started: u64) -> bool {
        let Some(h) = open(pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION) else {
            return false;
        };
        if created(&h) != Some(started) {
            return false;
        }
        // SAFETY: valid handle with PROCESS_TERMINATE. Exit code 1, as Task Manager.
        unsafe { TerminateProcess(h.0, 1) }.is_ok()
    }

    const ENV_KEY: &str = "Environment";
    const PATH_VALUE: &str = "Path";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The user's own PATH (`HKCU\Environment\Path`) and whether it is a
    /// REG_EXPAND_SZ; None when there is none, Err when it cannot be read.
    fn read_user_path() -> Result<Option<(String, bool)>, String> {
        use windows::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, REG_EXPAND_SZ, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
        };
        let key = wide(ENV_KEY);
        let name = wide(PATH_VALUE);
        let mut kind = REG_VALUE_TYPE::default();
        let mut size = 0u32;
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        // SAFETY: sizing call.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                flags,
                Some(&mut kind),
                None,
                Some(&mut size),
            )
        };
        if r.0 == 2 {
            return Ok(None);
        }
        if r.0 != 0 || size as usize > (astra_core::dev::path_env::MAX_PATH_VALUE + 1) * 2 {
            return Err("read".into());
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2) + 1];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: the buffer is `size` bytes.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                flags,
                Some(&mut kind),
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if r.0 != 0 {
            return Err("read".into());
        }
        let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Ok(Some((String::from_utf16_lossy(&buf[..len]), kind == REG_EXPAND_SZ)))
    }

    pub fn user_path_has(dir: &str) -> Option<bool> {
        match read_user_path() {
            Ok(Some((path, _))) => Some(astra_core::dev::path_env::contains(&path, dir)),
            Ok(None) => Some(false),
            Err(_) => None,
        }
    }

    /// Appends `dir` to the user's PATH and tells running programs (new
    /// terminals) the environment changed. Ok(false): it was already there.
    pub fn add_to_user_path(dir: &str) -> Result<bool, String> {
        use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_EXPAND_SZ, REG_SZ};
        use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};
        let (current, expand) = read_user_path()?.unwrap_or((String::new(), true));
        let Some(next) = astra_core::dev::path_env::with_dir(&current, dir) else {
            return if astra_core::dev::path_env::contains(&current, dir) {
                Ok(false)
            } else {
                Err("unsafe".into())
            };
        };
        let key = wide(ENV_KEY);
        let name = wide(PATH_VALUE);
        let data = wide(&next);
        let kind = if expand { REG_EXPAND_SZ } else { REG_SZ };
        // SAFETY: the data is ours, its size in bytes with the final NUL.
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                kind.0,
                Some(data.as_ptr().cast()),
                (data.len() * 2) as u32,
            )
        };
        if r.0 != 0 {
            return Err("write".into());
        }
        let env = wide("Environment");
        // SAFETY: a broadcast with a timeout; nothing is kept.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(env.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                3000,
                None,
            );
        }
        Ok(true)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use std::os::unix::fs::MetadataExt;

    fn uid() -> u32 {
        // SAFETY: no preconditions.
        unsafe { libc::getuid() }
    }

    fn mine(pid: u32) -> bool {
        std::fs::metadata(format!("/proc/{pid}")).is_ok_and(|m| m.uid() == uid())
    }

    /// `/proc/<pid>/stat`: (comm, state, ppid, starttime in clock ticks).
    pub(super) fn stat(pid: u32) -> Option<(String, char, u32, u64)> {
        let text = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        parse_stat(&text)
    }

    /// The comm is in parentheses and may hold spaces and ')': the fields
    /// after the last ')' are counted from there (proc(5)).
    pub(super) fn parse_stat(text: &str) -> Option<(String, char, u32, u64)> {
        let open = text.find('(')?;
        let close = text.rfind(')')?;
        let comm = text.get(open + 1..close)?.to_string();
        let rest: Vec<&str> = text.get(close + 1..)?.split_whitespace().collect();
        // rest[0] is field 3 (state), rest[1] field 4 (ppid), rest[19] field 22 (starttime).
        let state = rest.first()?.chars().next()?;
        let ppid = rest.get(1)?.parse().ok()?;
        let start = rest.get(19)?.parse().ok()?;
        Some((comm, state, ppid, start))
    }

    pub fn processes() -> Vec<Proc> {
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        dir.flatten()
            .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
            .filter_map(|pid| {
                let (comm, _, ppid, _) = stat(pid)?;
                Some(Proc {
                    pid,
                    ppid,
                    name: comm.to_ascii_lowercase(),
                })
            })
            .collect()
    }

    fn boot_ms() -> Option<u64> {
        let text = std::fs::read_to_string("/proc/stat").ok()?;
        let secs: u64 = text.lines().find_map(|l| l.strip_prefix("btime "))?.trim().parse().ok()?;
        Some(secs * 1000)
    }

    fn ticks() -> u64 {
        // SAFETY: no preconditions.
        let t = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if t > 0 {
            t as u64
        } else {
            100
        }
    }

    pub fn detail(pid: u32) -> Option<Detail> {
        if pid == std::process::id() || !mine(pid) {
            return None;
        }
        let (_, _, _, started) = stat(pid)?;
        let exe = std::fs::read_link(format!("/proc/{pid}/exe"))
            .ok()?
            .to_string_lossy()
            .trim_end_matches(" (deleted)")
            .to_string();
        let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        let args = raw
            .split(|b| *b == 0)
            .filter(|a| !a.is_empty())
            .map(|a| String::from_utf8_lossy(a).to_string())
            .collect();
        let cwd = std::fs::read_link(format!("/proc/{pid}/cwd"))
            .ok()
            .map(|p| p.to_string_lossy().to_string());
        let started_ms = boot_ms().unwrap_or(0) + started * 1000 / ticks();
        Some(Detail {
            exe,
            args,
            cwd,
            started,
            started_ms,
        })
    }

    /// One row of /proc/net/tcp{,6} in LISTEN state (0A): its address, port
    /// and socket inode.
    pub(super) fn parse_tcp_line(line: &str) -> Option<(IpAddr, u16, u64)> {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.get(3) != Some(&"0A") {
            return None;
        }
        let (addr, port) = f.get(1)?.split_once(':')?;
        let port = u16::from_str_radix(port, 16).ok()?;
        let inode = f.get(9)?.parse().ok()?;
        // The address is the kernel's in-memory words, each 32-bit word printed as hex.
        let ip = match addr.len() {
            8 => IpAddr::V4(Ipv4Addr::from(u32::from_str_radix(addr, 16).ok()?.to_le_bytes())),
            32 => {
                let mut bytes = [0u8; 16];
                for i in 0..4 {
                    let word = u32::from_str_radix(&addr[i * 8..i * 8 + 8], 16).ok()?;
                    bytes[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
                }
                IpAddr::V6(Ipv6Addr::from(bytes))
            }
            _ => return None,
        };
        Some((ip, port, inode))
    }

    pub fn listeners() -> Vec<Listener> {
        let mut sockets = Vec::new();
        for file in ["/proc/net/tcp", "/proc/net/tcp6"] {
            if let Ok(text) = std::fs::read_to_string(file) {
                sockets.extend(text.lines().skip(1).filter_map(parse_tcp_line));
            }
        }
        if sockets.is_empty() {
            return Vec::new();
        }
        // Who holds each socket: our own processes' open files.
        let mut out = Vec::new();
        let Ok(dir) = std::fs::read_dir("/proc") else { return out };
        for pid in dir.flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()) {
            if !mine(pid) {
                continue;
            }
            let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
                continue;
            };
            for fd in fds.flatten() {
                let Ok(target) = std::fs::read_link(fd.path()) else { continue };
                let Some(inode) = target
                    .to_str()
                    .and_then(|t| t.strip_prefix("socket:["))
                    .and_then(|t| t.strip_suffix(']'))
                    .and_then(|t| t.parse::<u64>().ok())
                else {
                    continue;
                };
                for (ip, port, _) in sockets.iter().filter(|(_, _, i)| *i == inode) {
                    out.push(Listener {
                        pid,
                        port: *port,
                        bind: bind_of(*ip),
                    });
                }
            }
        }
        out
    }

    /// The kernel's range for "any free port" (`ip_local_port_range`, 32768 by default).
    pub fn dynamic_port_start() -> u16 {
        std::fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range")
            .ok()
            .and_then(|t| t.split_whitespace().next()?.parse().ok())
            .unwrap_or(32768)
    }

    /// A process watched for its end. Linux gives the exit code only to the
    /// parent: the end is always "unknown".
    pub struct Watch {
        pid: u32,
        started: u64,
    }

    impl Watch {
        pub fn open(pid: u32, started: u64) -> Option<Watch> {
            (stat(pid)?.3 == started).then_some(Watch { pid, started })
        }

        pub fn ended(&self) -> Ended {
            match stat(self.pid) {
                // A zombie has ended; its parent has not collected it yet.
                Some((_, state, _, start)) if start == self.started && state != 'Z' => Ended::Running,
                _ => Ended::Unknown,
            }
        }
    }

    /// SIGTERM to the process `pid` started at `started`, if it is the user's.
    pub fn terminate(pid: u32, started: u64) -> bool {
        if !mine(pid) || stat(pid).map(|s| s.3) != Some(started) {
            return false;
        }
        // SAFETY: plain signal to a process of ours, checked just above.
        unsafe { libc::kill(pid as i32, libc::SIGTERM) == 0 }
    }

    /// Linux: no button (a shell's own files decide PATH); `None`: unknown.
    pub fn user_path_has(dir: &str) -> Option<bool> {
        std::env::var("PATH")
            .ok()
            .map(|p| p.split(':').any(|d| d.trim_end_matches('/') == dir.trim_end_matches('/')))
    }

    pub fn add_to_user_path(_dir: &str) -> Result<bool, String> {
        Err("unsupported".into())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn proc_files_are_read() {
            // proc(5): a comm with a space and a parenthesis.
            let s = "4242 (node (vite) x) S 4200 4242 4200 34816 4242 4194560 1 0 0 0 5 2 0 0 20 0 11 0 987654 1000 100 18446744073709551615";
            assert_eq!(parse_stat(s), Some(("node (vite) x".to_string(), 'S', 4200, 987654)));
            // /proc/net/tcp: 127.0.0.1:5173 and 0.0.0.0:3000 listening; one established.
            let l = "   0: 0100007F:1435 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 123456 1 0000000000000000 100 0 0 10 0";
            assert_eq!(parse_tcp_line(l), Some((IpAddr::V4(Ipv4Addr::LOCALHOST), 5173, 123456)));
            let any =
                "   1: 00000000:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 99 1 0 100 0 0 10 0";
            assert_eq!(parse_tcp_line(any).map(|x| (bind_of(x.0), x.1)), Some((Bind::Any, 3000)));
            let est =
                "   2: 0100007F:1435 0100007F:D4F2 01 00000000:00000000 00:00000000 00000000  1000        0 77 1 0 100 0 0 10 0";
            assert_eq!(parse_tcp_line(est), None);
            // /proc/net/tcp6: ::1 port 5173.
            let v6 = "   0: 00000000000000000000000001000000:1435 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 555 1 0 100 0 0 10 0";
            assert_eq!(parse_tcp_line(v6), Some((IpAddr::V6(Ipv6Addr::LOCALHOST), 5173, 555)));
        }

        #[test]
        fn our_own_process_is_seen_but_not_described() {
            assert!(processes().iter().any(|p| p.pid == std::process::id()));
            assert!(detail(std::process::id()).is_none());
            let (_, _, _, started) = stat(std::process::id()).unwrap();
            assert_eq!(Watch::open(std::process::id(), started).unwrap().ended(), Ended::Running);
            assert!(dynamic_port_start() > 1024);
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;
    pub fn processes() -> Vec<Proc> {
        Vec::new()
    }
    pub fn detail(_pid: u32) -> Option<Detail> {
        None
    }
    pub fn listeners() -> Vec<Listener> {
        Vec::new()
    }
    pub fn dynamic_port_start() -> u16 {
        49152
    }
    pub struct Watch;
    impl Watch {
        pub fn open(_pid: u32, _started: u64) -> Option<Watch> {
            None
        }
        pub fn ended(&self) -> Ended {
            Ended::Unknown
        }
    }
    pub fn terminate(_pid: u32, _started: u64) -> bool {
        false
    }
    pub fn user_path_has(_dir: &str) -> Option<bool> {
        None
    }
    pub fn add_to_user_path(_dir: &str) -> Result<bool, String> {
        Err("unsupported".into())
    }
}
