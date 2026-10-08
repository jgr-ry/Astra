//! The text in a picture ("Copiar texto" on a screenshot, ADR 0015), on the PC.
//!
//! - **Windows**: `Windows.Media.Ocr` with the languages of the user's profile
//!   (Spanish, English… as installed in Windows), the engine PowerToys' Text
//!   Extractor uses. Nothing leaves the PC.
//! - **Linux**: not offered (no OCR engine ships with the desktop).

/// Text can be read from pictures here (the languages are checked when used).
pub fn available() -> bool {
    cfg!(windows)
}

/// What the engine found, line by line, and the language it read in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub language: String,
}

/// Reads the text in an RGBA picture.
pub fn recognize(rgba: &[u8], width: u32, height: u32) -> Result<Text, String> {
    if width == 0 || height == 0 || rgba.len() != (width as usize) * (height as usize) * 4 {
        return Err("image".into());
    }
    imp::recognize(rgba, width, height)
}

/// Reads the text in a picture file of any format Windows can open (JPEG,
/// BMP, WebP, HEIC with its extension…), decoded at full size up to what the
/// engine reads. `Err("image")` when Windows cannot decode it.
pub fn recognize_file(path: &std::path::Path) -> Result<Text, String> {
    let bytes = std::fs::read(path).map_err(|_| "gone".to_string())?;
    imp::recognize_file(bytes)
}

/// Halves a picture until both sides fit `max` (box filter, RGBA).
pub fn shrink_to(rgba: &[u8], width: u32, height: u32, max: u32) -> (Vec<u8>, u32, u32) {
    let (mut px, mut w, mut h) = (rgba.to_vec(), width, height);
    while (w > max || h > max) && w > 1 && h > 1 {
        let (nw, nh) = (w / 2, h / 2);
        let mut out = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |xx: u32, yy: u32| u32::from(px[((yy * w + xx) * 4 + c) as usize]);
                    let sum = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
                    out[((y * nw + x) * 4 + c) as usize] = (sum / 4) as u8;
                }
            }
        }
        px = out;
        w = nw;
        h = nh;
    }
    (px, w, h)
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode, SoftwareBitmap,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    use super::Text;
    use crate::winrt::join_within;

    const LIMIT: Duration = Duration::from_secs(20);

    fn engine() -> Result<OcrEngine, String> {
        if let Ok(e) = OcrEngine::TryCreateFromUserProfileLanguages() {
            return Ok(e);
        }
        for tag in ["es-ES", "en-US"] {
            let Ok(lang) = Language::CreateLanguage(&HSTRING::from(tag)) else {
                continue;
            };
            if OcrEngine::IsLanguageSupported(&lang).unwrap_or(false) {
                if let Ok(e) = OcrEngine::TryCreateFromLanguage(&lang) {
                    return Ok(e);
                }
            }
        }
        Err("noLanguage".into())
    }

    fn read(rgba: &[u8], width: u32, height: u32) -> Result<Text, String> {
        let engine = engine()?;
        let max = OcrEngine::MaxImageDimension().unwrap_or(2600).max(64);
        let (px, w, h) = super::shrink_to(rgba, width, height, max);
        // RGBA → BGRA, the engine's pixel format.
        let mut bgra = px;
        for p in bgra.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        let ocr = |e: windows::core::Error| format!("ocr: {e}");
        let writer = DataWriter::new().map_err(ocr)?;
        writer.WriteBytes(&bgra).map_err(ocr)?;
        let buffer = writer.DetachBuffer().map_err(ocr)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32).map_err(ocr)?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .and_then(|op| join_within(op, LIMIT))
            .map_err(ocr)?;
        let mut lines = Vec::new();
        for line in result.Lines().map_err(ocr)? {
            if let Ok(t) = line.Text() {
                lines.push(t.to_string());
            }
        }
        let language = engine
            .RecognizerLanguage()
            .and_then(|l| l.LanguageTag())
            .map(|t| t.to_string())
            .unwrap_or_default();
        Ok(Text {
            text: lines.join("\n"),
            language,
        })
    }

    /// The file's picture as RGBA, scaled down (by the decoder) to what the
    /// engine reads at most.
    fn decode(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
        let image = |_: windows::core::Error| "image".to_string();
        let stream = InMemoryRandomAccessStream::new().map_err(image)?;
        let writer = DataWriter::CreateDataWriter(&stream).map_err(image)?;
        writer.WriteBytes(bytes).map_err(image)?;
        writer.StoreAsync().and_then(|op| join_within(op, LIMIT)).map_err(image)?;
        writer.DetachStream().map_err(image)?;
        stream.Seek(0).map_err(image)?;
        let decoder = BitmapDecoder::CreateAsync(&stream)
            .and_then(|op| join_within(op, LIMIT))
            .map_err(image)?;
        let (w, h) = (decoder.PixelWidth().map_err(image)?, decoder.PixelHeight().map_err(image)?);
        if w == 0 || h == 0 {
            return Err("image".into());
        }
        let max = OcrEngine::MaxImageDimension().unwrap_or(2600).max(64);
        let scale = (f64::from(max) / f64::from(w.max(h))).min(1.0);
        let (nw, nh) = (((f64::from(w) * scale) as u32).max(1), ((f64::from(h) * scale) as u32).max(1));
        let transform = BitmapTransform::new().map_err(image)?;
        transform.SetScaledWidth(nw).map_err(image)?;
        transform.SetScaledHeight(nh).map_err(image)?;
        transform.SetInterpolationMode(BitmapInterpolationMode::Fant).map_err(image)?;
        let data = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Rgba8,
                BitmapAlphaMode::Ignore,
                &transform,
                ExifOrientationMode::IgnoreExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )
            .and_then(|op| join_within(op, LIMIT))
            .map_err(image)?;
        let px = data.DetachPixelData().map_err(image)?.to_vec();
        if px.len() != (nw as usize) * (nh as usize) * 4 {
            return Err("image".into());
        }
        Ok((px, nw, nh))
    }

    /// Runs `f` on a thread of its own with COM (MTA), as WinRT wants.
    fn on_ocr_thread<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
        std::thread::Builder::new()
            .name("astra-ocr".into())
            .spawn(move || {
                // SAFETY: COM is initialised and released on this thread only.
                let ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                let r = f();
                if ok {
                    unsafe { CoUninitialize() };
                }
                r
            })
            .map_err(|_| "system".to_string())?
            .join()
            .map_err(|_| "system".to_string())?
    }

    pub fn recognize(rgba: &[u8], width: u32, height: u32) -> Result<Text, String> {
        let px = rgba.to_vec();
        on_ocr_thread(move || read(&px, width, height))
    }

    pub fn recognize_file(bytes: Vec<u8>) -> Result<Text, String> {
        on_ocr_thread(move || {
            let (px, w, h) = decode(&bytes)?;
            read(&px, w, h)
        })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Text;

    pub fn recognize(_rgba: &[u8], _width: u32, _height: u32) -> Result<Text, String> {
        Err("unsupported".into())
    }

    pub fn recognize_file(_bytes: Vec<u8>) -> Result<Text, String> {
        Err("unsupported".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_pictures_are_halved_to_fit() {
        let px = vec![200u8; 10 * 6 * 4];
        let (out, w, h) = shrink_to(&px, 10, 6, 4);
        assert_eq!((w, h), (2, 1));
        assert_eq!(out.len(), 2 * 4);
        assert!(out.iter().all(|&v| v == 200));
        let (same, w, h) = shrink_to(&px, 10, 6, 100);
        assert_eq!((w, h), (10, 6));
        assert_eq!(same, px);
    }

    #[test]
    fn a_wrong_size_is_refused() {
        assert_eq!(recognize(&[0; 12], 2, 2), Err("image".into()));
    }
}
