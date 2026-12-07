//! A picture's bytes (JPEG, PNG, HEIC where Windows reads it…) made into a
//! small square — a contact's photo for the call card (`astra_core::contacts`).
//! Scaled so its shorter side fits and cut from the middle
//! (`astra_core::contacts::cover`), then written as a JPEG (a PNG where the
//! JPEG writer fails).
//!
//! Windows: decoded, scaled and cut by Windows' imaging (WinRT
//! `BitmapDecoder` with a `BitmapTransform` whose bounds apply after the
//! scaling), written by `BitmapEncoder`. Linux: GdkPixbuf. Elsewhere: none.

/// The picture as a `side` px square (`(mime, bytes)`), or `None` when it
/// does not read. Blocking: call it off any UI thread.
pub fn square(bytes: &[u8], side: u32) -> Option<(&'static str, Vec<u8>)> {
    if bytes.is_empty() || bytes.len() > astra_core::contacts::MAX_PHOTO_BYTES {
        return None;
    }
    imp::square(bytes, side.clamp(16, 512))
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
        ColorManagementMode, ExifOrientationMode,
    };
    use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    use crate::winrt::join_within;

    const LIMIT: Duration = Duration::from_secs(10);

    pub fn square(bytes: &[u8], side: u32) -> Option<(&'static str, Vec<u8>)> {
        let bytes = bytes.to_vec();
        // WinRT wants COM: on a thread of its own, as the wallpaper's does.
        std::thread::Builder::new()
            .name("astra-photo".into())
            .spawn(move || {
                // SAFETY: COM is initialised and released on this thread only.
                let ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                let r = run(&bytes, side);
                if ok {
                    unsafe { CoUninitialize() };
                }
                r
            })
            .ok()?
            .join()
            .ok()?
    }

    fn run(bytes: &[u8], side: u32) -> Option<(&'static str, Vec<u8>)> {
        let (w, h, rgba) = decode(bytes, side)?;
        if let Some(jpeg) = encode_jpeg(w, h, &rgba) {
            return Some(("image/jpeg", jpeg));
        }
        astra_core::screenshot::png_rgba(w, h, &rgba).ok().map(|p| ("image/png", p))
    }

    fn decode(bytes: &[u8], side: u32) -> Option<(u32, u32, Vec<u8>)> {
        let stream = InMemoryRandomAccessStream::new().ok()?;
        let writer = DataWriter::CreateDataWriter(&stream).ok()?;
        writer.WriteBytes(bytes).ok()?;
        writer.StoreAsync().and_then(|op| join_within(op, LIMIT)).ok()?;
        writer.DetachStream().ok()?;
        stream.Seek(0).ok()?;
        let decoder = BitmapDecoder::CreateAsync(&stream)
            .and_then(|op| join_within(op, LIMIT))
            .ok()?;
        let (w, h) = (decoder.OrientedPixelWidth().ok()?, decoder.OrientedPixelHeight().ok()?);
        if w == 0 || h == 0 {
            return None;
        }
        let (sw, sh, x, y, s) = astra_core::contacts::cover(w, h, side);
        let transform = BitmapTransform::new().ok()?;
        transform.SetScaledWidth(sw).ok()?;
        transform.SetScaledHeight(sh).ok()?;
        transform.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
        transform
            .SetBounds(BitmapBounds {
                X: x,
                Y: y,
                Width: s,
                Height: s,
            })
            .ok()?;
        let data = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Rgba8,
                BitmapAlphaMode::Ignore,
                &transform,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::ColorManageToSRgb,
            )
            .and_then(|op| join_within(op, LIMIT))
            .ok()?;
        let px = data.DetachPixelData().ok()?.to_vec();
        (px.len() == (s * s * 4) as usize).then_some((s, s, px))
    }

    fn encode_jpeg(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
        let stream = InMemoryRandomAccessStream::new().ok()?;
        let encoder = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId().ok()?, &stream)
            .and_then(|op| join_within(op, LIMIT))
            .ok()?;
        encoder
            .SetPixelData(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Ignore, w, h, 96.0, 96.0, rgba)
            .ok()?;
        // In memory: it does not wait on anything outside this process.
        encoder.FlushAsync().ok()?.join().ok()?;
        let size = u32::try_from(stream.Size().ok()?).ok()?;
        if size == 0 {
            return None;
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
        let read = reader.LoadAsync(size).and_then(|op| join_within(op, LIMIT)).ok()?;
        let mut out = vec![0u8; read as usize];
        reader.ReadBytes(&mut out).ok()?;
        Some(out)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use gdk_pixbuf::prelude::*;
    use gdk_pixbuf::{InterpType, PixbufLoader};

    pub fn square(bytes: &[u8], side: u32) -> Option<(&'static str, Vec<u8>)> {
        let loader = PixbufLoader::new();
        loader.write(bytes).ok()?;
        loader.close().ok()?;
        let pixbuf = loader.pixbuf()?.apply_embedded_orientation()?;
        let (w, h) = (u32::try_from(pixbuf.width()).ok()?, u32::try_from(pixbuf.height()).ok()?);
        if w == 0 || h == 0 {
            return None;
        }
        let (sw, sh, x, y, s) = astra_core::contacts::cover(w, h, side);
        let scaled = pixbuf.scale_simple(sw as i32, sh as i32, InterpType::Bilinear)?;
        let cut = scaled.new_subpixbuf(x as i32, y as i32, s as i32, s as i32);
        cut.save_to_bufferv("jpeg", &[("quality", "85")])
            .ok()
            .map(|b| ("image/jpeg", b))
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn square(_bytes: &[u8], _side: u32) -> Option<(&'static str, Vec<u8>)> {
        None
    }
}
