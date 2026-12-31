//! Fur, wool, bristles and feathers over a body, and locks of hair for manes,
//! tails and plumes. Cards with painted strands, colored from the surface
//! they grow on, so stripes and spots go on into the coat.
use super::*;
use crate::rays::Tree;
use crate::scene::coat::noise::{Cells, noise};

mod feathers;
pub(super) use feathers::vane;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Fur,
    Wool,
    Spikes,
    Feathers,
    Hair,
    Plume,
    Brush,
}
impl Kind {
    fn read(v: &str, all: &[(&str, Self)]) -> Res<Self> {
        let found = all.iter().find(|k| k.0 == v).map(|k| k.1);
        found.ok_or_else(|| {
            let names: Vec<_> = all.iter().map(|k| k.0).collect();
            format!("kind={}", names.join("|"))
        })
    }
    fn bird(self) -> bool {
        matches!(self, Kind::Feathers | Kind::Plume)
    }
}
const COATS: [(&str, Kind); 4] = [
    ("fur", Kind::Fur),
    ("wool", Kind::Wool),
    ("spikes", Kind::Spikes),
    ("feathers", Kind::Feathers),
];
const LOCKS: [(&str, Kind); 4] = [
    ("hair", Kind::Hair),
    ("feather", Kind::Feathers),
    ("plume", Kind::Plume),
    ("brush", Kind::Brush),
];

/// One hair of a tuft. Places run -1..1 across and 0..1 from root to tip.
struct Strand {
    /// Where it begins, so that no lock starts in a line.
    start: f32,
    from: f32,
    to: f32,
    long: f32,
    half: f32,
    wave: f32,
    phase: f32,
    tone: f32,
    /// How much of the color of the tip it takes.
    pale: f32,
}
/// One picture out of the sheet.
struct Tuft {
    kind: Kind,
    strands: Vec<Strand>,
    seed: u32,
}
/// Tone, height, how much is there and how far it takes the color of the tip.
type Dot = (f32, f32, f32, f32);
impl Tuft {
    fn new(kind: Kind, wave: f32, seed: u32) -> Self {
        let mut dice = Dice::new(seed, 3301);
        let (count, thick, clumps, pull) = match kind {
            Kind::Fur => (58, 0.021, 5, 0.7),
            Kind::Wool => (22, 0.05, 5, 0.),
            Kind::Spikes => (4, 0.085, 4, 0.),
            Kind::Hair => (70, 0.026, 5, 0.75),
            Kind::Brush => (80, 0.02, 9, 0.35),
            Kind::Feathers | Kind::Plume => (0, 0., 1, 0.),
        };
        let mids: Vec<f32> = (0..clumps)
            .map(|i| ((i as f32 + dice.span(0.25, 0.75)) / clumps as f32 * 2. - 1.) * 0.86)
            .collect();
        let mut strands: Vec<Strand> = (0..count)
            .map(|i| {
                let x = (i as f32 + dice.span(0.1, 0.9)) / count as f32 * 2. - 1.;
                let near = mids.iter().copied();
                let clump = near
                    .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
                    .unwrap_or(0.);
                let (root, tip) = match kind {
                    Kind::Hair => (0.9, 0.7),
                    Kind::Brush => (0.86, 0.95),
                    Kind::Spikes => (0.5, 0.86),
                    // A lock of fur is widest in the middle and ends narrow.
                    Kind::Fur => (0.7, 0.72),
                    _ => (0.6, 0.92),
                };
                // Strands of one clump end together, the middle ones last.
                let to = (x + (clump - x) * pull) * tip + dice.span(-0.06, 0.06);
                let own = 1. - 0.55 * ((x - clump) * clumps as f32 * 0.5).abs().min(1.);
                let long = match kind {
                    Kind::Brush => dice.span(0.86, 0.99),
                    Kind::Spikes => dice.span(0.6, 0.98),
                    Kind::Fur => {
                        // Points of different length, so no lock ends in a line.
                        let point = 0.62 + 0.38 * (clump * 37.7 + seed as f32 * 0.37).sin().abs();
                        let reach = 0.72 + 0.28 * dice.next();
                        reach * point * (0.62 + 0.38 * (own - 0.45) / 0.55) * (1. - 0.2 * x * x)
                    }
                    _ => (0.55 + 0.45 * own) * dice.span(0.84, 1.),
                };
                let fur = kind == Kind::Fur;
                // One hair in six stands out from the coat.
                let guard = fur && dice.next() < 0.17;
                Strand {
                    start: if fur { 0.3 * dice.next().powf(1.5) } else { 0. },
                    pale: if !fur {
                        1.
                    } else if guard {
                        1.5
                    } else {
                        dice.span(0.25, 0.95)
                    },
                    from: x * root,
                    to,
                    long,
                    half: thick * dice.span(0.7, 1.3),
                    wave: match kind {
                        Kind::Wool => dice.span(0.06, 0.13),
                        Kind::Spikes => 0.,
                        _ => wave * dice.span(0.5, 1.) + dice.span(0., 0.015),
                    },
                    phase: clump * 9. + dice.span(-0.5, 0.5),
                    tone: if kind == Kind::Fur {
                        dice.span(0.68, 1.22) * if guard { 1.15 } else { 1. }
                    } else {
                        dice.span(0.8, 1.22)
                    },
                }
            })
            .collect();
        // Any strand may lie on top.
        for i in (1..strands.len()).rev() {
            strands.swap(i, (dice.next() * (i as f32 + 0.99)) as usize);
        }
        Self {
            kind,
            strands,
            seed,
        }
    }
    fn dot(&self, u: f32, v: f32) -> Option<Dot> {
        if self.kind == Kind::Feathers {
            return feathers::vane(self.seed, u, v);
        }
        if self.kind == Kind::Plume {
            return self.plume(u, v);
        }
        if self.kind == Kind::Wool {
            return self.curls(u, v);
        }
        let turns = 1.5;
        let over = self.strands.len() as f32;
        self.strands.iter().enumerate().rev().find_map(|(i, s)| {
            let t = v / s.long;
            if t >= 1. || v < s.start {
                return None;
            }
            let wave = s.wave * (t * turns * TAU + s.phase).sin() * t.sqrt();
            let mid = s.from + (s.to - s.from) * t.powf(1.4) + wave;
            let taper = match self.kind {
                Kind::Spikes => 1. - t,
                _ => (1. - t.powi(3)).max(0.) * (1.25 - 0.4 * t),
            };
            let w = s.half * taper;
            let e = (u - mid).abs() / w.max(1e-5);
            (e < 1.).then(|| {
                let round = 1. - 0.35 * e * e;
                let deep = if self.kind == Kind::Fur { 0.5 } else { 0.2 };
                let deep = 1. - deep * (1. - i as f32 / over);
                (
                    s.tone * round * deep,
                    0.03 * (1. - e * e) + 0.02 * i as f32 / over,
                    1.,
                    t * s.pale,
                )
            })
        })
    }
    /// Small rolled locks side by side.
    fn curls(&self, u: f32, v: f32) -> Option<Dot> {
        self.strands.iter().enumerate().rev().find_map(|(i, s)| {
            let r = 0.24 + 0.1 * s.tone;
            let high = (i as f32 * 0.618_034).fract();
            let wide = 0.95 - 0.35 * (2. * high - 1.).abs();
            let d = vec2(u - s.to * wide * 0.75, (v - 0.14 - 0.72 * high) * 2.);
            let l = d.length() / r;
            let edge = 1. - 0.12 * (d.y.atan2(d.x) * 5. + s.phase).sin();
            (l < edge).then(|| {
                // Hair winds up toward the middle of the lock.
                let roll = (l * 2.4 * TAU + d.y.atan2(d.x) + s.phase).sin();
                let round = (1. - l * l).max(0.);
                let tone = (0.7 + 0.42 * round) * (1. + 0.13 * roll) * (0.9 + 0.1 * s.tone);
                (tone, 0.06 * round + 0.008 * roll, 1., 0.35 + 0.5 * v)
            })
        })
    }
    /// Loose barbs as on an ostrich.
    fn plume(&self, u: f32, v: f32) -> Option<Dot> {
        let x = u - 0.05 * (v * 2.6).sin();
        let shaft = 0.035 * (1. - 0.85 * v);
        if x.abs() < shaft && v < 0.97 {
            let e = x / shaft;
            return Some((1.25 - 0.2 * e * e, 0.05, 1., 0.35 * v));
        }
        // Where the barb through this place leaves the shaft.
        let climb = 0.42;
        let a = x.abs();
        let s = v - climb * a * (1. - 0.25 * a);
        let start = 0.05;
        if !(start..=0.985).contains(&s) {
            return None;
        }
        let rows = 46.;
        let row = s * rows + 0.12 * noise(vec3(a * 5., v * 9., 0.), self.seed);
        let id = row.floor();
        let side = if x > 0. { 1u32 } else { 2 };
        let h = |k: u32| {
            let h = mix32((id as u32).wrapping_mul(977) ^ self.seed ^ (side * 7919) ^ (k << 20));
            h as f32 / u32::MAX as f32
        };
        let t = ((v - start) / (0.99 - start)).clamp(0., 1.);
        let vane = 0.94 * (PI * (0.06 + 0.94 * t).powf(0.8)).sin().max(0.).powf(0.6);
        let ragged = 0.3 * h(2);
        let end = vane * (0.95 + 0.08 * h(1) - ragged);
        if a > end {
            return None;
        }
        let f = (row - id - 0.5).abs() * 2.;
        let out = a / end.max(1e-4);
        let open = 1.05 - 0.6 * out;
        if f > open {
            return None;
        }
        let tone = (0.86 + 0.24 * h(3)) * (1. - 0.3 * f * f) * if x > 0. { 1.05 } else { 0.95 };
        let tone = tone * (0.92 + 0.16 * (self.seed % 97) as f32 / 97.);
        let light = 0.5 * v + 0.5 * out.powi(3) * v;
        Some((tone, 0.02 * (1. - f * f) + 0.01 * (1. - out), 1., light))
    }
}
/// A few tufts as small pictures, for hair that lies in the texture.
pub(in crate::scene) struct Stamps(Vec<Vec<[f32; 3]>>);
impl Stamps {
    const SIDE: usize = 96;
    pub fn new(seed: u32) -> Self {
        let n = Self::SIDE;
        let one = |i: u32| {
            let t = Tuft::new(Kind::Fur, 0.03, seed ^ mix32(i + 5));
            let dots = (0..n * n).into_par_iter().map(|k| {
                let mut sum = [0f32; 3];
                for s in 0..9 {
                    let x = (k % n) as f32 + ((s % 3) as f32 + 0.5) / 3.;
                    let y = (k / n) as f32 + ((s / 3) as f32 + 0.5) / 3.;
                    let at = (x / n as f32 * 2. - 1., y / n as f32);
                    if let Some(d) = t.dot(at.0, at.1) {
                        sum = [sum[0] + d.0, sum[1] + d.1, sum[2] + 1.];
                    }
                }
                let c = sum[2].max(1.);
                [sum[0] / c, sum[1] / c, sum[2] / 9.]
            });
            dots.collect()
        };
        Self((0..5).map(one).collect())
    }
    /// Tone, height and cover at -1..1 across and 0..1 from root to tip.
    pub fn at(&self, id: f32, x: f32, y: f32) -> [f32; 3] {
        let n = Self::SIDE;
        let p = &self.0[((id * 977.).fract() * self.0.len() as f32) as usize % self.0.len()];
        let (x, y) = ((x * 0.5 + 0.5) * n as f32 - 0.5, y * n as f32 - 0.5);
        let (i, j) = (x.floor().max(0.) as usize, y.floor().max(0.) as usize);
        let (fx, fy) = ((x - i as f32).clamp(0., 1.), (y - j as f32).clamp(0., 1.));
        let get = |i: usize, j: usize| p[j.min(n - 1) * n + i.min(n - 1)];
        let (a, b, c, d) = (get(i, j), get(i + 1, j), get(i, j + 1), get(i + 1, j + 1));
        [0, 1, 2].map(|k| {
            let top = a[k] + (b[k] - a[k]) * fx;
            let low = c[k] + (d[k] - c[k]) * fx;
            top + (low - top) * fy
        })
    }
}
/// Colors at the root and at the tip.
#[derive(Clone, Copy)]
struct Dye {
    root: Vec3,
    tip: Vec3,
}
/// Pictures of all colors and shapes on one sheet.
struct Sheet {
    across: usize,
    down: usize,
    shapes: usize,
    material: Material,
}
impl Sheet {
    fn new(kind: Kind, dyes: &[Dye], long: f32, wave: f32, side: usize, seed: u32) -> Self {
        // Locks and feathers are tall, tufts are square.
        let tall = match kind {
            Kind::Wool | Kind::Spikes => 1,
            Kind::Fur | Kind::Feathers | Kind::Brush => 2,
            Kind::Hair | Kind::Plume => 4,
        };
        let shapes = 4;
        let mut across = 4;
        while across * across / tall < dyes.len() * shapes {
            across *= 2;
        }
        let down = (across / tall).max(1);
        let tufts: Vec<Tuft> = (0..shapes)
            .map(|i| Tuft::new(kind, wave, seed ^ mix32(i as u32 + 5)))
            .collect();
        let (w, h) = (side / across, side / down);
        // Every shape once, then in every color.
        let fine = if w >= 128 { 3 } else { 4 };
        let drawn: Vec<Vec<Dot>> = tufts
            .iter()
            .map(|t| {
                (0..w * h)
                    .into_par_iter()
                    .map(|i| {
                        let mut sum = (0., 0., 0., 0.);
                        for k in 0..fine * fine {
                            let x = (i % w) as f32 + ((k % fine) as f32 + 0.5) / fine as f32;
                            let y = (i / w) as f32 + ((k / fine) as f32 + 0.5) / fine as f32;
                            // A free rim keeps neighbors apart.
                            let u = (x / w as f32 * 2. - 1.) * 1.04;
                            let v = 1. - y / h as f32 * 1.01;
                            if let Some(d) = t.dot(u, v) {
                                sum = (sum.0 + d.0, sum.1 + d.1, sum.2 + 1., sum.3 + d.3);
                            }
                        }
                        let n = f32::max(sum.2, 1.);
                        let there = sum.2 / (fine * fine) as f32;
                        if sum.2 == 0. {
                            // The gaps take the color of strands in shade.
                            let v = 1. - (i / w) as f32 / h as f32;
                            return (0.75, 0., 0., v);
                        }
                        (sum.0 / n, sum.1 / n, (1.7 * there).min(1.), sum.3 / n)
                    })
                    .collect()
            })
            .collect();
        let rough = match kind {
            Kind::Feathers | Kind::Plume => 0.68,
            Kind::Hair => 0.58,
            Kind::Wool => 0.95,
            Kind::Fur => 0.62,
            _ => 0.72,
        };
        // Relief of round strands in full would turn them into metal wire.
        let relief = match kind {
            Kind::Wool => 0.8,
            Kind::Fur => 0.55,
            _ => 0.35,
        } * long;
        let cell = |x: usize, y: usize| {
            let id = y / h * across + x / w;
            let dye = dyes[(id / shapes).min(dyes.len() - 1)];
            (drawn[id % shapes][y % h * w + x % w], dye)
        };
        let meters = long * down as f32;
        let mut material = foliage::sheet(side, meters, |x, y| {
            let ((tone, height, there, t), dye) = cell(x, y);
            let shade = if kind.bird() {
                0.8 + 0.25 * t
            } else if kind == Kind::Wool {
                0.85 + 0.2 * t
            } else if kind == Kind::Fur {
                0.72 + 0.55 * smooth(0., 0.7, t)
            } else {
                // Light does not reach the roots.
                0.5 + 0.62 * smooth(0., 0.75, t)
            };
            let mut light = tone * shade;
            if kind == Kind::Fur {
                // A lock grows out of the coat: its root has the color of the
                // skin and no dark line around it. Strands part toward the tip.
                light = 1. + (light - 1.) * (0.12 + 0.6 * smooth(0.05, 0.6, t));
            }
            let c = dye.root.lerp(dye.tip, smooth(0.25, 1., t)) * light;
            (c, height * relief, rough, there)
        });
        material.roughness = 1.;
        Self {
            across,
            down,
            shapes,
            material,
        }
    }
    fn uv(&self, dye: usize, shape: usize) -> [Vec2; 2] {
        let id = dye * self.shapes + shape % self.shapes;
        let size = vec2(1. / self.across as f32, 1. / self.down as f32);
        let at = vec2((id % self.across) as f32, (id / self.across) as f32) * size;
        let rim = size * vec2(0.012, 0.004);
        [at + rim, at + size - rim]
    }
}

/// Every lock takes the mean color of the coat around it. Single dark or
/// light locks between others would look like chips.
fn calm(roots: &[Root], colors: &[Vec3], reach: f32) -> Vec<Vec3> {
    let key = |p: Vec3| (p / reach).floor().as_ivec3();
    let mut grid: Cells<Vec<usize>> = Cells::default();
    for (i, r) in roots.iter().enumerate() {
        grid.entry(key(r.p)).or_default().push(i);
    }
    let one = |r: &Root| {
        let k = key(r.p);
        let around = (0..27).map(|i| k + glam::ivec3(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1));
        let (mut sum, mut all) = (Vec3::ZERO, 0.);
        for &j in around.filter_map(|k| grid.get(&k)).flatten() {
            let d = roots[j].p.distance_squared(r.p) / (reach * reach);
            let w = (1. - d).max(0.) * roots[j].n.dot(r.n).max(0.);
            sum += colors[j] * w;
            all += w;
        }
        sum / f32::max(all, 1e-6)
    };
    roots.par_iter().map(one).collect()
}
/// A few colors that stand for all, by distance as an eye sees it.
fn dyes(colors: &[Vec3], most: usize) -> (Vec<Vec3>, Vec<usize>) {
    let see = |c: Vec3| c.max(Vec3::ZERO).map(f32::sqrt);
    let seen: Vec<Vec3> = colors.iter().map(|c| see(*c)).collect();
    let mean = seen.iter().sum::<Vec3>() / seen.len().max(1) as f32;
    let mut mids = vec![mean];
    let near = |mids: &[Vec3], c: Vec3| {
        let d = mids.iter().map(|m| m.distance_squared(c)).enumerate();
        d.min_by(|a, b| a.1.total_cmp(&b.1)).unwrap()
    };
    while mids.len() < most {
        let far = seen.iter().map(|c| (near(&mids, *c).1, *c));
        let Some((d, c)) = far.max_by(|a, b| a.0.total_cmp(&b.0)) else {
            break;
        };
        // Colors closer than this look the same on a hair.
        if d < 0.03f32.powi(2) {
            break;
        }
        mids.push(c);
    }
    let mut pick = vec![0; seen.len()];
    for _ in 0..8 {
        let mut sum = vec![(Vec3::ZERO, 0f32); mids.len()];
        for (p, c) in pick.iter_mut().zip(&seen) {
            *p = near(&mids, *c).0;
            sum[*p].0 += *c;
            sum[*p].1 += 1.;
        }
        for (m, (c, n)) in mids.iter_mut().zip(sum) {
            if n > 0. {
                *m = c / n;
            }
        }
    }
    (mids.into_iter().map(|m| m * m).collect(), pick)
}
fn dye(c: Vec3, tip: Option<Vec3>, kind: Kind) -> Dye {
    let own = crate::media::luma(c);
    let light = c.lerp(Vec3::splat(own), 0.12);
    let light = light * if kind == Kind::Fur { 1.75 } else { 1.3 } + 0.012;
    // Pale ends on a dark coat would be a pattern of white marks. They take
    // the hue and as much of the light as still reads as one coat.
    let tip = tip.map(|t| match kind {
        Kind::Fur => {
            let most = (3.2 * own + 0.03) / crate::media::luma(t).max(1e-4);
            c.lerp(t * most.min(1.), 0.68)
        }
        _ => t,
    });
    Dye {
        root: c * if kind.bird() { 1. } else { 1.08 },
        tip: tip.unwrap_or(if kind.bird() { c * 1.06 } else { light }),
    }
}
type Pins = Vec<([u8; 4], [f32; 4])>;
/// Weights at a place on a bound part.
pub(super) struct Hold {
    list: Vec<Option<Pins>>,
}
impl Hold {
    pub(super) fn new(s: &Scene, items: &[(String, Draw)]) -> Self {
        Self {
            list: items
                .iter()
                .map(|(id, d)| s.rig.weights_of(id, d))
                .collect(),
        }
    }
    pub(super) fn at(&self, item: usize, ids: [u32; 3], w: Vec3) -> Option<([u8; 4], [f32; 4])> {
        let pins = self.list[item].as_ref()?;
        let mut sum: Vec<(u8, f32)> = vec![];
        for k in 0..3 {
            let (j, v) = pins[ids[k] as usize];
            for i in 0..4 {
                match sum.iter_mut().find(|s| s.0 == j[i]) {
                    Some(s) => s.1 += v[i] * w[k],
                    None => sum.push((j[i], v[i] * w[k])),
                }
            }
        }
        sum.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        sum.truncate(4);
        let total: f32 = sum.iter().map(|s| s.1).sum();
        let mut out = ([0u8; 4], [0f32; 4]);
        for (k, (j, v)) in sum.into_iter().enumerate() {
            out.0[k] = j;
            out.1[k] = v / total.max(1e-9);
        }
        Some(out)
    }
}
/// Joints and weights of one point.
type Pin = ([u8; 4], [f32; 4]);
/// Put the finished cards into the scene, 20 000 triangles to a mesh.
fn add(
    s: &mut Scene,
    name: &str,
    cards: Vec<(Build, Option<Pin>)>,
    material: Material,
) -> Res<(usize, usize)> {
    let faces: usize = cards.iter().map(|c| c.0.faces()).sum();
    let mut groups: Vec<Vec<(Build, _)>> = vec![vec![]];
    let mut run = 0;
    for c in cards {
        if run + c.0.faces() > 20_000 {
            groups.push(vec![]);
            run = 0;
        }
        run += c.0.faces();
        groups.last_mut().unwrap().push(c);
    }
    let mat = s.alloc_generated(name, material)?;
    let many = groups.len();
    for (k, group) in groups.into_iter().enumerate() {
        let mut b = Build::default();
        let mut pins: Pins = vec![];
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for p in group.iter().flat_map(|g| &g.0.0.positions) {
            lo = lo.min((*p).into());
            hi = hi.max((*p).into());
        }
        let origin = (lo + hi) * 0.5;
        for (card, hold) in group {
            let base = b.0.positions.len() as u32;
            let m = card.0;
            b.0.positions.extend(
                m.positions
                    .iter()
                    .map(|p| (Vec3::from(*p) - origin).to_array()),
            );
            b.0.normals.extend(m.normals);
            b.0.uvs.extend(m.uvs);
            b.0.indices.extend(m.indices.iter().map(|i| i + base));
            if let Some(h) = hold {
                pins.resize(b.0.positions.len(), h);
            }
        }
        let label = if many == 1 {
            name.to_owned()
        } else {
            format!("{name}.{}", k + 1)
        };
        let whole = pins.len() == b.0.positions.len();
        place(s, &label, b.finish()?, mat.clone(), origin)?;
        if whole {
            let d = s.get(&label)?.draw(s);
            s.rig.set_surface_weights(&label, &d, &pins)?;
        }
    }
    s.texture_budget()?;
    Ok((faces, many))
}
fn styled(s: &Scene, what: &str) -> Res<()> {
    let flat = s.style.is_some_and(|s| {
        !matches!(
            s.surface(),
            crate::scene::dress::Finish::Full | crate::scene::dress::Finish::Painted(_)
        )
    });
    if flat {
        return Err(format!(
            "{what} needs painted cards, this style uses flat colors or pixels. Build a few large tufts from cones or limbs"
        ));
    }
    Ok(())
}
fn way(v: Option<&str>) -> Res<Vec3> {
    let Some(v) = v else { return Ok(Vec3::ZERO) };
    match v {
        "x" => Ok(Vec3::X),
        "y" => Ok(Vec3::Y),
        "z" | "up" => Ok(Vec3::Z),
        "down" => Ok(Vec3::NEG_Z),
        v => Vec3::from(crate::parse::split::<3>(v, "flow")?)
            .try_normalize()
            .ok_or_else(|| "flow must have a direction".into()),
    }
}

/// Parts by their name that no hair grows over.
fn face(s: &Scene, coat: &[(String, Draw)], (lo, hi): (Vec3, Vec3)) -> Vec<Draw> {
    const BARE: [&str; 14] = [
        "eye", "lid", "iris", "pupil", "nose", "nostril", "claw", "nail", "hoof", "tooth", "teeth",
        "fang", "tongue", "beak",
    ];
    let named = |id: &str| {
        let id = id.to_ascii_lowercase();
        !id.contains("brow") && BARE.iter().any(|b| id.contains(b))
    };
    let ids = s
        .object_names()
        .filter(|id| named(id) && !coat.iter().any(|c| c.0 == *id));
    let parts = ids.filter_map(|id| Some(s.get(id).ok()?.draw(s)));
    let inside = |d: &Draw| {
        let far = 0.1 * (hi - lo);
        (d.world_bounds()).is_some_and(|(a, b)| a.cmple(hi + far).all() && b.cmpge(lo - far).all())
    };
    parts.filter(inside).collect()
}

#[derive(Clone, Copy)]
struct Root {
    p: Vec3,
    n: Vec3,
    item: usize,
    face: usize,
    w: Vec3,
    size: f32,
}
pub(super) fn fur(s: &mut Scene, selector: &str, name: &str, rest: &[&str]) -> Res<()> {
    styled(s, "fur")?;
    const KEYS: [&str; 20] = [
        "even", "ground", "kind", "length", "width", "lift", "flow", "tint", "tip", "curl", "tris",
        "seed", "res", "at", "radius", "height", "side", "clear", "vary", "gap",
    ];
    let mut o = Options::parse(rest, &KEYS)?;
    let kind = Kind::read(o.take("kind").unwrap_or("fur"), &COATS)?;
    let items = s.selected(selector)?;
    let draws: Vec<Draw> = items.iter().map(|i| i.1.clone()).collect();
    let (lo, hi) = draws
        .iter()
        .filter_map(Draw::world_bounds)
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .ok_or("nothing to grow on")?;
    let extent = (hi - lo).max_element();
    let usual = match kind {
        Kind::Wool => 0.035,
        Kind::Feathers => 0.16,
        _ => 0.045,
    };
    let long = o.number("length", 1e-4, 100.)?.unwrap_or(usual * extent);
    let lift = o.number("lift", 0., 1.)?.unwrap_or(match kind {
        Kind::Wool => 0.6,
        Kind::Spikes => 0.55,
        Kind::Feathers => 0.1,
        _ => 0.2,
    });
    let flow = way(o.take("flow"))?;
    let flow = if kind == Kind::Feathers && flow == Vec3::ZERO && (hi - lo).z >= (hi - lo).y {
        Vec3::NEG_Z
    } else {
        flow
    };
    let color = tint(&mut o)?;
    let tip = o
        .take("tip")
        .map(|v| crate::parse::hex_linear(v).map(Vec3::from))
        .transpose()?;
    let curl = o.number("curl", 0., 1.)?.unwrap_or(0.1);
    // Many narrow locks of nearly one length read as fur, a few wide ones as leaves.
    let coat = kind == Kind::Fur;
    let vary = o
        .number("vary", 0., 1.)?
        .unwrap_or(if coat { 0.14 } else { 0.25 });
    let tris = o
        .count("tris", 50, 200_000)?
        .unwrap_or(if coat { 14_000 } else { 7000 });
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let res = o
        .count("res", 128, 2048)?
        .unwrap_or(1024)
        .next_power_of_two();
    let balls: Vec<Vec3> = o.take("at").map_or(Ok(vec![]), |v| {
        v.split('/')
            .map(|p| crate::parse::split::<3>(p, "at").map(Vec3::from))
            .collect::<Res<_>>()
    })?;
    let radius = o.number("radius", 1e-4, 1e5)?.unwrap_or(0.2 * extent);
    let height = o
        .take("height")
        .map(|v| crate::parse::split::<2>(v, "height"))
        .transpose()?;
    let side = o
        .take("side")
        .map(|v| {
            Ok::<_, String>(match v {
                "top" => Vec3::Z,
                "bottom" => Vec3::NEG_Z,
                "front" => Vec3::NEG_Y,
                "back" => Vec3::Y,
                "left" => Vec3::X,
                "right" => Vec3::NEG_X,
                _ => return Err("side=top|bottom|front|back|left|right".into()),
            })
        })
        .transpose()?;
    let ratio = match kind {
        Kind::Feathers => 0.62,
        Kind::Spikes => 0.7,
        Kind::Fur => 0.42,
        _ => 1.,
    };
    let wide = o.number("width", 1e-4, 100.)?.unwrap_or(ratio * long);
    // Fur keeps away from eyes, noses and claws.
    let bare: Vec<Draw> = match o.take("clear") {
        Some("off") => vec![],
        Some(v) => s.selected(v)?.into_iter().map(|d| d.1).collect(),
        None if coat => face(s, &items, (lo, hi)),
        None => vec![],
    };
    let clear = (!bare.is_empty()).then(|| Tree::new(&bare)).transpose()?;
    let gap = o.number("gap", 0., 100.)?.unwrap_or(0.35 * long);
    let even = o.toggle("even")?.unwrap_or(false);
    let usual = matches!(kind, Kind::Fur | Kind::Spikes);
    let ground = o.toggle("ground")?.unwrap_or(usual);
    crate::operation::stage("fur");
    let tree = Tree::new(&draws)?;
    let mut faces = vec![];
    let mut area = 0.;
    for (k, d) in draws.iter().enumerate() {
        for f in 0..d.mesh.indices.len() / 3 {
            let [a, b, c] = d.tri_world(f);
            area += (b - a).cross(c - a).length() * 0.5;
            faces.push((area, k, f));
        }
    }
    if area <= 0. {
        return Err(format!("{selector} has no surface"));
    }
    let mut dice = Dice::new(seed, 5507);
    let allows = |p: Vec3, n: Vec3| {
        (balls.is_empty() || balls.iter().any(|c| c.distance(p) < radius))
            && height.is_none_or(|[a, b]| p.z >= a && p.z <= b)
            && side.is_none_or(|d| n.dot(d) > 0.25)
            && clear
                .as_ref()
                .is_none_or(|t| t.nearest(p, None, gap).is_none())
    };
    let grow = |dice: &mut Dice| -> Option<Root> {
        let x = dice.next() * area;
        let i = faces.partition_point(|f| f.0 < x).min(faces.len() - 1);
        let (_, item, face) = faces[i];
        let d = &draws[item];
        let (a, b) = (dice.next().sqrt(), dice.next());
        let w = vec3(1. - a, a * (1. - b), a * b);
        let t = d.tri_world(face);
        let ids = d.mesh.indices.as_chunks::<3>().0[face];
        let n: Vec3 = (0..3)
            .map(|c| Vec3::from(d.mesh.normals[ids[c] as usize]) * w[c])
            .sum();
        let p = t[0] * w.x + t[1] * w.y + t[2] * w.z;
        let n = (d.normal_matrix() * n).normalize_or(Vec3::Z);
        allows(p, n).then_some(Root {
            p,
            n,
            item,
            face,
            w,
            size: 1.,
        })
    };
    // Short hair where the body is thin: legs, ears, muzzle.
    let thick = |r: &Root| {
        let from = r.p - r.n * 1e-4 * extent;
        tree.cast(&draws, from, -r.n, extent)
            .map_or(extent, |h| h.distance)
    };
    // How much of the surface takes part, then even places over it.
    let tried = 1500;
    let found: Vec<Root> = (0..tried).filter_map(|_| grow(&mut dice)).collect();
    if found.is_empty() {
        return Err("no place fits at= height= side= clear=".into());
    }
    let mut deep: Vec<f32> = if kind == Kind::Feathers || even {
        vec![extent]
    } else {
        found.iter().map(thick).collect()
    };
    deep.sort_by(f32::total_cmp);
    let full = (0.75 * deep[deep.len() * 4 / 5]).min(4. * long);
    let least = if even { 1. } else { 0.36 };
    let sizes: Vec<f32> = items
        .iter()
        .map(|(id, _)| {
            let id = id.to_ascii_lowercase();
            if even {
                1.
            } else if id.contains("wing") || id.contains("tail") {
                1.3
            } else if id.contains("head") || id.contains("chest") {
                0.8
            } else {
                1.
            }
        })
        .collect();
    let short = |r: &Root| {
        if even {
            1.
        } else if kind == Kind::Feathers {
            // On one continuous skin shorten the front and crown too.
            let front = smooth(0.2, 0.9, -r.n.y);
            let top = smooth(0.65, 0.94, (r.p.z - lo.z) / extent);
            if sizes[r.item] != 1. {
                sizes[r.item]
            } else {
                1. - 0.12 * front.max(top)
            }
        } else {
            // And on a face: around the eyes and the nose it keeps clear of.
            let face = clear.as_ref().and_then(|t| t.nearest(r.p, None, 5. * long));
            let face = face.map_or(1., |n| 0.42 + 0.58 * smooth(0.5, 5., n.distance / long));
            (thick(r) / full).powf(0.8).min(face).clamp(least, 1.)
        }
    };
    // Short hair needs more tufts for the same ground.
    let need: f32 = found.iter().map(|r| short(r).powi(-2)).sum();
    let open = area * need / tried as f32;
    let layers = match kind {
        Kind::Fur => 3.4,
        Kind::Wool => 4.,
        Kind::Feathers => 3.3,
        _ => 2.4,
    };
    // Standing tufts are seen from behind as well. A face for each side keeps
    // both lit like the body, a single one would turn dark.
    let both = lift > 0.38 && kind != Kind::Feathers;
    let wish = (layers * open / (0.8 * wide * long)).max(1.);
    // On a tight budget twice as many flat locks cover better than bent ones.
    let sides = if both { 4 } else { 2 };
    let tight = coat && wish * (2 * sides) as f32 > 1.3 * tris as f32;
    let rows = if kind == Kind::Spikes || tight { 1 } else { 2 };
    let each = if kind == Kind::Feathers {
        8
    } else {
        rows * sides
    };
    let count = (wish as usize).clamp(1, (tris / each).max(1));
    // Too few cards for a full coat grow wider instead of leaving gaps.
    let widest = if ground { 1.25 } else { 1.7 };
    let stretch = (wish / count as f32).sqrt().clamp(1., widest);
    let bare = !ground && wish / count as f32 > if kind == Kind::Feathers { 32. } else { 3.2 };
    let mut plumage = feathers::Plumage {
        draws: &draws,
        tree: &tree,
        flow,
        long,
        wide,
        lift,
        vary,
        floor: lo.z,
    };
    let roots = if kind == Kind::Feathers {
        let scale = (1.08 * wish / (tris / each) as f32).sqrt().clamp(1., 6.);
        plumage.long *= scale;
        plumage.wide *= scale;
        plumage.rows(&found, allows, count, short)
    } else {
        let apart = 0.72 * (open / count as f32).sqrt();
        let key = |p: Vec3| (p / apart).floor().as_ivec3();
        let mut grid: Cells<Vec<Vec3>> = Cells::default();
        let mut roots: Vec<Root> = vec![];
        for _ in 0..count * 40 {
            if roots.len() >= count {
                break;
            }
            let Some(mut r) = grow(&mut dice) else {
                continue;
            };
            r.size = short(&r);
            if dice.next() > (least / r.size).powi(2) {
                continue;
            }
            let apart = apart * r.size;
            let k = key(r.p);
            let close = (-1..=1).any(|x| {
                (-1..=1).any(|y| {
                    (-1..=1).any(|z| {
                        grid.get(&(k + glam::ivec3(x, y, z)))
                            .is_some_and(|l| l.iter().any(|q| q.distance(r.p) < apart))
                    })
                })
            });
            if !close {
                grid.entry(k).or_default().push(r.p);
                roots.push(r);
            }
        }
        roots
    };
    let colors: Vec<Vec3> = roots
        .iter()
        .map(|r| {
            let shade = if kind == Kind::Feathers {
                dice.span(1. - vary, 1. + vary)
            } else {
                1.
            };
            color.unwrap_or_else(|| crate::atlas::albedo(&draws[r.item], r.face, r.w)) * shade
        })
        .collect();
    let colors = if color.is_none() && kind != Kind::Feathers {
        calm(&roots, &colors, 1.6 * long)
    } else {
        colors
    };
    let (mids, pick) = dyes(
        &colors,
        if matches!(kind, Kind::Feathers | Kind::Fur) && res >= 1024 {
            8
        } else if res >= 1024 {
            16
        } else {
            4
        },
    );
    let list: Vec<Dye> = mids.iter().map(|c| dye(*c, tip, kind)).collect();
    let res = s.sheet_side(res);
    let sheet = Sheet::new(kind, &list, plumage.long, 0.09 * curl, res, seed);
    let hold = Hold::new(s, &items);
    let mut cards = Vec::with_capacity(roots.len());
    for (r, c) in roots.iter().zip(&pick) {
        if kind == Kind::Feathers {
            let uv = sheet.uv(*c, (dice.next() * 4.) as usize);
            let b = plumage.card(r, uv, &mut dice);
            let ids = draws[r.item].mesh.indices.as_chunks::<3>().0[r.face];
            cards.push((b, hold.at(r.item, ids, r.w)));
            continue;
        }
        let run = crate::scene::coat::along(flow, r.n);
        let turn = 0.5 * noise(r.p / (6. * long), seed) + dice.span(-0.3, 0.3);
        let across = r.n.cross(run);
        let run = (run * turn.cos() + across * turn.sin()).normalize_or(run);
        // The place marks the middle of the card. Its root lies back along
        // the body, or bare spots would open where the coat parts.
        let back = r.p - run * 0.38 * (1. - lift) * long * r.size;
        let (foot, up) = match tree.nearest(back, Some(r.n), 0.6 * long) {
            Some(t) => (t.point, (t.flat + r.n).normalize_or(r.n)),
            None => (r.p, r.n),
        };
        let l = (lift + dice.span(-0.4, 0.4) * lift.min(0.35)).clamp(0.02, 1.);
        let run = (run - up * run.dot(up)).normalize_or(run);
        let d = (run * (1. - l) + up * l).normalize_or(up);
        let vary = if coat { 0.5 * vary } else { vary };
        let size = r.size * dice.span(1. - vary, 1. + 0.6 * vary);
        let (long, wide) = (long * size, wide * size * stretch);
        // No lock ends over an eye either.
        let over = |t: &Tree| t.nearest(foot + d * 0.85 * long, None, gap.max(0.4 * long));
        if clear.as_ref().is_some_and(|t| over(t).is_some()) {
            continue;
        }
        // Lying cards face outward, standing ones turn any way.
        let twist = dice.span(-0.5, 0.5) * (0.3 + 1.4 * l);
        let side = d.cross(r.n).normalize_or(across);
        let side = glam::Quat::from_axis_angle(d, twist) * side;
        let uv = sheet.uv(*c, (dice.next() * 4.) as usize);
        let mut b = Build::default();
        // The coat is lit like the body under it, with a little of its own.
        let own = side.cross(d);
        let own = if own.dot(r.n) < 0. { -own } else { own };
        let bent = if kind == Kind::Fur { 0.1 } else { 0.25 };
        // Where the body swells behind it, a flat lock would end under the skin.
        let clear_of = |at: Vec3, t: f32| {
            let short = |at: Vec3, t: f32| {
                let found = tree.nearest(at, Some(r.n), 0.7 * long).filter(|_| coat);
                found.map_or(Vec3::ZERO, |s| {
                    let out = (at - s.point).dot(s.flat);
                    s.flat * ((0.05 + 0.4 * l) * long * t - out).max(0.)
                })
            };
            let at = at + short(at, t);
            // One long face has no bend in the middle, so its end rises.
            if rows > 1 {
                return at;
            }
            at + (2. * short(foot.lerp(at, 0.5), 0.6)).clamp_length_max(0.35 * long)
        };
        for face in 0..=i32::from(both) {
            let mut last: Option<[u32; 2]> = None;
            let (gap, own) = if face == 0 {
                (Vec3::ZERO, own)
            } else {
                (-own * 0.015 * long, -own)
            };
            for i in 0..=rows {
                let t = i as f32 / rows as f32;
                // Hair starts under the skin and bends back along the body.
                let at = foot + gap - up * 0.05 * long
                    + d * long * t
                    + (run * 0.12 - r.n * 0.3 * l) * long * t * t;
                let at = if i > 0 { clear_of(at, t) } else { at };
                let now = [-1f32, 1.].map(|k| {
                    let u = uv[0].lerp(uv[1], 0.5 + 0.5 * k).x;
                    let v = uv[1].lerp(uv[0], t).y;
                    let n = r.n + own * bent + side * k * bent + run * 0.12 * t;
                    // Paws stand on the ground, not on their hair.
                    let at = at + side * k * 0.5 * wide;
                    b.point(at.with_z(at.z.max(lo.z)), n, vec2(u, v))
                });
                if let Some([p, q]) = last {
                    let [x, y] = now;
                    // The front looks away from the body.
                    if side.cross(d).dot(own) > 0. {
                        b.face(p, q, y);
                        b.face(p, y, x);
                    } else {
                        b.face(q, p, x);
                        b.face(q, x, y);
                    }
                }
                last = Some(now);
            }
        }
        let ids = draws[r.item].mesh.indices.as_chunks::<3>().0[r.face];
        cards.push((b, hold.at(r.item, ids, r.w)));
    }
    let n = cards.len();
    let long = plumage.long;
    let (faces, meshes) = add(s, name, cards, sheet.material)?;
    // The skin gets hair too. Where no picture fits the cards have to do.
    if ground && s.texture_room() > 12 << 18 {
        let size = format!("size={:.6}", 0.9 * long.min(0.25 * extent));
        let mut list = vec![size.as_str()];
        let area = ["at=", "radius=", "height=", "side=", "flow="];
        let same = rest
            .iter()
            .filter(|o| area.iter().any(|a| o.starts_with(a)));
        list.extend(same);
        crate::scene::coat::under(s, selector, &list).ok();
    }
    say(format!(
        "{} {name}: {n} cards {long:.3} m long in {} colors of {selector}, {faces} triangles{}{}",
        if kind == Kind::Feathers {
            "feathers"
        } else {
            "fur"
        },
        mids.len(),
        if meshes > 1 {
            format!(" in {meshes} meshes")
        } else {
            String::new()
        },
        if bare {
            ". Too few for a full coat: raise tris or length"
        } else {
            ""
        }
    ));
    Ok(())
}

pub(super) fn hair(s: &mut Scene, name: &str, rest: &[&str]) -> Res<()> {
    styled(s, "hair")?;
    const KEYS: [&str; 17] = [
        "root", "fall", "length", "kind", "width", "count", "spread", "droop", "wave", "on",
        "tint", "tip", "thick", "tris", "seed", "res", "taper",
    ];
    let mut o = Options::parse(rest, &KEYS)?;
    let kind = Kind::read(o.take("kind").unwrap_or("hair"), &LOCKS)?;
    let path: Vec<Vec3> = o
        .take("root")
        .ok_or("hair needs root=x,y,z or root=x,y,z/x,y,z/.. where it grows")?
        .split('/')
        .map(|p| crate::parse::split::<3>(p, "root").map(Vec3::from))
        .collect::<Res<_>>()?;
    if path.len() > 64 {
        return Err("root takes up to 64 points".into());
    }
    // One direction, or one for every point of the root line.
    let falls: Vec<Vec3> = o
        .take("fall")
        .unwrap_or("0,0,-1")
        .split('/')
        .map(|p| {
            Vec3::from(crate::parse::split::<3>(p, "fall")?)
                .try_normalize()
                .ok_or_else(|| "fall must have a direction".to_string())
        })
        .collect::<Res<_>>()?;
    let run: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let long: Vec<f32> = match o.take("length") {
        None => vec![if run > 0. { 0.4 * run } else { 0.3 }],
        Some(v) => v
            .split('/')
            .map(|v| crate::parse::bounded(v, 1e-4, 100., "length"))
            .collect::<Res<_>>()?,
    };
    let most = long.iter().copied().fold(0., f32::max);
    let wide = o.number("width", 1e-4, 100.)?.unwrap_or(match kind {
        Kind::Plume => 0.36 * most,
        Kind::Feathers => 0.24 * most,
        Kind::Brush => 0.45 * most,
        _ => 0.22 * most,
    });
    let spread = o.number("spread", 0., 1.)?.unwrap_or(match kind {
        Kind::Brush => 0.08,
        _ => 0.2,
    });
    let droop = o.number("droop", 0., 2.)?.unwrap_or(match kind {
        Kind::Hair => 0.6,
        Kind::Plume => 0.5,
        _ => 0.05,
    });
    let wave = o.number("wave", 0., 1.)?.unwrap_or(0.25);
    let thick = o.number("thick", 0., 100.)?.unwrap_or(0.3 * wide);
    let color = tint(&mut o)?;
    let tip = o
        .take("tip")
        .map(|v| crate::parse::hex_linear(v).map(Vec3::from))
        .transpose()?;
    let tris = o.count("tris", 24, 100_000)?.unwrap_or(3000);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let res = o
        .count("res", 128, 2048)?
        .unwrap_or(1024)
        .next_power_of_two();
    let taper = o.number("taper", 0., 1.)?.unwrap_or(0.35);
    let items = match o.take("on") {
        Some(v) => s.selected(v)?,
        None => vec![],
    };
    let draws: Vec<Draw> = items.iter().map(|i| i.1.clone()).collect();
    let tree = (!draws.is_empty()).then(|| Tree::new(&draws)).transpose()?;
    let wish = if run > 0. {
        match kind {
            Kind::Hair => run / wide * 7.,
            Kind::Brush => run / wide * 9.,
            Kind::Plume => run / wide * 7. + 1.,
            _ => run / wide * 4. + 1.,
        }
    } else {
        match kind {
            Kind::Hair => 34.,
            Kind::Brush => 16.,
            _ => 9.,
        }
    };
    const ROWS: usize = 7;
    let rows = match kind {
        Kind::Brush => 2,
        Kind::Feathers => 4,
        _ => ROWS,
    };
    let count = o
        .count("count", 1, 20_000)?
        .unwrap_or(wish.ceil() as usize)
        .clamp(1, (tris / (2 * rows)).max(1));
    crate::operation::stage("hair");
    let base = color.unwrap_or(vec3(0.035, 0.02, 0.012));
    // Locks next to each other differ a little.
    let list: Vec<Dye> = [1., 0.82, 1.2, 0.95]
        .iter()
        .map(|k| {
            let warm = vec3(1. + 0.08 * (k - 1.), 1., 1. - 0.2 * (k - 1.));
            dye(base * *k * warm, tip, kind)
        })
        .collect();
    let res = s.sheet_side(res);
    let sheet = Sheet::new(kind, &list, most, 0.12 * wave, res, seed);
    let hold = Hold::new(s, &items);
    let mut dice = Dice::new(seed, 7703);
    // A place on a broken line with its direction.
    let on = |t: f32| -> (Vec3, Vec3, f32) {
        if path.len() == 1 {
            return (path[0], Vec3::ZERO, 0.);
        }
        let mut left = t * run;
        for (i, w) in path.windows(2).enumerate() {
            let l = w[0].distance(w[1]);
            if left <= l || i + 2 == path.len() {
                let k = (left / l.max(1e-9)).min(1.);
                // Ease the corners.
                let dir = (w[1] - w[0]).normalize_or(Vec3::Y);
                return (
                    w[0].lerp(w[1], k),
                    dir,
                    (i as f32 + k) / (path.len() - 1) as f32,
                );
            }
            left -= l;
        }
        unreachable!()
    };
    let mix = |list: &[f32], t: f32| {
        let x = t * (list.len() - 1) as f32;
        let i = (x as usize).min(list.len().saturating_sub(2));
        let k = x - i as f32;
        list[i] + (list[(i + 1).min(list.len() - 1)] - list[i]) * k
    };
    let mut cards = vec![];
    let mut low = f32::INFINITY;
    for i in 0..count {
        let t = ((i as f32 + dice.span(0.15, 0.85)) / count as f32).clamp(0., 1.);
        let layer = (i * 7 % 5) as f32 / 4.;
        let (at, dir, part) = on(t);
        let fall = {
            let axis = |k: usize| falls.iter().map(|f| f[k]).collect::<Vec<_>>();
            let f = [0, 1, 2].map(|k| mix(&axis(k), part));
            Vec3::from(f).normalize_or(falls[0])
        };
        let single = dir == Vec3::ZERO;
        let around = i as f32 * 2.399_963;
        let (u, v) = {
            let u = fall.any_orthonormal_vector();
            (u, fall.cross(u))
        };
        // Which way the outside of this lock looks.
        let radial = u * around.cos() + v * around.sin();
        let far = ((i as f32 + 0.5) / count as f32).sqrt();
        let start = if single {
            at + radial * far * thick
        } else {
            let out = dir.cross(fall).normalize_or(u);
            at + out * (layer - 0.5) * thick * if tree.is_some() { 0. } else { 1. }
        };
        let mut d = if single {
            (fall + radial * spread * far).normalize_or(fall)
        } else {
            let out = dir.cross(fall).normalize_or(u);
            let a = dice.span(-1., 1.) * spread;
            let b = if tree.is_some() {
                0.3 * spread * layer
            } else {
                (layer - 0.5) * 2. * spread
            };
            (fall + dir * a + out * b).normalize_or(fall)
        };
        let l = mix(&long, part) * dice.span(0.82, 1.08);
        let w = wide * dice.span(0.8, 1.2) * (l / most).max(0.4);
        let step = l / rows as f32;
        let mut p = start;
        if let Some(hit) = tree
            .as_ref()
            .and_then(|t| t.nearest(start, None, 0.5 * most))
        {
            // Hair leaves the skin upward and falls over.
            p = hit.point - hit.flat * 0.015 * most;
            d = (d + hit.flat * 0.9).normalize_or(d);
        }
        // Sit on the body with the upper layers farther out.
        let lie = |p: Vec3, up: f32| {
            let hit = tree.as_ref()?.nearest(p, None, f32::INFINITY)?;
            let n = hit.flat;
            let away = (p - hit.point).dot(n);
            let want = 0.012 * most + layer * 0.25 * thick + up;
            Some((
                if away < want { hit.point + n * want } else { p },
                n,
                away < 0.6 * w + want,
            ))
        };
        let pin: Option<([u8; 4], [f32; 4])> = tree.as_ref().and_then(|t| {
            let hit = t.nearest(start, None, f32::INFINITY)?;
            let ids = draws[hit.object].mesh.indices.as_chunks::<3>().0[hit.face];
            hold.at(hit.object, ids, hit.weights)
        });
        let twist = dice.span(-0.45, 0.45) * if single { 1.2 } else { 1. };
        let mut b = Build::default();
        let uv = sheet.uv(dice.span(0., 3.99) as usize, (dice.next() * 4.) as usize);
        let mut last: Option<[u32; 3]> = None;
        let sway = dice.span(-1., 1.) * wave;
        for k in 0..=rows {
            let t = k as f32 / rows as f32;
            let mut out = if single {
                radial - d * radial.dot(d)
            } else {
                let o = d.cross(dir);
                if o.dot(radial) < 0. && tree.is_none() {
                    -o
                } else {
                    o
                }
            }
            .normalize_or(d.any_orthonormal_vector());
            // The first row stands in the skin, so no edge shows.
            if let Some((q, n, near)) = lie(p, 0.02 * most * t)
                && k > 0
            {
                p = q;
                if near {
                    out = (n - d * n.dot(d)).normalize_or(out);
                }
            }
            let side = glam::Quat::from_axis_angle(d, twist) * d.cross(out).normalize_or(u);
            let face = side.cross(d);
            let face = if face.dot(out) < 0. { -face } else { face };
            // Locks are narrow where they grow and close again at the end.
            let thin = 1. - taper * (1. - smooth(0., 0.3, t)) - 0.3 * taper * t * t;
            low = low.min(p.z);
            let row = [-1f32, 0., 1.].map(|s| {
                let u = uv[0].lerp(uv[1], 0.5 + 0.5 * s).x;
                let v = uv[1].lerp(uv[0], t).y;
                let at = p + side * s * 0.5 * w * thin - face * s.abs() * 0.1 * w * thin;
                b.point(at, out + side * s * 0.45 + face * 0.4, vec2(u, v))
            });
            if let Some(a) = last {
                let front = side.cross(d).dot(out) > 0.;
                for j in 0..2 {
                    let (p, q, y, x) = (a[j], a[j + 1], row[j + 1], row[j]);
                    if front {
                        b.face(p, q, y);
                        b.face(p, y, x);
                    } else {
                        b.face(q, p, x);
                        b.face(q, x, y);
                    }
                }
            }
            last = Some(row);
            let bend = droop * 1.6 * step / l;
            d = (d
                + Vec3::NEG_Z * bend
                + side * sway * 0.35 * (t * TAU * 0.8).sin() * step / l * 3.)
                .normalize_or(d);
            p += d * step;
        }
        cards.push((b, pin));
    }
    let n = cards.len();
    let (faces, meshes) = add(s, name, cards, sheet.material)?;
    say(format!(
        "hair {name}: {n} {} up to {most:.3} m, {faces} triangles{}, lowest at z={low:.3}",
        match kind {
            Kind::Feathers => "feathers",
            Kind::Plume => "plumes",
            Kind::Brush => "tufts",
            _ => "locks",
        },
        if meshes > 1 {
            format!(" in {meshes} meshes")
        } else {
            String::new()
        }
    ));
    Ok(())
}
