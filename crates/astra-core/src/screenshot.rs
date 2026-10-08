//! A screen capture made small enough to send to an AI: scaled down (area
//! averaging) so its long edge is at most [`MAX_EDGE`] and saved as PNG, plus
//! a small preview for the chat field. Pure: the platform layer supplies the
//! pixels.

/// Anthropic's vision guide: images whose long edge is over 1568 px are
/// scaled down by the API anyway, at the cost of time.
pub const MAX_EDGE: u32 = 1568;
/// The preview shown in the chat before sending.
pub const PREVIEW_EDGE: u32 = 320;

/// RGB pixels, 3 bytes each, row after row.
#[derive(Debug, Clone, PartialEq)]
pub struct Rgb {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// The size that fits in `max` on its long edge, keeping the shape.
pub fn fit(width: u32, height: u32, max: u32) -> (u32, u32) {
    let long = width.max(height);
    if long <= max || long == 0 {
        return (width, height);
    }
    let scale = f64::from(max) / f64::from(long);
    let w = (f64::from(width) * scale).round().max(1.0) as u32;
    let h = (f64::from(height) * scale).round().max(1.0) as u32;
    (w, h)
}

/// Scales down by averaging each target pixel's area of the source (sharp
/// text, no aliasing). Never scales up.
pub fn shrink(src: &Rgb, max: u32) -> Rgb {
    let (w, h) = fit(src.width, src.height, max);
    if (w, h) == (src.width, src.height) {
        return src.clone();
    }
    let sw = src.width as usize;
    let mut data = Vec::with_capacity(w as usize * h as usize * 3);
    // Source bounds of target column/row `i`: [i*S/T, (i+1)*S/T), at least one pixel.
    let span = |i: u32, s: u32, t: u32| -> (usize, usize) {
        let a = (u64::from(i) * u64::from(s) / u64::from(t)) as usize;
        let b = ((u64::from(i) + 1) * u64::from(s) / u64::from(t)) as usize;
        (a, b.max(a + 1).min(s as usize))
    };
    let cols: Vec<(usize, usize)> = (0..w).map(|x| span(x, src.width, w)).collect();
    for y in 0..h {
        let (y0, y1) = span(y, src.height, h);
        for &(x0, x1) in &cols {
            let mut sum = [0u32; 3];
            for row in y0..y1 {
                let line = &src.data[(row * sw + x0) * 3..(row * sw + x1) * 3];
                for px in line.as_chunks::<3>().0 {
                    sum[0] += u32::from(px[0]);
                    sum[1] += u32::from(px[1]);
                    sum[2] += u32::from(px[2]);
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            data.extend(sum.map(|s| ((s + n / 2) / n) as u8));
        }
    }
    Rgb {
        width: w,
        height: h,
        data,
    }
}

/// RGBA pixels (an icon, a thumbnail) as a PNG file.
pub fn png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
        return Err("size".into());
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The image as a PNG file.
pub fn png(img: &Rgb) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&img.data).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The largest picture read back (pixels), so a huge file cannot exhaust memory.
pub const MAX_DECODE: u64 = 64_000_000;

/// A PNG file's pixels as RGBA (8 bits; greyscale, RGB and palettes expanded).
pub fn decode_png_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(|_| "image".to_string())?;
    let (w, h) = (reader.info().width, reader.info().height);
    if u64::from(w) * u64::from(h) > MAX_DECODE {
        return Err("tooBig".into());
    }
    let mut buf = vec![0; reader.output_buffer_size().ok_or("image")?];
    let frame = reader.next_frame(&mut buf).map_err(|_| "image".to_string())?;
    let data = &buf[..frame.buffer_size()];
    let rgba = match frame.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("image".into()),
    };
    Ok((w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_reads_back_as_rgba() {
        let img = Rgb {
            width: 2,
            height: 1,
            data: vec![10, 20, 30, 40, 50, 60],
        };
        let (w, h, px) = decode_png_rgba(&png(&img).unwrap()).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(px, vec![10, 20, 30, 255, 40, 50, 60, 255]);
        let rgba = png_rgba(1, 1, &[1, 2, 3, 4]).unwrap();
        assert_eq!(decode_png_rgba(&rgba).unwrap().2, vec![1, 2, 3, 4]);
        assert!(decode_png_rgba(b"not a png").is_err());
    }

    #[test]
    fn sizes_keep_their_shape_and_small_ones_stay() {
        assert_eq!(fit(2560, 1440, MAX_EDGE), (1568, 882));
        assert_eq!(fit(1080, 1920, MAX_EDGE), (882, 1568));
        assert_eq!(fit(1280, 720, MAX_EDGE), (1280, 720));
        assert_eq!(fit(0, 0, MAX_EDGE), (0, 0));
    }

    #[test]
    fn shrinking_averages_each_area() {
        // 4×2: left half black, right half white → 2×1: one black, one white.
        let mut data = Vec::new();
        for _ in 0..2 {
            data.extend([0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 255, 255]);
        }
        let img = Rgb {
            width: 4,
            height: 2,
            data,
        };
        let small = shrink(&img, 2);
        assert_eq!((small.width, small.height), (2, 1));
        assert_eq!(small.data, vec![0, 0, 0, 255, 255, 255]);
        // An odd ratio still covers every source pixel once.
        let img = Rgb {
            width: 5,
            height: 3,
            data: vec![90; 5 * 3 * 3],
        };
        let small = shrink(&img, 3);
        assert_eq!((small.width, small.height), (3, 2));
        assert!(small.data.iter().all(|&v| v == 90));
    }

    #[test]
    fn png_starts_with_its_signature() {
        let img = Rgb {
            width: 2,
            height: 2,
            data: vec![10; 12],
        };
        let bytes = png(&img).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }
}
