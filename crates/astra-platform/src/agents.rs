//! What the agent relay needs from Windows: the per-user pipe name, a pipe only
//! the current user can open, and bringing a session's terminal to the front.
//!
//! The SID and process-ownership code is adapted from Coucou's
//! `src-tauri/src/platform/windows.rs` (MIT, © 2026 Louis Raillé).

/// `\\.\pipe\astra-<sid>`. Must match `astra-hook`'s `pipe_path()` exactly.
pub fn agent_pipe_name() -> String {
    let key = imp::current_user_sid().unwrap_or_else(|| std::env::var("USERNAME").unwrap_or_else(|_| "user".into()));
    format!(r"\\.\pipe\astra-{key}")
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
        EnumWindows, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
        ShowWindow, GW_OWNER, SW_RESTORE,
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

    /// pid → parent pid for every running process.
    fn parents() -> HashMap<u32, u32> {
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
                    map.insert(entry.th32ProcessID, entry.th32ParentProcessID);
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
    pub fn focus_terminal(ancestors: &[(u32, u64)], relay_ppid: Option<u32>, extra: Option<u32>) -> bool {
        let mut chain: Vec<u32> = extra.into_iter().collect();
        if ancestors.is_empty() {
            let parents = parents();
            let mut pid = relay_ppid;
            while let Some(p) = pid {
                if p == 0 || chain.contains(&p) || chain.len() > 32 {
                    break;
                }
                chain.push(p);
                pid = parents.get(&p).copied();
            }
        } else {
            chain.extend(
                ancestors
                    .iter()
                    .filter(|(pid, started)| created(*pid) == Some(*started))
                    .map(|(pid, _)| *pid),
            );
        }
        for &p in &chain {
            if let Some(hwnd) = window_of(p) {
                // SAFETY: a live top-level window found just now.
                let ok = unsafe {
                    if IsIconic(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                    }
                    SetForegroundWindow(hwnd).as_bool()
                };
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

    pub fn focus_terminal(_ancestors: &[(u32, u64)], _relay_ppid: Option<u32>, _extra: Option<u32>) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn vscode_urls_are_escaped() {
        assert_eq!(super::vscode_url(r"C:\dev\my app\"), "vscode://file/C:/dev/my%20app");
        assert_eq!(super::vscode_url("/home/ana/my app/"), "vscode://file/home/ana/my%20app");
        assert_eq!(super::vscode_url(r"D:\a#b%c"), "vscode://file/D:/a%23b%25c");
    }
}
