//! A body as small filled cells. Depth below the skin and shortest ways
//! through the flesh show where limbs run, however the surface is built.
use super::*;
use crate::scene::intake::volume;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

pub(super) const NONE: u32 = u32::MAX;
/// Going through air costs this much more than going through the body.
const AIR: f32 = 10.;

pub(super) struct Body {
    pub n: [usize; 3],
    pub start: Vec3,
    pub cell: f32,
    pub inside: Vec<bool>,
    /// Meters below the skin.
    pub depth: Vec<f32>,
    pub lo: Vec3,
    pub hi: Vec3,
}

struct Step(f32, u32);
impl PartialEq for Step {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Step {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}

/// A limb from its tip to the place where it joins the rest.
#[derive(Clone)]
pub(super) struct Branch {
    pub path: Vec<Vec3>,
    pub depth: Vec<f32>,
    pub length: f32,
}
impl Branch {
    pub fn tip(&self) -> Vec3 {
        self.path[0]
    }
    /// Position and depth after `along` meters from the tip.
    pub fn at(&self, along: f32) -> (Vec3, f32) {
        let mut left = along.max(0.);
        for (k, w) in self.path.windows(2).enumerate() {
            let l = w[0].distance(w[1]);
            if left <= l && l > 0. {
                let t = left / l;
                return (
                    w[0].lerp(w[1], t),
                    self.depth[k] + (self.depth[k + 1] - self.depth[k]) * t,
                );
            }
            left -= l;
        }
        (*self.path.last().unwrap(), *self.depth.last().unwrap())
    }
    /// Meters from the tip to every point.
    pub fn along(&self) -> Vec<f32> {
        let mut sum = 0.;
        let mut out = vec![0.];
        for w in self.path.windows(2) {
            sum += w[0].distance(w[1]);
            out.push(sum);
        }
        out
    }
    pub fn new(path: Vec<Vec3>, depth: Vec<f32>) -> Self {
        let length = path.windows(2).map(|w| w[0].distance(w[1])).sum();
        Self {
            path,
            depth,
            length,
        }
    }
    /// Lattice steps become a smooth line.
    fn smooth(mut self) -> Self {
        for _ in 0..6 {
            let old = self.path.clone();
            for i in 1..old.len().saturating_sub(1) {
                self.path[i] = old[i - 1] * 0.25 + old[i] * 0.5 + old[i + 1] * 0.25;
            }
        }
        Self::new(self.path, self.depth)
    }
}

impl Body {
    pub fn new(draws: &[Draw], detail: usize) -> Res<Self> {
        let f = volume::field(draws, detail, 0., 0.15)?;
        let inside: Vec<bool> = f.grid.iter().map(|&d| d < 0.).collect();
        let mut b = Self {
            n: f.n,
            start: f.start,
            cell: f.cell,
            depth: vec![],
            inside,
            lo: Vec3::splat(f32::INFINITY),
            hi: Vec3::splat(f32::NEG_INFINITY),
        };
        if !b.inside.iter().any(|&i| i) {
            return Err("nothing solid to rig in the selection".into());
        }
        for i in 0..b.inside.len() {
            if b.inside[i] {
                let p = b.at(i);
                b.lo = b.lo.min(p);
                b.hi = b.hi.max(p);
            }
        }
        b.depth = b.depths();
        Ok(b)
    }
    pub fn at(&self, i: usize) -> Vec3 {
        let [nx, ny, _] = self.n;
        self.start
            + Vec3::new(
                (i % nx) as f32,
                (i / nx % ny) as f32,
                (i / (nx * ny)) as f32,
            ) * self.cell
    }
    pub fn spot(&self, p: Vec3) -> usize {
        let q = ((p - self.start) / self.cell).round();
        let [x, y, z] = [q.x, q.y, q.z];
        let c = |v: f32, n: usize| (v.max(0.) as usize).min(n - 1);
        c(x, self.n[0]) + self.n[0] * (c(y, self.n[1]) + self.n[1] * c(z, self.n[2]))
    }
    /// Squared distances one axis at a time.
    fn depths(&self) -> Vec<f32> {
        let [nx, ny, nz] = self.n;
        let far = 1e12f32;
        let mut d: Vec<f32> = self
            .inside
            .iter()
            .map(|&i| if i { far } else { 0. })
            .collect();
        let mut line = vec![];
        let mut pass = |d: &mut [f32], first: usize, step: usize, n: usize| {
            line.clear();
            line.extend((0..n).map(|k| d[first + k * step]));
            // Lower envelope of parabolas.
            let mut v = vec![0usize; n];
            let mut z = vec![0f32; n + 1];
            let mut k = 0;
            z[0] = f32::NEG_INFINITY;
            z[1] = f32::INFINITY;
            for q in 1..n {
                loop {
                    let p = v[k];
                    let s = ((line[q] + (q * q) as f32) - (line[p] + (p * p) as f32))
                        / (2 * (q - p)) as f32;
                    if s <= z[k] && k > 0 {
                        k -= 1;
                        continue;
                    }
                    let s = if s <= z[k] { f32::NEG_INFINITY } else { s };
                    if s == f32::NEG_INFINITY {
                        v[0] = q;
                        z[1] = f32::INFINITY;
                    } else {
                        k += 1;
                        v[k] = q;
                        z[k] = s;
                        z[k + 1] = f32::INFINITY;
                    }
                    break;
                }
            }
            let mut k = 0;
            for q in 0..n {
                while z[k + 1] < q as f32 {
                    k += 1;
                }
                let e = q as f32 - v[k] as f32;
                d[first + q * step] = e * e + line[v[k]];
            }
        };
        for k in 0..nz {
            for j in 0..ny {
                pass(&mut d, nx * (j + ny * k), 1, nx);
            }
        }
        for k in 0..nz {
            for i in 0..nx {
                pass(&mut d, i + nx * ny * k, nx, ny);
            }
        }
        for j in 0..ny {
            for i in 0..nx {
                pass(&mut d, i + nx * j, nx * ny, nz);
            }
        }
        d.into_iter().map(|v| v.sqrt() * self.cell).collect()
    }
    /// Shortest ways from the sources. `rate` turns a step from a cell into a
    /// cost, `limit` ends the search at a cell.
    pub fn flood(
        &self,
        sources: &[(usize, f32)],
        rate: impl Fn(usize, u32) -> f32,
        limit: impl Fn(usize, f32) -> bool,
    ) -> (Vec<f32>, Vec<u32>, Vec<u32>) {
        let size = self.inside.len();
        let mut dist = vec![f32::INFINITY; size];
        let mut from = vec![NONE; size];
        let mut label = vec![NONE; size];
        let mut heap = BinaryHeap::new();
        for (k, &(i, d)) in sources.iter().enumerate() {
            if d < dist[i] {
                dist[i] = d;
                label[i] = k as u32;
                heap.push(Step(d, i as u32));
            }
        }
        let [nx, ny, nz] = self.n;
        while let Some(Step(d, i)) = heap.pop() {
            let i = i as usize;
            if d > dist[i] {
                continue;
            }
            let (x, y, z) = (i % nx, i / nx % ny, i / (nx * ny));
            for dz in -1i32..=1 {
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let k = dx * dx + dy * dy + dz * dz;
                        let (a, b, c) = (x as i32 + dx, y as i32 + dy, z as i32 + dz);
                        if k == 0
                            || a < 0
                            || b < 0
                            || c < 0
                            || a >= nx as i32
                            || b >= ny as i32
                            || c >= nz as i32
                        {
                            continue;
                        }
                        let j = a as usize + nx * (b as usize + ny * c as usize);
                        let l =
                            [0., 1., std::f32::consts::SQRT_2, 1.7320508][k as usize] * self.cell;
                        let air = if self.inside[j] { 1. } else { AIR };
                        let e = d + l * air * rate(j, label[i]);
                        if e < dist[j] && limit(j, e) {
                            dist[j] = e;
                            from[j] = i as u32;
                            label[j] = label[i];
                            heap.push(Step(e, j as u32));
                        }
                    }
                }
            }
        }
        (dist, from, label)
    }
    pub fn deepest(&self, ok: impl Fn(Vec3) -> bool) -> Option<(Vec3, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (i, &d) in self.depth.iter().enumerate() {
            if self.inside[i] && best.is_none_or(|b| d > b.1) && ok(self.at(i)) {
                best = Some((i, d));
            }
        }
        best.map(|(i, d)| (self.at(i), d))
    }
    /// The way from `a` to `b` through the middle of the body.
    pub fn way(&self, tree: &[u32], a: Vec3) -> Branch {
        let mut i = self.spot(a) as u32;
        let (mut path, mut depth) = (vec![], vec![]);
        while i != NONE && path.len() < 10_000 {
            path.push(self.at(i as usize));
            depth.push(self.depth[i as usize]);
            i = tree[i as usize];
        }
        Branch::new(path, depth).smooth()
    }
    /// Shortest ways to a point that keep to the middle of limbs.
    pub fn tree(&self, root: Vec3) -> Vec<u32> {
        let c = self.cell;
        let rate = |j: usize, _| {
            let d = self.depth[j] + 0.35 * c;
            c * c / (d * d)
        };
        self.flood(&[(self.nearest(root), 0.)], rate, |_, _| true).1
    }
    /// Closest filled cell.
    pub fn nearest(&self, p: Vec3) -> usize {
        let i = self.spot(p);
        if self.inside[i] {
            return i;
        }
        let mut best = (f32::INFINITY, i);
        for (j, &v) in self.inside.iter().enumerate() {
            if v {
                let d = self.at(j).distance_squared(p);
                if d < best.0 {
                    best = (d, j);
                }
            }
        }
        best.1
    }
    /// How sheet-like a limb is, 1 for a rod. Looks at the filled cells whose
    /// way inward joins the first `along` meters of the way from `tip`.
    pub fn flatness(&self, tree: &[u32], tip: Vec3, along: f32) -> f32 {
        let mut mark = vec![0u8; self.inside.len()];
        let mut i = self.nearest(tip) as u32;
        let mut sum = 0.;
        while i != NONE {
            mark[i as usize] = if sum < along { 1 } else { 2 };
            let next = tree[i as usize];
            if next != NONE {
                sum += self.at(i as usize).distance(self.at(next as usize));
            }
            i = next;
        }
        let mut cells = vec![];
        let mut walk = vec![];
        for k in 0..self.inside.len() {
            if !self.inside[k] {
                continue;
            }
            let mut at = k as u32;
            while at != NONE && mark[at as usize] == 0 {
                walk.push(at);
                at = tree[at as usize];
            }
            let m = if at == NONE { 2 } else { mark[at as usize] };
            for w in walk.drain(..) {
                mark[w as usize] = m;
            }
            if m == 1 {
                cells.push(self.at(k));
            }
        }
        let n = cells.len().max(1) as f32;
        let mean = cells.iter().sum::<Vec3>() / n;
        let mut m = glam::Mat3::ZERO;
        for c in &cells {
            let d = *c - mean;
            m += glam::Mat3::from_cols(d * d.x, d * d.y, d * d.z) * (1. / n);
        }
        // Spread along three square directions, by repeated projection.
        let mut spread = [0f32; 3];
        for s in &mut spread {
            let mut v = Vec3::new(0.57, 0.61, 0.55);
            for _ in 0..60 {
                v = (m * v).normalize_or_zero();
            }
            *s = v.dot(m * v).max(0.);
            m -= glam::Mat3::from_cols(v * v.x, v * v.y, v * v.z) * *s;
        }
        ((spread[1] + 0.1 * self.cell * self.cell) / (spread[2] + 0.1 * self.cell * self.cell))
            .sqrt()
    }
    /// Every limb, ear and horn, the farthest tips first.
    pub fn branches(&self, root: Vec3, tree: &[u32], least: f32) -> Vec<Branch> {
        let (far, _, _) = self.flood(&[(self.nearest(root), 0.)], |_, _| 1., |_, _| true);
        let mut order: Vec<u32> = (0..self.inside.len() as u32)
            .filter(|&i| self.inside[i as usize])
            .collect();
        order
            .sort_unstable_by(|&a, &b| far[b as usize].total_cmp(&far[a as usize]).then(a.cmp(&b)));
        let mut done = vec![false; self.inside.len()];
        let mut spine = vec![false; self.inside.len()];
        let [nx, ny, nz] = self.n;
        let mut out = vec![];
        for i in order {
            if done[i as usize] {
                continue;
            }
            let (mut path, mut depth) = (vec![], vec![]);
            let mut at = i;
            while at != NONE && !spine[at as usize] {
                path.push(at);
                at = tree[at as usize];
            }
            for &k in &path {
                spine[k as usize] = true;
                let k = k as usize;
                let r = (1.4 * self.depth[k] / self.cell + 2.).ceil() as i32;
                let (x, y, z) = (
                    (k % nx) as i32,
                    (k / nx % ny) as i32,
                    (k / (nx * ny)) as i32,
                );
                for c in (z - r).max(0)..=(z + r).min(nz as i32 - 1) {
                    for b in (y - r).max(0)..=(y + r).min(ny as i32 - 1) {
                        for a in (x - r).max(0)..=(x + r).min(nx as i32 - 1) {
                            if (a - x).pow(2) + (b - y).pow(2) + (c - z).pow(2) <= r * r {
                                done[a as usize + nx * (b as usize + ny * c as usize)] = true;
                            }
                        }
                    }
                }
            }
            if at != NONE {
                path.push(at);
            }
            for &k in &path {
                depth.push(self.depth[k as usize]);
            }
            let b = Branch::new(path.iter().map(|&k| self.at(k as usize)).collect(), depth);
            // Only what sticks out of the part it grows from counts.
            let free = b.length - b.depth.last().copied().unwrap_or(0.);
            if out.is_empty() || free > least {
                out.push(b.smooth());
            }
            if out.len() >= 48 {
                break;
            }
        }
        out
    }
}
