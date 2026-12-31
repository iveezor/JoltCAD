//! Where the grain of a part runs. Wood is bent and metal is drawn along a
//! curved leg or handle, so its pattern follows the middle line.
use crate::Draw;
use glam::Vec3;

const SLICES: usize = 24;

/// The middle of a part from end to end, in its own turned frame.
#[derive(Clone, Debug)]
pub(super) struct Bend {
    pub long: usize,
    lo: f32,
    step: f32,
    /// Its middle on the whole and how far the surface lies from it.
    mid: Vec3,
    wide: f32,
    /// Offset of the middle and the way walked to it, or empty when straight.
    path: Vec<(Vec3, f32)>,
}
impl Bend {
    /// `turn` and `at` lead into the frame: `turn * (p - at)`.
    pub fn new(d: &Draw, turn: glam::Quat, at: Vec3) -> Self {
        let place = |p: [f32; 3]| turn * (d.matrix.transform_point3(p.into()) - at);
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for p in &d.mesh.positions {
            let p = place(*p);
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        // A part as wide as it is long has boards across it, the way they are
        // laid, not whichever way a rounding error says.
        let most = (hi - lo).max_element();
        let long = (0..3).find(|k| hi[*k] - lo[*k] > 0.97 * most).unwrap_or(0);
        let size = hi[long] - lo[long];
        let mut out = Self {
            long,
            lo: lo[long],
            step: size / SLICES as f32,
            mid: ((lo + hi) * 0.5).with_long(long, 0.),
            wide: 0.,
            path: vec![],
        };
        if !size.is_finite() || size < 1e-6 {
            return out;
        }
        let faces = d.mesh.indices.as_chunks::<3>().0;
        let corner = |t: &[u32; 3]| t.map(|i| place(d.mesh.positions[i as usize]));
        let area = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a).length();
        let total: f32 = faces.iter().map(|t| area(corner(t))).sum();
        if total.is_nan() || total <= 0. {
            return out;
        }
        // Points spread evenly over the surface say where its middle is.
        let mut sum = [(Vec3::ZERO, 0f32, 0f32); SLICES];
        for (k, t) in faces.iter().enumerate() {
            let t = corner(t);
            let share = area(t) / total;
            let n = ((share * 6000.).ceil() as usize).clamp(1, 600);
            for i in 0..n {
                let (u, v) = (
                    ((i as f32 + 0.5) / n as f32).sqrt(),
                    (i as f32 * 0.618_034 + k as f32 * 0.37).fract(),
                );
                let p = t[0] * (1. - u) + (t[1] * (1. - v) + t[2] * v) * u;
                let s = ((p[long] - out.lo) / out.step).clamp(0., SLICES as f32 - 1.) as usize;
                let w = share / n as f32;
                sum[s].0 += p.with_long(long, 0.) * w;
                sum[s].1 += p.with_long(long, 0.).length_squared() * w;
                sum[s].2 += w;
            }
        }
        if sum.iter().any(|s| s.2 <= 0.) {
            return out;
        }
        let mut mid: Vec<Vec3> = sum.iter().map(|s| s.0 / s.2).collect();
        let wide = (sum.iter().zip(&mid))
            .map(|(s, m)| (s.1 / s.2 - m.length_squared()).max(0.).sqrt())
            .sum::<f32>()
            / SLICES as f32;
        out.wide = wide;
        for _ in 0..3 {
            let was = mid.clone();
            for i in 1..SLICES - 1 {
                mid[i] = was[i] * 0.5 + (was[i - 1] + was[i + 1]) * 0.25;
            }
        }
        let far = mid.iter().map(|m| m.distance(mid[0])).fold(0., f32::max);
        // A frame or a board has no one middle line worth following.
        if wide > 0.16 * size || far < 0.2 * wide {
            return out;
        }
        let mut way = out.lo + 0.5 * out.step;
        for i in 0..SLICES {
            if i > 0 {
                way += mid[i].distance(mid[i - 1]).hypot(out.step);
            }
            out.path.push((mid[i], way));
        }
        out
    }
    /// How far outside the part a place lies, below zero inside of it.
    fn off(&self, p: Vec3) -> f32 {
        let end = (self.lo - p[self.long]).max(p[self.long] - self.lo - self.step * SLICES as f32);
        let s = ((p[self.long] - self.lo) / self.step - 0.5).clamp(0., SLICES as f32 - 1.);
        let i = (s as usize).min(SLICES - 2);
        let mid = match self.path.get(i..i + 2) {
            Some(v) => v[0].0.lerp(v[1].0, s - i as f32),
            None => self.mid,
        };
        let out = (p - mid).with_long(self.long, 0.).length() - self.wide;
        if end > 0. {
            out.max(0.).hypot(end)
        } else {
            out
        }
    }
    /// The place as if the part were straight.
    pub fn straight(&self, p: Vec3) -> Vec3 {
        if self.path.is_empty() {
            return p;
        }
        let s = (p[self.long] - self.lo) / self.step - 0.5;
        let i = s.floor().clamp(0., SLICES as f32 - 2.) as usize;
        let k = s - i as f32;
        let (a, b) = (self.path[i], self.path[i + 1]);
        let (off, way) = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
        (p - off).with_long(self.long, way)
    }
    /// The same with the way along the part as z.
    pub fn grain(&self, p: Vec3) -> Vec3 {
        self.side(self.straight(p))
    }
    /// The way the middle line runs beside a place.
    fn way(&self, p: Vec3) -> Vec3 {
        let up = Vec3::ZERO.with_long(self.long, self.step.max(1e-9));
        let s = (p[self.long] - self.lo) / self.step.max(1e-9) - 0.5;
        let i = s.clamp(0., SLICES as f32 - 2.) as usize;
        match self.path.get(i..i + 2) {
            Some(v) => (v[1].0 - v[0].0 + up).normalize(),
            None => up.normalize(),
        }
    }
    /// A direction seen with the way along the part as z.
    pub fn side(&self, p: Vec3) -> Vec3 {
        glam::vec3(p[(self.long + 1) % 3], p[(self.long + 2) % 3], p[self.long])
    }
}
/// The grain of a skin over several limbs: every place takes that of the limb
/// it belongs to.
#[derive(Clone, Debug)]
pub(in crate::scene) struct Grains {
    limbs: Vec<(glam::Quat, Vec3, Bend)>,
    /// From the skin to the place where the limbs were.
    pub shift: Vec3,
}
impl Grains {
    pub fn new(draws: &[Draw]) -> Self {
        let one = |d: &Draw| {
            let (_, turn, _) = d.matrix.to_scale_rotation_translation();
            let (a, b) = d.mesh.bounds(None).unwrap_or_default();
            let mid = d.matrix.transform_point3((a + b) * 0.5);
            (turn.inverse(), mid, Bend::new(d, turn.inverse(), mid))
        };
        Self {
            limbs: draws.iter().map(one).collect(),
            shift: Vec3::ZERO,
        }
    }
    /// Which way the limbs around a place run, each turned to agree with `to`.
    pub fn way(&self, p: Vec3, band: f32, to: Vec3) -> Vec3 {
        let p = p + self.shift;
        let off = |(turn, mid, bend): &(glam::Quat, Vec3, Bend)| bend.off(*turn * (p - *mid));
        let far: Vec<f32> = self.limbs.iter().map(off).collect();
        let least = far.iter().copied().fold(f32::INFINITY, f32::min);
        let mut sum = Vec3::ZERO;
        for ((turn, mid, bend), far) in self.limbs.iter().zip(far) {
            let w = (-(far - least) / band.max(1e-9)).exp();
            if w > 0.01 {
                let d = turn.inverse() * bend.way(*turn * (p - *mid));
                sum += if d.dot(to) < 0. { -d } else { d } * w;
            }
        }
        sum.normalize_or(to)
    }
    fn on(&self, i: usize, p: Vec3) -> Vec3 {
        let (turn, mid, bend) = &self.limbs[i];
        // No two limbs carry the same stretch of a pattern.
        bend.grain(*turn * (p - *mid)) + glam::vec3(3.17, 1.73, 5.39) * i as f32
    }
    /// The grain here, that of the next limb and the share of it, which is a
    /// half where both meet and nothing `band` away from there.
    pub fn at(&self, p: Vec3, band: f32) -> (Vec3, Vec3, f32) {
        let p = p + self.shift;
        let (mut a, mut b) = ((f32::INFINITY, 0), (f32::INFINITY, 0));
        for (i, (turn, mid, bend)) in self.limbs.iter().enumerate() {
            let off = bend.off(*turn * (p - *mid));
            if off < a.0 {
                (a, b) = ((off, i), a);
            } else if off < b.0 {
                b = (off, i);
            }
        }
        let k = (0.5 - 0.5 * (b.0 - a.0) / band.max(1e-9)).max(0.);
        if k > 0. {
            (self.on(a.1, p), self.on(b.1, p), k)
        } else {
            let g = self.on(a.1, p);
            (g, g, 0.)
        }
    }
}
trait With {
    fn with_long(self, long: usize, v: f32) -> Self;
}
impl With for Vec3 {
    fn with_long(mut self, long: usize, v: f32) -> Self {
        self[long] = v;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grain_follows_a_bent_leg_and_leaves_a_board_alone() {
        let build = |code: &str| {
            let done = crate::Scene::default().batch(code, std::path::Path::new("."));
            let s = done.unwrap().0.unwrap();
            s.selected("a").unwrap().remove(0).1
        };
        let leg = build("tube a .02 12 smooth 0,0,0 .12,0,.25 .02,0,.5 .15,0,.8");
        let b = Bend::new(&leg, glam::Quat::IDENTITY, Vec3::ZERO);
        assert!(!b.path.is_empty());
        // The surface of the bent tube lies about its radius from the middle.
        let far = (leg.mesh.positions.iter())
            .map(|p| {
                let p = b.grain(leg.matrix.transform_point3((*p).into()));
                p.x.hypot(p.y)
            })
            .fold(0., f32::max);
        assert!(far < 0.05, "{far}");
        // A skin over two limbs takes the grain of the nearer one.
        let other = build("tube a .02 12 1,0,0 1.3,0,0");
        let both = Grains::new(&[leg, other]);
        let (a, _, k) = both.at(glam::vec3(1.1, 0., 0.02), 0.02);
        let (b, _, _) = both.at(glam::vec3(1.2, 0., 0.02), 0.02);
        assert!(k == 0. && (b.z - a.z).abs() > 0.099 && (b.x - a.x).abs() < 1e-3);
        let board = build("box a .3 .02 1");
        let b = Bend::new(&board, glam::Quat::IDENTITY, Vec3::ZERO);
        assert!(b.path.is_empty());
    }
}
