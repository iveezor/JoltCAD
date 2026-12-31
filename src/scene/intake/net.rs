//! A closed triangle net that can be refined in place. Every operation keeps
//! it two-sided and closed, except for one open rim on the mirror plane.
use super::*;
use crate::rays::Tree;
use glam::DVec3;
use rayon::prelude::*;

pub(super) const NONE: u32 = u32::MAX;

/// The surface the net has to follow.
pub(super) struct Guide {
    pub tree: Tree,
    pub reach: f32,
}
impl Guide {
    pub fn near(&self, p: Vec3, n: Vec3) -> Option<crate::rays::Near> {
        self.tree
            .nearest(p, Some(n), self.reach)
            .or_else(|| self.tree.nearest(p, None, f32::INFINITY))
    }
}

/// Upper triangle of a plane sum: xx xy xz xd yy yz yd zz zd dd.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);
impl Quadric {
    fn plane(n: DVec3, p: DVec3, w: f64) -> Self {
        let v = [n.x, n.y, n.z, -n.dot(p)];
        let mut out = [0.; 10];
        let mut k = 0;
        for x in 0..4 {
            for y in x..4 {
                out[k] = v[x] * v[y] * w;
                k += 1;
            }
        }
        Self(out)
    }
    fn mirrored(mut self) -> Self {
        for k in [1, 2, 3] {
            self.0[k] = -self.0[k];
        }
        self
    }
    fn add(&mut self, q: &Self) {
        self.0.iter_mut().zip(q.0).for_each(|(a, b)| *a += b);
    }
    fn weight(&self) -> f64 {
        self.0[0] + self.0[4] + self.0[7]
    }
    fn at(&self, p: DVec3) -> f64 {
        let [xx, xy, xz, xd, yy, yz, yd, zz, zd, dd] = self.0;
        (p.x * (xx * p.x + 2. * (xy * p.y + xz * p.z + xd))
            + p.y * (yy * p.y + 2. * (yz * p.z + yd))
            + p.z * (zz * p.z + 2. * zd)
            + dd)
            .max(0.)
    }
    /// The spot closest to all planes, held near `mid` with strength `hold`.
    fn best(&self, mid: DVec3, hold: f64) -> DVec3 {
        let [xx, xy, xz, xd, yy, yz, yd, zz, zd, _] = self.0;
        let h = self.weight() * hold + 1e-30;
        let m = glam::DMat3::from_cols(
            DVec3::new(xx + h, xy, xz),
            DVec3::new(xy, yy + h, yz),
            DVec3::new(xz, yz, zz + h),
        );
        // Solved around `mid` to keep digits far from the origin.
        let g = DVec3::new(
            xx * mid.x + xy * mid.y + xz * mid.z + xd,
            xy * mid.x + yy * mid.y + yz * mid.z + yd,
            xz * mid.x + yz * mid.y + zz * mid.z + zd,
        );
        let q = mid - m.inverse() * g;
        if q.is_finite() { q } else { mid }
    }
}

#[derive(Clone, Default)]
pub(super) struct Net {
    pub p: Vec<Vec3>,
    pub f: Vec<[u32; 3]>,
    pub ring: Vec<Vec<u32>>,
    /// Points held on the mirror plane.
    pub rim: Vec<bool>,
    /// Squared distance to every source plane a point stands for.
    metric: Vec<Quadric>,
    /// How far a triangle may turn or narrow, raised only when a budget
    /// cannot be met otherwise.
    loose: usize,
    pub live: usize,
}

fn cross(a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    (b - a).cross(c - a)
}
/// Shape of a triangle, 1 when equilateral.
fn shape(a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let sum = a.distance_squared(b) + b.distance_squared(c) + c.distance_squared(a);
    cross(a, b, c).length() * 3.4641016 / sum.max(1e-30)
}

/// The two faces of an edge, its new ends, and the faces after the turn.
type Turned = ([u32; 2], [u32; 2], [[u32; 3]; 2]);
impl Net {
    pub fn new(p: Vec<Vec3>, f: Vec<[u32; 3]>) -> Self {
        let mut ring = vec![Vec::with_capacity(8); p.len()];
        for (i, t) in f.iter().enumerate() {
            for &v in t {
                ring[v as usize].push(i as u32);
            }
        }
        let n = p.len();
        Self {
            live: f.len(),
            p,
            f,
            ring,
            rim: vec![false; n],
            metric: vec![],
            loose: 0,
        }
    }
    /// Faces on an edge and the point across from it in each.
    fn sides(&self, a: u32, b: u32) -> ([(u32, u32); 2], usize) {
        let mut out = [(NONE, NONE); 2];
        let mut n = 0;
        for &t in &self.ring[a as usize] {
            let v = self.f[t as usize];
            if let Some(k) = v.iter().position(|&x| x == b) {
                let i = v.iter().position(|&x| x == a).unwrap();
                if n < 2 {
                    out[n] = (t, v[3 - k - i]);
                }
                n += 1;
            }
        }
        (out, n)
    }
    fn area(&self, t: [u32; 3]) -> Vec3 {
        let [a, b, c] = t.map(|i| self.p[i as usize]);
        cross(a, b, c)
    }
    fn normal(&self, v: u32) -> Vec3 {
        self.ring[v as usize]
            .iter()
            .map(|&t| self.area(self.f[t as usize]))
            .sum::<Vec3>()
            .normalize_or(Vec3::Z)
    }
    pub fn edges(&self) -> Vec<(u32, u32)> {
        let mut out = Vec::with_capacity(self.live * 3 / 2);
        for t in &self.f {
            if t[0] == NONE {
                continue;
            }
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                // The rim has one face and is listed from that side.
                if a < b
                    || (self.rim[a as usize] && self.rim[b as usize] && self.sides(a, b).1 == 1)
                {
                    out.push((a, b));
                }
            }
        }
        out
    }
    fn split(&mut self, a: u32, b: u32) -> u32 {
        let (sides, n) = self.sides(a, b);
        let m = self.p.len() as u32;
        self.p.push((self.p[a as usize] + self.p[b as usize]) * 0.5);
        self.rim.push(n == 1);
        self.ring.push(Vec::with_capacity(8));
        for &(t, c) in &sides[..n.min(2)] {
            let old = self.f[t as usize];
            let swap = |from: u32| old.map(|v| if v == from { m } else { v });
            let new = self.f.len() as u32;
            self.f[t as usize] = swap(b);
            self.f.push(swap(a));
            self.live += 1;
            let r = &mut self.ring[b as usize];
            let k = r.iter().position(|&x| x == t).unwrap();
            r[k] = new;
            self.ring[c as usize].push(new);
            self.ring[m as usize].extend([t, new]);
        }
        m
    }
    /// Pull `a` into `b` at `to`. Refused where it would tear, pinch or fold.
    fn collapse(&mut self, a: u32, b: u32, to: Vec3) -> bool {
        let (sides, n) = self.sides(a, b);
        if n == 0 || n > 2 || (self.rim[a as usize] && self.rim[b as usize] && n == 2) {
            return false;
        }
        if self.rim[a as usize] && !self.rim[b as usize] {
            return false;
        }
        let ends = [sides[0].1, sides[n - 1].1];
        // An inner edge between two rim points would meet its own mirror.
        if self.rim[b as usize]
            && !self.rim[a as usize]
            && self.ring[a as usize]
                .iter()
                .flat_map(|&t| self.f[t as usize])
                .any(|v| v != b && self.rim[v as usize] && !ends.contains(&v))
        {
            return false;
        }
        let mut around = [0u32; 64];
        let mut count = 0;
        for &t in &self.ring[a as usize] {
            for v in self.f[t as usize] {
                if v != a && !around[..count].contains(&v) {
                    if count == 64 {
                        return false;
                    }
                    around[count] = v;
                    count += 1;
                }
            }
        }
        let mut shared = [NONE; 3];
        let mut k = 0;
        for &t in &self.ring[b as usize] {
            for v in self.f[t as usize] {
                if v != b && around[..count].contains(&v) && !shared[..k].contains(&v) {
                    if k == 3 {
                        return false;
                    }
                    shared[k] = v;
                    k += 1;
                }
            }
        }
        // Only the points across from the edge may touch both ends. `a`
        // itself is a neighbor of `b` but never of itself.
        if shared[..k].iter().filter(|&&v| v != a).count() != n
            || !shared[..k]
                .iter()
                .filter(|&&v| v != a)
                .all(|v| ends.contains(v))
        {
            return false;
        }
        for &c in &ends[..n] {
            let least = if self.rim[c as usize] { 2 } else { 3 };
            if self.ring[c as usize].len() <= least {
                return false;
            }
        }
        let (turn, thin) = [(0.3, 0.15), (0.1, 0.06), (-0.1, 0.02), (-0.5, 0.004)][self.loose];
        for (v, other) in [(a, b), (b, a)] {
            // A needle has no direction of its own to protect.
            let mut round = None;
            for &t in &self.ring[v as usize] {
                let old = self.f[t as usize];
                if old.contains(&other) {
                    continue;
                }
                let o = old.map(|x| self.p[x as usize]);
                let q = old.map(|x| if x == v { to } else { self.p[x as usize] });
                let after = cross(q[0], q[1], q[2]);
                let (was, now) = (shape(o[0], o[1], o[2]), shape(q[0], q[1], q[2]));
                let mut before = self.area(old);
                if was < 0.12 {
                    let n = *round.get_or_insert_with(|| self.normal(v));
                    // One that is folded already cannot get worse.
                    if before.dot(n) > turn * before.length() {
                        before = n;
                    }
                }
                if before.dot(after) <= turn * before.length() * after.length()
                    || now < (0.7 * was).min(thin)
                    || now < 0.004
                {
                    return false;
                }
            }
        }
        for t in std::mem::take(&mut self.ring[a as usize]) {
            let old = self.f[t as usize];
            if old.contains(&b) {
                for v in old {
                    if v != a {
                        let r = &mut self.ring[v as usize];
                        let k = r.iter().position(|&x| x == t).unwrap();
                        r.swap_remove(k);
                    }
                }
                self.f[t as usize] = [NONE; 3];
                self.live -= 1;
            } else {
                self.f[t as usize] = old.map(|v| if v == a { b } else { v });
                self.ring[b as usize].push(t);
            }
        }
        self.p[b as usize] = to;
        true
    }
    /// Both triangles of an edge after turning it, if that is allowed.
    fn turned(&self, a: u32, b: u32) -> Option<Turned> {
        let ([(t0, c), (t1, d)], n) = self.sides(a, b);
        if n != 2 || c == d || self.sides(c, d).1 != 0 {
            return None;
        }
        if self.rim[c as usize] && self.rim[d as usize] {
            return None;
        }
        let least = |v: u32| if self.rim[v as usize] { 2 } else { 3 };
        if self.ring[a as usize].len() <= least(a) || self.ring[b as usize].len() <= least(b) {
            return None;
        }
        // Keep the winding of the first face: a, b, c in its own order.
        let f = self.f[t0 as usize];
        let i = f.iter().position(|&v| v == a).unwrap();
        let (x, y) = if f[(i + 1) % 3] == b { (a, b) } else { (b, a) };
        Some(([t0, t1], [c, d], [[x, d, c], [d, y, c]]))
    }
    fn flip(&mut self, a: u32, b: u32, faces: [u32; 2], tips: [u32; 2], new: [[u32; 3]; 2]) {
        for (t, tri) in faces.into_iter().zip(new) {
            self.f[t as usize] = tri;
            for v in [a, b] {
                let r = &mut self.ring[v as usize];
                match (r.iter().position(|&x| x == t), tri.contains(&v)) {
                    (Some(k), false) => {
                        r.swap_remove(k);
                    }
                    (None, true) => r.push(t),
                    _ => (),
                }
            }
            for v in tips {
                let r = &mut self.ring[v as usize];
                if !r.contains(&t) {
                    r.push(t);
                }
            }
        }
    }
    fn length(&self, a: u32, b: u32) -> f32 {
        self.p[a as usize].distance(self.p[b as usize])
    }
    /// Break inner edges between two rim points.
    pub fn free_rim(&mut self) {
        for (a, b) in self.edges() {
            if self.rim[a as usize] && self.rim[b as usize] && self.sides(a, b).1 == 2 {
                self.split(a, b);
            }
        }
    }
    /// Cut long edges until none is over `limit`.
    pub fn split_long(&mut self, limit: f32) {
        for _ in 0..16 {
            let mut long: Vec<_> = self
                .edges()
                .into_par_iter()
                .filter_map(|(a, b)| {
                    let l = self.length(a, b);
                    (l > limit).then_some((l, a, b))
                })
                .collect();
            if long.is_empty() {
                break;
            }
            long.par_sort_unstable_by(|x, y| y.0.total_cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
            let mut touched = vec![false; self.f.len()];
            for (_, a, b) in long {
                let (sides, n) = self.sides(a, b);
                if n == 0
                    || n > 2
                    || sides[..n]
                        .iter()
                        .any(|s| touched.get(s.0 as usize).copied().unwrap_or(true))
                {
                    continue;
                }
                for s in &sides[..n] {
                    touched[s.0 as usize] = true;
                }
                self.split(a, b);
            }
        }
    }
    /// Six neighbors for every point, four on the rim.
    pub fn even_out(&mut self) {
        for (a, b) in self.edges() {
            let Some((faces, tips, new)) = self.turned(a, b) else {
                continue;
            };
            let miss = |v: u32, change: i32| {
                let (n, best) = if self.rim[v as usize] {
                    (self.ring[v as usize].len() as i32 + 1, 4)
                } else {
                    (self.ring[v as usize].len() as i32, 6)
                };
                (n + change - best).pow(2)
            };
            let now = miss(a, 0) + miss(b, 0) + miss(tips[0], 0) + miss(tips[1], 0);
            let then = miss(a, -1) + miss(b, -1) + miss(tips[0], 1) + miss(tips[1], 1);
            if then < now && self.smooth_turn(faces, new, 0.35, 0.94) {
                self.flip(a, b, faces, tips, new);
            }
        }
    }
    fn smooth_turn(&self, faces: [u32; 2], new: [[u32; 3]; 2], least: f32, flat: f32) -> bool {
        let old = faces.map(|t| self.area(self.f[t as usize]).normalize_or_zero());
        let next = new.map(|t| self.area(t).normalize_or_zero());
        let mean = (old[0] + old[1]).normalize_or_zero();
        old[0].dot(old[1]) > flat
            && next.iter().all(|n| n.dot(mean) > flat.max(0.5))
            && new.iter().all(|t| {
                let [a, b, c] = t.map(|i| self.p[i as usize]);
                shape(a, b, c) > least
            })
    }
    /// Turn an edge when its other diagonal lies closer to the surface, so
    /// ridges and creases run along edges.
    pub fn follow(&mut self, guide: &Guide) {
        let edges = self.edges();
        let mut turns: Vec<_> = edges
            .par_iter()
            .filter_map(|&(a, b)| {
                let (faces, tips, new) = self.turned(a, b)?;
                let n = faces
                    .map(|t| self.area(self.f[t as usize]))
                    .iter()
                    .sum::<Vec3>()
                    .normalize_or(Vec3::Z);
                let off = |x: u32, y: u32| {
                    let m = (self.p[x as usize] + self.p[y as usize]) * 0.5;
                    guide.near(m, n).map_or(0., |h| h.distance)
                };
                let (now, then) = (off(a, b), off(tips[0], tips[1]));
                let gain = now - then;
                (gain > 0.02 * self.length(a, b) && self.smooth_turn(faces, new, 0.2, -0.5))
                    .then_some((gain, a, b))
            })
            .collect();
        turns.par_sort_unstable_by(|x, y| y.0.total_cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
        let mut touched = vec![false; self.f.len()];
        for (_, a, b) in turns {
            let Some((faces, tips, new)) = self.turned(a, b) else {
                continue;
            };
            if faces.iter().any(|&t| touched[t as usize])
                || !self.smooth_turn(faces, new, 0.2, -0.5)
            {
                continue;
            }
            faces.iter().for_each(|&t| touched[t as usize] = true);
            self.flip(a, b, faces, tips, new);
        }
    }
    /// Measure how far any later point strays from the surface as it is now.
    pub fn measure(&mut self) {
        let mut metric = vec![Quadric::default(); self.p.len()];
        for t in self.f.iter().filter(|t| t[0] != NONE) {
            let n = self.area(*t).as_dvec3();
            let l = n.length();
            if l == 0. {
                continue;
            }
            let q = Quadric::plane(n / l, self.p[t[0] as usize].as_dvec3(), l);
            for &i in t {
                metric[i as usize].add(&q);
                if self.rim[i as usize] {
                    metric[i as usize].add(&q.mirrored());
                }
            }
        }
        self.metric = metric;
    }
    /// Quadric reduction. Flat areas empty out first, while ridges and the
    /// borders of thin sheets keep their place. `even` adds cost to long
    /// edges, so limbs keep rings to bend at.
    pub fn reduce(&mut self, target: usize, even: f64) -> Res<()> {
        self.loose = 0;
        for _ in 0..100 {
            if self.live <= target {
                break;
            }
            crate::operation::checkpoint()?;
            let mut list: Vec<_> = self
                .edges()
                .into_par_iter()
                .map(|(a, b)| {
                    // A point on the rim takes in the free one.
                    let (a, b) = if self.rim[a as usize] && !self.rim[b as usize] {
                        (b, a)
                    } else {
                        (a, b)
                    };
                    let mut q = self.metric[a as usize];
                    let rim = self.rim[b as usize];
                    if rim && !self.rim[a as usize] {
                        q.add(&self.metric[a as usize].mirrored());
                    }
                    q.add(&self.metric[b as usize]);
                    let (u, v) = (self.p[a as usize].as_dvec3(), self.p[b as usize].as_dvec3());
                    let mut mid = (u + v) * 0.5;
                    if rim {
                        mid.x = 0.;
                    }
                    let l = u.distance(v);
                    let to = mid + (q.best(mid, 2e-3) - mid).clamp_length_max(l);
                    // Many spokes on one hub make needles.
                    let spokes = self.ring[a as usize].len() + self.ring[b as usize].len();
                    let crowd = spokes.saturating_sub(11) as f64;
                    let cost = (q.at(to) + even * l * l * q.weight()) * (1. + 0.15 * crowd * crowd);
                    (cost as f32, a, b, to.as_vec3())
                })
                .collect();
            list.par_sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2))));
            let mut held = vec![false; self.p.len()];
            let before = self.live;
            for (_, a, b, to) in list {
                if held[a as usize] || held[b as usize] {
                    continue;
                }
                let (u, v) = (self.p[a as usize], self.p[b as usize]);
                let mid = if self.rim[b as usize] && !self.rim[a as usize] {
                    v
                } else {
                    (u + v) * 0.5
                };
                if self.collapse(a, b, to) || self.collapse(a, b, mid) || self.collapse(a, b, v) {
                    held[a as usize] = true;
                    held[b as usize] = true;
                    let mut q = self.metric[a as usize];
                    if self.rim[b as usize] && !self.rim[a as usize] {
                        q.add(&self.metric[a as usize].mirrored());
                    }
                    self.metric[b as usize].add(&q);
                    if self.live <= target || (before - self.live) * 6 > before {
                        break;
                    }
                }
            }
            if (before - self.live) * 50 < before {
                self.loose += 1;
                if self.loose == 4 {
                    break;
                }
            }
        }
        Ok(())
    }
    /// Move points to the middle of their neighbors as far as the surface
    /// allows: freely on flat parts, along ridges, and hardly at corners.
    pub fn relax(&mut self, pull: f64) {
        let moved: Vec<Option<Vec3>> = (0..self.p.len() as u32)
            .into_par_iter()
            .map(|v| {
                let ring = &self.ring[v as usize];
                if ring.is_empty() {
                    return None;
                }
                let rim = self.rim[v as usize];
                let (mut sum, mut total) = (Vec3::ZERO, 0.);
                for &t in ring {
                    let f = self.f[t as usize];
                    let c = (self.p[f[0] as usize] + self.p[f[1] as usize] + self.p[f[2] as usize])
                        / 3.;
                    let w = self.area(f).length().sqrt();
                    sum += c * w;
                    total += w;
                }
                let p = self.p[v as usize];
                let mut to = (sum / total.max(1e-30)).as_dvec3();
                if rim {
                    to.x = 0.;
                }
                let q = self.metric[v as usize].best(to, pull).as_vec3();
                let reach = p.as_dvec3().distance(to) as f32;
                Some(p + (q - p).clamp_length_max(1.5 * reach))
            })
            .collect();
        let before = self.p.clone();
        for (v, m) in moved.into_iter().enumerate() {
            if let Some(q) = m {
                self.p[v] = q;
                if self.rim[v] {
                    self.p[v].x = 0.;
                }
            }
        }
        // Undo any step that turned a triangle over.
        for _ in 0..6 {
            let bad: Vec<u32> = self
                .f
                .par_iter()
                .filter(|t| t[0] != NONE)
                .flat_map_iter(|t| {
                    let old = t.map(|i| before[i as usize]);
                    let a = cross(old[0], old[1], old[2]);
                    let b = self.area(*t);
                    let new = t.map(|i| self.p[i as usize]);
                    let broken = a.dot(b) <= 0.5 * a.length() * b.length()
                        || (shape(new[0], new[1], new[2]) < 0.1
                            && shape(old[0], old[1], old[2]) >= 0.1);
                    broken.then_some(*t).into_iter().flatten()
                })
                .collect();
            if bad.is_empty() {
                break;
            }
            for v in bad {
                self.p[v as usize] = before[v as usize];
            }
        }
    }
    /// Two points in one spot would read as a torn or pinched surface.
    pub fn part(&mut self) {
        for _ in 0..4 {
            let mut seen = std::collections::HashSet::with_capacity(self.p.len());
            let twins: Vec<u32> = (0..self.p.len() as u32)
                .filter(|&v| !self.ring[v as usize].is_empty())
                .filter(|&v| !seen.insert(surface::key(self.p[v as usize].to_array())))
                .collect();
            if twins.is_empty() {
                return;
            }
            for v in twins {
                let ring = &self.ring[v as usize];
                let all = ring.iter().flat_map(|&t| self.f[t as usize]);
                let mid = all.map(|u| self.p[u as usize]).sum::<Vec3>() / (3 * ring.len()) as f32;
                let mut q = self.p[v as usize].lerp(mid, 0.12);
                if self.rim[v as usize] {
                    q.x = 0.;
                }
                self.p[v as usize] = q;
            }
        }
    }
    /// Points and faces that are still in use, renumbered.
    pub fn finish(&self) -> (Vec<Vec3>, Vec<[u32; 3]>, Vec<bool>) {
        let mut slot = vec![NONE; self.p.len()];
        let (mut p, mut rim) = (vec![], vec![]);
        let f = self
            .f
            .iter()
            .filter(|t| t[0] != NONE)
            .map(|t| {
                t.map(|v| {
                    if slot[v as usize] == NONE {
                        slot[v as usize] = p.len() as u32;
                        p.push(self.p[v as usize]);
                        rim.push(self.rim[v as usize]);
                    }
                    slot[v as usize]
                })
            })
            .collect();
        (p, f, rim)
    }
}
