//! The colour a wallpaper suggests (Settings › Appearance › Accent colour ›
//! «Wallpaper») and how bright its top is (where the island and the panel
//! hang), for the glass's tint. Pure: the platform reads the picture and
//! shrinks it (astra-platform `wallpaper`); this picks the colour.
//!
//! How: the pixels go to Oklab (a space where distances look like the
//! differences people see), a k-means groups them into a few colours, and
//! the one picked has the most of both area and colour: a big grey sky does
//! not beat a sunset that fills a third of the picture, and a red speck does
//! not win either. Then it is tamed: vivid but not neon (its chroma is
//! capped), never too dark or too light, and dark enough that white text on
//! it reads at 4.5:1 (WCAG AA), as on Windows' own accent colours.

/// An sRGB colour.
pub type Rgb = [u8; 3];

/// What a wallpaper says about how ASTRA should look over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallpaperLook {
    /// The accent, or `None` when the wallpaper has no colour to speak of
    /// (black and white, greys): then the system's accent stays.
    pub accent: Option<Rgb>,
    /// Mean relative luminance (0 black – 1 white) of the top fifth.
    pub top_luminance: f64,
}

/// Colours the k-means looks for.
const K: usize = 6;
const ROUNDS: usize = 12;
/// A colour covering less of the picture than this is a speck: never the accent.
const MIN_SHARE: f64 = 0.03;
/// Below this chroma (Oklab) a colour is a grey.
const MIN_CHROMA: f64 = 0.035;
/// The accent's chroma: at least this vivid…
const MIN_ACCENT_CHROMA: f64 = 0.09;
/// …and no more than this: ASTRA's own blue (#0a84ff) is 0.19, an sRGB
/// primary 0.26–0.32 (neon).
const MAX_ACCENT_CHROMA: f64 = 0.19;
/// The accent's lightness (Oklab L).
const LIGHTNESS: (f64, f64) = (0.42, 0.66);
/// Yellows, limes and aquas are light by nature: from a light one, a light
/// accent that takes black text (the UI's `onAccent` picks black over a
/// relative luminance of 0.4) instead of an olive or a teal.
const LIGHT_LIGHTNESS: (f64, f64) = (0.8, 0.86);
/// A light accent is softer still: at this lightness more would glow.
const MAX_LIGHT_CHROMA: f64 = 0.14;
const LIGHT_HUES: (f64, f64) = (75.0, 205.0);
const LIGHT_LUMINANCE: f64 = 0.4;
/// The text on the accent (white, or black on a light one) reads at least
/// this well (WCAG AA).
pub const MIN_CONTRAST: f64 = 4.5;

/// The look of a picture given as rows of `width` pixels. `None` for an
/// empty picture.
pub fn analyse(pixels: &[Rgb], width: usize) -> Option<WallpaperLook> {
    if pixels.is_empty() || width == 0 {
        return None;
    }
    let rows = pixels.len().div_ceil(width);
    let top = (rows / 5).max(1) * width;
    let top_px = &pixels[..top.min(pixels.len())];
    let top_luminance = top_px.iter().map(|p| luminance(*p)).sum::<f64>() / top_px.len() as f64;
    Some(WallpaperLook {
        accent: accent(pixels),
        top_luminance,
    })
}

/// The accent a picture suggests, tamed (see the module).
pub fn accent(pixels: &[Rgb]) -> Option<Rgb> {
    let lab: Vec<Lab> = pixels.iter().map(|p| to_oklab(*p)).collect();
    let clusters = kmeans(&lab);
    let total = lab.len() as f64;
    let best = clusters
        .iter()
        .filter(|(_, n)| *n as f64 / total >= MIN_SHARE)
        .map(|(c, n)| (c, score(c, *n as f64 / total)))
        .filter(|(_, s)| *s > 0.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    Some(tame(*best.0))
}

/// `#rrggbb`.
pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// WCAG relative luminance, 0–1.
pub fn luminance(c: Rgb) -> f64 {
    let [r, g, b] = c.map(|v| to_linear(f64::from(v) / 255.0));
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// How well white text reads on `c` (WCAG contrast ratio, 1–21).
pub fn contrast_with_white(c: Rgb) -> f64 {
    1.05 / (luminance(c) + 0.05)
}

/// Area counts, but colour counts more: the square root of the share times
/// the chroma, less for colours near black or white.
fn score(c: &Lab, share: f64) -> f64 {
    let chroma = c.chroma();
    if chroma < MIN_CHROMA {
        return 0.0;
    }
    let edge = if c.l < 0.18 || c.l > 0.96 { 0.35 } else { 1.0 };
    share.sqrt() * chroma.min(0.22) * edge
}

/// Vivid but not neon, its text readable on it, in sRGB: mid-light with
/// white text, or (from a light yellow, lime or aqua) light with black text.
fn tame(c: Lab) -> Rgb {
    let hue = c.b.atan2(c.a);
    let chroma = c.chroma().clamp(MIN_ACCENT_CHROMA, MAX_ACCENT_CHROMA);
    let degrees = hue.to_degrees().rem_euclid(360.0);
    if c.l >= LIGHT_LIGHTNESS.0 && (LIGHT_HUES.0..=LIGHT_HUES.1).contains(&degrees) {
        let mut l = c.l.clamp(LIGHT_LIGHTNESS.0, LIGHT_LIGHTNESS.1);
        while l <= 0.97 {
            let rgb = in_gamut(l, chroma.min(MAX_LIGHT_CHROMA), hue);
            if luminance(rgb) > LIGHT_LUMINANCE {
                return rgb;
            }
            l += 0.01;
        }
    }
    let mut l = c.l.clamp(LIGHTNESS.0, LIGHTNESS.1);
    loop {
        let rgb = in_gamut(l, chroma, hue);
        if contrast_with_white(rgb) >= MIN_CONTRAST || l <= 0.2 {
            return rgb;
        }
        l -= 0.01;
    }
}

/// Into the sRGB gamut by giving up chroma, never hue or lightness.
fn in_gamut(l: f64, mut chroma: f64, hue: f64) -> Rgb {
    loop {
        if let Some(rgb) = from_oklab(l, chroma, hue) {
            return rgb;
        }
        if chroma <= 0.01 {
            return grey(l);
        }
        chroma *= 0.96;
    }
}

/// How well the accent's own text reads on it: black on a light accent
/// (as the UI's `onAccent` chooses), white otherwise.
pub fn text_contrast(c: Rgb) -> f64 {
    let y = luminance(c);
    if y > LIGHT_LUMINANCE {
        (y + 0.05) / 0.05
    } else {
        1.05 / (y + 0.05)
    }
}

fn grey(l: f64) -> Rgb {
    let v = to_srgb_u8(l.powi(3));
    [v, v, v]
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Lab {
    l: f64,
    a: f64,
    b: f64,
}

impl Lab {
    fn chroma(&self) -> f64 {
        self.a.hypot(self.b)
    }

    fn distance2(&self, o: &Lab) -> f64 {
        (self.l - o.l).powi(2) + (self.a - o.a).powi(2) + (self.b - o.b).powi(2)
    }
}

/// `K` colours and how many pixels each has, deterministic: the first centre
/// is the mean, each next one the pixel farthest from those already chosen.
fn kmeans(px: &[Lab]) -> Vec<(Lab, usize)> {
    if px.is_empty() {
        return Vec::new();
    }
    let n = px.len() as f64;
    let mean = px.iter().fold(Lab { l: 0.0, a: 0.0, b: 0.0 }, |m, p| Lab {
        l: m.l + p.l / n,
        a: m.a + p.a / n,
        b: m.b + p.b / n,
    });
    let mut centres = vec![mean];
    let mut nearest: Vec<f64> = px.iter().map(|p| p.distance2(&mean)).collect();
    while centres.len() < K {
        let Some((i, d)) = nearest.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)) else {
            break;
        };
        if d <= 1e-6 {
            break;
        }
        centres.push(px[i]);
        for (k, p) in px.iter().enumerate() {
            nearest[k] = nearest[k].min(p.distance2(&px[i]));
        }
    }
    let mut owner = vec![0usize; px.len()];
    for _ in 0..ROUNDS {
        let mut moved = false;
        for (k, p) in px.iter().enumerate() {
            let best = closest(&centres, p);
            if best != owner[k] {
                owner[k] = best;
                moved = true;
            }
        }
        let mut sums = vec![(0.0, 0.0, 0.0, 0usize); centres.len()];
        for (k, p) in px.iter().enumerate() {
            let s = &mut sums[owner[k]];
            s.0 += p.l;
            s.1 += p.a;
            s.2 += p.b;
            s.3 += 1;
        }
        for (c, s) in centres.iter_mut().zip(&sums) {
            if s.3 > 0 {
                let m = s.3 as f64;
                *c = Lab {
                    l: s.0 / m,
                    a: s.1 / m,
                    b: s.2 / m,
                };
            }
        }
        if !moved {
            break;
        }
    }
    let mut counts = vec![0usize; centres.len()];
    for o in &owner {
        counts[*o] += 1;
    }
    centres.into_iter().zip(counts).filter(|(_, n)| *n > 0).collect()
}

fn closest(centres: &[Lab], p: &Lab) -> usize {
    let mut best = 0;
    let mut d = f64::INFINITY;
    for (i, c) in centres.iter().enumerate() {
        let e = p.distance2(c);
        if e < d {
            d = e;
            best = i;
        }
    }
    best
}

fn to_linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb_u8(v: f64) -> u8 {
    let s = if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Björn Ottosson's Oklab, from sRGB.
fn to_oklab(c: Rgb) -> Lab {
    let [r, g, b] = c.map(|v| to_linear(f64::from(v) / 255.0));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    Lab {
        l: 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        a: 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        b: 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    }
}

/// sRGB from Oklab lightness, chroma and hue; `None` outside the sRGB gamut.
fn from_oklab(lightness: f64, chroma: f64, hue: f64) -> Option<Rgb> {
    let (a, b) = (chroma * hue.cos(), chroma * hue.sin());
    let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    let rgb = [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
    ];
    const EPS: f64 = 1e-4;
    if rgb.iter().any(|v| *v < -EPS || *v > 1.0 + EPS) {
        return None;
    }
    Some(rgb.map(to_srgb_u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(parts: &[(Rgb, usize)]) -> Vec<Rgb> {
        parts.iter().flat_map(|(c, n)| std::iter::repeat_n(*c, *n)).collect()
    }

    fn chroma(c: Rgb) -> f64 {
        to_oklab(c).chroma()
    }

    fn hue_deg(c: Rgb) -> f64 {
        let l = to_oklab(c);
        l.b.atan2(l.a).to_degrees()
    }

    #[test]
    fn a_red_picture_gives_a_red_accent_that_white_text_reads_on() {
        let px = fill(&[([208, 52, 44], 400)]);
        let a = accent(&px).expect("a colour");
        assert!(a[0] > a[1] && a[0] > a[2], "{a:?}");
        assert!((hue_deg(a) - hue_deg([208, 52, 44])).abs() < 4.0, "the hue is kept");
        assert!(contrast_with_white(a) >= MIN_CONTRAST);
    }

    #[test]
    fn neon_is_tamed_but_stays_vivid_and_keeps_its_hue() {
        for neon in [[0, 255, 0], [255, 0, 255], [0, 255, 255], [255, 255, 0]] {
            let a = accent(&fill(&[(neon, 500)])).expect("a colour");
            let c = chroma(a);
            assert!(c <= MAX_ACCENT_CHROMA + 0.01, "{neon:?} → {a:?}: chroma {c}");
            assert!(c >= 0.06, "{neon:?} → {a:?} still vivid: chroma {c}");
            assert!(text_contrast(a) >= MIN_CONTRAST, "{neon:?} → {a:?}");
            let dh = (hue_deg(a) - hue_deg(neon)).abs();
            assert!(dh.min(360.0 - dh) < 12.0, "{neon:?} → {a:?}: hue moved {dh}°");
        }
    }

    #[test]
    fn a_light_yellow_stays_light_and_takes_black_text() {
        let a = accent(&fill(&[([255, 214, 10], 300)])).expect("yellow");
        assert!(luminance(a) > LIGHT_LUMINANCE, "{a:?} is light: black text on it");
        assert!(text_contrast(a) >= 9.0);
        // A dark yellow (ochre) keeps white text.
        let a = accent(&fill(&[([150, 110, 10], 300)])).expect("ochre");
        assert!(contrast_with_white(a) >= MIN_CONTRAST, "{a:?}");
    }

    #[test]
    fn a_grey_picture_has_no_accent() {
        let px: Vec<Rgb> = (0..=255u8).map(|v| [v, v, v]).collect();
        assert_eq!(accent(&px), None);
        assert_eq!(accent(&fill(&[([12, 12, 14], 300), ([240, 240, 238], 300)])), None);
    }

    #[test]
    fn a_speck_of_colour_is_not_the_accent() {
        let px = fill(&[([128, 128, 128], 985), ([230, 20, 20], 15)]);
        assert_eq!(accent(&px), None);
    }

    #[test]
    fn colour_beats_a_bigger_dull_area() {
        // A sunset: a dark, dull sky over half of it, orange over a third, pale haze.
        let px = fill(&[([27, 42, 74], 500), ([255, 140, 26], 300), ([236, 228, 220], 200)]);
        let a = accent(&px).expect("a colour");
        let h = hue_deg(a);
        assert!((h - hue_deg([255, 140, 26])).abs() < 10.0, "orange wins: {a:?} at {h}°");
        // A grey room with a blue wall: blue.
        let a = accent(&fill(&[([120, 120, 120], 800), ([30, 90, 220], 200)])).expect("a colour");
        assert!(a[2] > a[0] && a[2] > a[1], "{a:?}");
    }

    #[test]
    fn a_pale_or_dark_colour_comes_out_mid_light() {
        let pale = accent(&fill(&[([250, 214, 226], 400)])).expect("pink");
        let deep = accent(&fill(&[([18, 0, 50], 400)])).expect("indigo");
        for c in [pale, deep] {
            let l = to_oklab(c).l;
            assert!((0.38..=0.67).contains(&l), "{c:?}: L {l}");
            assert!(contrast_with_white(c) >= MIN_CONTRAST, "{c:?}");
        }
    }

    #[test]
    fn the_top_fifth_says_how_bright_it_is_behind_the_island() {
        let width = 10;
        let mut px = vec![[255, 255, 255]; width * 2];
        px.extend(vec![[0, 0, 0]; width * 8]);
        let look = analyse(&px, width).unwrap();
        assert!((look.top_luminance - 1.0).abs() < 1e-9);
        px.reverse();
        assert!(analyse(&px, width).unwrap().top_luminance < 1e-9);
        assert_eq!(analyse(&[], 10), None);
        assert_eq!(analyse(&px, 0), None);
    }

    #[test]
    fn the_same_picture_always_gives_the_same_colour() {
        let px: Vec<Rgb> = (0..4096u32)
            .map(|i| [(i * 7 % 256) as u8, (i * 13 % 256) as u8, (i * 29 % 256) as u8])
            .collect();
        let a = accent(&px);
        assert_eq!(a, accent(&px));
        if let Some(c) = a {
            assert!(text_contrast(c) >= MIN_CONTRAST);
        }
    }

    #[test]
    fn colours_read_as_hex_and_round_trip_through_oklab() {
        assert_eq!(hex([10, 132, 255]), "#0a84ff");
        for c in [[10u8, 132, 255], [200, 30, 60], [0, 0, 0], [255, 255, 255]] {
            let l = to_oklab(c);
            let back = from_oklab(l.l, l.chroma(), l.b.atan2(l.a)).unwrap();
            for i in 0..3 {
                assert!((i16::from(back[i]) - i16::from(c[i])).abs() <= 1, "{c:?} → {back:?}");
            }
        }
        assert!((contrast_with_white([0, 0, 0]) - 21.0).abs() < 1e-9);
    }
}
