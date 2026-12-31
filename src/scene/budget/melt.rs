//! One pass of edge collapses from the full shape down to nothing, with stops
//! on the way. Texture and shading seams are gone before it starts, so that
//! no limit is out of reach. Shells that are too small to matter vanish whole.
use super::*;
use glam::DVec3;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) type Surface = (Vec<Vec3>, Vec<[u32; 3]>);

#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);
impl Quadric {
    fn plane(n: DVec3, p: DVec3, w: f64) -> Self {
        let d = -n.dot(p);
        let (a, b, c) = (n.x, n.y, n.z);
        let all = [
            a * a,
            a * b,
            a * c,
            a * d,
            b * b,
            b * c,
            b * d,
            c * c,
            c * d,
            d * d,
        ];
        Self(all.map(|v| v * w))
    }
    fn plus(&self, o: &Self) -> Self {
        let mut s = *self;
        s.0.iter_mut().zip(o.0).for_each(|(a, b)| *a += b);
        s
    }
    fn at(&self, p: DVec3) -> f64 {
        let q = &self.0;
        let (x, y, z) = (p.x, p.y, p.z);
        (q[0] * x * x + q[4] * y * y + q[7] * z * z + q[9])
            + 2. * (q[1] * x * y + q[2] * x * z + q[5] * y * z)
            + 2. * (q[3] * x + q[6] * y + q[8] * z)
    }
    /// The place with the least error, drawn a little to `mid`.
    fn best(&self, mid: DVec3) -> DVec3 {
        let q = &self.0;
        let w = (q[0] + q[4] + q[7]).max(1e-300) * 1e-3;
        let m = glam::DMat3::from_cols(
            DVec3::new(q[0] + w, q[1], q[2]),
            DVec3::new(q[1], q[4] + w, q[5]),
            DVec3::new(q[2], q[5], q[7] + w),
        );
        let to = m.inverse() * (mid * w - DVec3::new(q[3], q[6], q[8]));
        if to.is_finite() { to } else { mid }
    }
}
/// Cheapest first, and the same order on every machine.
struct Step {
    cost: f64,
    a: u32,
    b: u32,
    age: [u32; 2],
}
impl PartialEq for Step {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o).is_eq()
    }
}
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Step {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        (self.cost.total_cmp(&o.cost)).then((self.a, self.b).cmp(&(o.a, o.b)))
    }
}
const WHOLE: u32 = u32::MAX;

struct Melt {
    p: Vec<DVec3>,
    f: Vec<Option<[u32; 3]>>,
    ring: Vec<Vec<u32>>,
    q: Vec<Quadric>,
    age: Vec<u32>,
    /// The point across the middle of a part that is the same on both sides.
    twin: Option<Vec<u32>>,
    middle: f64,
    /// No corner may leave the space of the full shape.
    space: (DVec3, DVec3),
    shell: Vec<u32>,
    live: usize,
    /// How far the triangles of a shell may turn and narrow, and whether a
    /// step was refused for that. Raised before a shell is given up.
    loose: Vec<(usize, bool)>,
    of_shell: BTreeMap<u32, Vec<u32>>,
    heap: BinaryHeap<Reverse<Step>>,
}
impl Melt {
    fn new((p, f): &Surface) -> Self {
        let p: Vec<DVec3> = p.iter().map(|p| p.as_dvec3()).collect();
        let mut ring = vec![vec![]; p.len()];
        for (i, t) in f.iter().enumerate() {
            t.iter().for_each(|&v| ring[v as usize].push(i as u32));
        }
        let mut m = Self {
            q: vec![Quadric::default(); p.len()],
            age: vec![0; p.len()],
            shell: vec![0; p.len()],
            twin: None,
            middle: 0.,
            space: (DVec3::ZERO, DVec3::ZERO),
            live: f.len(),
            f: f.iter().map(|t| Some(*t)).collect(),
            ring,
            p,
            loose: vec![],
            of_shell: BTreeMap::new(),
            heap: BinaryHeap::new(),
        };
        m.weigh();
        m.pair();
        m.loose = vec![(0, false); m.p.len()];
        m.shells();
        let all: Vec<u32> = m.of_shell.keys().copied().collect();
        all.into_iter().for_each(|k| m.fill(k));
        m
    }
    fn cross(&self, t: [u32; 3]) -> DVec3 {
        let [a, b, c] = t.map(|i| self.p[i as usize]);
        (b - a).cross(c - a)
    }
    fn weigh(&mut self) {
        let mut edges: HashMap<(u32, u32), (u32, DVec3)> = HashMap::new();
        for t in self.f.iter().flatten() {
            let n = self.cross(*t);
            let l = n.length();
            if l == 0. {
                continue;
            }
            let q = Quadric::plane(n / l, self.p[t[0] as usize], l);
            for k in 0..3 {
                self.q[t[k] as usize] = self.q[t[k] as usize].plus(&q);
                let (a, b) = (t[k], t[(k + 1) % 3]);
                edges.entry((a.min(b), a.max(b))).or_default().0 += 1;
                edges.get_mut(&(a.min(b), a.max(b))).unwrap().1 = n / l;
            }
        }
        // The border of an open sheet holds its place.
        let mut rim: Vec<_> = edges.into_iter().filter(|e| e.1.0 == 1).collect();
        rim.sort_unstable_by_key(|e| e.0);
        for ((a, b), (_, n)) in rim {
            let (p, d) = (self.p[a as usize], self.p[b as usize] - self.p[a as usize]);
            let q = Quadric::plane(d.cross(n).normalize_or_zero(), p, d.length_squared() * 2.);
            for v in [a, b] {
                self.q[v as usize] = self.q[v as usize].plus(&q);
            }
        }
    }
    /// Look for a twin of every point across the middle.
    fn pair(&mut self) {
        let lo = self.p.iter().fold(DVec3::MAX, |a, b| a.min(*b));
        let hi = self.p.iter().fold(DVec3::MIN, |a, b| a.max(*b));
        self.middle = (lo.x + hi.x) / 2.;
        self.space = (lo, hi);
        let cell = ((hi - lo).max_element() * 2e-4).max(1e-9);
        let slot = |p: DVec3| [p.x, p.y, p.z].map(|v| (v / cell).floor() as i64);
        let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
        for (i, p) in self.p.iter().enumerate() {
            grid.entry(slot(*p)).or_default().push(i as u32);
        }
        let mut twin = Vec::with_capacity(self.p.len());
        for p in &self.p {
            let q = DVec3::new(2. * self.middle - p.x, p.y, p.z);
            let s = slot(q);
            let mut found = None;
            for d in 0..27i64 {
                let k = [s[0] + d % 3 - 1, s[1] + d / 3 % 3 - 1, s[2] + d / 9 - 1];
                for &i in grid.get(&k).into_iter().flatten() {
                    let far = self.p[i as usize].distance(q);
                    if far < cell && found.is_none_or(|(_, f)| far < f) {
                        found = Some((i, far));
                    }
                }
            }
            match found {
                Some((i, _)) => twin.push(i),
                None => return,
            }
        }
        if (0..twin.len()).all(|i| twin[twin[i] as usize] == i as u32) {
            self.twin = Some(twin);
        }
    }
    fn shells(&mut self) {
        let mut up: Vec<u32> = (0..self.p.len() as u32).collect();
        for t in self.f.iter().flatten() {
            for k in 1..3 {
                let a = crate::scene::intake::shell::find(&mut up, t[0]);
                let b = crate::scene::intake::shell::find(&mut up, t[k]);
                up[a.max(b) as usize] = a.min(b);
            }
        }
        for v in 0..up.len() as u32 {
            self.shell[v as usize] = crate::scene::intake::shell::find(&mut up, v);
        }
        // What it costs to leave a whole shell out.
        let mut size: BTreeMap<u32, (f64, f64)> = BTreeMap::new();
        for (i, t) in self.f.iter().enumerate() {
            let t = t.as_ref().unwrap();
            let k = self.shell[t[0] as usize];
            self.of_shell.entry(k).or_default().push(i as u32);
            let s = size.entry(self.shell[t[0] as usize]).or_default();
            let o = self.p[self.shell[t[0] as usize] as usize];
            let [a, b, c] = t.map(|i| self.p[i as usize] - o);
            s.0 += self.cross(*t).length();
            s.1 += a.dot(b.cross(c));
        }
        for (k, (area, volume)) in size {
            // Half the thickness of a rod, or a part of the width of a card.
            let deep = (volume.abs() * 2. / 3. / area.max(1e-300)).max(0.02 * area.sqrt());
            self.heap.push(Reverse(Step {
                cost: 1.5 * area * deep * deep,
                a: k,
                b: WHOLE,
                age: [0; 2],
            }));
        }
    }
    fn fill(&mut self, shell: u32) {
        let mut seen: Vec<(u32, u32)> = (self.of_shell[&shell].iter())
            .filter_map(|&t| self.f[t as usize])
            .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect();
        seen.sort_unstable();
        seen.dedup();
        seen.into_iter().for_each(|(a, b)| self.offer(a, b));
    }
    fn offer(&mut self, a: u32, b: u32) {
        let (a, b) = (a.min(b), a.max(b));
        let q = self.q[a as usize].plus(&self.q[b as usize]);
        let l = self.p[a as usize].distance_squared(self.p[b as usize]);
        let to = self.place(a, b);
        let crowd = (self.ring[a as usize].len() + self.ring[b as usize].len())
            .saturating_sub(12)
            .min(40) as f64;
        let weight = q.0[0] + q.0[4] + q.0[7];
        let cost = (q.at(to).max(0.) + 1e-4 * l * weight) * (1. + 0.1 * crowd);
        self.heap.push(Reverse(Step {
            cost,
            a,
            b,
            age: [self.age[a as usize], self.age[b as usize]],
        }));
    }
    fn place(&self, a: u32, b: u32) -> DVec3 {
        let (u, v) = (self.p[a as usize], self.p[b as usize]);
        let mid = (u + v) / 2.;
        let q = self.q[a as usize].plus(&self.q[b as usize]);
        let mut to = mid + (q.best(mid) - mid).clamp_length_max(u.distance(v));
        if let Some(t) = &self.twin {
            let still = |v: u32| t[v as usize] == v;
            if still(a) || still(b) || t[a as usize] == b {
                to.x = self.middle;
            }
        }
        to.clamp(self.space.0, self.space.1)
    }
    fn around(&self, v: u32) -> Vec<u32> {
        let mut out: Vec<u32> = (self.ring[v as usize].iter())
            .flat_map(|&t| self.f[t as usize].unwrap())
            .filter(|&x| x != v)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
    fn allowed(&self, a: u32, b: u32, to: DVec3) -> bool {
        let shared = (self.ring[a as usize].iter())
            .filter(|&&t| self.f[t as usize].unwrap().contains(&b))
            .count();
        let (na, nb) = (self.around(a), self.around(b));
        let both = na.iter().filter(|v| nb.binary_search(v).is_ok()).count();
        // Anything else pinches the surface or closes a tetrahedron.
        if shared == 0 || both != shared || na.len().max(nb.len()) > 60 {
            return false;
        }
        if na.len() + nb.len() <= 6 && shared == 2 {
            return false;
        }
        let (turn, thin) = [(0.35, 0.10), (0.1, 0.03), (-0.3, 0.004), (-0.8, 1e-4)]
            [self.loose[self.shell[a as usize] as usize].0];
        for (v, other) in [(a, b), (b, a)] {
            for &t in &self.ring[v as usize] {
                let t = self.f[t as usize].unwrap();
                if t.contains(&other) {
                    continue;
                }
                let q = t.map(|x| if x == v { to } else { self.p[x as usize] });
                let (n, m) = (self.cross(t), (q[1] - q[0]).cross(q[2] - q[0]));
                let long = (q[0].distance_squared(q[1]) + q[1].distance_squared(q[2]))
                    + q[2].distance_squared(q[0]);
                let (l, k) = (n.length(), m.length());
                if n.dot(m) < turn * l * k || k < thin * 0.2887 * long {
                    return false;
                }
            }
        }
        true
    }
    fn collapse(&mut self, a: u32, b: u32, to: DVec3) {
        for t in std::mem::take(&mut self.ring[b as usize]) {
            let old = self.f[t as usize].unwrap();
            if old.contains(&a) {
                for v in old.into_iter().filter(|&v| v != b) {
                    self.ring[v as usize].retain(|&x| x != t);
                }
                self.f[t as usize] = None;
                self.live -= 1;
            } else {
                self.f[t as usize] = Some(old.map(|v| if v == b { a } else { v }));
                self.ring[a as usize].push(t);
            }
        }
        self.p[a as usize] = to;
        self.q[a as usize] = self.q[a as usize].plus(&self.q[b as usize]);
        self.age[b as usize] += 1;
        self.age[a as usize] += 1;
    }
    fn renew(&mut self, a: u32) {
        for v in self.around(a) {
            self.offer(a, v);
        }
    }
    fn leave(&mut self, shell: u32) {
        for v in 0..self.p.len() {
            if self.shell[v] == shell {
                for t in std::mem::take(&mut self.ring[v]) {
                    self.live -= usize::from(self.f[t as usize].take().is_some());
                }
                self.age[v] += 1;
            }
        }
    }
    fn refuse(&mut self, v: u32) {
        self.loose[self.shell[v as usize] as usize].1 = true;
    }
    fn step(&mut self) -> bool {
        while let Some(Reverse(s)) = self.heap.pop() {
            let (a, b) = (s.a, s.b);
            if b == WHOLE {
                let l = &mut self.loose[a as usize];
                if l.1 && l.0 < 3 {
                    *l = (l.0 + 1, false);
                    self.heap.push(Reverse(s));
                    self.fill(a);
                    continue;
                }
                let other = self
                    .twin
                    .as_ref()
                    .map(|t| self.shell[t[a as usize] as usize]);
                self.leave(a);
                if let Some(o) = other.filter(|&o| o != a) {
                    self.leave(o);
                }
                return true;
            }
            if s.age != [self.age[a as usize], self.age[b as usize]] {
                continue;
            }
            let to = self.place(a, b);
            let twins = (self.twin.as_ref()).map(|t| [t[a as usize], t[b as usize]]);
            let Some([c, d]) = twins else {
                if !self.allowed(a, b, to) {
                    self.refuse(a);
                    continue;
                }
                self.collapse(a, b, to);
                self.renew(a);
                return true;
            };
            let same = (c == a && d == b) || (c == b && d == a);
            // An edge that shares one point with its mirror image would
            // make a crooked middle.
            if !same && (c == a || c == b || d == a || d == b) {
                // One end lies on the middle: the other two come to it.
                let (still, side) = if c == a { (a, b) } else { (b, a) };
                if c != a && d != b {
                    continue;
                }
                let far = self.twin.as_ref().unwrap()[side as usize];
                let to = self.p[still as usize];
                let mut to = to.lerp(self.place(a, b), 1.);
                to.x = self.middle;
                if !self.allowed(still, side, to) {
                    self.refuse(a);
                    continue;
                }
                self.collapse(still, side, to);
                if self.allowed(still, far, to) {
                    self.collapse(still, far, to);
                } else {
                    // The two halves go their own ways from here.
                    self.twin = None;
                }
                self.renew(still);
                return true;
            }
            if !self.allowed(a, b, to) {
                self.refuse(a);
                continue;
            }
            self.collapse(a, b, to);
            if !same {
                let mut other = to;
                other.x = 2. * self.middle - to.x;
                if self.allowed(c, d, other) {
                    self.collapse(c, d, other);
                    self.renew(c);
                } else {
                    self.twin = None;
                }
            }
            self.renew(a);
            return true;
        }
        false
    }
    fn now(&self) -> Surface {
        let mut slot = vec![WHOLE; self.p.len()];
        let mut p = vec![];
        let f = (self.f.iter().flatten())
            .map(|t| {
                t.map(|v| {
                    if slot[v as usize] == WHOLE {
                        slot[v as usize] = p.len() as u32;
                        p.push(self.p[v as usize].as_vec3());
                    }
                    slot[v as usize]
                })
            })
            .collect();
        (p, f)
    }
}
/// The shape at or below each count of triangles, largest count first.
pub(in crate::scene) fn melt(from: &Surface, stops: &[usize]) -> Res<Vec<Surface>> {
    let mut m = Melt::new(from);
    let mut out = vec![];
    for &stop in stops {
        while m.live > stop {
            if !m.step() {
                return Ok(out);
            }
        }
        crate::operation::checkpoint()?;
        if m.live == 0 {
            break;
        }
        out.push(m.now());
    }
    Ok(out)
}
