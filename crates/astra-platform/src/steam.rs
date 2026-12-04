//! Where Steam lives and what it says right now, from its own registry keys
//! (Windows: `HKCU\Software\Valve\Steam`; Linux: `~/.steam/registry.vdf`,
//! the same keys in Steam's text format). The rest — manifests, libraries,
//! downloads — is read from disk by `astra_core::steam`.

use std::path::PathBuf;

/// Steam's folder (the one with `steamapps`), when Steam is installed.
pub fn steam_root() -> Option<PathBuf> {
    imp::steam_root().filter(|p| p.join("steamapps").is_dir())
}

/// The game running now (Steam's `RunningAppID`; 0: none).
pub fn running_app() -> u32 {
    imp::running_app()
}

/// Of `ids`, those Steam marks as updating right now.
pub fn updating(ids: &[u32]) -> Vec<u32> {
    ids.iter().copied().filter(|id| imp::updating(*id)).collect()
}

#[cfg(windows)]
mod imp {
    use std::path::PathBuf;

    use windows::core::HSTRING;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};

    const KEY: &str = r"Software\Valve\Steam";

    fn dword(key: &str, value: &str) -> Option<u32> {
        let (key, value) = (HSTRING::from(key), HSTRING::from(value));
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: a DWORD read into a u32 we own, its size passed.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &key,
                &value,
                RRF_RT_REG_DWORD,
                None,
                Some((&mut data as *mut u32).cast()),
                Some(&mut size),
            )
        };
        (r == ERROR_SUCCESS).then_some(data)
    }

    fn string(key: &str, value: &str) -> Option<String> {
        let (key, value) = (HSTRING::from(key), HSTRING::from(value));
        let mut buf = vec![0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: the buffer is ours and its size in bytes is passed; a longer
        // value fails (ERROR_MORE_DATA) and reads as none.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &key,
                &value,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if r != ERROR_SUCCESS {
            return None;
        }
        let len = (size as usize / 2).saturating_sub(1).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    pub fn steam_root() -> Option<PathBuf> {
        // Steam writes it with forward slashes ("c:/program files (x86)/steam").
        string(KEY, "SteamPath").map(|p| PathBuf::from(p.replace('/', "\\")))
    }

    pub fn running_app() -> u32 {
        dword(KEY, "RunningAppID").unwrap_or(0)
    }

    pub fn updating(id: u32) -> bool {
        dword(&format!(r"{KEY}\Apps\{id}"), "Updating").unwrap_or(0) != 0
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;

    fn home() -> Option<PathBuf> {
        std::env::var_os("HOME").map(PathBuf::from)
    }

    pub fn steam_root() -> Option<PathBuf> {
        let home = home()?;
        [
            home.join(".steam/steam"),
            home.join(".local/share/Steam"),
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        ]
        .into_iter()
        .find(|p| p.join("steamapps").is_dir())
    }

    /// `Registry/HKCU/Software/Valve/Steam` of `~/.steam/registry.vdf`.
    fn steam_key() -> Option<astra_core::steam::Kv> {
        let text = std::fs::read_to_string(home()?.join(".steam/registry.vdf")).ok()?;
        let root = astra_core::steam::parse(&text)?;
        let mut at = root.get("Registry")?.clone();
        for k in ["HKCU", "Software", "Valve", "Steam"] {
            at = at.get(k)?.clone();
        }
        Some(at)
    }

    pub fn running_app() -> u32 {
        steam_key()
            .and_then(|k| k.num("RunningAppID"))
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    }

    pub fn updating(id: u32) -> bool {
        steam_key()
            .and_then(|k| {
                k.get("apps")
                    .and_then(|a| a.get(&id.to_string()))
                    .and_then(|a| a.num("Updating"))
            })
            .unwrap_or(0)
            != 0
    }
}
