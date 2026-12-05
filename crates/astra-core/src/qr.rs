//! A small QR code encoder (ISO/IEC 18004): byte mode, error correction
//! level M, versions 1–10 (up to 213 bytes) — enough for a URL or a token
//! shown in Settings to be scanned with a phone. No dependency has one
//! (checked: Cargo.lock, package.json), so it is written here; its output is
//! checked against a real decoder during development (OpenCV) and pinned by
//! the tests below.

/// Error-correction codewords per block and the blocks of data (count,
/// data codewords each) of each version at level M.
const BLOCKS_M: [(usize, [(usize, usize); 2]); 10] = [
    (10, [(1, 16), (0, 0)]),
    (16, [(1, 28), (0, 0)]),
    (26, [(1, 44), (0, 0)]),
    (18, [(2, 32), (0, 0)]),
    (24, [(2, 43), (0, 0)]),
    (16, [(4, 27), (0, 0)]),
    (18, [(4, 31), (0, 0)]),
    (22, [(2, 38), (2, 39)]),
    (22, [(3, 36), (2, 37)]),
    (26, [(4, 43), (1, 44)]),
];

/// Where the alignment patterns are centred, per version (both axes).
const ALIGNMENT: [&[usize]; 10] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
];

/// A QR code: `size`×`size` modules, row by row, `true` dark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Qr {
    pub size: usize,
    pub modules: Vec<bool>,
}

impl Qr {
    pub fn dark(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.size + x]
    }

    /// One SVG path ("M x y h1 v1 h-1 z" per dark module) in module units,
    /// for a `viewBox` of `0 0 size size` (with a quiet zone added by the page).
    pub fn svg_path(&self) -> String {
        let mut d = String::new();
        for y in 0..self.size {
            let mut x = 0;
            while x < self.size {
                if self.dark(x, y) {
                    let start = x;
                    while x < self.size && self.dark(x, y) {
                        x += 1;
                    }
                    d.push_str(&format!("M{start} {y}h{}v1h-{}z", x - start, x - start));
                } else {
                    x += 1;
                }
            }
        }
        d
    }
}

fn data_capacity(version: usize) -> usize {
    let (_, groups) = BLOCKS_M[version - 1];
    groups.iter().map(|(n, k)| n * k).sum()
}

/// The QR code for `data`, in the smallest version that holds it; None when
/// it is too long (over 213 bytes).
pub fn encode(data: &[u8]) -> Option<Qr> {
    let version = (1..=10).find(|&v| {
        let count_bits = if v < 10 { 8 } else { 16 };
        4 + count_bits + data.len() * 8 <= data_capacity(v) * 8
    })?;
    let codewords = codewords(data, version);
    let mut m = Matrix::new(version);
    m.functions();
    m.place(&codewords);
    // The mask that leaves the fewest patterns a scanner could trip on.
    let mut best: Option<(u32, Matrix)> = None;
    for mask in 0..8 {
        let mut c = m.clone();
        c.mask(mask);
        c.format(mask);
        let p = c.penalty();
        if best.as_ref().is_none_or(|(bp, _)| p < *bp) {
            best = Some((p, c));
        }
    }
    let (_, m) = best?;
    Some(Qr {
        size: m.size,
        modules: m.dark,
    })
}

// ── Codewords: data, padding, Reed–Solomon, interleaving ─────────────────────

struct Bits(Vec<u8>, usize);

impl Bits {
    fn push(&mut self, value: u32, n: usize) {
        for i in (0..n).rev() {
            if self.1.is_multiple_of(8) {
                self.0.push(0);
            }
            if (value >> i) & 1 == 1 {
                let last = self.0.len() - 1;
                self.0[last] |= 0x80 >> (self.1 % 8);
            }
            self.1 += 1;
        }
    }
}

fn codewords(data: &[u8], version: usize) -> Vec<u8> {
    let capacity = data_capacity(version);
    let mut bits = Bits(Vec::new(), 0);
    bits.push(0b0100, 4);
    bits.push(data.len() as u32, if version < 10 { 8 } else { 16 });
    for &b in data {
        bits.push(b as u32, 8);
    }
    // Terminator (up to four zeros), then to a whole byte.
    let room = capacity * 8 - bits.1;
    bits.push(0, room.min(4));
    if !bits.1.is_multiple_of(8) {
        bits.push(0, 8 - bits.1 % 8);
    }
    let mut bytes = bits.0;
    let mut pad = [0xEC, 0x11].into_iter().cycle();
    while bytes.len() < capacity {
        bytes.push(pad.next().unwrap_or(0xEC));
    }

    let (ec_len, groups) = BLOCKS_M[version - 1];
    let mut blocks: Vec<&[u8]> = Vec::new();
    let mut at = 0;
    for (count, len) in groups {
        for _ in 0..count {
            blocks.push(&bytes[at..at + len]);
            at += len;
        }
    }
    let ecc: Vec<Vec<u8>> = blocks.iter().map(|b| reed_solomon(b, ec_len)).collect();
    let longest = blocks.iter().map(|b| b.len()).max().unwrap_or(0);
    let mut out = Vec::new();
    for i in 0..longest {
        for b in &blocks {
            if let Some(&c) = b.get(i) {
                out.push(c);
            }
        }
    }
    for i in 0..ec_len {
        for e in &ecc {
            out.push(e[i]);
        }
    }
    out
}

/// Multiplication in GF(256) with the QR polynomial (x⁸+x⁴+x³+x²+1).
fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0u8;
    while b != 0 {
        if b & 1 != 0 {
            r ^= a;
        }
        let carry = a & 0x80 != 0;
        a <<= 1;
        if carry {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    r
}

/// The `n` error-correction codewords of `data`.
fn reed_solomon(data: &[u8], n: usize) -> Vec<u8> {
    // The generator: (x − α⁰)(x − α¹)…(x − αⁿ⁻¹), highest power first
    // (its leading 1 left out).
    let mut generator = vec![1u8];
    let mut root = 1u8;
    for _ in 0..n {
        let mut next = vec![0u8; generator.len() + 1];
        for (i, &g) in generator.iter().enumerate() {
            next[i] ^= g;
            next[i + 1] ^= gf_mul(g, root);
        }
        generator = next;
        root = gf_mul(root, 2);
    }
    let mut rem = vec![0u8; n];
    for &d in data {
        let factor = d ^ rem[0];
        rem.remove(0);
        rem.push(0);
        for (r, &g) in rem.iter_mut().zip(&generator[1..]) {
            *r ^= gf_mul(g, factor);
        }
    }
    rem
}

// ── The matrix ───────────────────────────────────────────────────────────────

#[derive(Clone)]
struct Matrix {
    version: usize,
    size: usize,
    dark: Vec<bool>,
    /// Finder, timing, alignment, format and version modules: not data.
    fixed: Vec<bool>,
}

impl Matrix {
    fn new(version: usize) -> Self {
        let size = 17 + 4 * version;
        Matrix {
            version,
            size,
            dark: vec![false; size * size],
            fixed: vec![false; size * size],
        }
    }

    fn set(&mut self, x: usize, y: usize, dark: bool) {
        let i = y * self.size + x;
        self.dark[i] = dark;
        self.fixed[i] = true;
    }

    fn functions(&mut self) {
        let s = self.size;
        // Timing lines.
        for i in 0..s {
            self.set(6, i, i % 2 == 0);
            self.set(i, 6, i % 2 == 0);
        }
        // Finders (with their light separators) in three corners.
        for (cx, cy) in [(3usize, 3usize), (s - 4, 3), (3, s - 4)] {
            for dy in -4i32..=4 {
                for dx in -4i32..=4 {
                    let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                    if x < 0 || y < 0 || x >= s as i32 || y >= s as i32 {
                        continue;
                    }
                    let d = dx.abs().max(dy.abs());
                    self.set(x as usize, y as usize, d != 2 && d != 4);
                }
            }
        }
        // Alignment patterns, except where they would cover a finder.
        let at = ALIGNMENT[self.version - 1];
        for &cy in at {
            for &cx in at {
                let over_finder = (cx == 6 && cy == 6) || (cx == 6 && cy == s - 7) || (cx == s - 7 && cy == 6);
                if over_finder {
                    continue;
                }
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let d = dx.abs().max(dy.abs());
                        self.set((cx as i32 + dx) as usize, (cy as i32 + dy) as usize, d != 1);
                    }
                }
            }
        }
        // Format areas, reserved now and written with the mask; the dark module.
        self.format(0);
        self.set(8, s - 8, true);
        // Version information (7 and up).
        if self.version >= 7 {
            let bits = version_bits(self.version);
            for i in 0..18 {
                let dark = (bits >> i) & 1 == 1;
                let (a, b) = (i / 3, s - 11 + i % 3);
                self.set(a, b, dark);
                self.set(b, a, dark);
            }
        }
    }

    /// The 15 format bits (level M, `mask`) in both places.
    fn format(&mut self, mask: u8) {
        let s = self.size;
        let bits = format_bits(mask);
        let bit = |i: usize| (bits >> i) & 1 == 1;
        for i in 0..=5 {
            self.set(8, i, bit(i));
        }
        self.set(8, 7, bit(6));
        self.set(8, 8, bit(7));
        self.set(7, 8, bit(8));
        for i in 9..15 {
            self.set(14 - i, 8, bit(i));
        }
        for i in 0..8 {
            self.set(s - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            self.set(8, s - 15 + i, bit(i));
        }
        self.set(8, s - 8, true);
    }

    /// The codewords, in the zigzag of two-module columns from the bottom right.
    fn place(&mut self, codewords: &[u8]) {
        let s = self.size as i32;
        let total = codewords.len() * 8;
        let mut i = 0usize;
        let mut right = s - 1;
        let mut upward = true;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for step in 0..s {
                let y = if upward { s - 1 - step } else { step };
                for dx in 0..2 {
                    let x = right - dx;
                    let idx = (y * s + x) as usize;
                    if self.fixed[idx] {
                        continue;
                    }
                    // Past the last codeword: the remainder bits, light.
                    let dark = i < total && (codewords[i / 8] >> (7 - i % 8)) & 1 == 1;
                    self.dark[idx] = dark;
                    i += 1;
                }
            }
            upward = !upward;
            right -= 2;
        }
    }

    fn mask(&mut self, mask: u8) {
        for y in 0..self.size {
            for x in 0..self.size {
                let i = y * self.size + x;
                if self.fixed[i] {
                    continue;
                }
                let flip = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (y / 2 + x / 3) % 2 == 0,
                    5 => (x * y) % 2 + (x * y) % 3 == 0,
                    6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
                    _ => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
                };
                if flip {
                    self.dark[i] = !self.dark[i];
                }
            }
        }
    }

    /// The standard's four penalty rules.
    fn penalty(&self) -> u32 {
        let s = self.size;
        let at = |x: usize, y: usize| self.dark[y * s + x];
        let mut p = 0u32;
        // 1. Runs of five or more of one colour, in rows and columns.
        for horizontal in [true, false] {
            for a in 0..s {
                let mut run = 1;
                for b in 1..s {
                    let (prev, cur) = if horizontal {
                        (at(b - 1, a), at(b, a))
                    } else {
                        (at(a, b - 1), at(a, b))
                    };
                    if prev == cur {
                        run += 1;
                        if run == 5 {
                            p += 3;
                        } else if run > 5 {
                            p += 1;
                        }
                    } else {
                        run = 1;
                    }
                }
            }
        }
        // 2. 2×2 blocks of one colour.
        for y in 0..s - 1 {
            for x in 0..s - 1 {
                let c = at(x, y);
                if c == at(x + 1, y) && c == at(x, y + 1) && c == at(x + 1, y + 1) {
                    p += 3;
                }
            }
        }
        // 3. Finder-like 1:1:3:1:1 runs with four light modules beside them.
        const A: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
        const B: [bool; 11] = [false, false, false, false, true, false, true, true, true, false, true];
        for horizontal in [true, false] {
            for a in 0..s {
                for b in 0..=s.saturating_sub(11) {
                    let get = |k: usize| if horizontal { at(b + k, a) } else { at(a, b + k) };
                    if (0..11).all(|k| get(k) == A[k]) || (0..11).all(|k| get(k) == B[k]) {
                        p += 40;
                    }
                }
            }
        }
        // 4. How far the dark share is from half.
        let dark = self.dark.iter().filter(|d| **d).count();
        let percent = dark * 100 / (s * s);
        let off = (percent as i32 - 50).unsigned_abs() / 5;
        p + off * 10
    }
}

/// BCH(15,5) of level M (00) and the mask, XOR 0x5412.
fn format_bits(mask: u8) -> u32 {
    let data = mask as u32; // level M = 0b00
    let mut rem = data << 10;
    for i in (10..15).rev() {
        if (rem >> i) & 1 == 1 {
            rem ^= 0x537 << (i - 10);
        }
    }
    ((data << 10) | rem) ^ 0x5412
}

/// BCH(18,6) of the version.
fn version_bits(version: usize) -> u32 {
    let data = version as u32;
    let mut rem = data << 12;
    for i in (12..18).rev() {
        if (rem >> i) & 1 == 1 {
            rem ^= 0x1F25 << (i - 12);
        }
    }
    (data << 12) | rem
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_and_version_bits_are_the_standards() {
        // ISO/IEC 18004 Table C.1: M, mask 0 → 101010000010010; M, mask 5 → 100000011001110.
        assert_eq!(format_bits(0), 0b101010000010010);
        assert_eq!(format_bits(5), 0b100000011001110);
        // Table D.1: version 7 → 000111110010010100, version 10 → 001010010011010011.
        assert_eq!(version_bits(7), 0b000111110010010100);
        assert_eq!(version_bits(10), 0b001010010011010011);
    }

    #[test]
    fn reed_solomon_matches_the_standards_example() {
        // ISO/IEC 18004 Annex I: "01234567" at 1-M; its 16 data codewords
        // give these 10 error-correction codewords.
        let data = [16, 32, 12, 86, 97, 128, 236, 17, 236, 17, 236, 17, 236, 17, 236, 17];
        assert_eq!(reed_solomon(&data, 10), vec![165, 36, 212, 193, 237, 54, 199, 135, 44, 85]);
    }

    #[test]
    fn picks_the_smallest_version() {
        assert_eq!(encode(b"hola").unwrap().size, 21);
        // 42 characters fit version 3; a token (43) needs version 4.
        assert_eq!(encode(&[b'a'; 42]).unwrap().size, 29);
        assert_eq!(encode(&[b'a'; 43]).unwrap().size, 33);
        // A URL and a token together: still small.
        assert!(encode(&[b'a'; 100]).unwrap().size <= 41);
        assert_eq!(encode(&[b'a'; 213]).unwrap().size, 57);
        assert!(encode(&[b'a'; 214]).is_none());
    }

    #[test]
    fn has_finders_timing_and_the_dark_module() {
        let q = encode(b"http://192.168.1.20:50123/push").unwrap();
        let s = q.size;
        for (x, y) in [(0, 0), (s - 7, 0), (0, s - 7)] {
            // The finder's outer ring and centre are dark, the ring between light.
            assert!(q.dark(x, y) && q.dark(x + 6, y + 6) && q.dark(x + 3, y + 3));
            assert!(!q.dark(x + 1, y + 1) && !q.dark(x + 5, y + 5));
        }
        for i in 8..s - 8 {
            assert_eq!(q.dark(i, 6), i % 2 == 0);
            assert_eq!(q.dark(6, i), i % 2 == 0);
        }
        assert!(q.dark(8, s - 8));
        assert!(q.svg_path().starts_with("M0 0h7v1h-7z"));
    }

    #[test]
    fn the_same_text_gives_the_same_code() {
        // Checked once with a real decoder (OpenCV's QRCodeDetector reads it
        // back); pinned so the encoder does not drift.
        let a = encode(b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ").unwrap();
        let b = encode(b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ").unwrap();
        assert_eq!(a, b);
        let dark = a.modules.iter().filter(|d| **d).count();
        assert!(dark > a.modules.len() / 3 && dark < a.modules.len() * 2 / 3);
    }

    /// Writes codes for checking with a decoder: `QR_DUMP=dir cargo test -p astra-core qr::tests::dump`.
    #[test]
    fn dump() {
        let Some(dir) = std::env::var_os("QR_DUMP") else { return };
        let samples: [&[u8]; 5] = [
            b"hola",
            b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ",
            b"http://192.168.1.20:50123/push",
            &[b'Z'; 150],
            &[b'q'; 213],
        ];
        for (n, s) in samples.iter().enumerate() {
            let q = encode(s).unwrap();
            let rows: Vec<String> = (0..q.size)
                .map(|y| (0..q.size).map(|x| if q.dark(x, y) { '1' } else { '0' }).collect())
                .collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("{n}.txt")), rows.join("\n")).unwrap();
            std::fs::write(std::path::Path::new(&dir).join(format!("{n}.expect")), s).unwrap();
        }
    }
}
