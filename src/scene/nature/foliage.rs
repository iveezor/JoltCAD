//! Leaves as games draw them: a painted twig on a card whose empty places are
//! holes. A few hundred cards fill a crown.
use super::*;
use crate::scene::coat::noise::noise;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Shape {
    Lobed,
    Oval,
    Lance,
    Needle,
    Petal,
    Blade,
}
impl Shape {
    /// Half the width at a place along the leaf, for a leaf of length one.
    fn width(self, s: f32) -> f32 {
        let hump = |peak: f32| (PI * s.powf(peak)).sin().max(0.);
        match self {
            Shape::Lobed => {
                let lobe = (PI * (3.6 * s + 0.12)).sin().abs().powf(0.6);
                0.31 * hump(1.35).powf(0.55) * (0.5 + 0.5 * lobe)
            }
            Shape::Oval => {
                let tooth = (s * 13.).fract();
                0.31 * hump(0.72).powf(0.85) * (1. - 0.09 * tooth)
            }
            Shape::Lance => 0.1 * hump(0.7).powf(0.8),
            Shape::Needle => 0.022 * (1. - s.powi(5)),
            Shape::Petal => 0.36 * hump(1.5).powf(0.6),
            Shape::Blade => 0.045 * (1. - s).powf(0.65),
        }
    }
    fn veins(self) -> f32 {
        match self {
            Shape::Lobed | Shape::Oval => 1.,
            Shape::Lance => 0.4,
            _ => 0.,
        }
    }
}
/// One painted leaf. Places run over a square with the root of the twig at
/// the middle of its lower side.
#[derive(Clone, Copy)]
pub(super) struct Leaf {
    pub at: Vec2,
    /// Radians from straight up.
    pub turn: f32,
    pub long: f32,
    /// Sideways bend of the tip as a share of the length.
    pub bend: f32,
    pub shape: Shape,
    pub color: Vec3,
}
#[derive(Clone, Copy, Default)]
struct Dot {
    color: Vec3,
    height: f32,
    there: f32,
}
/// A finished picture of a twig.
pub(super) struct Sprig {
    size: (usize, usize),
    dots: Vec<Dot>,
}
impl Sprig {
    /// Later leaves lie on top of earlier ones.
    pub fn paint(size: (usize, usize), leaves: &[Leaf], seed: u32) -> Self {
        let (w, h) = size;
        // Leave a rim, so neighbors on the sheet never touch.
        let reach = leaves.iter().fold(0.5f32, |a, l| {
            let tip = l.at + vec2(l.turn.sin(), l.turn.cos()) * l.long;
            let side = l.shape.width(0.5) * l.long;
            a.max((tip.x - 0.5).abs() + side)
                .max(tip.y - 0.5 + side)
                .max(0.5 - tip.y + side)
        });
        let zoom = reach / 0.485;
        let fine = 3;
        let dots = (0..w * h)
            .into_par_iter()
            .map(|i| {
                let mut sum = Dot::default();
                for k in 0..fine * fine {
                    let sub = vec2((k % fine) as f32 + 0.5, (k / fine) as f32 + 0.5) / fine as f32;
                    let p = (vec2((i % w) as f32, (i / w) as f32) + sub) / vec2(w as f32, h as f32);
                    let p = (vec2(p.x, 1. - p.y) - 0.5) * zoom + 0.5;
                    if let Some(d) = leaves
                        .iter()
                        .enumerate()
                        .rev()
                        .find_map(|(n, l)| l.dot(p, n, seed))
                    {
                        sum.color += d.color;
                        sum.height += d.height;
                        sum.there += 1.;
                    }
                }
                if sum.there > 0. {
                    sum.color /= sum.there;
                    sum.height /= sum.there;
                    sum.there /= (fine * fine) as f32;
                }
                sum
            })
            .collect();
        let mut out = Self { size, dots };
        out.spread();
        out
    }
    /// Color runs on into the holes, or edges would pick up black.
    fn spread(&mut self) {
        let (w, h) = self.size;
        let (mut sum, mut n) = (Vec3::ZERO, 0.);
        for d in self.dots.iter().filter(|d| d.there > 0.) {
            sum += d.color;
            n += 1.;
        }
        let mean = sum / f32::max(n, 1.);
        let mut known: Vec<bool> = self.dots.iter().map(|d| d.there > 0.).collect();
        for _ in 0..10 {
            let next: Vec<Option<Vec3>> = (0..w * h)
                .into_par_iter()
                .map(|i| {
                    if known[i] {
                        return None;
                    }
                    let (x, y) = (i % w, i / w);
                    let (mut c, mut n) = (Vec3::ZERO, 0.);
                    for (a, b) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                        let (Some(a), Some(b)) = (x.checked_add_signed(a), y.checked_add_signed(b))
                        else {
                            continue;
                        };
                        if a < w && b < h && known[b * w + a] {
                            c += self.dots[b * w + a].color;
                            n += 1.;
                        }
                    }
                    (n > 0.).then(|| c / n)
                })
                .collect();
            for (i, c) in next.into_iter().enumerate() {
                if let Some(c) = c {
                    self.dots[i].color = c;
                    known[i] = true;
                }
            }
        }
        for (d, k) in self.dots.iter_mut().zip(known) {
            if !k {
                d.color = mean;
            }
        }
    }
    /// Color, height as a share of the twig, and how much of the dot is leaf.
    pub fn at(&self, x: usize, y: usize) -> (Vec3, f32, f32) {
        let d = &self.dots[y.min(self.size.1 - 1) * self.size.0 + x.min(self.size.0 - 1)];
        (d.color, d.height, d.there)
    }
}
impl Leaf {
    fn dot(&self, p: Vec2, order: usize, seed: u32) -> Option<Dot> {
        let up = vec2(self.turn.sin(), self.turn.cos());
        let side = vec2(up.y, -up.x);
        let q = p - self.at;
        let s = q.dot(up) / self.long;
        if !(0. ..1.).contains(&s) {
            return None;
        }
        let t = q.dot(side) / self.long - self.bend * s * s;
        let w = self.shape.width(s);
        if t.abs() >= w {
            return None;
        }
        let e = t.abs() / w;
        let rough = noise(vec3(p.x * 34., p.y * 34., order as f32), seed);
        let mut tone = 0.74 + 0.34 * s + 0.1 * rough;
        // One half catches more light, as if folded along the middle.
        tone *= if t > 0. { 1.07 } else { 0.93 };
        tone *= 1. - 0.28 * e.powi(5);
        let mut color = self.color * tone;
        let mut height = 0.05 * (1. - e * e) + 0.012 * order as f32 / 10.;
        let veins = self.shape.veins();
        if veins > 0. {
            let rib = (-(t / 0.014).powi(2)).exp();
            let k = ((s - t.abs() * 0.8) * 7.).fract();
            let vein = smooth(0.84, 0.96, k) * (1. - smooth(0.96, 1., k));
            let light = self.color * 1.55 + 0.015;
            color = color.lerp(light, veins * (0.55 * rib + 0.28 * vein));
            height -= veins * 0.012 * (rib + 0.5 * vein);
        }
        Some(Dot {
            color,
            height,
            there: 1.,
        })
    }
}

/// How a species sets its leaves on a twig.
#[derive(Clone, Copy)]
pub(super) enum Twig {
    /// Leaves in turns along the stem, by number and length.
    Leafy(Shape, usize, f32),
    Spray,
    Strand,
    Bloom,
    /// Blades of grass, with this many flowers between them.
    Tuft(usize),
}
/// Two twigs: one in the light and one in the shade of the crown.
pub(super) fn twig(kind: Twig, color: Vec3, wood: Vec3, lit: bool, seed: u32) -> Vec<Leaf> {
    let mut dice = Dice::new(seed ^ (u32::from(lit) * 77), 911);
    let base = if lit { color * 1.12 } else { color * 0.7 };
    let shade = |dice: &mut Dice| {
        // Some leaves are older and yellower than their neighbors.
        let age = dice.next().powi(2);
        let c = base * dice.span(0.78, 1.22);
        c * vec3(1. + 0.45 * age, 1. + 0.12 * age, 1. - 0.35 * age)
    };
    let stem = |long: f32| Leaf {
        at: vec2(0.5, 0.),
        turn: 0.,
        long,
        bend: 0.03,
        shape: Shape::Needle,
        // Young wood is nearly as green as its leaves.
        color: wood.lerp(base, 0.65) * 0.75,
    };
    let mut out = vec![];
    match kind {
        Twig::Leafy(shape, count, long) => {
            out.push(stem(0.62));
            for i in 0..count {
                let t = i as f32 / (count - 1) as f32;
                let s = if i % 2 == 0 { 1. } else { -1. };
                // The twig opens wide below and closes at its tip.
                let turn = s * (1.75 - 1.6 * t.powf(1.2)) + dice.span(-0.22, 0.22);
                let y = 0.16 + 0.5 * t;
                out.push(Leaf {
                    at: vec2(0.5 + s * 0.006, y),
                    turn,
                    long: long * (0.82 + 0.4 * (PI * t).sin()) * dice.span(0.88, 1.12),
                    bend: dice.span(-0.1, 0.1),
                    shape,
                    color: shade(&mut dice),
                });
            }
            // The tip lies on top, the rest in no order.
            let last = out.len() - 1;
            for i in (2..last).rev() {
                out.swap(i, 1 + (dice.next() * i as f32) as usize);
            }
            // Upper leaves shade the ones below.
            for (i, l) in out.iter_mut().enumerate().skip(1) {
                l.color *= 0.62 + 0.5 * i as f32 / last as f32;
            }
        }
        Twig::Spray => {
            // Three fingers of needles.
            for (at, turn, long) in [
                (vec2(0.5, 0.28), 0.75, 0.5),
                (vec2(0.5, 0.24), -0.75, 0.5),
                (vec2(0.5, 0.0), 0., 0.98),
            ] {
                let up = vec2(f32::sin(turn), f32::cos(turn));
                out.push(Leaf {
                    at,
                    turn,
                    long,
                    ..stem(1.)
                });
                let n = (long * 70.) as usize;
                for i in 0..n {
                    let t = (i as f32 + 0.5) / n as f32;
                    let s = if i % 2 == 0 { 1. } else { -1. };
                    out.push(Leaf {
                        at: at + up * long * (0.06 + 0.9 * t),
                        turn: turn + s * (0.95 - 0.5 * t) + dice.span(-0.12, 0.12),
                        long: 0.2 * (1.08 - 0.45 * t) * dice.span(0.8, 1.15),
                        bend: -s * 0.12,
                        shape: Shape::Needle,
                        color: shade(&mut dice),
                    });
                }
            }
        }
        Twig::Strand => {
            for x in [0.2f32, 0.5, 0.8] {
                out.push(Leaf {
                    at: vec2(x, 0.),
                    ..stem(0.97)
                });
                for i in 0..13 {
                    let t = (i as f32 + dice.span(0.2, 0.8)) / 13.;
                    let s = if i % 2 == 0 { 1. } else { -1. };
                    out.push(Leaf {
                        at: vec2(x, 0.03 + 0.8 * t),
                        turn: s * dice.span(0.25, 0.75),
                        long: dice.span(0.17, 0.25),
                        bend: -s * 0.15,
                        shape: Shape::Lance,
                        color: shade(&mut dice),
                    });
                }
            }
        }
        Twig::Tuft(flowers) => {
            for i in 0..15 {
                let x = (i as f32 + 0.5) / 15. - 0.5 + dice.span(-0.03, 0.03);
                let s = if x < 0. { -1. } else { 1. };
                out.push(Leaf {
                    at: vec2(0.5 + 0.55 * x, 0.),
                    turn: 0.75 * x + dice.span(-0.16, 0.16),
                    long: (1. - 0.9 * x * x) * dice.span(0.62, 0.95),
                    bend: s * dice.span(0., 0.22),
                    shape: Shape::Blade,
                    color: shade(&mut dice) * dice.span(0.75, 1.2),
                });
            }
            for i in 0..flowers {
                let x = (i as f32 + 0.5) / flowers as f32 - 0.5;
                let (turn, long) = (0.6 * x, dice.span(0.66, 0.86));
                let at = vec2(0.5 + 0.3 * x, 0.);
                out.push(Leaf {
                    at,
                    turn,
                    long,
                    bend: 0.,
                    ..stem(1.)
                });
                let head = at + vec2(turn.sin(), turn.cos()) * long;
                let petals = [vec3(0.86, 0.84, 0.78), vec3(0.85, 0.55, 0.06)][i % 2];
                for k in 0..9 {
                    out.push(Leaf {
                        at: head,
                        turn: k as f32 * TAU / 8.,
                        // The last one is the round middle.
                        long: if k < 8 { 0.075 } else { 0.03 },
                        bend: 0.,
                        shape: if k < 8 { Shape::Lance } else { Shape::Petal },
                        color: if k < 8 { petals } else { vec3(0.6, 0.3, 0.02) },
                    });
                }
            }
        }
        Twig::Bloom => {
            out.push(stem(0.7));
            for i in 0..5 {
                let s = if i % 2 == 0 { 1. } else { -1. };
                out.push(Leaf {
                    at: vec2(0.5, 0.2 + 0.12 * i as f32),
                    turn: s * dice.span(0.9, 1.5),
                    long: 0.34,
                    bend: 0.,
                    shape: Shape::Oval,
                    color: vec3(0.1, 0.16, 0.03) * dice.span(0.8, 1.2) * if lit { 1. } else { 0.6 },
                });
            }
            for i in 0..19 {
                let r = 0.38 * ((i as f32 + 0.5) / 19.).sqrt();
                let a = i as f32 * 2.399963;
                let at = vec2(0.5 + r * a.cos(), 0.54 + r * a.sin());
                let turn = dice.span(0., TAU);
                let long = dice.span(0.085, 0.125);
                let tint = shade(&mut dice).lerp(base, 0.7) * dice.span(0.85, 1.2);
                for k in 0..5 {
                    out.push(Leaf {
                        at,
                        turn: turn + k as f32 * TAU / 5.,
                        long,
                        bend: 0.,
                        shape: Shape::Petal,
                        color: tint * if k % 2 == 0 { 1. } else { 0.93 },
                    });
                }
                for k in 0..5 {
                    out.push(Leaf {
                        at,
                        turn: turn + 0.6 + k as f32 * TAU / 5.,
                        long: 0.42 * long,
                        bend: 0.,
                        shape: Shape::Lance,
                        color: vec3(0.55, 0.12, 0.2) * if lit { 1. } else { 0.6 },
                    });
                }
            }
        }
    }
    out
}

/// A card bent along its middle. `p` is the root of the twig, `n` the side
/// that shows and `soft` where the crown around it faces.
pub(super) fn card(
    b: &mut Build,
    p: Vec3,
    d: Vec3,
    n: Vec3,
    size: Vec2,
    uv: [Vec2; 2],
    soft: Vec3,
) {
    // Low twigs bend up instead of growing into the ground.
    let least = ((0.05 * size.y - p.z) / size.y).min(0.8);
    let d = if d.z < least {
        d.with_z(least).normalize()
    } else {
        d
    };
    // The front looks the way it is lit, or renderers show the twig dark.
    let n = if n.dot(soft) < 0. { -n } else { n };
    let side = d.cross(n).normalize_or(d.any_orthonormal_vector());
    let n = side.cross(d);
    // Twigs that stand out are seen from both sides.
    let own = 0.12 + 0.7 * (1. - n.dot(soft).abs().min(1.));
    let row = |t: f32| {
        let mid = p + d * size.y * t - n * size.y * 0.16 * t * t;
        [-1f32, 0., 1.].map(|s| {
            let at = mid + side * s * 0.5 * size.x - n * size.x * 0.13 * s.abs();
            let look = soft + side * s * 0.22 + d * 0.2 * (t - 0.4) + n * own;
            let u = uv[0].lerp(uv[1], 0.5 + 0.5 * s).x;
            let v = uv[1].lerp(uv[0], t).y;
            (at, look, vec2(u, v))
        })
    };
    let rows = [0., 1.].map(row);
    let low = rows.as_flattened().iter().fold(0f32, |a, r| a.min(r.0.z));
    let ids = rows.map(|r| r.map(|(p, n, uv)| b.point(p - Vec3::Z * low, n, uv)));
    let [a, c] = ids;
    for k in 0..2 {
        b.face(a[k], a[k + 1], c[k + 1]);
        b.face(a[k], c[k + 1], c[k]);
    }
}

/// A larger piece of a crown: three twigs on one stem, with smaller leaves.
pub(super) fn bough(kind: Twig, color: Vec3, wood: Vec3, lit: bool, seed: u32) -> Vec<Leaf> {
    let mut out = vec![];
    for (i, (y, turn, size)) in [(0.05, -0.85, 0.66), (0.09, 0.8, 0.66), (0.3, 0., 0.72)]
        .into_iter()
        .enumerate()
    {
        let (s, c) = f32::sin_cos(turn);
        for mut l in twig(kind, color, wood, lit, seed + i as u32) {
            let p = (l.at - vec2(0.5, 0.)) * size;
            l.at = vec2(0.5 + p.x * c + p.y * s, y + p.y * c - p.x * s);
            l.turn += turn;
            l.long *= size;
            out.push(l);
        }
    }
    let mut stem = out[0];
    (stem.at, stem.turn, stem.long) = (vec2(0.5, 0.), 0., 0.6);
    out.insert(0, stem);
    out
}

/// Color, relief and roughness with the holes in a cutout.
pub(super) fn sheet(
    side: usize,
    meters: f32,
    texel: impl Fn(usize, usize) -> (Vec3, f32, f32, f32) + Sync,
) -> Material {
    let mut m = picture(side, meters, |x, y| {
        let (c, h, r, _) = texel(x, y);
        (c, h, r)
    });
    let rgb = (0..side * side)
        .into_par_iter()
        .map(|i| (texel(i % side, i / side).3.clamp(0., 1.) * 255.).round() as u8)
        .collect();
    m.finish = Some(Arc::new(crate::Finish {
        alpha: crate::Alpha::Mask,
        cutout: Some(Arc::new(crate::Texture {
            width: side as u32,
            height: side as u32,
            rgb,
        })),
        ..Default::default()
    }));
    m
}
/// Plants of one kind and color share their picture.
pub(super) fn shared(s: &mut Scene, name: String, make: impl FnOnce() -> Material) -> String {
    if !s.materials.contains_key(&name) {
        let mut m = make();
        m.name = Some(Arc::from(name.as_str()));
        Arc::make_mut(&mut s.materials).insert(name.clone(), m);
        s.atlas_mats.insert(name.clone());
    }
    name
}

/// Real blades need the same two-sided export as the cutouts.
pub(super) fn two_sided(m: &mut Material) {
    let map = m.texture.as_ref().unwrap();
    m.finish = Some(Arc::new(crate::Finish {
        alpha: crate::Alpha::Mask,
        cutout: Some(Arc::new(crate::Texture {
            width: map.width,
            height: map.height,
            rgb: vec![255; (map.width * map.height) as usize],
        })),
        ..Default::default()
    }));
}
