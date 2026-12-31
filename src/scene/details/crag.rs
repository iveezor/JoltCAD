//! Rock that broke along planes. Every stone is a convex block cut the way
//! stone breaks, outcrops and mountains are piles of them, and snow is a cap
//! of the same shape lying on top.
use super::*;
use props::{Colors, Seed};
use std::collections::BTreeMap;

/// A convex body as polygons, corners counterclockwise from outside.
#[derive(Clone)]
struct Stone(Vec<Vec<Vec3>>);
impl Stone {
    fn block(lo: Vec3, hi: Vec3) -> Self {
        let c = |i: usize| {
            let on = |bit: usize| i >> bit & 1 == 1;
            v(
                if on(0) { hi.x } else { lo.x },
                if on(1) { hi.y } else { lo.y },
                if on(2) { hi.z } else { lo.z },
            )
        };
        let sides = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        Self(sides.map(|s| s.map(c).to_vec()).to_vec())
    }
    /// Keep what lies behind the plane. A cut that would leave a sliver is
    /// left out.
    fn cut(&mut self, n: Vec3, far: f32) -> bool {
        const LEAST: f32 = 0.006;
        let n = n.normalize_or(Vec3::Z);
        let side = |p: Vec3| n.dot(p) - far;
        let all = || self.0.iter().flatten().map(|p| side(*p));
        if all().all(|d| d < 0.) || all().all(|d| d > 0.) || all().any(|d| d.abs() < 1e-4) {
            return false;
        }
        let mut rim: Vec<Vec3> = vec![];
        let mut next = vec![];
        for face in &self.0 {
            let mut kept = vec![];
            for (i, &p) in face.iter().enumerate() {
                let q = face[(i + 1) % face.len()];
                if side(p) < 0. {
                    kept.push(p);
                }
                if (side(p) < 0.) != (side(q) < 0.) {
                    // Both faces at this edge must find the very same point.
                    let bits = |p: Vec3| p.to_array().map(f32::to_bits);
                    let (a, b) = if bits(p) < bits(q) { (p, q) } else { (q, p) };
                    let at = a.lerp(b, side(a) / (side(a) - side(b)));
                    kept.push(at);
                    if !rim.contains(&at) {
                        rim.push(at);
                    }
                }
            }
            if kept.len() >= 3 {
                next.push(kept);
            }
        }
        let mid = rim.iter().sum::<Vec3>() / rim.len() as f32;
        let x = n.any_orthonormal_vector();
        let y = n.cross(x);
        let turn = |p: &Vec3| (y.dot(*p - mid)).atan2(x.dot(*p - mid));
        rim.sort_by(|a, b| turn(a).total_cmp(&turn(b)));
        next.push(rim);
        let sound = next.iter().all(|f| {
            (0..f.len()).all(|i| f[i].distance(f[(i + 1) % f.len()]) > LEAST)
                && (1..f.len() - 1)
                    .all(|i| (f[i] - f[0]).cross(f[i + 1] - f[0]).length() > LEAST * LEAST)
        });
        if sound {
            self.0 = next;
        }
        sound
    }
    fn emit(&self, b: &mut Part, slot: Slot, place: impl Fn(Vec3) -> Vec3) {
        for f in &self.0 {
            for i in 1..f.len() - 1 {
                b.tri(slot, place(f[0]), place(f[i]), place(f[i + 1]));
            }
        }
    }
}

pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, seed: u32) -> Res<Colors> {
    let cliff = kind == "cliff";
    let peak = kind == "peak";
    let d = o
        .number("d", 0.1 * b.w, 4. * b.w)?
        .map_or(if cliff { 0.45 } else { 0.84 }, |v| v / b.w);
    let h = b.height(o, if peak { 0.95 } else { 0.78 }, 0.12, 4.)?;
    let snow = o.number("snow", 0., 1.)?.unwrap_or(0.);
    let facets = o.count("facets", 8, 48)?.unwrap_or(b.quality(26, 14));
    let mut rng = Seed(mix32(seed));
    let dip = v(rng.jitter(0.16), rng.jitter(0.1), 1.);
    let mut pile = Pile {
        b,
        rng: &mut rng,
        snow,
        dip,
        cuts: facets / 3 + 1,
        size: v(1., d, h),
    };
    match kind {
        "cliff" => pile.wall(),
        "peak" => pile.mountain(),
        _ => pile.outcrop(),
    }
    // Stones stay inside their section, so walls join end to end.
    let within = |x: f32| x.signum() * (0.4 + 0.099 * ((x.abs() - 0.4) * 10.).tanh());
    if cliff {
        pile.b.warp(|p| match p.x.abs() {
            0.5 | ..0.4 => p,
            _ => v(within(p.x), p.y, p.z),
        });
    }
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for p in b.meshes.iter().flat_map(|m| &m.positions) {
        lo = lo.min(Vec3::from(*p));
        hi = hi.max(Vec3::from(*p));
    }
    let scale = v(1., d, h) / (hi - lo);
    b.warp(|p| {
        if cliff && p.x.abs() == 0.5 {
            p
        } else {
            (p - lo) * scale - v(0.5, d * 0.5, 0.)
        }
    });
    Ok(["747880", "93938F", "565A64", "EEF4FA"])
}

struct Pile<'a> {
    b: &'a mut Part,
    rng: &'a mut Seed,
    snow: f32,
    /// The way all beds of the rock tilt.
    dip: Vec3,
    cuts: usize,
    /// Width, depth and height of the whole.
    size: Vec3,
}
impl Pile<'_> {
    fn span(&mut self, a: f32, b: f32) -> f32 {
        0.5 * (a + b) + self.rng.jitter(0.5 * (b - a))
    }
    fn tone(&mut self) -> Slot {
        match self.span(0., 1.) {
            ..0.24 => Metal,
            0.8.. => Dark,
            _ => Main,
        }
    }
    /// One block around `at`, given in shares of the whole, with its snow.
    fn block(&mut self, slot: Slot, at: Vec3, half: Vec3, turn: f32) {
        let mut s = Stone::block(Vec3::NEG_ONE, Vec3::ONE);
        let tilt = self.dip + v(self.rng.jitter(0.12), self.rng.jitter(0.12), 0.);
        s.cut(tilt, tilt.length().recip() * 0.86);
        for _ in 0..self.cuts {
            let n = v(
                self.rng.jitter(1.),
                self.rng.jitter(1.),
                self.span(-0.35, 0.75),
            );
            let n = n.normalize_or(Vec3::X);
            let far = n.abs().element_sum() * self.span(0.66, 0.9);
            s.cut(n, far);
        }
        let (size, turn) = (self.size, rz(turn));
        let lean = v(self.rng.jitter(0.1), self.rng.jitter(0.1), 0.);
        let place = |p: Vec3| {
            let q = turn * ((p + lean * p.z) * half);
            (at + q) * size
        };
        s.emit(self.b, slot, place);
        if self.snow > 0. && self.span(0., 1.) < 0.35 + self.snow {
            // Thick enough to see, on a tall stone as on a flat one.
            let deep = (0.055 * (size.x * size.y).sqrt() / (half.z * size.z)).min(0.5);
            let rise = v(1.035, 1.035, 1.);
            let mut cap = Stone(
                (s.0.iter())
                    .map(|f| f.iter().map(|p| *p * rise + Vec3::Z * 0.5 * deep).collect())
                    .collect(),
            );
            let top = (cap.0.iter().flatten()).fold(-1f32, |m, p| m.max(p.z));
            let line = top - deep * (1.4 + 1.2 * self.snow);
            let slant = v(self.rng.jitter(0.12), self.rng.jitter(0.12), -1.);
            // Another height when this one leaves a sliver.
            if (0..12).any(|i| cap.cut(slant, -(line - 0.011 * i as f32) / slant.length())) {
                cap.emit(self.b, Accent, place);
            }
        }
    }
    /// Beds of blocks, each set back a little from the one below.
    fn wall(&mut self) {
        // What shows between the blocks. Its ends are the same for all seeds.
        let line = [
            [-0.36, 0.],
            [0.42, 0.],
            [0.42, 0.88],
            [0.02, 0.88],
            [-0.12, 0.84],
            [-0.14, 0.62],
            [-0.24, 0.58],
            [-0.26, 0.32],
            [-0.36, 0.28],
        ];
        let at = |x: f32, [y, z]: [f32; 2]| v(x, y, z) * self.size;
        let mid = [0.15, 0.3];
        for (i, &p) in line.iter().enumerate() {
            let q = line[(i + 1) % line.len()];
            let [a, b, c, d] = [at(0.5, p), at(-0.5, p), at(-0.5, q), at(0.5, q)];
            self.b.tri(Main, a, b, c);
            self.b.tri(Main, a, c, d);
            self.b.tri(Main, at(0.5, mid), a, d);
            self.b.tri(Main, at(-0.5, mid), c, b);
        }
        let ratio = self.size.x / self.size.z;
        let n = ((3.4 * ratio).round() as usize).clamp(2, self.b.quality(5, 3));
        let tiers = 3;
        for k in 0..tiers {
            let set = 0.12 * k as f32;
            for i in 0..n + k % 2 {
                let mid = (i as f32 + 0.5 - 0.5 * (k % 2) as f32) / n as f32 - 0.5;
                let x = mid + self.rng.jitter(0.1 / n as f32);
                let half = self.span(0.52, 0.72) / n as f32;
                let front = -0.5 + set + self.span(0., 0.13);
                let back = 0.5 - self.span(0., 0.06);
                let top = (k as f32 + 1.) / tiers as f32 + self.rng.jitter(0.07);
                let low = (k as f32 / tiers as f32 - 0.12).max(0.);
                let slot = self.tone();
                let turn = self.rng.jitter(5.);
                self.block(
                    slot,
                    v(x, 0.5 * (front + back), 0.5 * (top + low)),
                    v(half, 0.5 * (back - front), 0.5 * (top - low)),
                    turn,
                );
            }
        }
        self.rubble(self.b.quality(5, 2), |t, r| {
            v(0.86 * t - 0.43, -0.47 + 0.03 * r, 0.)
        });
    }
    /// One great stone with others leaning on it.
    fn outcrop(&mut self) {
        let wide = self.span(0.27, 0.33);
        let at = v(self.rng.jitter(0.06), self.rng.jitter(0.06), 0.5);
        let turn = self.rng.jitter(40.);
        self.block(Main, at, v(wide, 0.9 * wide, 0.5), turn);
        let n = self.b.quality(8, 5);
        let from = self.rng.jitter(PI);
        for i in 0..n {
            let a = from + TAU * i as f32 / n as f32 + self.rng.jitter(0.25);
            // High ones and low ones by turns.
            let tall = if i % 2 == 0 {
                self.span(0.55, 0.84)
            } else {
                self.span(0.24, 0.48)
            };
            let r = self.span(0.24, 0.3) + 0.08 * (1. - tall);
            let wide = self.span(0.14, 0.2);
            let slot = self.tone();
            let turn = a.to_degrees() + self.rng.jitter(25.);
            let at = v(a.cos() * r, a.sin() * r, 0.5 * tall);
            let half = v(wide, wide * self.span(0.7, 1.), 0.5 * tall);
            self.block(slot, at, half, turn);
        }
        self.rubble(self.b.quality(9, 4), |t, r| {
            let a = t * TAU;
            v(a.cos(), a.sin(), 0.) * (0.44 + 0.04 * r)
        });
    }
    fn rubble(&mut self, n: usize, at: impl Fn(f32, f32) -> Vec3) {
        for i in 0..n {
            let t = (i as f32 + 0.5 + self.rng.jitter(0.3)) / n as f32;
            let r = self.span(0.025, 0.055);
            let at = at(t, self.rng.jitter(1.));
            let (slot, turn) = (self.tone(), self.rng.jitter(90.));
            let flat = r * self.span(0.7, 1.) * self.size.x / self.size.z;
            let snow = std::mem::replace(&mut self.snow, 0.);
            let cuts = std::mem::replace(&mut self.cuts, 5);
            self.block(slot, at + z(0.7 * flat), v(r, r / self.size.y, flat), turn);
            (self.snow, self.cuts) = (snow, cuts);
        }
    }
    /// A summit whose ridges run out between hollows, with lower ones on its
    /// flanks. Snow stays where it is not too steep.
    fn mountain(&mut self) {
        let n = self.cuts * 2 + 3;
        let rings = self.b.quality(8, 5);
        let from = self.rng.jitter(PI);
        let count = 4. + self.span(0., 1.99).floor();
        let bend = self.rng.jitter(1.1);
        let shift = v(self.rng.jitter(0.1), self.rng.jitter(0.1), 0.);
        // Lower summits: place, height and how wide they stand.
        let sides: Vec<(Vec2, f32, f32)> = (0..4)
            .map(|i| {
                let a = from + TAU * i as f32 / 4. + self.rng.jitter(0.5);
                let tall = self.span(0.3, 0.66);
                let r = 0.62 - 0.42 * tall + self.rng.jitter(0.05);
                (Vec2::from_angle(a) * r, tall, self.span(0.4, 0.56))
            })
            .collect();
        let ground = |q: Vec2| {
            let (r, a) = (q.length().min(1.), q.y.atan2(q.x));
            let wave = (count * (a + bend * r) + from).cos();
            let crest = 1. - (0.5 - 0.5 * wave).powf(0.7);
            let main = (1. - r).powf(2.3 - 1.45 * crest);
            sides.iter().fold(main, |z, (at, tall, wide)| {
                let far = (q.distance(*at) / wide).min(1.);
                z.max(tall * (1. - far).powf(1.15) * (1. - r).min(0.25) * 4.)
            })
        };
        let grid: Vec<Vec<Vec3>> = (1..=rings)
            .map(|j| {
                let r = j as f32 / rings as f32;
                (0..n)
                    .map(|i| {
                        // Rows are set off against each other like bricks.
                        let i = i as f32 + 0.5 * (j % 2) as f32 + self.rng.jitter(0.27);
                        let edge = j == rings;
                        let r = if edge {
                            1. - self.span(0., 0.1)
                        } else {
                            r + self.rng.jitter(0.3 / rings as f32)
                        };
                        let q = Vec2::from_angle(TAU * i / n as f32) * r;
                        let rough = self.rng.jitter(0.035) * (4. * r * (1. - r)).min(1.);
                        let z = if edge {
                            0.
                        } else {
                            (ground(q) + rough).max(0.012)
                        };
                        (q * 0.5).extend(z) + shift * z
                    })
                    .collect()
            })
            .collect();
        let tip = z(1.) + shift;
        let mut faces = vec![];
        for i in 0..n {
            let j = (i + 1) % n;
            let last = &grid[rings - 1];
            faces.push([grid[0][i], grid[0][j], tip]);
            faces.push([last[j], last[i], O]);
            for (k, pair) in grid.windows(2).enumerate() {
                let (up, low) = (&pair[0], &pair[1]);
                // The row below starts half a step later, or earlier.
                if k % 2 == 1 {
                    faces.push([low[i], low[j], up[i]]);
                    faces.push([low[j], up[j], up[i]]);
                } else {
                    faces.push([low[i], up[j], up[i]]);
                    faces.push([low[i], low[j], up[j]]);
                }
            }
        }
        // Which sides hold snow depends on how steep this mountain is.
        let tilt = |f: &[Vec3; 3]| {
            let [a, b, c] = f.map(|p| p * self.size);
            (b - a).cross(c - a).normalize_or(Vec3::NEG_Z).z
        };
        let mut tilts: Vec<f32> = faces.iter().map(tilt).filter(|u| *u > 0.).collect();
        tilts.sort_by(f32::total_cmp);
        let mut powder = vec![];
        for f in &faces {
            let [a, b, c] = f.map(|p| p * self.size);
            self.b.tri(Main, a, b, c);
            let up = tilt(f);
            let level = (f[0].z + f[1].z + f[2].z) / 3.;
            // The top is white all around, further down only the flatter sides.
            let line = 0.8 - 0.76 * self.snow;
            let bare = (0.55 - 0.9 * (level - line)).clamp(0.05, 0.95);
            let least = tilts[((tilts.len() - 1) as f32 * bare) as usize];
            if self.snow > 0.
                && f.iter().all(|p| p.z > 0.005)
                && up > least + self.rng.jitter(0.03)
                && level > line + self.rng.jitter(0.06)
            {
                powder.push([a, b, c]);
            }
        }
        if !powder.is_empty() {
            blanket(self.b, &powder, self.snow, self.size.z.min(1.), 2200);
        }
        self.rubble(self.b.quality(12, 5), |t, r| {
            let a = t * TAU;
            v(a.cos(), a.sin(), 0.) * (0.45 + 0.03 * r)
        });
    }
}

// Adjacent snowy faces share a rim. Two patches touching only at a corner
// need separate vertical edges, so merge corners only across shared sides.
fn blanket(b: &mut Part, faces: &[[Vec3; 3]], snow: f32, scale: f32, budget: usize) {
    let mut edges = BTreeMap::new();
    let mut group = (0..3 * faces.len()).collect::<Vec<_>>();
    let next = |i: usize| i / 3 * 3 + (i + 1) % 3;
    let p = |i: usize| faces[i / 3][i % 3];
    let key = |i: usize| surface::key(p(i).into());
    let root = |mut k: usize, g: &[usize]| {
        while g[k] != k {
            k = g[k];
        }
        k
    };
    for i in 0..group.len() {
        let j = next(i);
        if let Some(k) = edges.remove(&(key(j), key(i))) {
            for (a, c) in [(j, k), (i, next(k))] {
                let (x, y) = (root(a, &group), root(c, &group));
                group[y] = x;
            }
        } else {
            edges.insert((key(i), key(j)), i);
        }
    }
    if 2 * (faces.len() + edges.len()) > budget {
        return;
    }
    let point = |i: usize, top: bool| {
        let hash = mix32(root(i, &group) as u32) as f32 / u32::MAX as f32;
        let h = if top { 0.005 + 0.016 * snow } else { -0.003 };
        p(i) + z(scale * h * (0.68 + hash * 0.58))
    };
    for i in (0..group.len()).step_by(3) {
        b.tri(
            Accent,
            point(i, true),
            point(i + 1, true),
            point(i + 2, true),
        );
        b.tri(
            Accent,
            point(i + 2, false),
            point(i + 1, false),
            point(i, false),
        );
    }
    for i in edges.into_values() {
        let j = next(i);
        b.tri(Accent, point(i, false), point(j, false), point(j, true));
        b.tri(Accent, point(i, false), point(j, true), point(i, true));
    }
}
