//! The user's own folders that ASTRA watches for the Files page (ADR 0015):
//! where screenshots and downloads land.
//!
//! - **Windows**: the known folders `FOLDERID_Screenshots` (where Snipping Tool
//!   saves every capture by default) and `FOLDERID_Downloads`, wherever the user
//!   moved them.
//! - **Linux**: the XDG user folders (Pictures/Screenshots, as GNOME saves them,
//!   and Downloads).

use std::path::PathBuf;

/// Where screenshots are saved (the folder may not exist yet: Windows makes
/// it with the first one saved).
pub fn screenshots() -> Option<PathBuf> {
    imp::screenshots()
}

/// The Downloads folder.
pub fn downloads() -> Option<PathBuf> {
    imp::downloads()
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::path::PathBuf;

    use windows::core::GUID;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Downloads, FOLDERID_Screenshots, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY};

    fn known(id: &GUID) -> Option<PathBuf> {
        unsafe {
            // Its path even before it exists (a PC that never saved a screenshot).
            let p = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const c_void));
            s.map(PathBuf::from)
        }
    }

    pub fn screenshots() -> Option<PathBuf> {
        known(&FOLDERID_Screenshots)
    }

    pub fn downloads() -> Option<PathBuf> {
        known(&FOLDERID_Downloads)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::path::PathBuf;

    use gio::glib::{home_dir, user_special_dir, UserDirectory};

    /// The folder the desktop names (`user-dirs.dirs`), else — a minimal
    /// desktop without xdg-user-dirs, where GLib knows none — the usual one
    /// in the home folder when it is there (`~/Downloads`, `~/Pictures`).
    fn special(dir: UserDirectory, usual: &str) -> Option<PathBuf> {
        user_special_dir(dir).or_else(|| Some(home_dir().join(usual)).filter(|p| p.is_dir()))
    }

    pub fn screenshots() -> Option<PathBuf> {
        special(UserDirectory::Pictures, "Pictures").map(|p| p.join("Screenshots"))
    }

    pub fn downloads() -> Option<PathBuf> {
        special(UserDirectory::Downloads, "Downloads")
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::path::PathBuf;

    pub fn screenshots() -> Option<PathBuf> {
        None
    }
    pub fn downloads() -> Option<PathBuf> {
        None
    }
}
