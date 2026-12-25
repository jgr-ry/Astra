//! What the Files page does to the user's files (ADR 0026): a new name,
//! another folder, the Recycle Bin and back, the clipboard, and finding one
//! again that was moved.
//!
//! The rules here are the page's promise: **nothing is ever replaced and
//! nothing is ever deleted for good.**
//!
//! - **Windows**: `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` (std's
//!   `rename` replaces); `IFileOperation` for the Recycle Bin, refused when the
//!   system says the file would not go there (a network folder, a bin switched
//!   off: `TSF_DELETE_RECYCLE_IF_POSSIBLE`) or that it does not fit in it; the file's number on its disk (`OpenFileById`).
//! - **Linux**: `renameat2(RENAME_NOREPLACE)`; GIO's trash.

use std::io;
use std::path::{Path, PathBuf};

/// A file sent to the Recycle Bin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trashed {
    pub from: PathBuf,
    /// Where it is in the bin, to bring it back.
    pub bin: Option<PathBuf>,
}

/// Moves or renames, never over something that is there (`AlreadyExists`).
/// To another disk it copies first and lets go of the original after.
pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    imp::move_new(from, to)
}

/// Sends a file to the Recycle Bin, or says why not and leaves it there:
/// `gone`, `locked`, `noBin` and `binSmall` (it would be deleted for good), `other`.
pub fn trash(path: &Path) -> Result<Trashed, String> {
    if path.symlink_metadata().is_err() {
        return Err("gone".into());
    }
    imp::trash(path)
}

/// Brings one back from the bin as `to` (which must be free).
pub fn restore(t: &Trashed, to: &Path) -> io::Result<()> {
    let bin = t.bin.as_ref().ok_or(io::ErrorKind::NotFound)?;
    move_new(bin, to)?;
    imp::restored(bin);
    Ok(())
}

/// The file's own number on its disk, which stays when it is renamed or moved
/// there (Windows; None elsewhere).
pub fn file_id(path: &Path) -> Option<String> {
    imp::file_id(path)
}

/// Where the file with that number is now, on the disk `was` was on. None:
/// deleted, in the Recycle Bin, or its disk is not there.
pub fn find_by_id(id: &str, was: &Path) -> Option<PathBuf> {
    imp::find_by_id(id, was)
}

/// Files can be put on the clipboard here, for another app to paste.
pub fn copy_available() -> bool {
    imp::copy_available()
}

/// Files can be sent to the bin and brought back, opened with another app…
pub fn open_with_available() -> bool {
    cfg!(windows)
}

/// Puts files on the clipboard, as copied in the file manager. On Windows
/// call it on the window's thread.
pub fn copy_files(window: crate::RawWindow, paths: &[PathBuf]) -> bool {
    imp::copy_files(window, paths)
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::{Component, Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use windows::core::{implement, Ref, HRESULT, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{E_ABORT, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        FileIdType, GetFileInformationByHandle, GetFinalPathNameByHandleW, GetVolumeNameForVolumeMountPointW, MoveFileExW,
        OpenFileById, BY_HANDLE_FILE_INFORMATION, FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_DESCRIPTOR, FILE_ID_DESCRIPTOR_0, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, GETFINALPATHNAMEBYHANDLE_FLAGS, MOVEFILE_COPY_ALLOWED, MOVEFILE_WRITE_THROUGH,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    use windows::Win32::UI::Shell::{
        FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
        SHCreateItemFromParsingName, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS,
        FOF_NO_UI, FOF_WANTNUKEWARNING, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
    };

    use super::Trashed;

    fn io_error(e: &windows::core::Error) -> io::Error {
        // HRESULT_FROM_WIN32: the low 16 bits are the system's error.
        io::Error::from_raw_os_error(e.code().0 & 0xFFFF)
    }

    /// `\\?\` for a path longer than the old limit (the shell's other calls do
    /// not need it: these files came from a listing).
    fn wide(path: &Path) -> HSTRING {
        let s = path.as_os_str();
        if s.len() < 248 || path.to_string_lossy().starts_with(r"\\") {
            HSTRING::from(s)
        } else {
            HSTRING::from(format!(r"\\?\{}", path.display()))
        }
    }

    pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
        // SAFETY: two strings that outlive the call.
        unsafe { MoveFileExW(&wide(from), &wide(to), MOVEFILE_COPY_ALLOWED | MOVEFILE_WRITE_THROUGH) }.map_err(|e| io_error(&e))
    }

    /// What became of the one file being deleted.
    #[derive(Default)]
    struct Outcome {
        /// The bin would not take it: stopped before anything happened.
        refused: bool,
        result: Option<HRESULT>,
        bin: Option<PathBuf>,
    }

    #[implement(IFileOperationProgressSink)]
    struct Sink {
        out: Arc<Mutex<Outcome>>,
    }

    impl Sink_Impl {
        fn with(&self, f: impl FnOnce(&mut Outcome)) {
            if let Ok(mut o) = self.out.lock() {
                f(&mut o);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    impl IFileOperationProgressSink_Impl for Sink_Impl {
        fn PreDeleteItem(&self, flags: u32, _item: Ref<IShellItem>) -> windows::core::Result<()> {
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                self.with(|o| o.refused = true);
                return Err(E_ABORT.into());
            }
            Ok(())
        }
        fn PostDeleteItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            result: HRESULT,
            new: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            let bin = new.as_ref().and_then(|i| unsafe {
                let p = i.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0 as *const _));
                s.map(PathBuf::from)
            });
            self.with(|o| {
                o.result = Some(result);
                o.bin = bin;
            });
            Ok(())
        }
        fn StartOperations(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn FinishOperations(&self, _r: HRESULT) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreRenameItem(&self, _f: u32, _i: Ref<IShellItem>, _n: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostRenameItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            _n: &PCWSTR,
            _r: HRESULT,
            _new: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreMoveItem(&self, _f: u32, _i: Ref<IShellItem>, _d: Ref<IShellItem>, _n: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostMoveItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            _d: Ref<IShellItem>,
            _n: &PCWSTR,
            _r: HRESULT,
            _new: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreCopyItem(&self, _f: u32, _i: Ref<IShellItem>, _d: Ref<IShellItem>, _n: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostCopyItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            _d: Ref<IShellItem>,
            _n: &PCWSTR,
            _r: HRESULT,
            _new: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreNewItem(&self, _f: u32, _d: Ref<IShellItem>, _n: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostNewItem(
            &self,
            _f: u32,
            _d: Ref<IShellItem>,
            _n: &PCWSTR,
            _t: &PCWSTR,
            _a: u32,
            _r: HRESULT,
            _new: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _total: u32, _done: u32) -> windows::core::Result<()> {
            Ok(())
        }
        fn ResetTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
    }

    /// How much the bin of the disk a file is on holds (bytes), as set in its
    /// properties. None: not said (a disk whose bin was never used).
    pub(super) fn bin_size(path: &Path) -> Option<u64> {
        let Component::Prefix(p) = path.components().next()? else {
            return None;
        };
        let root = HSTRING::from(format!("{}\\", p.as_os_str().to_string_lossy()));
        let mut name = [0u16; 64];
        // SAFETY: strings and buffers of ours, that outlive the calls.
        unsafe {
            GetVolumeNameForVolumeMountPointW(&root, &mut name).ok()?;
            let volume = String::from_utf16_lossy(&name);
            let guid = &volume[volume.find('{')?..=volume.find('}')?];
            let key = HSTRING::from(format!(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}"
            ));
            let (mut mb, mut len) = (0u32, 4u32);
            RegGetValueW(
                HKEY_CURRENT_USER,
                &key,
                windows::core::w!("MaxCapacity"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut mb).cast()),
                Some(&mut len),
            )
            .ok()
            .ok()?;
            Some(u64::from(mb) * 1024 * 1024)
        }
    }

    pub fn trash(path: &Path) -> Result<Trashed, String> {
        let from = path.to_path_buf();
        // Windows would ask to delete it for good: that is never done from here.
        let size = path.symlink_metadata().map_or(0, |m| m.len());
        if bin_size(path).is_some_and(|max| size > max) {
            return Err("binSmall".into());
        }
        crate::desktop::shell(move || {
            let out = Arc::new(Mutex::new(Outcome::default()));
            let sink: IFileOperationProgressSink = Sink { out: out.clone() }.into();
            // SAFETY: COM set up on this thread (`shell`); every object dies here.
            let ran = unsafe {
                (|| -> windows::core::Result<()> {
                    let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                    // One file at a time and nothing with it (a web page's
                    // folder of pictures stays); should one still not fit in the
                    // bin, Windows asks before deleting it for good.
                    op.SetOperationFlags(
                        FOF_NO_UI
                            | FOF_ALLOWUNDO
                            | FOF_WANTNUKEWARNING
                            | FOF_NO_CONNECTED_ELEMENTS
                            | FOFX_RECYCLEONDELETE
                            | FOFX_EARLYFAILURE,
                    )?;
                    let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(from.as_os_str()), None)?;
                    op.DeleteItem(&item, &sink)?;
                    op.PerformOperations()
                })()
            };
            let o = out
                .lock()
                .map(|mut o| std::mem::take(&mut *o))
                .map_err(|_| "other".to_string())?;
            if o.refused {
                return Err("noBin".to_string());
            }
            if from.symlink_metadata().is_err() {
                return Ok(Trashed { from, bin: o.bin });
            }
            // Still there: another app has it open, or it may not be touched.
            tracing::info!(target: "windows", result = ?o.result, error = ?ran.err(), "a file did not go to the Recycle Bin");
            Err("locked".to_string())
        })?
    }

    /// The bin's note about the file (`$I…` beside its `$R…`) goes with it.
    pub fn restored(bin: &Path) {
        let Some(name) = bin.file_name().and_then(|n| n.to_str()) else {
            return;
        };
        if let Some(rest) = name.strip_prefix("$R") {
            let _ = std::fs::remove_file(bin.with_file_name(format!("$I{rest}")));
        }
    }

    /// Opened to ask about it, never to read it: a file only in the cloud
    /// stays there.
    fn look_at(path: &Path) -> io::Result<std::fs::File> {
        std::fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
            .open(path)
    }

    fn number(file: &impl AsRawHandle) -> Option<(u32, u64)> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: a live handle and a struct of ours.
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.ok()?;
        let index = u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow);
        (index != 0).then_some((info.dwVolumeSerialNumber, index))
    }

    pub fn file_id(path: &Path) -> Option<String> {
        let (disk, index) = number(&look_at(path).ok()?)?;
        Some(format!("{disk:x}-{index:x}"))
    }

    pub fn find_by_id(id: &str, was: &Path) -> Option<PathBuf> {
        let (disk, index) = id.split_once('-')?;
        let disk = u32::from_str_radix(disk, 16).ok()?;
        let index = u64::from_str_radix(index, 16).ok()?;
        // Only a disk of this PC ("C:\"): never waits for a network.
        let Component::Prefix(p) = was.components().next()? else {
            return None;
        };
        if !matches!(p.kind(), std::path::Prefix::Disk(_)) {
            return None;
        }
        let root = look_at(Path::new(&format!("{}\\", p.as_os_str().to_string_lossy()))).ok()?;
        if number(&root)?.0 != disk {
            return None;
        }
        let what = FILE_ID_DESCRIPTOR {
            dwSize: std::mem::size_of::<FILE_ID_DESCRIPTOR>() as u32,
            Type: FileIdType,
            Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: index as i64 },
        };
        // SAFETY: a live handle on that disk; the one returned is owned below.
        let file = unsafe {
            let h = OpenFileById(
                HANDLE(root.as_raw_handle()),
                &what,
                FILE_READ_ATTRIBUTES.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                FILE_FLAGS_AND_ATTRIBUTES((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0),
            )
            .ok()?;
            OwnedHandle::from_raw_handle(h.0)
        };
        let mut buf = vec![0u16; 32_768];
        // SAFETY: the handle is live and the buffer is ours.
        let n = unsafe { GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) };
        let full = String::from_utf16(buf.get(..n as usize)?).ok()?;
        let path = full.strip_prefix(r"\\?\")?;
        let deleted = path.to_ascii_lowercase().contains(r"\$recycle.bin\");
        (!path.is_empty() && !deleted).then(|| PathBuf::from(path))
    }

    pub fn copy_available() -> bool {
        true
    }

    pub fn copy_files(window: crate::RawWindow, paths: &[PathBuf]) -> bool {
        // DROPFILES: where the names start, no point, wide characters.
        let mut data: Vec<u8> = Vec::new();
        for n in [20u32, 0, 0, 0, 1] {
            data.extend_from_slice(&n.to_le_bytes());
        }
        for p in paths {
            for c in p.as_os_str().encode_wide().chain(std::iter::once(0)) {
                data.extend_from_slice(&c.to_le_bytes());
            }
        }
        data.extend_from_slice(&[0, 0]);
        crate::win::write_clipboard_files(window, &data)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::ffi::CString;
    use std::io::{self, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    use gio::prelude::*;

    use super::Trashed;

    pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
        let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput));
        let (a, b) = (c(from)?, c(to)?);
        // SAFETY: two C strings that outlive the call.
        let r = unsafe { libc::renameat2(libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_NOREPLACE) };
        if r == 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        match e.raw_os_error() {
            // A file system that does not know "do not replace": asked first.
            Some(libc::EINVAL | libc::ENOSYS) => {
                if to.symlink_metadata().is_ok() {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
                std::fs::rename(from, to)
            }
            Some(libc::EXDEV) => {
                let mut src = std::fs::File::open(from)?;
                let meta = src.metadata()?;
                if !meta.is_file() {
                    return Err(e);
                }
                let mut dst = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
                let copied = io::copy(&mut src, &mut dst).and_then(|n| {
                    dst.set_permissions(meta.permissions())?;
                    dst.sync_all()?;
                    Ok(n == meta.len())
                });
                if !matches!(copied, Ok(true)) {
                    // The unfinished copy, made here: the original stays.
                    let _ = std::fs::remove_file(to);
                    return Err(copied.err().unwrap_or_else(|| io::ErrorKind::UnexpectedEof.into()));
                }
                std::fs::remove_file(from)
            }
            _ => Err(e),
        }
    }

    fn data_home() -> Option<PathBuf> {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    }

    fn unescape(s: &str) -> Vec<u8> {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            let hex = (b[i] == b'%')
                .then(|| s.get(i + 1..i + 3))
                .flatten()
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(h) = hex {
                out.push(h);
                i += 3;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        out
    }

    /// Where the home's trash put `from` just now (the freedesktop.org Trash
    /// specification: a note in `info` names where each came from).
    fn in_trash(from: &Path) -> Option<PathBuf> {
        let trash = data_home()?.join("Trash");
        let mut notes: Vec<_> = std::fs::read_dir(trash.join("info"))
            .ok()?
            .flatten()
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        notes.sort_by_key(|n| std::cmp::Reverse(n.0));
        notes.into_iter().take(200).find_map(|(_, note)| {
            let text = std::fs::read_to_string(&note).ok()?;
            let was = text.lines().find_map(|l| l.strip_prefix("Path="))?;
            (unescape(was) == from.as_os_str().as_bytes()).then(|| trash.join("files").join(note.file_stem().unwrap_or_default()))
        })
    }

    pub fn trash(path: &Path) -> Result<Trashed, String> {
        gio::File::for_path(path).trash(None::<&gio::Cancellable>).map_err(|e| {
            tracing::info!(target: "windows", %e, "a file did not go to the trash");
            match e.kind::<gio::IOErrorEnum>() {
                Some(gio::IOErrorEnum::NotSupported) => "noBin",
                Some(gio::IOErrorEnum::NotFound) => "gone",
                Some(gio::IOErrorEnum::PermissionDenied) => "locked",
                _ => "other",
            }
            .to_string()
        })?;
        Ok(Trashed {
            from: path.to_path_buf(),
            bin: in_trash(path),
        })
    }

    pub fn restored(bin: &Path) {
        if let (Some(files), Some(name)) = (bin.parent(), bin.file_name()) {
            let mut note = name.to_os_string();
            note.push(".trashinfo");
            let _ = std::fs::remove_file(files.with_file_name("info").join(note));
        }
    }

    pub fn file_id(_path: &Path) -> Option<String> {
        None
    }
    pub fn find_by_id(_id: &str, _was: &Path) -> Option<PathBuf> {
        None
    }

    fn tool() -> Option<(&'static str, &'static [&'static str])> {
        let has = |p: &str| std::env::var_os("PATH").is_some_and(|v| std::env::split_paths(&v).any(|d| d.join(p).is_file()));
        if std::env::var_os("WAYLAND_DISPLAY").is_some() && has("wl-copy") {
            return Some(("wl-copy", &["--type", "text/uri-list"]));
        }
        (std::env::var_os("DISPLAY").is_some() && has("xclip"))
            .then_some(("xclip", &["-selection", "clipboard", "-t", "text/uri-list"]))
    }

    pub fn copy_available() -> bool {
        tool().is_some()
    }

    pub fn copy_files(_window: crate::RawWindow, paths: &[PathBuf]) -> bool {
        let Some((program, args)) = tool() else { return false };
        let text: String = paths
            .iter()
            .map(|p| format!("{}\r\n", gio::File::for_path(p).uri()))
            .collect();
        let Ok(mut child) = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        let ok = child.stdin.take().is_some_and(|mut s| s.write_all(text.as_bytes()).is_ok());
        crate::reap(child);
        ok
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::io;
    use std::path::{Path, PathBuf};

    use super::Trashed;

    pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
        if to.symlink_metadata().is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        std::fs::rename(from, to)
    }
    pub fn trash(_path: &Path) -> Result<Trashed, String> {
        Err("noBin".into())
    }
    pub fn restored(_bin: &Path) {}
    pub fn file_id(_path: &Path) -> Option<String> {
        None
    }
    pub fn find_by_id(_id: &str, _was: &Path) -> Option<PathBuf> {
        None
    }
    pub fn copy_available() -> bool {
        false
    }
    pub fn copy_files(_window: crate::RawWindow, _paths: &[PathBuf]) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("astra-filing-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn moving_never_replaces_what_is_there() {
        let d = dir("move");
        let (a, b) = (d.join("a.txt"), d.join("b.txt"));
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        assert_eq!(move_new(&a, &b).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&a).unwrap(), b"a");
        assert_eq!(std::fs::read(&b).unwrap(), b"b");
        move_new(&a, &d.join("c ñ.txt")).unwrap();
        assert_eq!(std::fs::read(d.join("c ñ.txt")).unwrap(), b"a");
        assert!(!a.exists());
        assert_eq!(move_new(&a, &d.join("z")).unwrap_err().kind(), io::ErrorKind::NotFound);
        // Only its capitals change: that is a new name too.
        move_new(&b, &d.join("B.txt")).unwrap();
        assert!(std::fs::read_dir(&d).unwrap().flatten().any(|e| e.file_name() == "B.txt"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The promise that matters most: it went to the bin and comes back whole,
    /// or it was not touched. A file of the test's own.
    #[test]
    fn the_bin_gives_back_what_it_took() {
        let d = dir("bin");
        let f = d.join("para la papelera ñ.txt");
        std::fs::write(&f, b"vuelve").unwrap();
        match trash(&f) {
            Ok(t) => {
                assert!(!f.exists());
                if t.bin.is_some() {
                    // The name was taken meanwhile: not replaced.
                    std::fs::write(&f, b"otro").unwrap();
                    assert!(restore(&t, &f).is_err());
                    let back = d.join("vuelto.txt");
                    restore(&t, &back).unwrap();
                    assert_eq!(std::fs::read(&back).unwrap(), b"vuelve");
                    assert_eq!(std::fs::read(&f).unwrap(), b"otro");
                }
            }
            // A runner without a bin: then the file is where it was.
            Err(why) => assert!(f.exists(), "{why}"),
        }
        assert_eq!(trash(&d.join("no está")).unwrap_err(), "gone");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Read from the bin's own settings: nothing, or a real size.
    #[cfg(windows)]
    #[test]
    fn the_bin_says_how_much_it_holds() {
        let size = imp::bin_size(&std::env::temp_dir());
        println!("bin: {size:?}");
        assert!(size.is_none_or(|b| b >= 1024 * 1024));
        assert_eq!(imp::bin_size(Path::new(r"\\servidor\carpeta\a.txt")), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_in_use_is_left_alone() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("locked");
        let f = d.join("en uso.txt");
        std::fs::write(&f, b"x").unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&f).unwrap();
        assert_eq!(trash(&f).unwrap_err(), "locked");
        assert!(move_new(&f, &d.join("otro.txt")).is_err());
        drop(held);
        assert_eq!(std::fs::read(&f).unwrap(), b"x");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_file_is_found_after_it_moves_but_not_after_it_is_deleted() {
        let d = dir("id");
        std::fs::create_dir(d.join("otra")).unwrap();
        let f = d.join("a.txt");
        std::fs::write(&f, b"x").unwrap();
        let id = file_id(&f).expect("a number on this disk");
        assert_eq!(
            find_by_id(&id, &f).map(|p| p.file_name().unwrap().to_owned()),
            Some("a.txt".into())
        );
        std::fs::rename(&f, d.join("otra/b.txt")).unwrap();
        let now = find_by_id(&id, &f).unwrap();
        assert!(now.ends_with("otra\\b.txt"), "{}", now.display());
        std::fs::remove_file(&now).unwrap();
        assert_eq!(find_by_id(&id, &f), None);
        assert_eq!(find_by_id("zz", &f), None);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
