//! What the chat's actions need from the system (ADR 0014): the installed
//! apps and starting one, opening a page, a link or a file with its handler,
//! showing a file in its folder, small pictures (an app's icon, an image's
//! thumbnail), the main volume and the clipboard.
//!
//! - **Windows**: the apps are the Start menu's own list, the shell's Apps
//!   folder (`FOLDERID_AppsFolder`, Store apps included), started through
//!   `shell:AppsFolder\<id>`; links, pages and files through `ShellExecuteW`;
//!   `SHOpenFolderAndSelectItems` to show a file; `IShellItemImageFactory` for
//!   icons and thumbnails; Core Audio's `IAudioEndpointVolume` for the volume
//!   (the clipboard is written through ASTRA's window: `write_clipboard`).
//!   Shell calls run on a short-lived thread of their own with COM initialised
//!   as the shell asks (single-threaded apartment).
//! - **Linux**: the applications menu (GIO's `AppInfo`, the desktop files),
//!   `xdg-open`, the File Manager D-Bus interface (`ShowItems`), GdkPixbuf for
//!   thumbnails, `wpctl` (PipeWire) or `pactl` (PulseAudio) for the volume, and
//!   `wl-copy`, `xclip` or `xsel` for the clipboard, when installed.

use std::path::Path;

pub use astra_core::actions::App;

/// The apps in the Start menu (Windows) or the applications menu (Linux).
pub fn apps() -> Result<Vec<App>, String> {
    imp::apps()
}

/// Starts an app from [`apps`].
pub fn launch(app: &App) -> Result<(), String> {
    imp::launch(app)
}

/// An app's icon as PNG, about `size` px.
pub fn app_icon(app: &App, size: u32) -> Option<Vec<u8>> {
    imp::app_icon(app, size)
}

/// A small picture of an image file (PNG, fitting in `size` px), when the
/// system can make one.
pub fn thumbnail(path: &Path, size: u32) -> Option<Vec<u8>> {
    imp::thumbnail(path, size)
}

/// A file's icon (a program's own icon for an .exe) as PNG, about `size` px.
pub fn file_icon(path: &Path, size: u32) -> Option<Vec<u8>> {
    imp::file_icon(path, size)
}

/// Files can be dragged out of ASTRA's window to other apps here.
pub fn drag_available() -> bool {
    cfg!(windows)
}

/// Starts dragging files out of ASTRA's window (the button is down): the
/// shell's own drag (`SHDoDragDrop` with the files' shell data object), so they
/// land in any app as if dragged from Explorer. Returns when they are dropped
/// (true) or the drag is cancelled. **Call on the window's UI thread** (OLE).
#[cfg(windows)]
pub fn drag_files(window: crate::RawWindow, paths: &[std::path::PathBuf]) -> Result<bool, String> {
    imp::drag_files(window, paths)
}

/// Runs `f` on a thread of its own with COM set up for the shell.
#[cfg(windows)]
pub(crate) use imp::shell;

/// Asks with which app to open a file (Windows' own dialog), and opens it.
pub fn open_with(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::open_with(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("unavailable".into())
    }
}

/// Opens a link with its handler (`https:`, `ms-settings:`, `spotify:`…).
/// Callers check the link first (`astra_core::actions::link_scheme`).
pub fn open_uri(uri: &str) -> Result<(), String> {
    imp::open_uri(uri)
}

/// Opens a file or folder with its default app.
pub fn open_path(path: &Path) -> Result<(), String> {
    imp::open_path(path)
}

/// Shows a file selected in its folder.
pub fn reveal(path: &Path) -> Result<(), String> {
    imp::reveal(path)
}

/// Opens a picture to draw on and crop: Windows' Snipping Tool editor
/// (`ms-screensketch:edit`, handed the file with a shared-access token, the
/// way it takes one from another app), else the picture's "Edit" app (Paint),
/// else its default app. Linux: its default app.
pub fn edit_image(path: &Path) -> Result<(), String> {
    imp::edit_image(path)
}

/// Windows Settings pages can be opened by id (`ms-settings:`).
pub fn settings_pages() -> bool {
    cfg!(windows)
}

/// The main volume can be read and changed here.
pub fn volume_available() -> bool {
    imp::volume_available()
}

/// The main volume (0–100) and whether it is muted, after setting `level`,
/// changing it by `change` and/or (un)muting.
pub fn set_volume(level: Option<u8>, change: Option<i32>, mute: Option<bool>) -> Result<(u8, bool), String> {
    imp::set_volume(level, change, mute)
}

/// Text can be put on the clipboard here without a window of ASTRA's (on
/// Windows the clipboard needs an owner window: `write_clipboard`).
#[cfg(not(windows))]
pub fn clipboard_available() -> bool {
    imp::clipboard_available()
}

#[cfg(not(windows))]
pub fn set_clipboard(text: &str) -> Result<(), String> {
    imp::set_clipboard(text)
}

/// Turns the screens off now, as the power button of a monitor would (the
/// PC keeps running; the mouse or a key wakes them). Windows: the
/// `SC_MONITORPOWER` system command, posted to every top-level window as
/// Windows' own power plan does; Linux: `kscreen-doctor --dpms off` (KDE)
/// or `xset dpms force off` (X11), when installed.
pub fn screen_off() -> Result<(), String> {
    screen::off()
}

#[cfg(windows)]
mod screen {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND};

    pub fn off() -> Result<(), String> {
        // 2: the display is being shut off (1 low power, -1 on). Posted, not
        // sent: a window that hangs cannot hang ASTRA.
        // SAFETY: a message with plain numbers, no pointers.
        unsafe {
            PostMessageW(
                Some(HWND_BROADCAST),
                WM_SYSCOMMAND,
                WPARAM(SC_MONITORPOWER as usize),
                LPARAM(2),
            )
        }
        .map_err(|e| e.message())
    }
}

#[cfg(not(windows))]
mod screen {
    use std::process::{Command, Stdio};

    pub fn off() -> Result<(), String> {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let x11 = std::env::var_os("DISPLAY").is_some();
        let tries: &[(&str, &[&str], bool)] = &[
            ("kscreen-doctor", &["--dpms", "off"], wayland || x11),
            ("xset", &["dpms", "force", "off"], x11),
        ];
        for (program, args, fits) in tries {
            if !fits {
                continue;
            }
            let ran = Command::new(program)
                .args(*args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if ran.is_ok_and(|s| s.success()) {
                return Ok(());
            }
        }
        Err("unsupported".into())
    }
}

/// The level after a change: set, then moved, kept in 0–100.
pub fn next_level(now: u8, level: Option<u8>, change: Option<i32>) -> u8 {
    let base = i32::from(level.unwrap_or(now));
    (base + change.unwrap_or(0)).clamp(0, 100) as u8
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::path::Path;

    use astra_core::actions::App;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HBITMAP, HGDIOBJ,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
        COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, ILCreateFromPathW, ILFree, IShellItem, IShellItemImageFactory,
        SHCreateItemFromParsingName, SHGetKnownFolderItem, SHOpenFolderAndSelectItems, ShellExecuteW, KF_FLAG_DEFAULT, SIGDN,
        SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, SIIGBF, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// Runs `f` on a thread of its own with COM set up for the shell.
    pub(crate) fn shell<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
        std::thread::Builder::new()
            .name("astra-shell".into())
            .spawn(move || {
                // SAFETY: COM is initialised and released on this thread only.
                let ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
                let r = f();
                if ok {
                    unsafe { CoUninitialize() };
                }
                r
            })
            .map_err(|_| "system".to_string())?
            .join()
            .map_err(|_| "system".to_string())
    }

    unsafe fn name_of(item: &IShellItem, kind: SIGDN) -> Option<String> {
        let p = unsafe { item.GetDisplayName(kind) }.ok()?;
        let s = unsafe { p.to_string() }.ok();
        unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
        s
    }

    pub fn apps() -> Result<Vec<App>, String> {
        shell(|| unsafe {
            let folder: IShellItem =
                SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None).map_err(|e| e.to_string())?;
            let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems).map_err(|e| e.to_string())?;
            let mut out: Vec<App> = Vec::new();
            loop {
                let mut one = [None];
                let mut fetched = 0u32;
                if items.Next(&mut one, Some(&mut fetched)).is_err() || fetched == 0 {
                    break;
                }
                let Some(item) = one[0].take() else { break };
                let (Some(name), Some(id)) = (
                    name_of(&item, SIGDN_NORMALDISPLAY),
                    name_of(&item, SIGDN_PARENTRELATIVEPARSING),
                ) else {
                    continue;
                };
                // Web links pinned in Start are not apps.
                if id.starts_with("http://") || id.starts_with("https://") || name.is_empty() {
                    continue;
                }
                // One entry per app id: two installs with one display name
                // (a user and a system VS Code) are two apps.
                if !out.iter().any(|a| a.id == id) {
                    out.push(App { name, id });
                }
                if out.len() >= 2000 {
                    break;
                }
            }
            Ok(out)
        })?
    }

    fn execute(target: String) -> Result<(), String> {
        shell(move || {
            let target = HSTRING::from(target);
            // SAFETY: plain strings; ShellExecute's documented use from a COM thread.
            let r = unsafe { ShellExecuteW(None, w!("open"), &target, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
            // Above 32 is success; 31 is "no app for this".
            match r.0 as isize {
                n if n > 32 => Ok(()),
                31 => Err("notInstalled".to_string()),
                2 | 3 => Err("notFound".to_string()),
                _ => Err("system".to_string()),
            }
        })?
    }

    pub fn launch(app: &App) -> Result<(), String> {
        execute(format!("shell:AppsFolder\\{}", app.id))
    }

    pub fn open_uri(uri: &str) -> Result<(), String> {
        execute(uri.to_string())
    }

    pub fn open_path(path: &Path) -> Result<(), String> {
        execute(path.display().to_string())
    }

    /// The Snipping Tool editor on `path` (see `edit_image`): true once it
    /// was launched.
    fn snipping_editor(path: &Path) -> windows::core::Result<bool> {
        use std::time::Duration;
        use windows::ApplicationModel::DataTransfer::SharedStorageAccessManager;
        use windows::Foundation::Uri;
        use windows::Storage::StorageFile;
        use windows::System::Launcher;
        let file = crate::winrt::join_within(
            StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?,
            Duration::from_secs(5),
        )?;
        let token = SharedStorageAccessManager::AddFile(&file)?;
        let uri = Uri::CreateUri(&HSTRING::from(format!(
            "ms-screensketch:edit?source=ASTRA&isTemporary=false&sharedAccessToken={token}"
        )))?;
        crate::winrt::join_within(Launcher::LaunchUriAsync(&uri)?, Duration::from_secs(10))
    }

    pub fn edit_image(path: &Path) -> Result<(), String> {
        if !path.is_file() {
            return Err("notFound".into());
        }
        let p = path.to_path_buf();
        // WinRT on a thread of its own (the multithreaded apartment it wants).
        let launched = std::thread::Builder::new()
            .name("astra-edit".into())
            .spawn(move || snipping_editor(&p))
            .map_err(|_| "system".to_string())?
            .join()
            .map_err(|_| "system".to_string())?;
        match launched {
            Ok(true) => return Ok(()),
            Ok(false) => tracing::info!(target: "windows", "Snipping Tool did not take the picture; its Edit app"),
            Err(err) => tracing::info!(target: "windows", %err, "no Snipping Tool editor; the picture's Edit app"),
        }
        let target = HSTRING::from(path.as_os_str());
        let edited = shell(move || {
            // SAFETY: plain strings; ShellExecute's documented use from a COM thread.
            let r = unsafe { ShellExecuteW(None, w!("edit"), &target, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
            r.0 as isize > 32
        })?;
        if edited {
            Ok(())
        } else {
            open_path(path)
        }
    }

    pub fn reveal(path: &Path) -> Result<(), String> {
        let path = HSTRING::from(path.as_os_str());
        shell(move || unsafe {
            let pidl = ILCreateFromPathW(&path);
            if pidl.is_null() {
                return Err("notFound".to_string());
            }
            let r = SHOpenFolderAndSelectItems(pidl, None, 0);
            ILFree(Some(pidl));
            r.map_err(|_| "system".to_string())
        })?
    }

    /// A shell bitmap (32-bit, premultiplied alpha) as straight-alpha RGBA.
    unsafe fn rgba(bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
        let object = HGDIOBJ(bitmap.0);
        let mut bm = BITMAP::default();
        let got = unsafe {
            GetObjectW(
                object,
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bm as *mut BITMAP as *mut c_void),
            )
        };
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        let result = if got == 0 || w <= 0 || h <= 0 || w > 1024 || h > 1024 {
            None
        } else {
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    // Negative: rows top to bottom.
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let dc = unsafe { GetDC(None) };
            let lines = unsafe {
                GetDIBits(
                    dc,
                    bitmap,
                    0,
                    h as u32,
                    Some(px.as_mut_ptr() as *mut c_void),
                    &mut info,
                    DIB_RGB_COLORS,
                )
            };
            unsafe { ReleaseDC(None, dc) };
            (lines > 0).then(|| {
                let opaque = px.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
                for p in px.as_chunks_mut::<4>().0 {
                    p.swap(0, 2);
                    if opaque {
                        p[3] = 255;
                    } else if p[3] > 0 && p[3] < 255 {
                        let a = u32::from(p[3]);
                        for c in &mut p[..3] {
                            *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                        }
                    }
                }
                (w as u32, h as u32, px)
            })
        };
        let _ = unsafe { DeleteObject(object) };
        result
    }

    fn image(parsing: HSTRING, size: u32, flags: SIIGBF) -> Option<Vec<u8>> {
        shell(move || unsafe {
            let item: IShellItemImageFactory = SHCreateItemFromParsingName(&parsing, None).ok()?;
            let side = size.clamp(16, 256) as i32;
            let bitmap = item.GetImage(SIZE { cx: side, cy: side }, flags).ok()?;
            let (w, h, px) = rgba(bitmap)?;
            astra_core::screenshot::png_rgba(w, h, &px).ok()
        })
        .ok()
        .flatten()
    }

    pub fn app_icon(app: &App, size: u32) -> Option<Vec<u8>> {
        image(HSTRING::from(format!("shell:AppsFolder\\{}", app.id)), size, SIIGBF_ICONONLY)
    }

    pub fn thumbnail(path: &Path, size: u32) -> Option<Vec<u8>> {
        image(HSTRING::from(path.as_os_str()), size, SIIGBF_THUMBNAILONLY)
    }

    pub fn file_icon(path: &Path, size: u32) -> Option<Vec<u8>> {
        image(HSTRING::from(path.as_os_str()), size, SIIGBF_ICONONLY)
    }

    /// The files as the shell hands them to another app (those still there).
    fn files_object(paths: &[std::path::PathBuf]) -> Result<windows::Win32::System::Com::IDataObject, String> {
        use windows::Win32::UI::Shell::Common::ITEMIDLIST;
        use windows::Win32::UI::Shell::{BHID_DataObject, SHCreateShellItemArrayFromIDLists};
        // SAFETY: COM is set up on the calling thread; every list made here is freed here.
        unsafe {
            let ids: Vec<*const ITEMIDLIST> = paths
                .iter()
                .map(|p| ILCreateFromPathW(&HSTRING::from(p.as_os_str())) as *const ITEMIDLIST)
                .filter(|p| !p.is_null())
                .collect();
            if ids.is_empty() {
                return Err("gone".into());
            }
            let items = SHCreateShellItemArrayFromIDLists(&ids);
            for id in ids {
                ILFree(Some(id));
            }
            items
                .and_then(|i| i.BindToHandler(None, &BHID_DataObject))
                .map_err(|e| format!("drag: {e}"))
        }
    }

    /// What another app is given when these are dropped on it (for the tests).
    #[cfg(test)]
    pub(super) fn files_given(paths: &[std::path::PathBuf]) -> Result<Vec<std::path::PathBuf>, String> {
        use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
        use windows::Win32::System::Ole::{ReleaseStgMedium, CF_HDROP};
        use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
        let paths = paths.to_vec();
        // SAFETY: the medium is read while it is held and released once.
        shell(move || unsafe {
            let data = files_object(&paths)?;
            let how = FORMATETC {
                cfFormat: CF_HDROP.0,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            };
            let mut medium = data.GetData(&how).map_err(|e| e.to_string())?;
            let drop = HDROP(medium.u.hGlobal.0);
            let given = (0..DragQueryFileW(drop, u32::MAX, None))
                .map(|i| {
                    let mut name = [0u16; 1024];
                    let n = DragQueryFileW(drop, i, Some(&mut name));
                    String::from_utf16_lossy(&name[..n as usize]).into()
                })
                .collect();
            ReleaseStgMedium(&mut medium);
            Ok(given)
        })?
    }

    pub fn drag_files(window: crate::RawWindow, paths: &[std::path::PathBuf]) -> Result<bool, String> {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Ole::{IDropSource, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE};
        use windows::Win32::UI::Shell::SHDoDragDrop;
        // SAFETY: COM is set up on the window's thread; the object lives for the drag.
        unsafe {
            let data = files_object(paths)?;
            // No drop source of our own: the shell's default one (and its drag image).
            match SHDoDragDrop(
                Some(HWND(window as *mut c_void)),
                &data,
                None::<&IDropSource>,
                DROPEFFECT_COPY | DROPEFFECT_LINK,
            ) {
                Ok(effect) => Ok(effect != DROPEFFECT_NONE),
                // DRAGDROP_S_CANCEL and DRAGDROP_S_DROP are both fine.
                Err(e) if e.code().is_ok() => Ok(false),
                Err(e) => Err(format!("drag: {e}")),
            }
        }
    }

    pub fn open_with(path: &Path) -> Result<(), String> {
        use windows::Win32::UI::Shell::{SHOpenWithDialog, OAIF_EXEC, OAIF_HIDE_REGISTRATION, OPENASINFO};
        if !path.is_file() {
            return Err("notFound".into());
        }
        let path = HSTRING::from(path.as_os_str());
        // SAFETY: the string outlives the call, which returns once answered.
        shell(move || unsafe {
            let info = OPENASINFO {
                pcszFile: PCWSTR(path.as_ptr()),
                pcszClass: PCWSTR::null(),
                oaifInFlags: OAIF_EXEC | OAIF_HIDE_REGISTRATION,
            };
            match SHOpenWithDialog(None, &info) {
                Ok(()) => Ok(()),
                // ERROR_CANCELLED: closed without choosing.
                Err(e) if e.code().0 as u32 == 0x8007_04C7 => Ok(()),
                Err(_) => Err("system".to_string()),
            }
        })?
    }

    fn endpoint() -> Result<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume, String> {
        // The same device role as the Sound page's mixer (audio.rs), so the
        // volume the chat sets is the one the page shows.
        use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|_| "noAudio".to_string())?;
            let device = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|_| "noAudio".to_string())?;
            device.Activate(CLSCTX_ALL, None).map_err(|_| "noAudio".to_string())
        }
    }

    pub fn volume_available() -> bool {
        true
    }

    pub fn set_volume(level: Option<u8>, change: Option<i32>, mute: Option<bool>) -> Result<(u8, bool), String> {
        shell(move || unsafe {
            let v = endpoint()?;
            let now = (v.GetMasterVolumeLevelScalar().map_err(|_| "noAudio".to_string())? * 100.0).round() as u8;
            if level.is_some() || change.is_some() {
                let next = super::next_level(now, level, change);
                v.SetMasterVolumeLevelScalar(f32::from(next) / 100.0, std::ptr::null())
                    .map_err(|_| "noAudio".to_string())?;
                // Setting it, or turning it up, is wanting to hear it.
                if mute.is_none() && next > 0 && (level.is_some() || change.unwrap_or(0) > 0) {
                    let _ = v.SetMute(false, std::ptr::null());
                }
            }
            if let Some(m) = mute {
                v.SetMute(m, std::ptr::null()).map_err(|_| "noAudio".to_string())?;
            }
            let after = (v.GetMasterVolumeLevelScalar().map_err(|_| "noAudio".to_string())? * 100.0).round() as u8;
            let muted = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            Ok((after, muted))
        })?
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    use astra_core::actions::App;
    use gio::prelude::*;

    pub fn apps() -> Result<Vec<App>, String> {
        let mut out: Vec<App> = Vec::new();
        for a in gio::AppInfo::all() {
            if !a.should_show() {
                continue;
            }
            let Some(id) = a.id() else { continue };
            let name = a.display_name().to_string();
            if !name.is_empty() && !out.iter().any(|x| x.name == name) {
                out.push(App {
                    name,
                    id: id.to_string(),
                });
            }
        }
        Ok(out)
    }

    pub fn launch(app: &App) -> Result<(), String> {
        let info = gio::DesktopAppInfo::new(&app.id).ok_or_else(|| "notFound".to_string())?;
        info.launch(&[], None::<&gio::AppLaunchContext>).map_err(|e| {
            tracing::warn!(target: "windows", "app not started: {e}");
            "system".to_string()
        })
    }

    pub fn file_icon(_path: &Path, _size: u32) -> Option<Vec<u8>> {
        None
    }

    pub fn app_icon(_app: &App, _size: u32) -> Option<Vec<u8>> {
        // Theme icons need GTK's icon theme on its own thread: the card shows a letter instead.
        None
    }

    pub fn thumbnail(path: &Path, size: u32) -> Option<Vec<u8>> {
        let side = size.clamp(16, 256) as i32;
        let pixbuf = gdk_pixbuf::Pixbuf::from_file_at_scale(path, side, side, true).ok()?;
        pixbuf.save_to_bufferv("png", &[]).ok()
    }

    fn spawn(program: &str, args: &[&str]) -> Result<(), String> {
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(crate::reap)
            .map_err(|_| "system".to_string())
    }

    pub fn open_uri(uri: &str) -> Result<(), String> {
        spawn("xdg-open", &[uri])
    }

    pub fn open_path(path: &Path) -> Result<(), String> {
        if !path.exists() {
            return Err("notFound".into());
        }
        spawn("xdg-open", &[&path.display().to_string()])
    }

    pub fn edit_image(path: &Path) -> Result<(), String> {
        open_path(path)
    }

    fn file_uri(path: &Path) -> String {
        let mut out = String::from("file://");
        for b in path.display().to_string().bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    pub fn reveal(path: &Path) -> Result<(), String> {
        if !path.exists() {
            return Err("notFound".into());
        }
        // The File Manager D-Bus interface (freedesktop.org), which Files,
        // Dolphin, Nemo and others implement; else the folder itself.
        let shown = dbus::blocking::Connection::new_session().ok().and_then(|c| {
            let proxy = c.with_proxy(
                "org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                std::time::Duration::from_secs(3),
            );
            proxy
                .method_call::<(), _, _, _>("org.freedesktop.FileManager1", "ShowItems", (vec![file_uri(path)], ""))
                .ok()
        });
        if shown.is_some() {
            return Ok(());
        }
        let parent = path.parent().unwrap_or(path);
        spawn("xdg-open", &[&parent.display().to_string()])
    }

    fn which(program: &str) -> Option<PathBuf> {
        std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join(program)).find(|p| p.is_file()))
    }

    fn run(program: &str, args: &[&str]) -> Result<String, String> {
        // pactl translates its output ("Mute: yes" → "sí"): the C locale.
        // A sound server that does not answer gives an error, never a wait for ever.
        let (status, out) = crate::output_within(
            Command::new(program).env("LC_ALL", "C").args(args),
            std::time::Duration::from_secs(3),
            1 << 20,
        )
        .ok_or_else(|| "noAudio".to_string())?;
        if !status.success() {
            return Err("noAudio".into());
        }
        Ok(String::from_utf8_lossy(&out).to_string())
    }

    pub fn volume_available() -> bool {
        which("wpctl").is_some() || which("pactl").is_some()
    }

    /// (level, muted) from `wpctl get-volume` ("Volume: 0.40 [MUTED]").
    fn wpctl_now() -> Result<(u8, bool), String> {
        let s = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
        let level = s
            .split_whitespace()
            .nth(1)
            .and_then(|v| v.parse::<f32>().ok())
            .ok_or("noAudio")?;
        Ok(((level * 100.0).round().clamp(0.0, 150.0) as u8, s.contains("[MUTED]")))
    }

    /// (level, muted) from `pactl` ("Volume: front-left: 26214 /  40% / …", "Mute: no").
    fn pactl_now() -> Result<(u8, bool), String> {
        let v = run("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])?;
        let level = v
            .split('/')
            .nth(1)
            .and_then(|p| p.trim().trim_end_matches('%').parse::<u8>().ok())
            .ok_or("noAudio")?;
        let m = run("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])?;
        Ok((level, m.contains("yes")))
    }

    pub fn set_volume(level: Option<u8>, change: Option<i32>, mute: Option<bool>) -> Result<(u8, bool), String> {
        if which("wpctl").is_some() {
            let (now, _) = wpctl_now()?;
            if level.is_some() || change.is_some() {
                let next = super::next_level(now.min(100), level, change);
                run(
                    "wpctl",
                    &[
                        "set-volume",
                        "@DEFAULT_AUDIO_SINK@",
                        &format!("{:.2}", f32::from(next) / 100.0),
                    ],
                )?;
                if mute.is_none() && next > 0 && (level.is_some() || change.unwrap_or(0) > 0) {
                    let _ = run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"]);
                }
            }
            if let Some(m) = mute {
                run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", if m { "1" } else { "0" }])?;
            }
            return wpctl_now();
        }
        let (now, _) = pactl_now()?;
        if level.is_some() || change.is_some() {
            let next = super::next_level(now.min(100), level, change);
            run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &format!("{next}%")])?;
            if mute.is_none() && next > 0 && (level.is_some() || change.unwrap_or(0) > 0) {
                let _ = run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "0"]);
            }
        }
        if let Some(m) = mute {
            run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", if m { "1" } else { "0" }])?;
        }
        pactl_now()
    }

    /// The clipboard tool for this session, with its arguments.
    fn clipboard_tool() -> Option<(&'static str, &'static [&'static str])> {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        if wayland && which("wl-copy").is_some() {
            return Some(("wl-copy", &[]));
        }
        if std::env::var_os("DISPLAY").is_some() {
            if which("xclip").is_some() {
                return Some(("xclip", &["-selection", "clipboard"]));
            }
            if which("xsel").is_some() {
                return Some(("xsel", &["--clipboard", "--input"]));
            }
        }
        None
    }

    pub fn clipboard_available() -> bool {
        clipboard_tool().is_some()
    }

    pub fn set_clipboard(text: &str) -> Result<(), String> {
        let (program, args) = clipboard_tool().ok_or_else(|| "unavailable".to_string())?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "system".to_string())?;
        let written = child
            .stdin
            .take()
            .ok_or("system")
            .and_then(|mut stdin| stdin.write_all(text.as_bytes()).map_err(|_| "system"));
        // xclip and wl-copy stay behind to serve the text: their exit is
        // waited for elsewhere (stdin is closed here, so they get to it).
        crate::reap(child);
        written.map_err(str::to_string)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::path::Path;

    use astra_core::actions::App;

    pub fn apps() -> Result<Vec<App>, String> {
        Err("unavailable".into())
    }
    pub fn launch(_app: &App) -> Result<(), String> {
        Err("unavailable".into())
    }
    pub fn file_icon(_path: &Path, _size: u32) -> Option<Vec<u8>> {
        None
    }

    pub fn app_icon(_app: &App, _size: u32) -> Option<Vec<u8>> {
        None
    }
    pub fn thumbnail(_path: &Path, _size: u32) -> Option<Vec<u8>> {
        None
    }
    pub fn open_uri(_uri: &str) -> Result<(), String> {
        Err("unavailable".into())
    }
    pub fn open_path(_path: &Path) -> Result<(), String> {
        Err("unavailable".into())
    }
    pub fn edit_image(_path: &Path) -> Result<(), String> {
        Err("unavailable".into())
    }
    pub fn reveal(_path: &Path) -> Result<(), String> {
        Err("unavailable".into())
    }
    pub fn volume_available() -> bool {
        false
    }
    pub fn set_volume(_l: Option<u8>, _c: Option<i32>, _m: Option<bool>) -> Result<(u8, bool), String> {
        Err("unavailable".into())
    }
    pub fn clipboard_available() -> bool {
        false
    }
    pub fn set_clipboard(_text: &str) -> Result<(), String> {
        Err("unavailable".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_changes_stay_in_range() {
        assert_eq!(next_level(40, Some(70), None), 70);
        assert_eq!(next_level(40, None, Some(-50)), 0);
        assert_eq!(next_level(95, None, Some(10)), 100);
        assert_eq!(next_level(40, Some(20), Some(5)), 25);
        assert_eq!(next_level(40, None, None), 40);
    }

    /// Dragged out together, from different folders: another app gets them all.
    #[cfg(windows)]
    #[test]
    fn every_file_dragged_out_reaches_the_other_app() {
        let d = std::env::temp_dir().join(format!("astra-drag-{}", std::process::id()));
        std::fs::create_dir_all(d.join("otra")).unwrap();
        let files = [d.join("uno ñ.txt"), d.join("otra").join("dos.pdf"), d.join("otra")];
        std::fs::write(&files[0], b"1").unwrap();
        std::fs::write(&files[1], b"2").unwrap();
        let mut asked = files.to_vec();
        asked.push(d.join("ya no está.txt"));
        let names = |v: &[std::path::PathBuf]| v.iter().map(|p| p.file_name().unwrap().to_owned()).collect::<Vec<_>>();
        let given = imp::files_given(&asked).unwrap();
        assert_eq!(names(&given), names(&files));
        assert!(given.iter().all(|p| p.exists()));
        assert_eq!(imp::files_given(&asked[3..]).unwrap_err(), "gone");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
