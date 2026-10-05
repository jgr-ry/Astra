//! Start with the system. Windows: the per-user `Run` key (HKCU, no admin
//! rights), the same mechanism Windows' own Startup apps page lists and lets the
//! user switch off. Linux: an XDG autostart entry, `~/.config/autostart/<name>.desktop`.

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub use imp::{autostart_command, set_autostart};

#[cfg(windows)]
mod imp {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };

    use super::RUN;

    /// The command registered under `name`, if any.
    pub fn autostart_command(name: &str) -> Option<String> {
        let (key, value) = (HSTRING::from(RUN), HSTRING::from(name));
        let mut size = 0u32;
        // SAFETY: first call sizes the buffer, second fills it; both bounded by `size`.
        unsafe {
            if RegGetValueW(HKEY_CURRENT_USER, &key, &value, RRF_RT_REG_SZ, None, None, Some(&mut size)) != ERROR_SUCCESS
                || size == 0
            {
                return None;
            }
            let mut buf = vec![0u16; (size as usize).div_ceil(2)];
            if RegGetValueW(
                HKEY_CURRENT_USER,
                &key,
                &value,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            ) != ERROR_SUCCESS
            {
                return None;
            }
            let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        }
    }

    /// Registers `command` under `name`, or removes it with `None`. True on success.
    pub fn set_autostart(name: &str, command: Option<&str>) -> bool {
        let (key, value) = (HSTRING::from(RUN), HSTRING::from(name));
        // SAFETY: the data pointer and length describe `wide`, which outlives the call.
        unsafe {
            match command {
                Some(cmd) => {
                    let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                    RegSetKeyValueW(
                        HKEY_CURRENT_USER,
                        &key,
                        &value,
                        REG_SZ.0,
                        Some(wide.as_ptr().cast()),
                        (wide.len() * 2) as u32,
                    ) == ERROR_SUCCESS
                }
                None => {
                    let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &value);
                    r == ERROR_SUCCESS || autostart_command(name).is_none()
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::path::PathBuf;

    fn entry(name: &str) -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(config.join("autostart").join(format!("{}.desktop", name.to_lowercase())))
    }

    /// The `Exec=` of our entry, unless it is switched off (`Hidden=true`).
    pub fn autostart_command(name: &str) -> Option<String> {
        let _ = super::RUN;
        let text = std::fs::read_to_string(entry(name)?).ok()?;
        if text.lines().any(|l| l.trim() == "Hidden=true") {
            return None;
        }
        text.lines().find_map(|l| l.strip_prefix("Exec=").map(str::to_string))
    }

    pub fn set_autostart(name: &str, command: Option<&str>) -> bool {
        let Some(path) = entry(name) else { return false };
        match command {
            Some(cmd) => {
                let text = format!(
                    "[Desktop Entry]\nType=Application\nName={name}\nExec={cmd}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
                );
                path.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&path, text).is_ok()
            }
            None => std::fs::remove_file(&path).is_ok() || !path.exists(),
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn autostart_command(_name: &str) -> Option<String> {
        let _ = super::RUN;
        None
    }

    pub fn set_autostart(_name: &str, _command: Option<&str>) -> bool {
        false
    }
}
