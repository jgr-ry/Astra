//! Which system ASTRA runs on, for what depends on the version (Windows 11's
//! Mica) and for Settings › About.

/// Windows' build number (22000 and up is Windows 11), from the registry
/// value Windows' own "winver" shows. `None` elsewhere or if unreadable.
pub fn windows_build() -> Option<u32> {
    imp::windows_build()
}

/// Windows 11's Mica material behind a window. Windows 10 has none: a window
/// asking for it stays fully transparent, so it gets an opaque background.
pub fn mica() -> bool {
    windows_build().is_some_and(|b| b >= 22000)
}

/// Windows 11's Acrylic as a system backdrop (`DWMSBT_TRANSIENTWINDOW`,
/// build 22523 and up): it blurs whatever is behind the window, other
/// windows included. Older systems only have the Windows 10 way, which
/// stutters while the window is moved: ASTRA does not use it.
pub fn acrylic() -> bool {
    windows_build().is_some_and(|b| b >= 22523)
}

/// "Windows 11 (26200)", "Windows 10 (19045)" or "Linux".
pub fn describe() -> String {
    match windows_build() {
        Some(b) if b >= 22000 => format!("Windows 11 ({b})"),
        Some(b) => format!("Windows 10 ({b})"),
        None if cfg!(windows) => "Windows".into(),
        None => "Linux".into(),
    }
}

#[cfg(windows)]
mod imp {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

    pub fn windows_build() -> Option<u32> {
        static BUILD: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
        *BUILD.get_or_init(|| {
            let key = HSTRING::from(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
            let value = HSTRING::from("CurrentBuildNumber");
            let mut buf = [0u16; 32];
            let mut size = (buf.len() * 2) as u32;
            // SAFETY: the buffer and its size in bytes describe `buf`, which outlives the call.
            let ok = unsafe {
                RegGetValueW(
                    HKEY_LOCAL_MACHINE,
                    &key,
                    &value,
                    RRF_RT_REG_SZ,
                    None,
                    Some(buf.as_mut_ptr().cast()),
                    Some(&mut size),
                ) == ERROR_SUCCESS
            };
            if !ok {
                return None;
            }
            let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            String::from_utf16_lossy(&buf[..len]).trim().parse().ok()
        })
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn windows_build() -> Option<u32> {
        None
    }
}
