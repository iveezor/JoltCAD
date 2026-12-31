//! Baseline JPEG without color subsampling, for the large painted pictures of
//! an export. Tables are fitted to each picture.
use rayon::prelude::*;

const LUMA: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Code length and code of each symbol.
struct Codes {
    counts: [u8; 16],
    symbols: Vec<u8>,
    of: [(u16, u8); 256],
}
impl Codes {
    fn fit(uses: &[u32; 257]) -> Self {
        // Join the two rarest until one tree is left. Symbol 256 is never
        // written and keeps the code of only ones free.
        let mut freq: Vec<u64> = uses.iter().map(|&n| u64::from(n)).collect();
        freq[256] = 1;
        let mut size = [0u8; 257];
        let mut next = [usize::MAX; 257];
        loop {
            let mut low = [usize::MAX; 2];
            for i in (0..257).filter(|&i| freq[i] > 0) {
                if low[0] == usize::MAX || freq[i] <= freq[low[0]] {
                    low = [i, low[0]];
                } else if low[1] == usize::MAX || freq[i] <= freq[low[1]] {
                    low[1] = i;
                }
            }
            let [mut a, mut b] = low;
            if b == usize::MAX {
                break;
            }
            freq[a] += freq[b];
            freq[b] = 0;
            size[a] += 1;
            while next[a] != usize::MAX {
                a = next[a];
                size[a] += 1;
            }
            next[a] = b;
            size[b] += 1;
            while next[b] != usize::MAX {
                b = next[b];
                size[b] += 1;
            }
        }
        let mut bits = [0i32; 64];
        size.iter()
            .filter(|s| **s > 0)
            .for_each(|&s| bits[usize::from(s.min(63))] += 1);
        // No code longer than sixteen bits.
        for i in (17..64).rev() {
            while bits[i] > 0 {
                let mut j = i - 2;
                while bits[j] == 0 {
                    j -= 1;
                }
                bits[i] -= 2;
                bits[i - 1] += 1;
                bits[j + 1] += 2;
                bits[j] -= 1;
            }
        }
        let last = (1..=16).rev().find(|&i| bits[i] > 0).unwrap_or(1);
        bits[last] -= 1;
        let mut order: Vec<usize> = (0..256).filter(|&i| size[i] > 0).collect();
        order.sort_by_key(|&i| (size[i], i));
        let mut out = Self {
            counts: std::array::from_fn(|i| bits[i + 1] as u8),
            symbols: order.iter().map(|&i| i as u8).collect(),
            of: [(0, 0); 256],
        };
        let (mut code, mut at) = (0u32, 0);
        for (i, &n) in out.counts.iter().enumerate() {
            for _ in 0..n {
                out.of[order[at]] = (code as u16, i as u8 + 1);
                code += 1;
                at += 1;
            }
            code <<= 1;
        }
        out
    }
}
struct Bits {
    out: Vec<u8>,
    hold: u64,
    len: u32,
}
impl Bits {
    fn put(&mut self, value: u32, len: u32) {
        self.hold = self.hold << len | u64::from(value);
        self.len += len;
        while self.len >= 8 {
            self.len -= 8;
            let byte = (self.hold >> self.len) as u8;
            self.out.push(byte);
            if byte == 255 {
                self.out.push(0);
            }
        }
    }
}
/// How many bits a coefficient takes, and those bits.
fn amount(v: i16) -> (u32, u32) {
    let n = 16 - v.unsigned_abs().leading_zeros();
    let bits = if v < 0 { v as i32 - 1 } else { v as i32 };
    (n, bits as u32 & ((1 << n) - 1))
}
/// The symbols of a block in order, with the bits after each.
fn symbols(block: &[i16; 64], before: i16, mut each: impl FnMut(bool, u8, u32, u32)) {
    let (n, bits) = amount(block[0] - before);
    each(true, n as u8, bits, n);
    let mut run = 0u8;
    for &v in &block[1..] {
        if v == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            each(false, 0xf0, 0, 0);
            run -= 16;
        }
        let (n, bits) = amount(v);
        each(false, run << 4 | n as u8, bits, n);
        run = 0;
    }
    if run > 0 {
        each(false, 0, 0, 0);
    }
}

/// An RGB picture as JPEG. `quality` is the usual 1 to 100.
pub(crate) fn encode(width: usize, height: usize, rgb: &[u8], quality: u32) -> Vec<u8> {
    let scale = if quality < 50 {
        5000 / quality.max(1)
    } else {
        200 - 2 * quality.min(100)
    };
    // One table for all channels: normal and gloss maps need all three.
    let table = LUMA.map(|q| ((u32::from(q) * scale + 50) / 100).clamp(1, 255) as u8);
    let wave: [[f32; 8]; 8] = std::array::from_fn(|k| {
        std::array::from_fn(|x| {
            let c = if k == 0 { 0.5f32.sqrt() } else { 1. };
            0.5 * c * ((2 * x + 1) as f32 * k as f32 * std::f32::consts::PI / 16.).cos()
        })
    });
    let share: [f32; 64] = std::array::from_fn(|i| 1. / f32::from(table[i]));
    let (across, down) = (width.div_ceil(8), height.div_ceil(8));
    let rows: Vec<Vec<[i16; 64]>> = (0..down)
        .into_par_iter()
        .map(|by| {
            let mut out = Vec::with_capacity(across * 3);
            for bx in 0..across {
                let mut parts = [[0f32; 64]; 3];
                for i in 0..64 {
                    let x = (bx * 8 + i % 8).min(width - 1);
                    let y = (by * 8 + i / 8).min(height - 1);
                    let p = &rgb[3 * (y * width + x)..][..3];
                    let [r, g, b] = [p[0], p[1], p[2]].map(f32::from);
                    parts[0][i] = 0.299 * r + 0.587 * g + 0.114 * b - 128.;
                    parts[1][i] = -0.168_736 * r - 0.331_264 * g + 0.5 * b;
                    parts[2][i] = 0.5 * r - 0.418_688 * g - 0.081_312 * b;
                }
                for part in &parts {
                    let mut half = [0f32; 64];
                    for k in 0..8 {
                        for y in 0..8 {
                            let row = part[y * 8..][..8].iter().zip(&wave[k]);
                            half[y * 8 + k] = row.map(|(a, b)| a * b).sum();
                        }
                    }
                    let mut full = [0f32; 64];
                    for k in 0..8 {
                        for y in 0..8 {
                            for x in 0..8 {
                                full[k * 8 + x] += half[y * 8 + x] * wave[k][y];
                            }
                        }
                    }
                    out.push(ZIGZAG.map(|i| {
                        let i = usize::from(i);
                        (full[i] * share[i]).round() as i16
                    }));
                }
            }
            out
        })
        .collect();
    let walk = |each: &mut dyn FnMut(bool, u8, u32, u32)| {
        let mut before = [0i16; 3];
        for (i, block) in rows.iter().flatten().enumerate() {
            symbols(block, before[i % 3], &mut *each);
            before[i % 3] = block[0];
        }
    };
    let mut uses = [[0u32; 257]; 2];
    walk(&mut |first, symbol, _, _| uses[usize::from(!first)][usize::from(symbol)] += 1);
    let codes = uses.each_ref().map(Codes::fit);

    let mut out = Vec::with_capacity(width * height / 2);
    let mut segment = |mark: u8, data: &[u8]| {
        out.extend([255, mark]);
        out.extend((data.len() as u16 + 2).to_be_bytes());
        out.extend(data);
    };
    segment(0xe0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    let mut tables = vec![0];
    tables.extend(ZIGZAG.map(|i| table[usize::from(i)]));
    segment(0xdb, &tables);
    let [h, w] = [height, width].map(|v| (v as u16).to_be_bytes());
    let frame = [8, h[0], h[1], w[0], w[1], 3];
    let parts = [1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0];
    segment(0xc0, &[&frame[..], &parts].concat());
    for (kind, c) in [0u8, 0x10].into_iter().zip(&codes) {
        segment(0xc4, &[&[kind], &c.counts[..], &c.symbols].concat());
    }
    segment(0xda, &[3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
    out.splice(0..0, [255, 0xd8]);
    let mut bits = Bits {
        out,
        hold: 0,
        len: 0,
    };
    walk(&mut |first, symbol, value, len| {
        let (code, size) = codes[usize::from(!first)].of[usize::from(symbol)];
        bits.put(u32::from(code), u32::from(size));
        bits.put(value, len);
    });
    bits.put(127, 7);
    bits.out.extend([255, 0xd9]);
    bits.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use zune_jpeg::{JpegDecoder, zune_core};

    #[test]
    fn a_picture_survives_and_takes_less_room() {
        for (w, h) in [(203usize, 118usize), (8, 8), (1, 1), (512, 64)] {
            let mut seed = 7u32;
            let rgb: Vec<u8> = (0..w * h)
                .flat_map(|i| {
                    seed = crate::parse::mix32(seed);
                    let (x, y) = ((i % w) as f32, (i / w) as f32);
                    let wave = 90. * (x * 0.11).sin() * (y * 0.07).cos();
                    let noise = (seed % 13) as f32;
                    [130. + wave + noise, 120. - wave, 40. + 0.4 * x + noise]
                        .map(|v| v.clamp(0., 255.) as u8)
                })
                .collect();
            let bytes = encode(w, h, &rgb, 93);
            let options = zune_core::options::DecoderOptions::default()
                .jpeg_set_out_colorspace(zune_core::colorspace::ColorSpace::RGB);
            let mut d =
                JpegDecoder::new_with_options(zune_core::bytestream::ZCursor::new(&bytes), options);
            let back = d.decode().unwrap();
            assert_eq!(back.len(), rgb.len());
            let sum: f64 = (rgb.iter().zip(&back))
                .map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2))
                .sum();
            let error = (sum / rgb.len() as f64).sqrt();
            assert!(error < 2.9, "{w}x{h} differs by {error}");
            assert!(
                w * h < 1000 || bytes.len() < rgb.len() / 3,
                "{}",
                bytes.len()
            );
        }
        // One color: a table with a single symbol.
        assert!(encode(64, 64, &[128; 64 * 64 * 3], 90).len() < 900);
    }
}
