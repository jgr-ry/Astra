//! The user's own sounds (Settings › Sounds › "Elegir archivo…"): a WAV, MP3
//! or OGG file, told by its first bytes (never by its name), at most 2 MB and
//! 10 seconds long. Its length is read from the file's own headers.

use serde::Serialize;

pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_SECS: f64 = 10.0;

/// What a sound file is, by its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SoundKind {
    Wav,
    Mp3,
    Ogg,
}

impl SoundKind {
    pub fn extension(self) -> &'static str {
        match self {
            SoundKind::Wav => "wav",
            SoundKind::Mp3 => "mp3",
            SoundKind::Ogg => "ogg",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            SoundKind::Wav => "audio/wav",
            SoundKind::Mp3 => "audio/mpeg",
            SoundKind::Ogg => "audio/ogg",
        }
    }
}

/// Why a file cannot be one's sound (the codes Settings words).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundFileError {
    TooLarge,
    NotSound,
    TooLong,
}

impl SoundFileError {
    pub fn code(self) -> &'static str {
        match self {
            SoundFileError::TooLarge => "soundTooLarge",
            SoundFileError::NotSound => "soundNotSound",
            SoundFileError::TooLong => "soundTooLong",
        }
    }
}

/// Checks a file's bytes: what it is, if it is a sound short and small enough.
pub fn check(bytes: &[u8]) -> Result<SoundKind, SoundFileError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(SoundFileError::TooLarge);
    }
    let kind = kind_of(bytes).ok_or(SoundFileError::NotSound)?;
    let secs = duration_of(kind, bytes).ok_or(SoundFileError::NotSound)?;
    if secs.is_nan() || secs <= 0.0 {
        return Err(SoundFileError::NotSound);
    }
    if secs > MAX_SECS + 0.05 {
        return Err(SoundFileError::TooLong);
    }
    Ok(kind)
}

/// What the file is by its first bytes.
pub fn kind_of(b: &[u8]) -> Option<SoundKind> {
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        return Some(SoundKind::Wav);
    }
    if b.starts_with(b"OggS") {
        return Some(SoundKind::Ogg);
    }
    if mp3_start(b).is_some() {
        return Some(SoundKind::Mp3);
    }
    None
}

/// How long it plays, in seconds (None: not a file of that kind after all).
pub fn duration_of(kind: SoundKind, b: &[u8]) -> Option<f64> {
    match kind {
        SoundKind::Wav => wav_secs(b),
        SoundKind::Ogg => ogg_secs(b),
        SoundKind::Mp3 => mp3_secs(b),
    }
}

fn u16le(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u32be(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn wav_secs(b: &[u8]) -> Option<f64> {
    let mut at = 12;
    let mut byte_rate = None;
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let size = u32le(b, at + 4)? as usize;
        let body = at + 8;
        if id == b"fmt " {
            let rate = u32le(b, body + 8)?;
            if rate == 0 {
                return None;
            }
            byte_rate = Some(rate);
        } else if id == b"data" {
            // A size the writer never filled in (streamed): what is there.
            let data = size.min(b.len().saturating_sub(body));
            return Some(data as f64 / f64::from(byte_rate?));
        }
        at = body.checked_add(size)?.checked_add(size & 1)?;
    }
    None
}

fn ogg_secs(b: &[u8]) -> Option<f64> {
    // The first page's packet says the codec and its rate.
    let segments = *b.get(26)? as usize;
    let first = 27 + segments;
    let head = b.get(first..)?;
    let (rate, skip) = if head.starts_with(b"\x01vorbis") {
        (u32le(head, 12)?, 0u64)
    } else if head.starts_with(b"OpusHead") {
        (48_000, u64::from(u16le(head, 10)?))
    } else {
        return None;
    };
    if rate == 0 {
        return None;
    }
    // The last page's granule position: samples so far.
    let last = b.windows(4).rposition(|w| w == b"OggS")?;
    let granule = u64::from_le_bytes(b.get(last + 6..last + 14)?.try_into().ok()?);
    if granule == u64::MAX {
        return None;
    }
    Some(granule.saturating_sub(skip) as f64 / f64::from(rate))
}

/// One MPEG audio frame's header.
#[derive(Debug, Clone, Copy)]
struct Frame {
    /// 1, 2 or 25 (2.5).
    version: u8,
    layer: u8,
    bitrate: u32,
    rate: u32,
    len: usize,
    mono: bool,
}

const BITRATES_V1: [[u32; 15]; 3] = [
    [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
    [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
    [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
];
const BITRATES_V2: [[u32; 15]; 2] = [
    [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
];

fn frame_at(b: &[u8], at: usize) -> Option<Frame> {
    let h = b.get(at..at + 4)?;
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 {
        return None;
    }
    let version = match (h[1] >> 3) & 3 {
        0 => 25,
        2 => 2,
        3 => 1,
        _ => return None,
    };
    let layer = match (h[1] >> 1) & 3 {
        1 => 3,
        2 => 2,
        3 => 1,
        _ => return None,
    };
    let bi = (h[2] >> 4) as usize;
    if bi == 0 || bi == 15 {
        return None;
    }
    let kbps = if version == 1 {
        BITRATES_V1[layer as usize - 1][bi]
    } else {
        BITRATES_V2[if layer == 1 { 0 } else { 1 }][bi]
    };
    let base = match (h[2] >> 2) & 3 {
        0 => 44_100,
        1 => 48_000,
        2 => 32_000,
        _ => return None,
    };
    let rate = match version {
        1 => base,
        2 => base / 2,
        _ => base / 4,
    };
    let pad = u32::from((h[2] >> 1) & 1);
    let bitrate = kbps * 1000;
    let len = match (layer, version) {
        (1, _) => (12 * bitrate / rate + pad) * 4,
        (3, v) if v != 1 => 72 * bitrate / rate + pad,
        _ => 144 * bitrate / rate + pad,
    } as usize;
    if len < 4 {
        return None;
    }
    Some(Frame {
        version,
        layer,
        bitrate,
        rate,
        len,
        mono: h[3] >> 6 == 3,
    })
}

/// Where the audio starts (after an ID3v2 tag), with two frames in a row
/// there (one alone could be chance).
fn mp3_start(b: &[u8]) -> Option<(usize, Frame)> {
    let mut at = 0;
    if b.starts_with(b"ID3") && b.len() >= 10 {
        let size = b[6..10].iter().fold(0usize, |n, x| (n << 7) | usize::from(x & 0x7F));
        at = 10 + size + if b[5] & 0x10 != 0 { 10 } else { 0 };
    }
    // A little padding after the tag is common; not a whole file of it.
    let end = (at + 4096).min(b.len());
    while at < end {
        if let Some(f) = frame_at(b, at) {
            if at + f.len + 4 > b.len() || frame_at(b, at + f.len).is_some() {
                return Some((at, f));
            }
        }
        at += 1;
    }
    None
}

fn mp3_secs(b: &[u8]) -> Option<f64> {
    let (at, f) = mp3_start(b)?;
    let per_frame = match (f.layer, f.version) {
        (1, _) => 384.0,
        (3, v) if v != 1 => 576.0,
        _ => 1152.0,
    };
    // A VBR file says its frame count in a Xing/Info (or VBRI) header.
    let side = match (f.version, f.mono) {
        (1, false) => 32,
        (1, true) => 17,
        (_, false) => 17,
        (_, true) => 9,
    };
    let xing = at + 4 + side;
    if matches!(b.get(xing..xing + 4), Some(b"Xing") | Some(b"Info")) {
        let flags = u32be(b, xing + 4)?;
        if flags & 1 != 0 {
            let frames = u32be(b, xing + 8)?;
            return Some(f64::from(frames) * per_frame / f64::from(f.rate));
        }
    }
    if b.get(at + 36..at + 40) == Some(b"VBRI") {
        let frames = u32be(b, at + 36 + 14)?;
        return Some(f64::from(frames) * per_frame / f64::from(f.rate));
    }
    // Constant bit rate: the bytes say it.
    Some((b.len() - at) as f64 * 8.0 / f64::from(f.bitrate))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PCM WAV of `secs` seconds (8 kHz, mono, 8-bit).
    fn wav(secs: f64) -> Vec<u8> {
        let rate = 8_000u32;
        let data = (f64::from(rate) * secs) as u32;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes()); // PCM
        v.extend_from_slice(&1u16.to_le_bytes()); // mono
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes()); // byte rate
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&8u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        v.resize(v.len() + data as usize, 128);
        v
    }

    /// A CBR MPEG-1 Layer III file: 128 kbps, 44.1 kHz, `frames` frames.
    fn mp3(frames: usize, id3: bool) -> Vec<u8> {
        let mut v = Vec::new();
        if id3 {
            v.extend_from_slice(b"ID3\x04\x00\x00\x00\x00\x00\x0A");
            v.extend_from_slice(&[0; 10]);
        }
        for _ in 0..frames {
            // 144 * 128000 / 44100 = 417 bytes, no padding.
            let mut f = vec![0xFF, 0xFB, 0x90, 0x00];
            f.resize(417, 0);
            v.extend_from_slice(&f);
        }
        v
    }

    fn ogg_page(granule: u64, payload: &[u8]) -> Vec<u8> {
        let mut v = b"OggS\x00\x02".to_vec();
        v.extend_from_slice(&granule.to_le_bytes());
        v.extend_from_slice(&[0; 12]); // serial, sequence, crc
        v.push(1);
        v.push(payload.len() as u8);
        v.extend_from_slice(payload);
        v
    }

    #[test]
    fn tells_wav_mp3_and_ogg_by_their_bytes() {
        assert_eq!(kind_of(&wav(1.0)), Some(SoundKind::Wav));
        assert_eq!(kind_of(&mp3(10, true)), Some(SoundKind::Mp3));
        assert_eq!(kind_of(&mp3(10, false)), Some(SoundKind::Mp3));
        assert_eq!(kind_of(b"OggS\x00\x02rest"), Some(SoundKind::Ogg));
        assert_eq!(kind_of(b"%PDF-1.7 not a sound at all"), None);
        assert_eq!(kind_of(b"\x89PNG\r\n\x1a\n...."), None);
        assert_eq!(kind_of(b"MZ\x90\x00"), None);
        // One frame-looking word in junk is not an MP3.
        let mut junk = vec![0u8; 3000];
        junk[100..104].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
        assert_eq!(kind_of(&junk), None);
    }

    #[test]
    fn reads_how_long_each_plays() {
        let w = duration_of(SoundKind::Wav, &wav(2.5)).unwrap();
        assert!((w - 2.5).abs() < 0.01, "{w}");
        // 100 frames × 1152 samples / 44 100 Hz ≈ 2.61 s.
        let m = duration_of(SoundKind::Mp3, &mp3(100, true)).unwrap();
        assert!((m - 2.61).abs() < 0.05, "{m}");
        let mut vorbis = b"\x01vorbis".to_vec();
        vorbis.extend_from_slice(&0u32.to_le_bytes());
        vorbis.push(2);
        vorbis.extend_from_slice(&44_100u32.to_le_bytes());
        let mut o = ogg_page(0, &vorbis);
        o.extend(ogg_page(44_100 * 3, b"audio"));
        let s = duration_of(SoundKind::Ogg, &o).unwrap();
        assert!((s - 3.0).abs() < 0.001, "{s}");
        let mut opus = b"OpusHead\x01\x02".to_vec();
        opus.extend_from_slice(&312u16.to_le_bytes());
        let mut o = ogg_page(0, &opus);
        o.extend(ogg_page(48_000 + 312, b"audio"));
        let s = duration_of(SoundKind::Ogg, &o).unwrap();
        assert!((s - 1.0).abs() < 0.001, "{s}");
    }

    #[test]
    fn a_vbr_mp3_says_its_frames() {
        let mut v = mp3(3, false);
        // Xing header 4 + 32 bytes into the first frame: 1000 frames.
        v[36..40].copy_from_slice(b"Xing");
        v[40..44].copy_from_slice(&1u32.to_be_bytes());
        v[44..48].copy_from_slice(&1000u32.to_be_bytes());
        let s = duration_of(SoundKind::Mp3, &v).unwrap();
        assert!((s - 1000.0 * 1152.0 / 44_100.0).abs() < 0.01);
        assert_eq!(check(&v), Err(SoundFileError::TooLong));
    }

    #[test]
    fn checks_size_kind_and_length() {
        assert_eq!(check(&wav(3.0)), Ok(SoundKind::Wav));
        assert_eq!(check(&wav(10.0)), Ok(SoundKind::Wav));
        assert_eq!(check(&wav(12.0)), Err(SoundFileError::TooLong));
        assert_eq!(check(b"hello"), Err(SoundFileError::NotSound));
        let big = vec![0u8; MAX_BYTES as usize + 1];
        assert_eq!(check(&big), Err(SoundFileError::TooLarge));
        // A WAV header with no data chunk is not a sound.
        assert_eq!(check(&wav(1.0)[..36]), Err(SoundFileError::NotSound));
        assert_eq!(check(&mp3(50, true)), Ok(SoundKind::Mp3));
    }
}
