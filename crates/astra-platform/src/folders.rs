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

/// The Videos folder (screen recordings go in `ASTRA` inside it).
pub fn videos() -> Option<PathBuf> {
    imp::videos()
}

/// The Pictures folder, wherever the user moved it (iCloud for Windows keeps
/// iCloud Photos inside it).
pub fn pictures() -> Option<PathBuf> {
    imp::pictures()
}

/// Free bytes for the user on the disk that holds `path` (an existing folder).
pub fn free_bytes(path: &std::path::Path) -> Option<u64> {
    imp::free_bytes(path)
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::path::PathBuf;

    use windows::core::GUID;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Screenshots, FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY,
    };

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

    pub fn videos() -> Option<PathBuf> {
        known(&FOLDERID_Videos)
    }

    pub fn pictures() -> Option<PathBuf> {
        known(&FOLDERID_Pictures)
    }

    pub fn free_bytes(path: &std::path::Path) -> Option<u64> {
        use windows::core::HSTRING;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let mut free = 0u64;
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path.as_os_str()), Some(&mut free), None, None) }.ok()?;
        Some(free)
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

    pub fn videos() -> Option<PathBuf> {
        special(UserDirectory::Videos, "Videos")
    }

    pub fn pictures() -> Option<PathBuf> {
        special(UserDirectory::Pictures, "Pictures")
    }

    pub fn free_bytes(path: &std::path::Path) -> Option<u64> {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: a valid C string and a struct of the right size.
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return None;
        }
        Some(st.f_bavail as u64 * st.f_frsize as u64)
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
    pub fn videos() -> Option<PathBuf> {
        None
    }
    pub fn pictures() -> Option<PathBuf> {
        None
    }
    pub fn free_bytes(_path: &std::path::Path) -> Option<u64> {
        None
    }
}
