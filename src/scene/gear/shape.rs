//! Shapes that bikes are made of, written as ordinary commands: turned and
//! drawn parts, plates with rounded edges, gears and roller chains.
use super::*;

pub(super) const X: Vec3 = Vec3::X;
pub(super) const Y: Vec3 = Vec3::Y;
pub(super) const Z: Vec3 = Vec3::Z;
/// Turns the axis of a lathe to the side.
pub(super) const SIDE: Vec3 = Vec3::new(0., 90., 0.);

pub(super) fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}
pub(super) fn num(a: f32) -> String {
    let s = format!("{a:.5}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
pub(super) fn p3(p: Vec3) -> String {
    format!("{},{},{}", num(p.x), num(p.y), num(p.z))
}
/// A direction in the plane of the bike.
pub(super) fn ray(a: f32) -> Vec3 {
    v(0., a.cos(), a.sin())
}
pub(super) fn circle(r: f32, n: usize) -> Vec<Vec2> {
    (0..n)
        .map(|i| Vec2::from_angle(TAU * i as f32 / n as f32) * r)
        .collect()
}
/// Outline of a toothed wheel, `h` the depth of the teeth.
pub(super) fn gear(teeth: usize, r: f32, h: f32, root: f32, tip: f32) -> Vec<Vec2> {
    let q = TAU / teeth as f32;
    (0..teeth)
        .flat_map(|i| {
            let a = q * i as f32;
            [(r - h, -root), (r, -tip), (r, tip), (r - h, root)]
                .map(|(r, d)| Vec2::from_angle(a + q * d) * r)
        })
        .collect()
}
/// Radius on which the rollers of a chain run.
pub(super) fn pitch_radius(teeth: f32, pitch: f32) -> f32 {
    pitch / 2. / (PI / teeth).sin()
}

/// Three directions and a place for a flat outline: across, up, along.
#[derive(Clone, Copy)]
pub(super) struct Frame(pub Vec3, pub Vec3, pub Vec3, pub Vec3);
/// Seen from the side of the bike.
pub(super) fn flat(o: Vec3) -> Frame {
    Frame(o, Y, Z, X)
}

/// One mesh out of many closed shells.
#[derive(Default)]
pub(super) struct Shells {
    v: Vec<Vec3>,
    t: Vec<[usize; 3]>,
}
impl Shells {
    /// A plate, `d` thick around its place, for outlines seen whole from
    /// their middle.
    pub fn star(&mut self, outline: &[Vec2], f: Frame, d: f32) {
        self.cover(outline, f, &[(-d / 2., 0.), (d / 2., 0.)]);
    }
    /// A plate with a hole of as many points.
    pub fn ring(&mut self, outer: &[Vec2], inner: &[Vec2], f: Frame, d: f32) {
        let Frame(o, u, w, n) = f;
        let (k, b) = (outer.len(), self.v.len());
        for z in [-d / 2., d / 2.] {
            for side in [outer, inner] {
                (self.v).extend(side.iter().map(|p| o + u * p.x + w * p.y + n * z));
            }
        }
        let first = self.t.len();
        for i in 0..k {
            let j = (i + 1) % k;
            let q = |ring: usize, i: usize| b + ring * k + i;
            for [a, b, c, d] in [
                [q(0, i), q(0, j), q(2, j), q(2, i)],
                [q(1, j), q(1, i), q(3, i), q(3, j)],
                [q(2, i), q(2, j), q(3, j), q(3, i)],
                [q(0, j), q(0, i), q(1, i), q(1, j)],
            ] {
                self.t.extend([[a, b, c], [a, c, d]]);
            }
        }
        self.face(first, u.cross(w).dot(n));
    }
    fn face(&mut self, first: usize, sign: f32) {
        if sign < 0. {
            self.t[first..].iter_mut().for_each(|t| t.swap(1, 2));
        }
    }
    /// A round rod.
    pub fn rod(&mut self, a: Vec3, b: Vec3, r: f32, k: usize) {
        let n = (b - a).normalize();
        let u = n.cross(if n.z.abs() < 0.9 { Z } else { X }).normalize();
        self.cover(
            &circle(r, k),
            Frame(a, u, n.cross(u), n),
            &[(0., 0.), (a.distance(b), 0.)],
        );
    }
    /// Outlines stacked along the normal, (height, inset) each: a plate with
    /// rounded edges, a casting, a domed lid.
    pub fn cover(&mut self, outline: &[Vec2], f: Frame, steps: &[(f32, f32)]) {
        let Frame(o, u, w, n) = f;
        let mut p: Vec<Vec2> = vec![];
        for (i, q) in outline.iter().enumerate() {
            let last = outline[(i + outline.len() - 1) % outline.len()];
            if q.distance(last) > 1.5e-4 {
                p.push(*q);
            }
        }
        let (k, b) = (p.len(), self.v.len());
        let mid = p.iter().sum::<Vec2>() / k as f32;
        let mean = p.iter().map(|q| q.distance(mid)).sum::<f32>() / k as f32;
        let place = |q: Vec2, z: f32| o + u * q.x + w * q.y + n * z;
        for &(z, inset) in steps {
            // A little runs along the normals of the outline, more shrinks it.
            let near = inset.clamp(-0.006, 0.004);
            let shrink = 1. - (inset - near) / mean;
            for i in 0..k {
                let d = (p[(i + 1) % k] - p[(i + k - 1) % k]).normalize_or_zero();
                let q = p[i] + d.perp() * near;
                self.v.push(place(mid + (q - mid) * shrink, z));
            }
        }
        let caps = self.v.len();
        self.v.push(place(mid, steps[0].0));
        self.v.push(place(mid, steps[steps.len() - 1].0));
        let (first, top) = (self.t.len(), b + k * (steps.len() - 1));
        for i in 0..k {
            let j = (i + 1) % k;
            self.t.push([caps, b + j, b + i]);
            self.t.push([caps + 1, top + i, top + j]);
            for r in 0..steps.len() - 1 {
                let (lo, hi) = (b + r * k, b + (r + 1) * k);
                self.t.push([lo + i, lo + j, hi + j]);
                self.t.push([lo + i, hi + j, hi + i]);
            }
        }
        self.face(
            first,
            u.cross(w).dot(n) * (steps[steps.len() - 1].0 - steps[0].0),
        );
    }
    /// A block of rubber: center of its foot, across, along, out.
    pub fn block(&mut self, o: Vec3, across: Vec3, along: Vec3, size: Vec3) {
        let out = across.cross(along);
        let b = self.v.len();
        for (h, e) in [(-0.004, 1.12), (size.z, 0.86)] {
            for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                let q = across * (x * size.x / 2. * e) + along * (y * size.y / 2. * e);
                self.v.push(o + out * h + q);
            }
        }
        self.t.push([b + 4, b + 5, b + 6]);
        self.t.push([b + 4, b + 6, b + 7]);
        // The foot is inside the tire, but the shell stays closed.
        self.t.push([b, b + 2, b + 1]);
        self.t.push([b, b + 3, b + 2]);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.t.push([b + i, b + j, b + 4 + j]);
            self.t.push([b + i, b + 4 + j, b + 4 + i]);
        }
    }
}

/// How much of it is modeled.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub(super) enum Lod {
    Low,
    Mid,
    High,
}
/// Writes the commands of one bike. Parts are ID.name, materials ID_name.
pub(super) struct Pen<'a> {
    pub id: &'a str,
    pub at: Vec3,
    pub lod: Lod,
    pub out: Vec<String>,
}
impl Pen<'_> {
    /// Sides of round things.
    pub fn sides(&self, n: usize) -> usize {
        match self.lod {
            Lod::High => n,
            Lod::Mid => (n * 3 / 5).max(6),
            Lod::Low => (n / 3).max(5),
        }
    }
    pub fn fine(&self) -> bool {
        self.lod == Lod::High
    }
    pub fn low(&self) -> bool {
        self.lod == Lod::Low
    }
    pub fn say(&mut self, line: String) {
        self.out.push(line);
    }
    fn place(&self, p: Vec3) -> String {
        p3(p + self.at)
    }
    fn turned(turn: Vec3) -> String {
        if turn == Vec3::ZERO {
            String::new()
        } else {
            format!(" ^{}", p3(turn))
        }
    }
    pub fn mat(&mut self, name: &str, color: &str, rest: &str) {
        let color = color.trim_start_matches('#');
        self.say(format!("mat {}_{name} {color} {rest}", self.id));
    }
    /// A turned part: (radius, height) up the outside. A bore closes itself.
    pub fn lathe(&mut self, name: &str, n: usize, p: &[(f32, f32)], at: Vec3, turn: Vec3, m: &str) {
        let mut p = p.to_vec();
        if p[0].0.min(p[p.len() - 1].0) > 0. && p[0] != p[p.len() - 1] {
            p.push(p[0]);
        }
        let list: Vec<_> = p
            .iter()
            .map(|p| format!("{},{}", num(p.0), num(p.1)))
            .collect();
        let line = format!(
            "lathe {0}.{name} {1} {2} @{3}{4} :{0}_{m}",
            self.id,
            // A nut keeps its corners.
            if n <= 6 { n } else { self.sides(n) },
            list.join(" "),
            self.place(at),
            Self::turned(turn)
        );
        self.say(line);
    }
    pub fn tube(&mut self, name: &str, r: f32, p: &[Vec3], m: &str, n: usize) {
        let mut path = p.to_vec();
        if self.low() && path.len() > 6 {
            let last = path[path.len() - 1];
            path = path.into_iter().step_by(2).collect();
            if path[path.len() - 1] != last {
                path.push(last);
            }
        }
        let list: Vec<_> = path.iter().map(|p| self.place(*p)).collect();
        let smooth = if path.len() > 2 && !self.low() {
            "smooth "
        } else {
            ""
        };
        let n = if n <= 6 { n } else { self.sides(n) };
        let line = format!(
            "tube {0}.{name} {1} {n} {smooth}{2} :{0}_{m}",
            self.id,
            num(r),
            list.join(" ")
        );
        self.say(line);
    }
    pub fn rod(&mut self, name: &str, a: Vec3, b: Vec3, r: f32, m: &str, n: usize) {
        self.tube(name, r, &[a, b], m, n);
    }
    pub fn mesh(&mut self, name: &str, s: Shells, m: &str) {
        self.shaded(name, s, m, 32);
    }
    /// Edges sharper than the angle stay sharp.
    pub fn shaded(&mut self, name: &str, s: Shells, m: &str, angle: u32) {
        if s.t.is_empty() {
            return;
        }
        let mut line = String::with_capacity(s.v.len() * 26);
        let _ = write!(line, "mesh {}.{name}", self.id);
        for p in &s.v {
            let _ = write!(line, " {}", self.place(*p));
        }
        line += " /";
        for [a, b, c] in &s.t {
            let _ = write!(line, " {a},{b},{c}");
        }
        let _ = write!(line, " :{}_{m}", self.id);
        self.say(line);
        self.say(format!("shade {}.{name} {angle}", self.id));
    }
}

/// Points at equal steps on a chain around wheels: (y, z, radius, turn) each,
/// turn +1 for wheels inside the loop, -1 for one pushed on from outside.
pub(super) fn loop_around(wheels: &[(Vec2, f32, f32)], pitch: f32) -> Vec<Vec2> {
    let n = wheels.len();
    let runs: Vec<[Vec2; 2]> = (0..n)
        .map(|i| {
            let (a, b) = (wheels[i], wheels[(i + 1) % n]);
            let d = b.0 - a.0;
            let l = d.length();
            let d = d / l;
            let k = ((a.1 * a.2 - b.1 * b.2) / l).clamp(-1., 1.);
            let m = d * k - d.perp() * (1. - k * k).sqrt();
            [a.0 + m * a.1 * a.2, b.0 + m * b.1 * b.2]
        })
        .collect();
    let mut path = vec![];
    for i in 0..n {
        let (c, r, turn) = wheels[(i + 1) % n];
        let (from, to) = (runs[i][1] - c, runs[(i + 1) % n][0] - c);
        path.extend(runs[i]);
        let (a, b) = (from.to_angle(), to.to_angle());
        let sweep = if turn > 0. {
            (b - a).rem_euclid(TAU)
        } else {
            -(a - b).rem_euclid(TAU)
        };
        let k = ((sweep.abs() / 0.05) as usize).max(2);
        path.extend((1..k).map(|j| c + Vec2::from_angle(a + sweep * j as f32 / k as f32) * r));
    }
    path.push(path[0]);
    let mut far = vec![0.];
    for w in path.windows(2) {
        far.push(far[far.len() - 1] + w[0].distance(w[1]));
    }
    let long = far[far.len() - 1];
    let count = (long / pitch / 2.).round().max(2.) as usize * 2;
    let mut j = 0;
    (0..count)
        .map(|i| {
            let s = long * i as f32 / count as f32;
            while far[j + 1] < s {
                j += 1;
            }
            let t = (s - far[j]) / (far[j + 1] - far[j]).max(1e-9);
            path[j].lerp(path[j + 1], t)
        })
        .collect()
}
