//! The little bit of Win32 the relay needs: who we are, who is on the other end
//! of the pipe, and who started us.
//!
//! Named pipes live in a machine-wide namespace, so `\\.\pipe\astra-<name>` can
//! be created by *any* account that gets there first. Three defences: ASTRA
//! creates the pipe with a DACL for the current user only, the pipe name carries
//! our SID, and once connected we check the server process really belongs to us
//! before sending anything.

use std::time::{Duration, Instant};

use windows::core::PWSTR;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::CONNECT_TIMEOUT;

/// `ERROR_PIPE_BUSY` — every instance is serving someone else right now. This is
/// the one error worth retrying: the server exists and a slot will free up.
const ERROR_PIPE_BUSY: i32 = 231;

/// `SECURITY_IDENTIFICATION` (`SecurityIdentification << 16`): the pipe's server
/// may learn who we are but never act as us. Without it, `CreateFile` lets the
/// server impersonate the client fully — before the same-user check below can
/// run, a server squatting on our pipe name (an account with
/// `SeImpersonatePrivilege`, while ASTRA is closed) could use our token.
const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;

/// `\\.\pipe\astra-<sid>` (or `astra-run-<sid>` for `astra run`). Must match
/// `astra_platform::agent_pipe_name()` / `run_pipe_name()`.
fn pipe_path(prefix: &str) -> String {
    let key = current_user_sid().unwrap_or_else(|| std::env::var("USERNAME").unwrap_or_else(|_| "user".into()));
    format!(r"\\.\pipe\{prefix}{key}")
}

/// Opens the relay pipe. Retries only while the server is busy: any other error means
/// there is nothing to talk to, and waiting would only delay Claude Code.
pub fn connect() -> Option<std::fs::File> {
    connect_to("astra-")
}

/// `astra run`'s pipe (`\\.\pipe\astra-run-<sid>`), with the same checks.
pub fn connect_run() -> Option<std::fs::File> {
    connect_to("astra-run-")
}

fn connect_to(prefix: &str) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    let path = pipe_path(prefix);
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    loop {
        // std adds SECURITY_SQOS_PRESENT when these flags are set.
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(&path);
        match opened {
            Ok(file) => {
                let handle = HANDLE(file.as_raw_handle());
                // Somebody else's server on our pipe name gets nothing from us.
                return pipe_server_is_same_user(handle).then_some(file);
            }
            Err(err) => {
                if err.raw_os_error() != Some(ERROR_PIPE_BUSY) || Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    }
}

/// The SID of the account this process runs as, as `S-1-5-21-…`.
fn current_user_sid() -> Option<String> {
    // SAFETY: the pseudo-handle of our own process is always valid.
    unsafe { token_sid(GetCurrentProcess()) }
}

/// True when the process serving `handle` runs as the same user we do.
///
/// A failure to answer is treated as "not ours": refusing to talk to a pipe we
/// cannot vouch for costs one hook event, while trusting it could hand another
/// account on this machine the contents of every tool call.
fn pipe_server_is_same_user(handle: HANDLE) -> bool {
    let Some(mine) = current_user_sid() else { return false };
    // SAFETY: `handle` is the open pipe; the process handle is closed below.
    unsafe {
        let mut pid = 0u32;
        if GetNamedPipeServerProcessId(handle, &mut pid).is_err() || pid == 0 {
            return false;
        }
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let theirs = token_sid(process);
        let _ = CloseHandle(process);
        theirs.as_deref() == Some(mine.as_str())
    }
}

/// The user SID behind a process handle. `process` is borrowed, never closed.
unsafe fn token_sid(process: HANDLE) -> Option<String> {
    let mut token = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;

    // First call sizes the buffer, second fills it.
    let mut needed = 0u32;
    let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
    if needed == 0 {
        let _ = CloseHandle(token);
        return None;
    }
    // u64s, not bytes: TOKEN_USER holds pointers and must be 8-byte aligned.
    let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
    let ok = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), needed, &mut needed).is_ok();
    let _ = CloseHandle(token);
    if !ok {
        return None;
    }

    let user = &*(buf.as_ptr() as *const TOKEN_USER);
    let mut text = PWSTR::null();
    ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
    let sid = text.to_string().ok();
    let _ = LocalFree(Some(HLOCAL(text.0 as *mut _)));
    sid
}

/// The process that started us (the shell Claude Code runs hooks in).
pub fn parent_pid() -> Option<u32> {
    // SAFETY: plain snapshot walk; the snapshot handle is closed before returning.
    unsafe {
        let me = GetCurrentProcessId();
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                if entry.th32ProcessID == me {
                    found = Some(entry.th32ParentProcessID);
                    break;
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

/// When a process started (100 ns units since 1601), None if it is gone or
/// not ours to ask. With the pid it names one process for good: Windows reuses
/// pids, never the pair.
pub fn created(pid: u32) -> Option<u64> {
    // SAFETY: the process handle is closed before returning; the out-params are ours.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut c, mut e, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let ok = GetProcessTimes(process, &mut c, &mut e, &mut k, &mut u).is_ok();
        let _ = CloseHandle(process);
        ok.then(|| (u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime))
    }
}

/// Our ancestors, nearest first, as (pid, start time): the shell that ran us,
/// the agent, the terminal's shell, the terminal… Taken now, while the short-
/// lived shell still exists: by the time the user asks for the terminal it is
/// gone and the chain could not be walked any more. Stops at a parent that
/// started after its child (its pid was reused: not our parent at all).
pub fn ancestors(max: usize) -> Vec<(u32, u64)> {
    let mut parents = std::collections::HashMap::new();
    // SAFETY: plain snapshot walk; the snapshot handle is closed before returning.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    // SAFETY: no preconditions.
    let me = unsafe { GetCurrentProcessId() };
    let mut chain = Vec::new();
    let mut child_started = created(me).unwrap_or(u64::MAX);
    let mut pid = parents.get(&me).copied();
    while let Some(p) = pid {
        if p == 0 || p == 4 || chain.len() >= max || chain.iter().any(|(q, _)| *q == p) {
            break;
        }
        let Some(started) = created(p) else { break };
        if started > child_started {
            break;
        }
        chain.push((p, started));
        child_started = started;
        pid = parents.get(&p).copied();
    }
    chain
}

/// The window of the console we share with the agent — the user's terminal:
/// a classic console's own window or, in Windows Terminal (where the console
/// window is a hidden pseudo-window), the terminal window that owns it. With
/// the process that owns that window and when it started, so ASTRA can tell
/// later it is still the same window. None without a visible one.
pub fn console_window() -> Option<(u64, u32, u64)> {
    use windows::Win32::System::Console::GetConsoleWindow;
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetWindowThreadProcessId, IsWindowVisible, GA_ROOTOWNER};
    // SAFETY: plain queries on window handles; nothing is kept but numbers.
    unsafe {
        let console = GetConsoleWindow();
        if console.is_invalid() {
            return None;
        }
        let target = if IsWindowVisible(console).as_bool() {
            console
        } else {
            GetAncestor(console, GA_ROOTOWNER)
        };
        if target.is_invalid() || !IsWindowVisible(target).as_bool() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(target, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        Some((target.0 as usize as u64, pid, created(pid)?))
    }
}
