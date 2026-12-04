//! A picture of the screen for the chat ("what is this on screen?"), taken
//! only when the user presses the button, of the monitor the drop is on, and
//! without ASTRA in it:
//!
//! - **Windows**: the screen is copied with GDI (`BitBlt` from the screen DC).
//!   The drop's window is left out by setting its display affinity to
//!   `WDA_EXCLUDEFROMCAPTURE` (Windows 10 2004+) for the moment of the copy —
//!   Microsoft's documented way to keep a window out of captures. Older
//!   builds would paint it black instead, so there the page hides itself.
//! - **Linux, X11**: the root window's image (`GetImage`), which is what is on
//!   screen; there is no way to leave one window out, so the page hides itself
//!   for the moment of the capture.
//! - **Wayland**: an app may not read the screen (only through a portal that
//!   asks the user every time); not offered.

use astra_core::screenshot::Rgb;

use crate::RawWindow;

/// How the drop stays out of a capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// The system leaves the window out.
    Exclude,
    /// The page must hide itself first.
    Hide,
}

impl Method {
    pub fn id(self) -> &'static str {
        match self {
            Method::Exclude => "exclude",
            Method::Hide => "hide",
        }
    }
}

/// Whether ASTRA can see the screen here, and how it keeps itself out.
pub fn method() -> Option<Method> {
    imp::method()
}

/// Keeps one of ASTRA's own windows out of every capture for its whole life
/// (the snipping layer), where the system can: it may still be fading away
/// when the screen is copied. False where it cannot (the window must be gone
/// from the screen first).
pub fn keep_out(window: RawWindow) -> bool {
    imp::keep_out(window)
}

/// Keeps the drop's window out of captures while the screen is recorded
/// (`on`), then lets it back in. False where the system cannot leave it out
/// (the recording then shows it).
pub fn hold_out(window: RawWindow, on: bool) -> bool {
    imp::hold_out(window, on)
}

/// The screen rectangle (physical pixels) as RGB. `exclude` is the drop's
/// window (left out where the system can).
pub fn screen(x: i32, y: i32, width: u32, height: u32, exclude: RawWindow) -> Result<Rgb, String> {
    if width == 0 || height == 0 || width > 16_384 || height > 16_384 {
        return Err("capture".into());
    }
    imp::screen(x, y, width, height, exclude)
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    use astra_core::screenshot::Rgb;
    use windows::core::w;
    use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};

    use super::Method;
    use crate::RawWindow;

    /// Windows 10 2004, where `WDA_EXCLUDEFROMCAPTURE` arrived.
    const EXCLUDE_BUILD: u32 = 19041;

    fn build() -> u32 {
        let mut buf = [0u16; 32];
        let mut size = std::mem::size_of_val(&buf) as u32;
        let ok = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
                w!("CurrentBuildNumber"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        } == ERROR_SUCCESS;
        if !ok {
            return 0;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).trim().parse().unwrap_or(0)
    }

    pub fn method() -> Option<Method> {
        static METHOD: std::sync::OnceLock<Method> = std::sync::OnceLock::new();
        Some(*METHOD.get_or_init(|| {
            if build() >= EXCLUDE_BUILD {
                Method::Exclude
            } else {
                Method::Hide
            }
        }))
    }

    pub fn keep_out(window: RawWindow) -> bool {
        window != 0
            && method() == Some(Method::Exclude)
            && unsafe { SetWindowDisplayAffinity(HWND(window as *mut c_void), WDA_EXCLUDEFROMCAPTURE) }.is_ok()
    }

    /// The drop is held out of captures (a recording): a picture for the
    /// chat leaves it out as well, and does not let it back in afterwards.
    static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub fn hold_out(window: RawWindow, on: bool) -> bool {
        use std::sync::atomic::Ordering;
        if window == 0 || method() != Some(Method::Exclude) {
            return false;
        }
        HELD.store(on, Ordering::Relaxed);
        let affinity = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        unsafe { SetWindowDisplayAffinity(HWND(window as *mut c_void), affinity) }.is_ok()
    }

    pub fn screen(x: i32, y: i32, width: u32, height: u32, exclude: RawWindow) -> Result<Rgb, String> {
        let window = HWND(exclude as *mut c_void);
        let wanted = exclude != 0 && method() == Some(Method::Exclude);
        let excluded = wanted && unsafe { SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) }.is_ok();
        if wanted && !excluded {
            // The page did not hide itself (it was told Windows would leave it
            // out): no picture rather than one with the chat in it.
            tracing::warn!(target: "windows", "cannot leave ASTRA out of the capture");
            return Err("capture".into());
        }
        if excluded {
            // The next two compositions are drawn without the window.
            unsafe {
                let _ = DwmFlush();
                let _ = DwmFlush();
            }
        }
        let shot = copy(x, y, width, height);
        if excluded && !HELD.load(std::sync::atomic::Ordering::Relaxed) {
            unsafe {
                let _ = SetWindowDisplayAffinity(window, WDA_NONE);
            }
        }
        tracing::info!(target: "windows", width, height, excluded, ok = shot.is_ok(), "screen captured");
        shot
    }

    fn copy(x: i32, y: i32, width: u32, height: u32) -> Result<Rgb, String> {
        let (w, h) = (width as i32, height as i32);
        let mut bgra = vec![0u8; width as usize * height as usize * 4];
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return Err("capture".into());
            }
            let mem = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(mem, bitmap.into());
            // CAPTUREBLT: layered windows (menus, tooltips) are in the copy too.
            let copied = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY | CAPTUREBLT).is_ok();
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
            SelectObject(mem, old);
            let rows = if copied {
                GetDIBits(
                    mem,
                    bitmap,
                    0,
                    height,
                    Some(bgra.as_mut_ptr().cast()),
                    &mut info,
                    DIB_RGB_COLORS,
                )
            } else {
                0
            };
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            if rows != h {
                return Err("capture".into());
            }
        }
        let mut data = Vec::with_capacity(width as usize * height as usize * 3);
        for px in bgra.as_chunks::<4>().0 {
            data.extend([px[2], px[1], px[0]]);
        }
        Ok(Rgb { width, height, data })
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use astra_core::screenshot::Rgb;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, ImageFormat, ImageOrder};
    use x11rb::rust_connection::RustConnection;

    use super::Method;
    use crate::RawWindow;

    pub fn method() -> Option<Method> {
        (!crate::wayland_session() && std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())).then_some(Method::Hide)
    }

    /// X11 copies whatever is on screen: the window has to be gone first.
    pub fn keep_out(_window: RawWindow) -> bool {
        false
    }

    pub fn hold_out(_window: RawWindow, _on: bool) -> bool {
        false
    }

    pub fn screen(x: i32, y: i32, width: u32, height: u32, _exclude: RawWindow) -> Result<Rgb, String> {
        if method().is_none() {
            return Err("capture".into());
        }
        // A connection of its own: a whole screen takes a moment to arrive, and
        // the drop's driver keeps reading the pointer meanwhile.
        let (conn, screen) = RustConnection::connect(None).map_err(|_| "capture".to_string())?;
        let setup = conn.setup();
        let root = setup.roots.get(screen).ok_or("capture")?;
        let (Ok(x), Ok(y), Ok(w), Ok(h)) = (
            i16::try_from(x),
            i16::try_from(y),
            u16::try_from(width),
            u16::try_from(height),
        ) else {
            return Err("capture".into());
        };
        let image = conn
            .get_image(ImageFormat::Z_PIXMAP, root.root, x, y, w, h, !0)
            .map_err(|_| "capture".to_string())?
            .reply()
            .map_err(|_| "capture".to_string())?;
        // Only the usual layout: 24 or 32 bits deep, 32 bits a pixel, B G R x.
        let bpp = setup
            .pixmap_formats
            .iter()
            .find(|f| f.depth == image.depth)
            .map(|f| f.bits_per_pixel);
        if bpp != Some(32) || setup.image_byte_order != ImageOrder::LSB_FIRST || !matches!(image.depth, 24 | 32) {
            tracing::info!(target: "windows", depth = image.depth, ?bpp, "screen format not supported");
            return Err("capture".into());
        }
        let n = usize::from(w) * usize::from(h);
        if image.data.len() < n * 4 {
            return Err("capture".into());
        }
        let mut data = Vec::with_capacity(n * 3);
        for px in image.data.as_chunks::<4>().0.iter().take(n) {
            data.extend([px[2], px[1], px[0]]);
        }
        tracing::info!(target: "windows", width, height, "screen captured");
        Ok(Rgb { width, height, data })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use astra_core::screenshot::Rgb;

    use super::Method;
    use crate::RawWindow;

    pub fn method() -> Option<Method> {
        None
    }

    pub fn keep_out(_window: RawWindow) -> bool {
        false
    }

    pub fn hold_out(_window: RawWindow, _on: bool) -> bool {
        false
    }

    pub fn screen(_x: i32, _y: i32, _width: u32, _height: u32, _exclude: RawWindow) -> Result<Rgb, String> {
        Err("capture".into())
    }
}
