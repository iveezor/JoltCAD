//! Cut-out pictures: clear or painted backdrops, outlines, glow and shadow.
use super::*;

/// What fills the picture where nothing was drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Backdrop {
    /// The sky and floor of the scene.
    Scene,
    Clear,
    /// Linear colors at the center and at the corners.
    Paint(Vec3, Vec3),
}
impl Backdrop {
    pub fn parse(v: &str) -> Res<Self> {
        const BAD: &str = "bg is scene, none, RRGGBB or CENTER:EDGE colors";
        let color = |v: &str| {
            crate::parse::hex_linear(v)
                .map(Vec3::from)
                .map_err(|_| BAD.to_string())
        };
        Ok(match v {
            "scene" => Self::Scene,
            "none" => Self::Clear,
            _ => {
                let (a, b) = v.split_once(':').unwrap_or((v, v));
                Self::Paint(color(a)?, color(b)?)
            }
        })
    }
    fn at(self, x: f32, y: f32) -> Option<Vec3> {
        let Self::Paint(a, b) = self else { return None };
        // A gentle falloff that reaches the edge color in the corners.
        let r = (vec2(x, y) - 0.5).length() * std::f32::consts::SQRT_2;
        Some(a.lerp(b, r * r * (3. - 2. * r)))
    }
}
/// A band around the subject: width in pixels and linear color.
pub(super) type Band = Option<(f32, Vec3)>;
pub(super) fn band(v: &str, color: Vec3) -> Res<Band> {
    if v == "off" {
        return Ok(None);
    }
    let (w, c) = v.split_once(':').map_or((v, None), |(w, c)| (w, Some(c)));
    let c = c.map_or(Ok(color), |c| crate::parse::hex_linear(c).map(Vec3::from));
    w.parse()
        .ok()
        .filter(|w| (0.5..=256.).contains(w))
        .zip(c.ok())
        .map(Some)
        .ok_or("outline and glow are PIXELS or PIXELS:RRGGBB".into())
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Trim {
    pub backdrop: Backdrop,
    pub outline: Band,
    pub glow: Band,
    pub shadow: f32,
}
/// Display pixels, how much of each the subject covers and how much light its
/// shadow takes. Whole pictures have no coverage.
#[derive(Default)]
pub(super) struct Canvas {
    pub rgb: Vec<u32>,
    pub cover: Vec<u8>,
    pub shade: Vec<u8>,
}
impl Canvas {
    /// Lay the subject over its shadow, glow, outline and backdrop.
    pub fn trim(mut self, width: usize, t: Trim) -> Self {
        if self.cover.is_empty() {
            return self;
        }
        let height = self.rgb.len() / width;
        let bare = t.outline.is_none() && t.glow.is_none() && self.shade.is_empty();
        if !bare || t.backdrop != Backdrop::Clear {
            let far = if t.outline.is_some() || t.glow.is_some() {
                rim(&self.cover, width)
            } else {
                Vec::new()
            };
            let (rgb, cover, shade) = (&self.rgb, &self.cover, &self.shade);
            let mixed: Vec<(u32, u8)> = (0..rgb.len())
                .into_par_iter()
                .with_min_len(4096)
                .map(|i| {
                    let own = f32::from(cover[i]) / 255.;
                    let under = t.backdrop.at(
                        (i % width) as f32 / width as f32,
                        (i / width) as f32 / height as f32,
                    );
                    if own >= 1. {
                        return (rgb[i], 255);
                    }
                    let mut c = under.unwrap_or(Vec3::ZERO);
                    let mut a = if under.is_some() { 1. } else { 0. };
                    let mut over = |color: Vec3, alpha: f32| {
                        c = color * alpha + c * (1. - alpha);
                        a = alpha + a * (1. - alpha);
                    };
                    if let Some(s) = shade.get(i) {
                        over(Vec3::ZERO, f32::from(*s) / 255. * t.shadow);
                    }
                    let edge = t.outline.map_or(0., |o| o.0);
                    if let Some((w, color)) = t.glow {
                        let x = (1. - (far[i] - edge).max(0.) / w).clamp(0., 1.);
                        over(color, x * x * 0.9);
                    }
                    if let Some((w, color)) = t.outline {
                        over(color, (w + 0.5 - far[i]).clamp(0., 1.));
                    }
                    over(lighting::linear(crate::media::unpack_rgb(rgb[i])), own);
                    let shown = (a * 255. + 0.5) as u8;
                    (fx::encode(c / a.max(1e-6)), shown)
                })
                .collect();
            (self.rgb, self.cover) = mixed.into_iter().unzip();
            self.shade = Vec::new();
        }
        if t.backdrop == Backdrop::Clear {
            self.bleed(width);
        } else {
            self.cover = Vec::new();
        }
        self
    }
    /// Carry edge colors into clear pixels. Engines blend neighbors when they
    /// shrink a picture, and black there would leave a dark fringe.
    fn bleed(&mut self, width: usize) {
        const REACH: f32 = 24.;
        let near = distance(&self.cover, width, 128);
        let source = self.rgb.clone();
        self.rgb
            .par_iter_mut()
            .zip(&self.cover)
            .zip(near)
            .for_each(|((p, a), (d, from))| {
                if *a < 8 {
                    *p = if d <= REACH { source[from as usize] } else { 0 };
                }
            });
    }
    /// Repeat whole pixels to reach the requested size.
    pub fn enlarge(self, from: (usize, usize), to: (usize, usize)) -> Self {
        if from == to {
            return self;
        }
        let grow = |v: &[u8]| match v {
            [] => Vec::new(),
            v => look::enlarge(v, from, to),
        };
        Self {
            rgb: look::enlarge(&self.rgb, from, to),
            cover: grow(&self.cover),
            shade: grow(&self.shade),
        }
    }
    pub fn png(&self, (w, h): (usize, usize)) -> Res<Vec<u8>> {
        if self.cover.is_empty() {
            return crate::media::encode_u32_png(w as u32, h as u32, &self.rgb, true);
        }
        let rgba: Vec<u8> = self
            .rgb
            .iter()
            .zip(&self.cover)
            .flat_map(|(p, a)| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, *a])
            .collect();
        crate::media::encode_rgba_png(w as u32, h as u32, &rgba, true)
    }
    /// Many pictures of one size on a grid, row by row.
    pub fn sheet(cells: &[Self], (w, h): (usize, usize), columns: usize) -> (Self, (usize, usize)) {
        let size = (w * columns, h * cells.len().div_ceil(columns));
        let mut out = Self {
            rgb: vec![0; size.0 * size.1],
            cover: Vec::new(),
            shade: Vec::new(),
        };
        if cells.iter().any(|c| !c.cover.is_empty()) {
            out.cover = vec![0; size.0 * size.1];
        }
        for (i, cell) in cells.iter().enumerate() {
            let corner = (i / columns * h) * size.0 + i % columns * w;
            for y in 0..h {
                let (to, from) = (corner + y * size.0, y * w);
                out.rgb[to..to + w].copy_from_slice(&cell.rgb[from..from + w]);
                if !cell.cover.is_empty() {
                    out.cover[to..to + w].copy_from_slice(&cell.cover[from..from + w]);
                }
            }
        }
        (out, size)
    }
}
/// Pixels on the rim of the subject saw little of the ground. Give them the
/// shadow found a few pixels out.
pub(super) fn settle(shade: &mut [u8], cover: &[u8], width: usize) {
    let clear: Vec<u8> = distance(cover, width, 1)
        .into_iter()
        .map(|(d, _)| u8::from(d > 2.5) * 255)
        .collect();
    let from = distance(&clear, width, 255);
    let old = shade.to_vec();
    for ((s, c), (_, near)) in shade.iter_mut().zip(&clear).zip(from) {
        if *c == 0 {
            *s = old[near as usize];
        }
    }
}
/// Pixels to the edge of the subject. A partly covered pixel tells where the
/// edge runs through it, so a line along it stays smooth.
fn rim(cover: &[u8], width: usize) -> Vec<f32> {
    let height = cover.len() / width;
    let near = distance(cover, width, 1);
    (near.into_par_iter().enumerate())
        .map(|(i, (d, from))| {
            if d > 1e9 {
                return d;
            }
            let (x, y) = (i % width, i / width);
            let (u, v) = (from as usize % width, from as usize / width);
            let mut best = f32::MAX;
            for q in v.saturating_sub(1)..(v + 2).min(height) {
                for p in u.saturating_sub(1)..(u + 2).min(width) {
                    let a = cover[q * width + p];
                    if a > 0 {
                        let to = (x.abs_diff(p).pow(2) + y.abs_diff(q).pow(2)) as f32;
                        best = best.min(to.sqrt() + 0.5 - f32::from(a) / 255.);
                    }
                }
            }
            best
        })
        .collect()
}
/// Pixels to the nearest covered one, and which one that is. Partly covered
/// pixels place the edge between them.
fn distance(cover: &[u8], width: usize, least: u8) -> Vec<(f32, u32)> {
    let height = cover.len() / width;
    let seed: Vec<(f32, u32)> = cover
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            let gap = (0.5 - f32::from(a) / 255.).max(0.);
            let d = if a >= least { gap * gap } else { f32::MAX };
            (d, i as u32)
        })
        .collect();
    let sweep = |grid: Vec<(f32, u32)>, width: usize| {
        let mut out = grid.clone();
        out.par_chunks_mut(width)
            .zip(grid.par_chunks(width))
            .for_each_init(Vec::new, |hull, (to, from)| envelope(from, to, hull));
        out
    };
    let turn = |grid: &[(f32, u32)], width: usize| -> Vec<(f32, u32)> {
        let height = grid.len() / width;
        (0..grid.len())
            .map(|i| grid[i % height * width + i / height])
            .collect()
    };
    let rows = sweep(seed, width);
    let columns = sweep(turn(&rows, width), height);
    let mut out = turn(&columns, height);
    out.iter_mut().for_each(|p| p.0 = p.0.sqrt());
    out
}
/// Lower envelope of parabolas (Felzenszwalb and Huttenlocher).
fn envelope(from: &[(f32, u32)], to: &mut [(f32, u32)], hull: &mut Vec<(usize, f32)>) {
    hull.clear();
    let height = |q: usize| from[q].0 + (q * q) as f32;
    for (q, source) in from.iter().enumerate() {
        if source.0 == f32::MAX {
            continue;
        }
        let start = loop {
            let Some(&(p, at)) = hull.last() else {
                break f32::MIN;
            };
            let cross = (height(q) - height(p)) / (2 * (q - p)) as f32;
            if cross > at {
                break cross;
            }
            hull.pop();
        };
        hull.push((q, start));
    }
    if hull.is_empty() {
        return;
    }
    let mut k = 0;
    for (x, out) in to.iter_mut().enumerate() {
        while hull.get(k + 1).is_some_and(|next| next.1 < x as f32) {
            k += 1;
        }
        let p = hull[k].0;
        *out = (from[p].0 + p.abs_diff(x).pow(2) as f32, from[p].1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_slanted_edge_has_even_distances() {
        // Coverage of the half plane under a gentle slope.
        let (w, h) = (64, 40);
        let line = |x: f32| 20. + 0.18 * x;
        let cover: Vec<u8> = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                ((line(x) - y + 0.5).clamp(0., 1.) * 255.).round() as u8
            })
            .collect();
        let far = rim(&cover, w);
        let tilt = (1f32 + 0.18 * 0.18).sqrt();
        for x in 16..48 {
            for y in 32..38 {
                let exact = (y as f32 - line(x as f32)) / tilt;
                let got = far[y * w + x];
                assert!((got - exact).abs() < 0.12, "{x} {y} {got} {exact}");
            }
        }
    }
    #[test]
    fn distances_match_a_direct_search() {
        let (w, h) = (23, 17);
        let cover: Vec<u8> = (0..w * h)
            .map(|i| match crate::parse::mix32(i as u32) % 37 {
                0 => 255,
                1 => 200,
                _ => 0,
            })
            .collect();
        for (i, (d, from)) in distance(&cover, w, 1).into_iter().enumerate() {
            let to = |j: usize| {
                let (x, y) = ((i % w).abs_diff(j % w), (i / w).abs_diff(j / w));
                ((x * x + y * y) as f32).sqrt()
            };
            let best = (0..w * h)
                .filter(|&j| cover[j] > 0)
                .map(to)
                .fold(f32::MAX, f32::min);
            assert!((d - best).abs() < 1e-3, "{i} {d} {best}");
            assert!((to(from as usize) - best).abs() < 1e-3);
        }
        assert!(distance(&[0; 6], 3, 1).iter().all(|p| p.0 > 1e9));
    }
    #[test]
    fn trim_layers_outline_glow_and_backdrop() {
        let (w, h) = (31, 31);
        let square = || Canvas {
            rgb: vec![0xff0000; w * h],
            cover: (0..w * h)
                .map(|i| u8::from((12..19).contains(&(i % w)) && (12..19).contains(&(i / w))) * 255)
                .collect(),
            shade: Vec::new(),
        };
        let plain = Trim {
            backdrop: Backdrop::Clear,
            outline: None,
            glow: None,
            shadow: 1.,
        };
        let row = |c: &Canvas, x: usize| (c.rgb[15 * w + x], c.cover[15 * w + x]);
        let c = square().trim(w, plain);
        assert_eq!(row(&c, 15), (0xff0000, 255));
        // Clear pixels keep the edge color but stay clear.
        assert_eq!(row(&c, 8), (0xff0000, 0));
        let c = square().trim(
            w,
            Trim {
                outline: band("3:00FF00", Vec3::ONE).unwrap(),
                glow: band("6", Vec3::ONE).unwrap(),
                ..plain
            },
        );
        assert_eq!(row(&c, 15), (0xff0000, 255));
        assert_eq!(row(&c, 10), (0x00ff00, 255));
        assert!((1..230).contains(&row(&c, 6).1), "{:?}", row(&c, 6));
        assert_eq!(row(&c, 1).1, 0);
        let c = square().trim(
            w,
            Trim {
                backdrop: Backdrop::parse("0000FF:000000").unwrap(),
                ..plain
            },
        );
        assert!(c.cover.is_empty());
        assert_eq!(c.rgb[15 * w + 15], 0xff0000);
        assert!(c.rgb[15 * w + 8] & 255 > 200 && c.rgb[0] & 255 < 40);
        assert!(Backdrop::parse("blue").is_err() && band("0", Vec3::ONE).is_err());
    }
}
