//! The resting notch on the other chosen screens (ADR 0015): a plain black
//! outline in a small layered window per screen — no web view, click-through,
//! never activated, drawn once and left alone until a screen changes. The real
//! drop moves to whichever chosen screen the pointer goes to.
//!
//! Windows only; elsewhere `available()` is false and `set` does nothing.

/// One resting notch: its window (physical pixels) and its outline (logical).
#[derive(Debug, Clone, PartialEq)]
pub struct Mirror {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Physical pixels per logical pixel on its monitor.
    pub scale: f64,
    pub notch_width: f64,
    pub notch_height: f64,
    pub radius: f64,
    pub ear: f64,
    /// Island mode: a pill floating `gap` logical px below the top of the
    /// window (no ears, every corner rounded). 0 = the notch, joined to the edge.
    pub gap: f64,
    /// A white outline (Settings › Appearance › Drop colour) instead of black.
    pub light: bool,
}

/// The light outline's colour, the page's `--bg` for the light tone (bubble.css).
pub const LIGHT_RGB: [u8; 3] = [242, 242, 245];

pub fn available() -> bool {
    cfg!(windows)
}

/// How much of each pixel the notch covers (0–255), row by row: a tab hanging
/// from the top edge with rounded bottom corners and concave "ears" where it
/// meets the edge — the same outline as the closed notch the page draws — or,
/// with `gap`, the island: a pill floating below the edge.
pub fn coverage(m: &Mirror) -> Vec<u8> {
    const SS: usize = 4;
    let (w, h) = (m.width.max(0) as usize, m.height.max(0) as usize);
    let s = m.scale.max(0.5);
    // The outline is centred in the window (it may be a pixel wider when rounded up).
    let cx = (w as f64 / s) / 2.0;
    let hw = m.notch_width / 2.0;
    let r = m.radius.clamp(0.0, hw.min(m.notch_height - 1.0).max(0.0));
    let (left, right) = (cx - hw, cx + hw);
    let island = m.gap > 0.0;
    let inside = |x: f64, y: f64| -> bool {
        if island {
            // A rounded rectangle from `gap` down, radius `r` at every corner.
            let (top, bottom) = (m.gap, m.gap + m.notch_height);
            if y < top || y > bottom || x < left || x > right {
                return false;
            }
            let (x0, x1) = (left + r, right - r);
            let (y0, y1) = (top + r, bottom - r);
            let dx = if x < x0 {
                x0 - x
            } else if x > x1 {
                x - x1
            } else {
                0.0
            };
            let dy = if y < y0 {
                y0 - y
            } else if y > y1 {
                y - y1
            } else {
                0.0
            };
            return dx * dx + dy * dy <= r * r;
        }
        if y < 0.0 || y > m.notch_height {
            return false;
        }
        if x >= left && x <= right {
            // Rounded bottom corners.
            let bottom = m.notch_height - r;
            if y > bottom {
                if x < left + r {
                    return (x - (left + r)).powi(2) + (y - bottom).powi(2) <= r * r;
                }
                if x > right - r {
                    return (x - (right - r)).powi(2) + (y - bottom).powi(2) <= r * r;
                }
            }
            return true;
        }
        // The ears: the edge's corner filled, outside a circle of radius `ear`.
        if y <= m.ear && x >= left - m.ear && x < left {
            return (x - (left - m.ear)).powi(2) + (y - m.ear).powi(2) >= m.ear * m.ear;
        }
        if y <= m.ear && x > right && x <= right + m.ear {
            return (x - (right + m.ear)).powi(2) + (y - m.ear).powi(2) >= m.ear * m.ear;
        }
        false
    };
    let mut out = vec![0u8; w * h];
    for py in 0..h {
        for px in 0..w {
            let mut n = 0;
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f64 + (sx as f64 + 0.5) / SS as f64) / s;
                    let y = (py as f64 + (sy as f64 + 0.5) / SS as f64) / s;
                    if inside(x, y) {
                        n += 1;
                    }
                }
            }
            out[py * w + px] = ((n * 255 + (SS * SS) / 2) / (SS * SS)) as u8;
        }
    }
    out
}

/// Shows exactly these (the others go). Call on the UI thread.
pub fn set(mirrors: &[Mirror]) {
    imp::set(mirrors);
}

#[cfg(windows)]
mod imp {
    use super::{coverage, Mirror};
    use std::cell::RefCell;
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, ShowWindow, UpdateLayeredWindow, HTTRANSPARENT,
        MA_NOACTIVATE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSEXW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    thread_local! {
        static SHOWN: RefCell<Vec<(Mirror, HWND)>> = const { RefCell::new(Vec::new()) };
        static CLASS: RefCell<bool> = const { RefCell::new(false) };
    }

    extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            // Never in the way: clicks go to what is under it, focus stays put.
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            // SAFETY: the default handling of our own window's messages.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn register() -> bool {
        CLASS.with(|c| {
            if *c.borrow() {
                return true;
            }
            // SAFETY: a plain window class with a static name and procedure.
            let ok = unsafe {
                let instance = GetModuleHandleW(None).map(|m| m.into()).unwrap_or_default();
                let class = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(proc),
                    hInstance: instance,
                    lpszClassName: w!("ASTRA.NotchMirror"),
                    ..Default::default()
                };
                RegisterClassExW(&class) != 0
            };
            *c.borrow_mut() = ok;
            ok
        })
    }

    /// Paints the outline into the layered window (premultiplied black, or
    /// the light tone's white).
    fn paint(hwnd: HWND, m: &Mirror) -> bool {
        let alpha = coverage(m);
        let [r, g, b] = if m.light { super::LIGHT_RGB } else { [0, 0, 0] };
        // SAFETY: a DIB section the size of the window, selected into a memory
        // DC for the one UpdateLayeredWindow call, then freed.
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: m.width,
                    biHeight: -m.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let ok = match CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) if !bits.is_null() => {
                    let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, alpha.len() * 4);
                    for (px, a) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(&alpha) {
                        // BGRA, premultiplied by the coverage (black stays 0).
                        let pre = |c: u8| ((u32::from(c) * u32::from(*a) + 127) / 255) as u8;
                        px[0] = pre(b);
                        px[1] = pre(g);
                        px[2] = pre(r);
                        px[3] = *a;
                    }
                    let old = SelectObject(mem, bitmap.into());
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                        ..Default::default()
                    };
                    let r = UpdateLayeredWindow(
                        hwnd,
                        Some(screen),
                        Some(&POINT { x: m.x, y: m.y }),
                        Some(&SIZE {
                            cx: m.width,
                            cy: m.height,
                        }),
                        Some(mem),
                        Some(&POINT { x: 0, y: 0 }),
                        COLORREF(0),
                        Some(&blend),
                        ULW_ALPHA,
                    );
                    SelectObject(mem, old);
                    let _ = DeleteObject(bitmap.into());
                    r.is_ok()
                }
                _ => false,
            };
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            ok
        }
    }

    fn create(m: &Mirror) -> Option<HWND> {
        if m.width <= 0 || m.height <= 0 || !register() {
            return None;
        }
        // SAFETY: a top-most, click-through tool window of our own class.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                w!("ASTRA.NotchMirror"),
                w!(""),
                WS_POPUP,
                m.x,
                m.y,
                m.width,
                m.height,
                None,
                None,
                GetModuleHandleW(None).ok().map(|h| h.into()),
                None,
            )
            .ok()?
        };
        if !paint(hwnd, m) {
            // SAFETY: our own window, just made.
            let _ = unsafe { DestroyWindow(hwnd) };
            return None;
        }
        // SAFETY: as above.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Some(hwnd)
    }

    pub fn set(list: &[Mirror]) {
        SHOWN.with(|shown| {
            let mut shown = shown.borrow_mut();
            shown.retain(|(m, hwnd)| {
                let keep = list.contains(m);
                if !keep {
                    // SAFETY: a window this thread made.
                    let _ = unsafe { DestroyWindow(*hwnd) };
                }
                keep
            });
            for m in list {
                if !shown.iter().any(|(x, _)| x == m) {
                    if let Some(hwnd) = create(m) {
                        shown.push((m.clone(), hwnd));
                    }
                }
            }
        });
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set(_mirrors: &[super::Mirror]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outline_is_a_tab_with_ears() {
        let m = Mirror {
            x: 0,
            y: 0,
            width: 180,
            height: 28,
            scale: 1.0,
            notch_width: 168.0,
            notch_height: 28.0,
            radius: 12.0,
            ear: 6.0,
            gap: 0.0,
            light: false,
        };
        let a = coverage(&m);
        let at = |x: usize, y: usize| a[y * 180 + x];
        assert_eq!(a.len(), 180 * 28);
        assert_eq!(at(90, 14), 255, "the middle is solid");
        assert_eq!(at(90, 27), 255, "down to the bottom");
        assert_eq!(at(6, 27), 0, "the bottom corners are round");
        assert_eq!(at(5, 0), 255, "the ears fill the corner where it meets the edge");
        assert_eq!(at(174, 0), 255);
        assert_eq!(at(0, 0), 0, "and curve away from it");
        assert_eq!(at(0, 5), 0);
        assert!(a.iter().any(|&v| v > 0 && v < 255), "the edges are smooth");
    }

    #[test]
    fn the_island_is_a_pill_floating_below_the_edge() {
        let m = Mirror {
            x: 0,
            y: 0,
            width: 160,
            height: 37,
            scale: 1.0,
            notch_width: 160.0,
            notch_height: 30.0,
            radius: 15.0,
            ear: 0.0,
            gap: 7.0,
            light: false,
        };
        let a = coverage(&m);
        let at = |x: usize, y: usize| a[y * 160 + x];
        assert_eq!(at(80, 3), 0, "nothing in the gap above it");
        assert_eq!(at(80, 22), 255, "the middle is solid");
        assert_eq!(at(1, 8), 0, "the top corners are round");
        assert_eq!(at(1, 35), 0, "and the bottom ones");
        assert_eq!(at(80, 36), 255, "down to its bottom");
        assert_eq!(at(80, 7), 255, "from its top");
        assert_eq!(at(0, 22), 255, "the pill spans the window's width at its middle");
    }
}
