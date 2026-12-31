//! Display mapping from scene light to a monitor.
use super::*;
use crate::scene::Style;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum Look {
    /// Filmic response with a soft shoulder. Bright colors ease toward white.
    #[default]
    Film,
    /// The same curve without the grade, as most programs show a model.
    Plain,
    /// Keeps authored colors exact until close to white.
    Neutral,
    /// The simple curve used by trace and reference.
    Soft,
    /// No tone curve. Values above one clip.
    Flat,
    /// Light falls in a few steps and shapes get an ink line.
    Toon,
    /// Low resolution with crisp outlines and stepped light.
    Pixel,
    /// 240 lines, 15 bit color and the console's own dither pattern.
    Psx,
}
impl Look {
    pub fn parse(name: &str) -> Res<Self> {
        Ok(match name {
            "film" => Self::Film,
            "plain" => Self::Plain,
            "neutral" => Self::Neutral,
            "soft" => Self::Soft,
            "flat" => Self::Flat,
            "toon" => Self::Toon,
            "pixel" => Self::Pixel,
            "psx" => Self::Psx,
            _ => return Err("look is film, plain, neutral, soft, flat, toon, pixel or psx".into()),
        })
    }
    /// The picture that suits a declared art style.
    pub fn of(style: Option<Style>) -> Self {
        match style {
            None | Some(Style::Realistic) => Self::Film,
            Some(Style::Semi | Style::Cartoon | Style::LowPoly | Style::Voxel) => Self::Neutral,
            Some(Style::Pixel) => Self::Pixel,
            Some(Style::Psx) => Self::Psx,
        }
    }
    /// The curve for the GPU. Drawn looks need shapes too, so they stay here.
    #[cfg(feature = "gpu")]
    pub fn code(self) -> Option<u32> {
        match self {
            Self::Film => Some(0),
            Self::Neutral | Self::Psx => Some(1),
            Self::Soft => Some(2),
            Self::Flat => Some(3),
            Self::Plain => Some(4),
            Self::Toon | Self::Pixel => None,
        }
    }
    pub fn map(self, c: Vec3) -> Vec3 {
        let c = c.max(Vec3::ZERO);
        match self {
            Self::Film => film(c, 1.22),
            Self::Plain => film(c, 1.),
            Self::Neutral | Self::Toon | Self::Pixel | Self::Psx => neutral(c),
            Self::Soft => c / (1. + c),
            Self::Flat => c,
        }
    }
    /// Rendered rows before whole pixels are enlarged.
    pub fn rows(self) -> Option<usize> {
        matches!(self, Self::Pixel | Self::Psx).then_some(240)
    }
    pub fn drawn(self) -> bool {
        matches!(self, Self::Toon | Self::Pixel)
    }
    /// Gather light into steps. Dividing by surface color first keeps painted
    /// detail smooth and puts the steps where the light changes.
    pub fn step(self, c: Vec3, surface: Vec3) -> Vec3 {
        if !self.drawn() {
            return c;
        }
        let light = crate::media::luma(c) / crate::media::luma(surface).max(0.02);
        if light.is_nan() || light <= 1e-5 {
            return c;
        }
        let x = light.log2();
        let blend = |at: f32, soft: f32| {
            let t = ((x - at) / soft + 0.5).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let want = if self == Self::Toon {
            // Deep shade, open shade, full light. A little of the real light
            // stays so large surfaces do not look cut from paper.
            let tone = -3.2 + 1.8 * blend(-2.7, 0.3) + 1.6 * blend(-0.75, 0.22);
            if x > 0.9 { x } else { tone + (x - tone) * 0.16 }
        } else {
            let f = (x * 2.).floor() * 0.5;
            f + 0.5 * blend(f + 0.25, 0.15)
        };
        c * (want - x).exp2()
    }
    /// Work on finished display pixels: ink lines, then the color grid.
    pub fn finish(self, pixels: &mut [u32], width: usize, hits: &[Hit], parts: usize) {
        if self.drawn() && hits.len() == pixels.len() {
            let rows = pixels.len() / width;
            let (reach, dark) = match self {
                Self::Toon => ((rows as i32 / 480).max(1), 0.16),
                _ => (1, 0.42),
            };
            let line: Vec<bool> = (0..pixels.len())
                .into_par_iter()
                .map(|i| {
                    (hits[i].id as usize) < parts
                        && outline(hits, width, i, reach, self == Self::Toon)
                })
                .collect();
            pixels.par_iter_mut().zip(line).for_each(|(p, on)| {
                if on {
                    let c = lighting::linear(crate::media::unpack_rgb(*p));
                    *p = fx::encode(c * dark * dark);
                }
            });
        }
        if self == Self::Psx {
            const DITHER: [[i32; 4]; 4] = [
                [-4, 0, -3, 1],
                [2, -2, 3, -1],
                [-3, 1, -4, 0],
                [3, -1, 2, -2],
            ];
            pixels.par_iter_mut().enumerate().for_each(|(i, p)| {
                let d = DITHER[i / width % 4][i % width % 4];
                let channel = |shift: u32| {
                    let v = ((*p >> shift & 255) as i32 + d).clamp(0, 255) as u32 >> 3;
                    (v << 3 | v >> 2) << shift
                };
                *p = channel(16) | channel(8) | channel(0);
            });
        }
    }
}
/// The nearer side of a depth break. Toon also separates touching parts.
fn outline(hits: &[Hit], width: usize, i: usize, reach: i32, parts: bool) -> bool {
    let (x, y) = ((i % width) as i32, (i / width) as i32);
    let rows = (hits.len() / width) as i32;
    let at = |dx: i32, dy: i32| {
        let (x, y) = (x + dx, y + dy);
        (x >= 0 && y >= 0 && x < width as i32 && y < rows)
            .then(|| &hits[y as usize * width + x as usize])
    };
    let here = &hits[i];
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .any(|(dx, dy)| {
            // Continue the surface from the other side to see where it should be.
            let slope = at(-dx, -dy).map_or(0., |back| here.near - back.near);
            (1..=reach).any(|r| {
                at(dx * r, dy * r).is_some_and(|there| {
                    let drop = here.near + slope * r as f32 - there.near;
                    if drop > here.near * 0.025 {
                        return there.near < here.near;
                    }
                    parts && here.id < there.id && drop > here.near * -0.025
                })
            })
        })
}
/// Repeat whole pixels to reach the requested size.
pub(super) fn enlarge<T: Copy + Send + Sync>(
    small: &[T],
    from: (usize, usize),
    to: (usize, usize),
) -> Vec<T> {
    let scale = to.0.div_ceil(from.0).max(to.1.div_ceil(from.1));
    (0..to.0 * to.1)
        .into_par_iter()
        .map(|i| small[i / to.0 / scale * from.0 + i % to.0 / scale])
        .collect()
}
/// AgX (Troy Sobotka) with Benjamin Wrensch's polynomial fit of its curve,
/// followed by a grade of contrast and saturation, 1 for none.
fn film(c: Vec3, grade: f32) -> Vec3 {
    const INSET: Mat3 = Mat3::from_cols_array(&[
        0.842_479_1,
        0.042_328_24,
        0.042_375_654,
        0.078_433_6,
        0.878_468_6,
        0.078_433_6,
        0.079_223_745,
        0.079_166_13,
        0.879_143,
    ]);
    const OUTSET: Mat3 = Mat3::from_cols_array(&[
        1.196_879,
        -0.052_896_85,
        -0.052_971_635,
        -0.098_020_88,
        1.151_903_1,
        -0.098_043_45,
        -0.099_029_74,
        -0.098_961_18,
        1.151_073_7,
    ]);
    let v = (INSET * c).max(Vec3::splat(1e-10)).map(f32::log2);
    let x = ((v + 12.473_93) / (4.026_069 + 12.473_93)).clamp(Vec3::ZERO, Vec3::ONE);
    let x2 = x * x;
    let x4 = x2 * x2;
    let curve =
        15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x
            - 0.00232;
    let y = curve.max(Vec3::ZERO).map(|v| v.powf(grade));
    let gray = crate::media::luma(y);
    let y = Vec3::splat(gray) + (y - gray) * grade;
    (OUTSET * y)
        .max(Vec3::ZERO)
        .map(|v| v.powf(2.2))
        .min(Vec3::ONE)
}
/// Khronos PBR Neutral.
fn neutral(c: Vec3) -> Vec3 {
    const START: f32 = 0.8 - 0.04;
    let low = c.min_element();
    let c = c - if low < 0.08 {
        low - 6.25 * low * low
    } else {
        0.04
    };
    let peak = c.max_element();
    if peak < START {
        return c;
    }
    let d = 1. - START;
    let top = 1. - d * d / (peak + d - START);
    let g = 1. - 1. / (0.15 * (peak - top) + 1.);
    (c * (top / peak)).lerp(Vec3::splat(top), g)
}
/// Portable float map: RGB float32, little endian, bottom row first.
pub(super) fn pfm(values: &[Vec3], (w, h): (usize, usize)) -> Vec<u8> {
    let mut file = format!("PF\n{w} {h}\n-1.0\n").into_bytes();
    file.reserve(values.len() * 12);
    for row in values.chunks_exact(w).rev() {
        for p in row {
            file.extend(p.to_array().into_iter().flat_map(f32::to_le_bytes));
        }
    }
    file
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curves_are_monotonic_and_bounded() {
        for look in [Look::Film, Look::Plain, Look::Neutral, Look::Soft] {
            let mut last = -1.;
            for i in 0..400 {
                let v = look.map(Vec3::splat((i as f32 * 0.05 - 10.).exp2()));
                assert!(
                    v.max_element() <= 1.0001 && v.min_element() >= 0.,
                    "{look:?}"
                );
                assert!(v.y >= last - 2e-3, "{look:?} {i}");
                last = v.y;
            }
        }
        for i in 0..200 {
            let c = Vec3::splat((i as f32 * 0.05 - 8.).exp2());
            let ratio = Look::Toon.step(c, Vec3::splat(0.5)).x / c.x;
            assert!((0.2..3.4).contains(&ratio) || i < 100, "{i} {ratio}");
        }
        // Mid gray stays mid gray.
        let gray = look_gray(Look::Film);
        assert!((0.12..0.24).contains(&gray), "{gray}");
    }
    #[test]
    fn console_look_keeps_15_bits_and_outlines_the_near_shape() {
        let mut pixels = vec![0x40_80_c0; 64];
        Look::Psx.finish(&mut pixels, 8, &[], 0);
        assert!(
            pixels
                .iter()
                .all(|p| (p >> 3 & 31) << 3 | (p & 255) >> 5 == p & 255)
        );
        assert!(pixels.iter().any(|p| *p != pixels[0]));
        let hits: Vec<_> = (0..64)
            .map(|i| Hit {
                id: u32::from(i % 8 < 4),
                depth: 0.,
                near: if i % 8 < 4 { 1. } else { 0.5 },
                surface: Vec3::ONE,
            })
            .collect();
        let mut pixels = vec![0xffffff; 64];
        Look::Pixel.finish(&mut pixels, 8, &hits, 2);
        for (i, p) in pixels.iter().enumerate() {
            assert_eq!(*p == 0xffffff, i % 8 != 3, "{i}");
        }
        assert_eq!(enlarge(&[1, 2, 3, 4], (2, 2), (4, 4))[5..8], [1, 2, 2]);
    }
    fn look_gray(l: Look) -> f32 {
        l.map(Vec3::splat(0.18)).y
    }
}
