//! A new screenshot with what can be done with it (its thumbnail in the drop
//! for a few seconds: Copy, Edit, Send to phone, Ask the AI, Save), and the
//! screen recordings that end the same way. Pure: the clipboard's bytes, the
//! names, which capture is which. The platform reads and writes them.

use std::path::{Path, PathBuf};

/// The thumbnail's long edge in the drop (px; drawn at about half that).
pub const THUMB_EDGE: u32 = 360;

/// A capture on the clipboard and a file in the screenshots folder this close
/// in time are the same one (Snipping Tool copies, then saves): one thumbnail,
/// with the file it became.
pub const SAME_CAPTURE_MS: u64 = 8_000;

/// The apps whose pictures on the clipboard are screenshots (by their exe's
/// name): Snipping Tool (Win+Shift+S and, on Windows 11, Print Screen), the
/// older Snip & Sketch, and the usual capture tools. A picture copied from a
/// browser or an editor is not a screenshot and shows nothing.
const SCREENSHOT_TOOLS: &[&str] = &[
    "snippingtool",
    "screenclippinghost",
    "screensketch",
    "sharex",
    "greenshot",
    "lightshot",
    "flameshot",
];

/// Whether a picture put on the clipboard by `exe` (a path or a file name;
/// empty: no owner, which is what Print Screen without Snipping Tool leaves)
/// is a screenshot.
pub fn from_screenshot_tool(exe: &str) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("").trim();
    if name.is_empty() {
        return true;
    }
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_ascii_lowercase();
    SCREENSHOT_TOOLS.contains(&stem.as_str())
}

/// Whether a file that arrived at `file_ms` is the capture that reached the
/// clipboard at `clip_ms` (never one from before it).
pub fn same_capture(clip_ms: u64, file_ms: u64) -> bool {
    file_ms >= clip_ms && file_ms - clip_ms <= SAME_CAPTURE_MS
}

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The pixels of a device-independent bitmap as the clipboard holds it
/// (`CF_DIB` / `CF_DIBV5`: the header, maybe colour masks, then the rows), as
/// straight RGBA. 24- and 32-bit only (what screenshots are); rows bottom-up
/// unless the height is negative. A 32-bit picture whose alpha is all zero
/// (most apps leave it so) is opaque.
pub fn dib_to_rgba(dib: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let bad = || "image".to_string();
    let header = u32_at(dib, 0).ok_or_else(bad)? as usize;
    if !(40..=124).contains(&header) {
        return Err(bad());
    }
    let width = u32_at(dib, 4).ok_or_else(bad)? as i32;
    let height = u32_at(dib, 8).ok_or_else(bad)? as i32;
    let bits = u16_at(dib, 14).ok_or_else(bad)?;
    let compression = u32_at(dib, 16).ok_or_else(bad)?;
    let colors_used = u32_at(dib, 32).ok_or_else(bad)? as usize;
    if width <= 0 || height == 0 || !(bits == 24 || bits == 32) {
        return Err(bad());
    }
    let (w, h) = (width as u32, height.unsigned_abs());
    if u64::from(w) * u64::from(h) > crate::screenshot::MAX_DECODE {
        return Err("tooBig".into());
    }
    // Where the colours are: masks after a plain 40-byte header (BITFIELDS),
    // inside a V4/V5 header; the order Windows uses (BGRA) otherwise.
    let (mut masks, mut offset) = ([0x00ff_0000u32, 0x0000_ff00, 0x0000_00ff, 0], header);
    if compression == BI_BITFIELDS {
        // Right after the 40-byte header: as extra bytes, or V4/V5's own fields.
        for (i, m) in masks.iter_mut().take(3).enumerate() {
            *m = u32_at(dib, 40 + i * 4).ok_or_else(bad)?;
        }
        if header >= 56 {
            masks[3] = u32_at(dib, 52).ok_or_else(bad)?;
        }
        if header == 40 {
            offset += 12;
        }
    } else if compression != BI_RGB {
        return Err(bad());
    }
    // A colour table is never needed at 24/32 bits, but may be there.
    offset += colors_used * 4;
    let stride = (w as usize * bits as usize).div_ceil(32) * 4;
    let rows = dib.get(offset..offset + stride * h as usize).ok_or_else(bad)?;
    let shift = |m: u32| if m == 0 { 0 } else { m.trailing_zeros() };
    let take = |px: u32, m: u32| -> u8 {
        if m == 0 {
            return 0;
        }
        let v = (px & m) >> shift(m);
        let max = m >> shift(m);
        if max == 255 {
            v as u8
        } else {
            ((v * 255 + max / 2) / max) as u8
        }
    };
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    let mut any_alpha = false;
    for y in 0..h as usize {
        // Bottom-up unless the height says otherwise.
        let row = if height > 0 { h as usize - 1 - y } else { y };
        let line = &rows[row * stride..row * stride + stride];
        for x in 0..w as usize {
            if bits == 24 {
                let p = &line[x * 3..x * 3 + 3];
                out.extend_from_slice(&[p[2], p[1], p[0], 255]);
            } else {
                let px = u32::from_le_bytes([line[x * 4], line[x * 4 + 1], line[x * 4 + 2], line[x * 4 + 3]]);
                let a = if masks[3] != 0 {
                    take(px, masks[3])
                } else if compression == BI_RGB {
                    (px >> 24) as u8
                } else {
                    0
                };
                any_alpha |= a != 0;
                out.extend_from_slice(&[take(px, masks[0]), take(px, masks[1]), take(px, masks[2]), a]);
            }
        }
    }
    if bits == 32 && !any_alpha {
        for px in out.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }
    Ok((w, h, out))
}

/// Straight RGBA as a 32-bit `CF_DIB` (a 40-byte header, rows bottom-up,
/// BGRA), the form every app pastes.
pub fn rgba_to_dib(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
        return Err("size".into());
    }
    let mut out = Vec::with_capacity(40 + rgba.len());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&BI_RGB.to_le_bytes());
    out.extend_from_slice(&(rgba.len() as u32).to_le_bytes());
    // 96 dpi in pixels per metre, no colour table.
    out.extend_from_slice(&3780i32.to_le_bytes());
    out.extend_from_slice(&3780i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let line = width as usize * 4;
    for row in rgba.chunks_exact(line).rev() {
        for px in row.as_chunks::<4>().0 {
            out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    Ok(out)
}

/// RGBA without its alpha (screenshots are opaque), for scaling and PNG.
pub fn rgb_of(width: u32, height: u32, rgba: &[u8]) -> crate::screenshot::Rgb {
    crate::screenshot::Rgb {
        width,
        height,
        data: rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(),
    }
}

/// The time in a file name, as Windows names its captures ("2026-12-04 153012").
pub fn stamp(at: &chrono::NaiveDateTime) -> String {
    at.format("%Y-%m-%d %H%M%S").to_string()
}

/// `dir/base.ext`, or `dir/base (2).ext`… when that is taken (`taken` asks).
pub fn unique_path(dir: &Path, base: &str, ext: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(format!("{base}.{ext}"));
    if !taken(&first) {
        return first;
    }
    (2..1000)
        .map(|n| dir.join(format!("{base} ({n}).{ext}")))
        .find(|p| !taken(p))
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_screenshot_tools_count() {
        assert!(from_screenshot_tool(
            r"C:\Program Files\WindowsApps\Microsoft.ScreenSketch_11\SnippingTool\SnippingTool.exe"
        ));
        assert!(from_screenshot_tool("ScreenClippingHost.exe"));
        assert!(from_screenshot_tool("ShareX.exe"));
        // Print Screen without Snipping Tool: nobody owns the picture.
        assert!(from_screenshot_tool(""));
        assert!(!from_screenshot_tool(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe"
        ));
        assert!(!from_screenshot_tool("mspaint.exe"));
    }

    #[test]
    fn a_file_soon_after_the_clipboard_is_the_same_capture() {
        assert!(same_capture(10_000, 10_000));
        assert!(same_capture(10_000, 12_500));
        assert!(!same_capture(10_000, 10_000 + SAME_CAPTURE_MS + 1));
        // A file from before the copy is another capture.
        assert!(!same_capture(10_000, 9_000));
    }

    fn header(w: i32, h: i32, bits: u16, compression: u32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&40u32.to_le_bytes());
        b.extend_from_slice(&w.to_le_bytes());
        b.extend_from_slice(&h.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&bits.to_le_bytes());
        b.extend_from_slice(&compression.to_le_bytes());
        b.extend_from_slice(&[0; 20]);
        b
    }

    #[test]
    fn a_24_bit_dib_reads_bottom_up_with_padded_rows() {
        // 1×2: the first row in the file is the bottom one (blue), each row
        // padded to 4 bytes.
        let mut b = header(1, 2, 24, BI_RGB);
        b.extend_from_slice(&[255, 0, 0, 0]); // bottom: blue
        b.extend_from_slice(&[0, 0, 255, 0]); // top: red
        let (w, h, px) = dib_to_rgba(&b).unwrap();
        assert_eq!((w, h), (1, 2));
        assert_eq!(px, vec![255, 0, 0, 255, 0, 0, 255, 255]);
    }

    #[test]
    fn a_32_bit_dib_without_alpha_is_opaque_and_masks_are_read() {
        let mut b = header(2, -1, 32, BI_RGB);
        b.extend_from_slice(&[1, 2, 3, 0, 4, 5, 6, 0]);
        let (_, _, px) = dib_to_rgba(&b).unwrap();
        assert_eq!(px, vec![3, 2, 1, 255, 6, 5, 4, 255]);
        // BITFIELDS with the masks after the header (RGBA order in memory).
        let mut b = header(1, 1, 32, BI_BITFIELDS);
        for m in [0x0000_00ffu32, 0x0000_ff00, 0x00ff_0000] {
            b.extend_from_slice(&m.to_le_bytes());
        }
        b.extend_from_slice(&[10, 20, 30, 0]);
        let (_, _, px) = dib_to_rgba(&b).unwrap();
        assert_eq!(px, vec![10, 20, 30, 255]);
    }

    #[test]
    fn what_is_not_a_picture_is_refused() {
        assert!(dib_to_rgba(b"nope").is_err());
        assert!(dib_to_rgba(&header(1, 1, 8, BI_RGB)).is_err());
        // Rows missing.
        assert!(dib_to_rgba(&header(4, 4, 32, BI_RGB)).is_err());
    }

    #[test]
    fn rgba_goes_to_the_clipboard_and_back() {
        let rgba = vec![10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 1, 2, 3, 255];
        let dib = rgba_to_dib(2, 2, &rgba).unwrap();
        assert_eq!(dib.len(), 40 + 16);
        assert_eq!(dib_to_rgba(&dib).unwrap(), (2, 2, rgba));
        assert!(rgba_to_dib(2, 2, &[0; 3]).is_err());
    }

    #[test]
    fn names_are_stamped_and_never_overwrite() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 12, 4)
            .unwrap()
            .and_hms_opt(15, 30, 12)
            .unwrap();
        assert_eq!(stamp(&at), "2026-12-04 153012");
        let dir = Path::new("/v");
        let taken = [PathBuf::from("/v/Grabación.mp4"), PathBuf::from("/v/Grabación (2).mp4")];
        assert_eq!(
            unique_path(dir, "Otra", "mp4", |p| taken.iter().any(|t| t == p)),
            dir.join("Otra.mp4")
        );
        assert_eq!(
            unique_path(dir, "Grabación", "mp4", |p| taken.iter().any(|t| t == p)),
            dir.join("Grabación (3).mp4")
        );
    }

    #[test]
    fn rgb_drops_the_alpha() {
        let img = rgb_of(1, 1, &[1, 2, 3, 4]);
        assert_eq!(img.data, vec![1, 2, 3]);
    }
}
