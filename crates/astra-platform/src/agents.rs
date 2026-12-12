//! What the agent relay needs from Windows: the per-user pipe name, a pipe only
//! the current user can open, and bringing a session's terminal to the front.

/// `\\.\pipe\astra-<sid>`. Must match `astra-hook`'s `pipe_path()` exactly.
pub fn agent_pipe_name() -> String {
    let key = imp::current_user_sid().unwrap_or_else(|| std::env::var("USERNAME").unwrap_or_else(|_| "user".into()));
    format!(r"\\.\pipe\astra-{key}")
}

/// `\\.\pipe\astra-run-<sid>`: `astra run`'s channel. Must match `astra-hook`'s
/// `connect_run()` exactly.
pub fn run_pipe_name() -> String {
    let key = imp::current_user_sid().unwrap_or_else(|| std::env::var("USERNAME").unwrap_or_else(|_| "user".into()));
    format!(r"\\.\pipe\astra-run-{key}")
}

pub use imp::{focus_terminal, scheme_registered, PipeSecurity};

/// `vscode://file/<path>`: opens a folder in VS Code through its own URL
/// handler (no shell, no PATH lookup). Spaces and URL-special characters are
/// escaped; backslashes become slashes.
pub fn vscode_url(path: &str) -> String {
    let path = path.trim_end_matches(['\\', '/']);
    // A Unix path already starts with its slash: vscode://file/home/…
    let mut out = String::from(if path.starts_with('/') {
        "vscode://file"
    } else {
        "vscode://file/"
    });
    for c in path.chars() {
        match c {
            '\\' => out.push('/'),
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '%' => out.push_str("%25"),
            '?' => out.push_str("%3F"),
            '"' => out.push_str("%22"),
            c => out.push(c),
        }
    }
    out
}

/// Processes that start others but are never "the terminal": bringing one of
/// them forward would show the desktop's file windows, not the session.
const NOT_TERMINALS: &[&str] = &[
    "explorer.exe",
    "userinit.exe",
    "sihost.exe",
    "svchost.exe",
    "services.exe",
    "wininit.exe",
    "winlogon.exe",
];
/// A classic console's window belongs to its host, a child of the first
/// process in the console (cmd, pwsh…), not to that process itself.
const CONSOLE_HOSTS: &[&str] = &["conhost.exe", "openconsole.exe"];

/// Where to look for a session's window, nearest first: each process of the
/// chain and the console hosts it started, up to (not including) the desktop
/// shell. `procs`: pid → (parent pid, executable name).
pub fn terminal_candidates(chain: &[u32], procs: &std::collections::HashMap<u32, (u32, String)>) -> Vec<u32> {
    let exe = |pid: u32| procs.get(&pid).map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let mut out = Vec::new();
    for &pid in chain {
        if NOT_TERMINALS.contains(&exe(pid).as_str()) {
            break;
        }
        out.push(pid);
        let mut hosts: Vec<u32> = procs
            .iter()
            .filter(|(_, (parent, e))| *parent == pid && CONSOLE_HOSTS.contains(&e.to_ascii_lowercase().as_str()))
            .map(|(child, _)| *child)
            .collect();
        hosts.sort_unstable();
        out.extend(hosts);
    }
    out
}

#[cfg(windows)]
mod imp {
    use std::collections::HashMap;
    use std::ffi::c_void;

    use windows::core::{BOOL, HSTRING, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, LocalFree, FILETIME, HANDLE, HLOCAL, HWND, LPARAM};
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
        SetForegroundWindow, ShowWindow, GW_OWNER, SW_RESTORE,
    };

    pub fn current_user_sid() -> Option<String> {
        // SAFETY: our own process pseudo-handle; the token handle is closed below.
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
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
    }

    /// Security attributes for a pipe only the current user may open: a
    /// protected DACL with a single entry, generic-all for our SID. Without it
    /// a named pipe gets the default DACL, which lets other accounts read it.
    pub struct PipeSecurity {
        attrs: SECURITY_ATTRIBUTES,
        descriptor: PSECURITY_DESCRIPTOR,
    }

    // SAFETY: the descriptor is an immutable LocalAlloc'd block owned by this value.
    unsafe impl Send for PipeSecurity {}
    unsafe impl Sync for PipeSecurity {}

    impl PipeSecurity {
        pub fn current_user_only() -> Option<PipeSecurity> {
            let sid = current_user_sid()?;
            let sddl = HSTRING::from(format!("D:P(A;;GA;;;{sid})"));
            let mut descriptor = PSECURITY_DESCRIPTOR::default();
            // SAFETY: valid SDDL string; the descriptor is freed in Drop.
            unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(&sddl, SDDL_REVISION_1, &mut descriptor, None).ok()?;
            }
            Some(PipeSecurity {
                attrs: SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: descriptor.0,
                    bInheritHandle: BOOL(0),
                },
                descriptor,
            })
        }

        /// For `CreateNamedPipe` (tokio's `create_with_security_attributes_raw`).
        /// Valid while `self` lives.
        pub fn as_raw(&self) -> *mut c_void {
            &self.attrs as *const SECURITY_ATTRIBUTES as *mut c_void
        }
    }

    impl Drop for PipeSecurity {
        fn drop(&mut self) {
            // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.descriptor.0)));
            }
        }
    }

    /// pid → (parent pid, executable name) for every running process.
    fn processes() -> HashMap<u32, (u32, String)> {
        let mut map = HashMap::new();
        // SAFETY: plain snapshot walk; the handle is closed before returning.
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return map;
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                    let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
                    map.insert(entry.th32ProcessID, (entry.th32ParentProcessID, exe));
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
        }
        map
    }

    struct Search {
        pid: u32,
        found: Option<HWND>,
    }

    unsafe extern "system" fn find_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam.0 as *mut Search);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let owned = GetWindow(hwnd, GW_OWNER).map(|h| !h.is_invalid()).unwrap_or(false);
        if pid == search.pid && IsWindowVisible(hwnd).as_bool() && !owned && GetWindowTextLengthW(hwnd) > 0 {
            search.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }

    fn window_of(pid: u32) -> Option<HWND> {
        let mut search = Search { pid, found: None };
        // SAFETY: the callback only reads `search` through the pointer we pass.
        unsafe {
            let _ = EnumWindows(Some(find_window), LPARAM(&mut search as *mut Search as isize));
        }
        search.found
    }

    /// Whether an app registered the `scheme://` URL protocol (HKCR\\scheme has "URL Protocol").
    pub fn scheme_registered(scheme: &str) -> bool {
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, RRF_RT_ANY};
        let (key, value) = (HSTRING::from(scheme), HSTRING::from("URL Protocol"));
        // SAFETY: existence check only: no buffer is passed.
        unsafe { RegGetValueW(HKEY_CLASSES_ROOT, &key, &value, RRF_RT_ANY, None, None, None) == ERROR_SUCCESS }
    }

    /// When a process started (100 ns units since 1601); None if it is gone.
    fn created(pid: u32) -> Option<u64> {
        // SAFETY: the handle is closed before returning; the out-params are ours.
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

    /// Brings forward the window of the terminal a session runs in: the first
    /// process that owns a visible top-level window (Windows Terminal, VS Code,
    /// a console…) among `extra` (VS Code's own pid, when the session runs
    /// inside it) and the relay's ancestors as it recorded them — each only if
    /// it is still the very process recorded (same start time), so a pid that
    /// Windows has since given to another program never brings that one
    /// forward. An older relay sends no ancestors: then the chain is walked up
    /// from `relay_ppid`, as long as that process still exists.
    /// Brings `hwnd` forward (restoring it if minimised). True if Windows did.
    fn bring_forward(hwnd: HWND) -> bool {
        // SAFETY: a window handle checked just before; plain calls.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd).as_bool()
        }
    }

    pub fn focus_terminal(
        console: Option<(u64, u32, u64)>,
        ancestors: &[(u32, u64)],
        relay_ppid: Option<u32>,
        extra: Option<u32>,
    ) -> bool {
        // The terminal window the relay saw, if it is still that window: same
        // process, started at the same time (window handles are reused too).
        if let Some((raw, pid, started)) = console {
            let hwnd = HWND(raw as usize as *mut c_void);
            let mut owner = 0u32;
            // SAFETY: queries on a handle that may be stale; IsWindow first.
            let alive = unsafe {
                IsWindow(Some(hwnd)).as_bool() && {
                    GetWindowThreadProcessId(hwnd, Some(&mut owner));
                    IsWindowVisible(hwnd).as_bool()
                }
            };
            if alive && owner == pid && created(pid) == Some(started) {
                let ok = bring_forward(hwnd);
                tracing::debug!(target: "agents", pid, ok, "terminal brought forward (its console window)");
                return ok;
            }
        }
        let procs = processes();
        let mut chain: Vec<u32> = extra.into_iter().collect();
        if ancestors.is_empty() {
            let mut pid = relay_ppid;
            while let Some(p) = pid {
                if p == 0 || chain.contains(&p) || chain.len() > 32 {
                    break;
                }
                chain.push(p);
                pid = procs.get(&p).map(|(parent, _)| *parent);
            }
        } else {
            chain.extend(
                ancestors
                    .iter()
                    .filter(|(pid, started)| created(*pid) == Some(*started))
                    .map(|(pid, _)| *pid),
            );
        }
        // The console hosts of each process too; never the desktop shell.
        let chain = super::terminal_candidates(&chain, &procs);
        for &p in &chain {
            if let Some(hwnd) = window_of(p) {
                let ok = bring_forward(hwnd);
                tracing::debug!(target: "agents", ?chain, pid = p, ok, "terminal brought forward");
                return ok;
            }
        }
        tracing::debug!(target: "agents", ?chain, "no terminal window among the session's processes");
        false
    }
}

#[cfg(not(windows))]
mod imp {
    use std::ffi::c_void;
    use std::process::Command;

    pub fn current_user_sid() -> Option<String> {
        None
    }

    pub struct PipeSecurity;

    impl PipeSecurity {
        pub fn current_user_only() -> Option<PipeSecurity> {
            None
        }
        pub fn as_raw(&self) -> *mut c_void {
            std::ptr::null_mut()
        }
    }

    /// Linux: does the desktop have a handler for `<scheme>://` (`xdg-mime`)?
    #[cfg(target_os = "linux")]
    pub fn scheme_registered(scheme: &str) -> bool {
        Command::new("xdg-mime")
            .args(["query", "default", &format!("x-scheme-handler/{scheme}")])
            .output()
            .is_ok_and(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).trim().is_empty())
    }

    #[cfg(not(target_os = "linux"))]
    pub fn scheme_registered(_scheme: &str) -> bool {
        let _ = Command::new;
        false
    }

    pub fn focus_terminal(
        _console: Option<(u64, u32, u64)>,
        _ancestors: &[(u32, u64)],
        _relay_ppid: Option<u32>,
        _extra: Option<u32>,
    ) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_terminal_is_looked_for_in_the_session_and_its_console_never_in_the_desktop() {
        use std::collections::HashMap;
        let procs: HashMap<u32, (u32, String)> = [
            (10, (20, "pwsh.exe")), // ran the relay
            (11, (10, "astra-hook.exe")),
            (20, (30, "cmd.exe")),     // the session's shell
            (21, (20, "conhost.exe")), // its console window's owner
            (22, (20, "node.exe")),
            (30, (40, "Explorer.EXE")), // started cmd: never "the terminal"
            (31, (30, "conhost.exe")),  // someone else's console
            (40, (1, "userinit.exe")),
        ]
        .into_iter()
        .map(|(pid, (parent, exe))| (pid, (parent, exe.to_string())))
        .collect();
        assert_eq!(super::terminal_candidates(&[10, 20, 30, 40], &procs), vec![10, 20, 21]);
        // Windows Terminal starts the shell itself: it is found by walking up.
        let mut wt = procs.clone();
        wt.insert(20, (50, "pwsh.exe".into()));
        wt.insert(50, (30, "WindowsTerminal.exe".into()));
        assert_eq!(super::terminal_candidates(&[10, 20, 50, 30], &wt), vec![10, 20, 21, 50]);
    }

    #[test]
    fn vscode_urls_are_escaped() {
        assert_eq!(super::vscode_url(r"C:\dev\my app\"), "vscode://file/C:/dev/my%20app");
        assert_eq!(super::vscode_url("/home/ana/my app/"), "vscode://file/home/ana/my%20app");
        assert_eq!(super::vscode_url(r"D:\a#b%c"), "vscode://file/D:/a%23b%25c");
    }
}
