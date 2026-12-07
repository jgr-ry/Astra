//! The desktop wallpaper, for Settings › Appearance › Accent colour ›
//! «Wallpaper» and the glass's tint: which picture it is (cheap, to tell a
//! change: no decoding) and the picture itself, shrunk (its colour is picked
//! by astra-core `wallpaper`).
//!
//! Windows: the file `SystemParametersInfo(SPI_GETDESKWALLPAPER)` names;
//! when there is none or it is gone (a slideshow, Spotlight), Windows' own
//! copy of what shows (`%APPDATA%\Microsoft\Windows\Themes\TranscodedWallpaper`);
//! a plain colour background is that colour. Decoded and shrunk by Windows'
//! imaging (WinRT `BitmapDecoder`). Elsewhere: none (the accent stays the
//! system's).

/// A shrunk picture: rows of `width` sRGB pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub pixels: Vec<[u8; 3]>,
}

/// What identifies the wallpaper on show now (its file, size and time, or
/// the plain colour): the same string means the same picture. `None` where
/// it cannot be told.
pub fn signature() -> Option<String> {
    imp::signature()
}

/// The wallpaper, shrunk so its longer side is at most `max_side` px.
/// Blocking (reads and decodes the file): call it off any UI thread.
pub fn picture(max_side: u32) -> Option<Picture> {
    imp::picture(max_side.max(1))
}

#[cfg(windows)]
mod imp {
    use std::path::PathBuf;
    use std::time::Duration;

    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    };
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use windows::Win32::Graphics::Gdi::{GetSysColor, COLOR_BACKGROUND};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    use super::Picture;
    use crate::winrt::join_within;

    const LIMIT: Duration = Duration::from_secs(10);
    /// A wallpaper bigger than this is not read (an 8K PNG is ~100 MB raw,
    /// but its file is far smaller).
    const MAX_FILE: u64 = 64 * 1024 * 1024;

    /// The file Windows says is the wallpaper ("" with a plain colour).
    fn named() -> Option<PathBuf> {
        let mut buf = [0u16; 1024];
        // SAFETY: the buffer outlives the call and its length in characters is given.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                buf.len() as u32,
                Some(buf.as_mut_ptr().cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        ok.ok()?;
        let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        let path = String::from_utf16_lossy(&buf[..len]);
        let path = path.trim();
        (!path.is_empty()).then(|| PathBuf::from(path))
    }

    /// Windows' copy of the picture on show (slideshows and Spotlight too).
    fn transcoded() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
    }

    /// The picture to read: the named file if it is there, else Windows' copy.
    fn file() -> Option<PathBuf> {
        named()
            .filter(|p| p.is_file())
            .or_else(|| transcoded().filter(|p| p.is_file()))
    }

    fn plain_colour() -> [u8; 3] {
        // SAFETY: a plain query of a system colour.
        let c = unsafe { GetSysColor(COLOR_BACKGROUND) };
        [(c & 0xff) as u8, ((c >> 8) & 0xff) as u8, ((c >> 16) & 0xff) as u8]
    }

    fn stamp(p: &std::path::Path) -> String {
        let meta = std::fs::metadata(p).ok();
        let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let time = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis())
            .unwrap_or(0);
        format!("{}|{len}|{time}", p.display())
    }

    pub fn signature() -> Option<String> {
        // Windows' copy changes with each slide even when the name does not.
        let copy = transcoded().map(|p| stamp(&p)).unwrap_or_default();
        Some(match file() {
            Some(p) => format!("{}#{copy}", stamp(&p)),
            None => format!("colour:{:?}", plain_colour()),
        })
    }

    pub fn picture(max_side: u32) -> Option<Picture> {
        let Some(path) = file() else {
            return Some(Picture {
                width: 1,
                pixels: vec![plain_colour()],
            });
        };
        if std::fs::metadata(&path).ok()?.len() > MAX_FILE {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        // WinRT wants COM: on a thread of its own, as the OCR does.
        std::thread::Builder::new()
            .name("astra-wallpaper-decode".into())
            .spawn(move || {
                // SAFETY: COM is initialised and released on this thread only.
                let ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                let r = decode(&bytes, max_side);
                if ok {
                    unsafe { CoUninitialize() };
                }
                r
            })
            .ok()?
            .join()
            .ok()?
    }

    fn decode(bytes: &[u8], max_side: u32) -> Option<Picture> {
        let stream = InMemoryRandomAccessStream::new().ok()?;
        let writer = DataWriter::CreateDataWriter(&stream).ok()?;
        writer.WriteBytes(bytes).ok()?;
        writer.StoreAsync().and_then(|op| join_within(op, LIMIT)).ok()?;
        writer.DetachStream().ok()?;
        stream.Seek(0).ok()?;
        let decoder = BitmapDecoder::CreateAsync(&stream)
            .and_then(|op| join_within(op, LIMIT))
            .ok()?;
        let (w, h) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
        if w == 0 || h == 0 {
            return None;
        }
        let (nw, nh) = super::shrunk(w, h, max_side);
        let transform = BitmapTransform::new().ok()?;
        transform.SetScaledWidth(nw).ok()?;
        transform.SetScaledHeight(nh).ok()?;
        transform.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
        let data = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Rgba8,
                BitmapAlphaMode::Ignore,
                &transform,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )
            .and_then(|op| join_within(op, LIMIT))
            .ok()?;
        let px = data.DetachPixelData().ok()?.to_vec();
        super::from_rgba(&px, nw as usize)
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn signature() -> Option<String> {
        None
    }

    pub fn picture(_max_side: u32) -> Option<super::Picture> {
        None
    }
}

/// `w` × `h` scaled down (never up) so the longer side is `max_side`.
#[cfg_attr(not(windows), allow(dead_code))]
fn shrunk(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    let k = (f64::from(max_side) / f64::from(w.max(h))).min(1.0);
    (
        ((f64::from(w) * k).round() as u32).max(1),
        ((f64::from(h) * k).round() as u32).max(1),
    )
}

/// RGBA rows into a picture; `None` unless they fill whole rows.
#[cfg_attr(not(windows), allow(dead_code))]
fn from_rgba(rgba: &[u8], width: usize) -> Option<Picture> {
    let (px, rest) = rgba.as_chunks::<4>();
    if width == 0 || px.is_empty() || !rest.is_empty() || px.len() % width != 0 {
        return None;
    }
    Some(Picture {
        width,
        pixels: px.iter().map(|p| [p[0], p[1], p[2]]).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_shrunk_to_its_longer_side_never_grown() {
        assert_eq!(shrunk(3840, 2160, 96), (96, 54));
        assert_eq!(shrunk(1080, 1920, 96), (54, 96));
        assert_eq!(shrunk(40, 30, 96), (40, 30));
        assert_eq!(shrunk(10_000, 1, 96), (96, 1));
    }

    #[test]
    fn rgba_rows_become_pixels_and_broken_buffers_none() {
        let p = from_rgba(&[1, 2, 3, 255, 4, 5, 6, 0], 2).unwrap();
        assert_eq!(p.pixels, vec![[1, 2, 3], [4, 5, 6]]);
        assert_eq!(from_rgba(&[1, 2, 3], 1), None);
        assert_eq!(from_rgba(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], 2), None);
        assert_eq!(from_rgba(&[], 2), None);
    }
}
