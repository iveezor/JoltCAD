//! World-space triangle hierarchy shared by baking and offline review.
//! Balanced median splits bound recursion even on coincident geometry.
use crate::Draw;
use glam::{Mat3, Vec3};
use std::ops::Range;

struct Triangle {
    p: Vec3,
    ab: Vec3,
    ac: Vec3,
    object: u32,
    face: u32,
}
// 32-byte cache-compact BVH node. Internal nodes have count == 0, left child at
// `id + 1`, and right child at `first`. Leaf nodes cover `first..first + count`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Node {
    min: [f32; 3],
    first: u32,
    max: [f32; 3],
    count: u32,
}
const _: () = assert!(std::mem::size_of::<Node>() == 32);
// Eight 4-byte fields without padding.
unsafe impl bytemuck::Zeroable for Node {}
unsafe impl bytemuck::Pod for Node {}

pub(crate) struct Tree {
    tris: Vec<Triangle>,
    nodes: Vec<Node>,
    normal: Vec<Mat3>,
    // -1 for mirrored items, whose triangles wind the other way.
    side: Vec<f32>,
    // Rays pass through the holes of these.
    holed: Vec<bool>,
}

pub(crate) struct Contact {
    pub distance: f32,
    pub object: usize,
    pub face: usize,
    pub weights: Vec3,
    pub normal: Vec3,
}

/// Closest surface point. `flat` is the unit normal of the triangle itself.
#[derive(Clone, Copy)]
pub(crate) struct Near {
    pub distance: f32,
    pub object: usize,
    pub face: usize,
    pub weights: Vec3,
    pub point: Vec3,
    pub flat: Vec3,
}
/// Barycentric weights of the point of a triangle closest to `s`, which is
/// given relative to its first corner.
fn closest(s: Vec3, ab: Vec3, ac: Vec3) -> Vec3 {
    let (d1, d2) = (ab.dot(s), ac.dot(s));
    if d1 <= 0. && d2 <= 0. {
        return Vec3::X;
    }
    let b = s - ab;
    let (d3, d4) = (ab.dot(b), ac.dot(b));
    if d3 >= 0. && d4 <= d3 {
        return Vec3::Y;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let v = d1 / (d1 - d3).max(f32::MIN_POSITIVE);
        return Vec3::new(1. - v, v, 0.);
    }
    let c = s - ac;
    let (d5, d6) = (ab.dot(c), ac.dot(c));
    if d6 >= 0. && d5 <= d6 {
        return Vec3::Z;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let w = d2 / (d2 - d6).max(f32::MIN_POSITIVE);
        return Vec3::new(1. - w, 0., w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(f32::MIN_POSITIVE);
        return Vec3::new(0., 1. - w, w);
    }
    let sum = va + vb + vc;
    if sum <= 0. {
        return Vec3::X;
    }
    Vec3::new(1. - (vb + vc) / sum, vb / sum, vc / sum)
}

#[inline]
fn slab(node: &Node, o: Vec3, inv: Vec3, limit: f32) -> Option<f32> {
    let a = (Vec3::from(node.min) - o) * inv;
    let b = (Vec3::from(node.max) - o) * inv;
    let tmin = a.min(b).max_element().max(0.);
    let tmax = a.max(b).min_element().min(limit);
    (tmin <= tmax).then_some(tmin)
}

impl Tree {
    pub fn new(items: &[Draw]) -> Result<Self, String> {
        let mut tree = Self::plant(items)?;
        tree.split(0..tree.tris.len());
        Ok(tree)
    }
    /// A tree that takes longer to grow and lets rays through in about half
    /// the time. Where two surfaces lie in the same place it may name the
    /// other one, so results that scenes already hold keep to `new`.
    pub fn swift(items: &[Draw]) -> Result<Self, String> {
        let mut tree = Self::plant(items)?;
        tree.carve(0..tree.tris.len(), 0);
        Ok(tree)
    }
    fn plant(items: &[Draw]) -> Result<Self, String> {
        let total: usize = items.iter().map(|d| d.mesh.indices.len() / 3).sum();
        if total == 0 {
            return Err("ray query needs geometry".into());
        }
        let mut tree = Self {
            tris: Vec::with_capacity(total),
            nodes: Vec::with_capacity(total / 2 + 1),
            normal: Vec::with_capacity(items.len()),
            side: Vec::with_capacity(items.len()),
            holed: items.iter().map(Draw::holed).collect(),
        };
        for (object, d) in items.iter().enumerate() {
            tree.normal.push(d.normal_matrix());
            tree.side.push(d.matrix.determinant().signum());
            for (face, idx) in d.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
                let [p, b, c] = idx.map(|i| {
                    d.matrix
                        .transform_point3(d.mesh.positions[i as usize].into())
                });
                tree.tris.push(Triangle {
                    object: object as u32,
                    face: face as u32,
                    p,
                    ab: b - p,
                    ac: c - p,
                });
            }
        }
        Ok(tree)
    }
    /// Nodes, then the object and face of every triangle in leaf order.
    #[cfg(feature = "gpu")]
    pub fn into_parts(self) -> (Vec<Node>, Vec<(u32, u32)>) {
        let order = self.tris.iter().map(|t| (t.object, t.face)).collect();
        (self.nodes, order)
    }
    fn node(&mut self, range: &Range<usize>) -> (Vec3, Vec3) {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for t in &self.tris[range.clone()] {
            min = min.min(t.p).min(t.p + t.ab).min(t.p + t.ac);
            max = max.max(t.p).max(t.p + t.ab).max(t.p + t.ac);
        }
        let pad = (min.abs().max(max.abs()) + 1.) * 1e-6;
        self.nodes.push(Node {
            min: (min - pad).to_array(),
            first: range.start as u32,
            max: (max + pad).to_array(),
            count: range.len() as u32,
        });
        (min, max)
    }
    /// Cut where rays have the least to test on both sides.
    fn carve(&mut self, range: Range<usize>, depth: usize) {
        const BINS: usize = 16;
        // Even cuts from here on keep every path short.
        if depth > 30 {
            self.split(range);
            return;
        }
        let index = self.nodes.len();
        self.node(&range);
        if range.len() <= 2 {
            return;
        }
        let center = |t: &Triangle| t.p + (t.ab + t.ac) / 3.;
        let span = &mut self.tris[range.clone()];
        let (lo, hi) = span
            .iter()
            .map(center)
            .fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |a, c| {
                (a.0.min(c), a.1.max(c))
            });
        let bin = |c: Vec3, axis: usize| {
            let k = (c[axis] - lo[axis]) / (hi[axis] - lo[axis]) * BINS as f32;
            (k as usize).min(BINS - 1)
        };
        let half = |b: &(Vec3, Vec3, usize)| {
            let d = (b.1 - b.0).max(Vec3::ZERO);
            (d.x * d.y + d.y * d.z + d.z * d.x) * b.2 as f32
        };
        let none = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN), 0);
        let join = |a: (Vec3, Vec3, usize), b: &(Vec3, Vec3, usize)| {
            (a.0.min(b.0), a.1.max(b.1), a.2 + b.2)
        };
        let mut best = (f32::MAX, 0, 0);
        for axis in 0..3 {
            if hi[axis] - lo[axis] <= f32::EPSILON * hi[axis].abs().max(lo[axis].abs()) {
                continue;
            }
            let mut bins = [none; BINS];
            for t in span.iter() {
                let (a, b, c) = (t.p, t.p + t.ab, t.p + t.ac);
                let k = &mut bins[bin(center(t), axis)];
                *k = join(*k, &(a.min(b).min(c), a.max(b).max(c), 1));
            }
            let mut right = [0f32; BINS];
            let mut run = none;
            for k in (1..BINS).rev() {
                run = join(run, &bins[k]);
                right[k] = half(&run);
            }
            run = none;
            for k in 1..BINS {
                run = join(run, &bins[k - 1]);
                let cost = half(&run) + right[k];
                if run.2 > 0 && run.2 < span.len() && cost < best.0 {
                    best = (cost, axis, k);
                }
            }
        }
        let whole = half(&span.iter().fold(none, |a, t| {
            let (p, b, c) = (t.p, t.p + t.ab, t.p + t.ac);
            join(a, &(p.min(b).min(c), p.max(b).max(c), 1))
        }));
        let step = whole / span.len() as f32;
        if span.len() <= 6 && best.0 + 1.5 * step >= whole {
            return;
        }
        let mid = if best.0 < f32::MAX {
            let mut mid = 0;
            for k in 0..span.len() {
                if bin(center(&span[k]), best.1) < best.2 {
                    span.swap(k, mid);
                    mid += 1;
                }
            }
            mid
        } else {
            span.len() / 2
        };
        let pivot = range.start + mid;
        self.carve(range.start..pivot, depth + 1);
        self.nodes[index].first = self.nodes.len() as u32;
        self.nodes[index].count = 0;
        self.carve(pivot..range.end, depth + 1);
    }
    fn split(&mut self, range: Range<usize>) -> usize {
        let index = self.nodes.len();
        let (min, max) = self.node(&range);
        let span = &mut self.tris[range.clone()];
        if span.len() > 6 {
            let axis = (max - min).max_position();
            let center = |t: &Triangle| 3. * t.p[axis] + t.ab[axis] + t.ac[axis];
            let mid = range.len() / 2;
            span.select_nth_unstable_by(mid, |a, b| center(a).total_cmp(&center(b)));
            let pivot = range.start + mid;
            let left = self.split(range.start..pivot);
            debug_assert_eq!(left, index + 1);
            let right = self.split(pivot..range.end);
            self.nodes[index].first = right as u32;
            self.nodes[index].count = 0;
        }
        index
    }
    /// Closest point within `limit`. With `facing`, triangles turned away from
    /// it are passed over, so thin parts keep their two sides apart.
    pub fn nearest(&self, p: Vec3, facing: Option<Vec3>, limit: f32) -> Option<Near> {
        let gap = |n: &Node| {
            (Vec3::from(n.min) - p)
                .max(p - Vec3::from(n.max))
                .max(Vec3::ZERO)
                .length_squared()
        };
        let mut best = limit * limit;
        let mut found = None;
        let mut stack = [(0u32, 0f32); 64];
        let mut depth = 1;
        stack[0] = (0, gap(&self.nodes[0]));
        while depth > 0 {
            depth -= 1;
            let (id, d) = stack[depth];
            if d >= best {
                continue;
            }
            let node = &self.nodes[id as usize];
            if node.count == 0 {
                let (l, r) = (id + 1, node.first);
                let (dl, dr) = (gap(&self.nodes[l as usize]), gap(&self.nodes[r as usize]));
                let (near, far) = if dl <= dr {
                    ((l, dl), (r, dr))
                } else {
                    ((r, dr), (l, dl))
                };
                if far.1 < best {
                    stack[depth] = far;
                    depth += 1;
                }
                if near.1 < best {
                    stack[depth] = near;
                    depth += 1;
                }
                continue;
            }
            for k in node.first as usize..(node.first + node.count) as usize {
                let t = &self.tris[k];
                if let Some(n) = facing
                    && t.ab.cross(t.ac).dot(n) * self.side[t.object as usize] <= 0.
                {
                    continue;
                }
                let s = p - t.p;
                let w = closest(s, t.ab, t.ac);
                let d = (t.ab * w.y + t.ac * w.z - s).length_squared();
                if d < best {
                    best = d;
                    found = Some((k, w));
                }
            }
        }
        found.map(|(k, weights)| {
            let t = &self.tris[k];
            Near {
                distance: best.sqrt(),
                object: t.object as usize,
                face: t.face as usize,
                weights,
                point: t.p + t.ab * weights.y + t.ac * weights.z,
                flat: t.ab.cross(t.ac).normalize_or(Vec3::Z) * self.side[t.object as usize],
            }
        })
    }
    pub fn cast(&self, items: &[Draw], o: Vec3, d: Vec3, limit: f32) -> Option<Contact> {
        let inv = d.map(|x| {
            if x.abs() < 1e-30 {
                1e30_f32.copysign(x)
            } else {
                x.recip()
            }
        });
        let mut hit = Contact {
            distance: limit,
            object: usize::MAX,
            face: 0,
            weights: Vec3::ZERO,
            normal: Vec3::ZERO,
        };
        slab(&self.nodes[0], o, inv, hit.distance)?;
        const BARY_EPS: f32 = 1e-7;
        let mut stack = [(0usize, 0f32); 64];
        let mut depth = 0usize;
        let mut id = 0usize;
        loop {
            let node = &self.nodes[id];
            if node.count == 0 {
                let l = id + 1;
                let r = node.first as usize;
                let hl = slab(&self.nodes[l], o, inv, hit.distance);
                let hr = slab(&self.nodes[r], o, inv, hit.distance);
                match (hl, hr) {
                    (Some(tl), Some(tr)) => {
                        if tl <= tr {
                            stack[depth] = (r, tr);
                            depth += 1;
                            id = l;
                        } else {
                            stack[depth] = (l, tl);
                            depth += 1;
                            id = r;
                        }
                        continue;
                    }
                    (Some(_), None) => {
                        id = l;
                        continue;
                    }
                    (None, Some(_)) => {
                        id = r;
                        continue;
                    }
                    (None, None) => {}
                }
            } else {
                let start = node.first as usize;
                let end = start + node.count as usize;
                for t in &self.tris[start..end] {
                    let p = d.cross(t.ac);
                    let det = p.dot(t.ab);
                    let eps = (t.ab.length_squared().max(t.ac.length_squared()) * 1e-15).min(1e-15);
                    if det.abs() <= eps {
                        continue;
                    }
                    let inv_det = det.recip();
                    if !inv_det.is_finite() {
                        continue;
                    }
                    let s = o - t.p;
                    let u = s.dot(p) * inv_det;
                    if !(-BARY_EPS..=1. + BARY_EPS).contains(&u) {
                        continue;
                    }
                    let q = s.cross(t.ab);
                    let v = d.dot(q) * inv_det;
                    if v < -BARY_EPS || u + v > 1. + BARY_EPS {
                        continue;
                    }
                    let distance = t.ac.dot(q) * inv_det;
                    if distance > 0. && distance < hit.distance {
                        let uc = u.clamp(0., 1.);
                        let vc = v.clamp(0., 1. - uc);
                        let object = t.object as usize;
                        if self.holed[object]
                            && !items[object].there(t.face as usize, 1. - uc - vc, uc, vc)
                        {
                            continue;
                        }
                        hit.distance = distance;
                        hit.object = t.object as usize;
                        hit.face = t.face as usize;
                        hit.weights = Vec3::new(1. - uc - vc, uc, vc);
                    }
                }
            }
            loop {
                if depth == 0 {
                    if hit.object == usize::MAX {
                        return None;
                    }
                    let m = &items[hit.object].mesh;
                    let [a, b, c] = m.indices.as_chunks::<3>().0[hit.face]
                        .map(|i| Vec3::from(m.normals[i as usize]));
                    let w = hit.weights;
                    hit.normal = (self.normal[hit.object] * (a * w.x + b * w.y + c * w.z))
                        .normalize_or(Vec3::Z);
                    return Some(hit);
                }
                depth -= 1;
                let (next, t_near) = stack[depth];
                if t_near <= hit.distance {
                    id = next;
                    break;
                }
            }
        }
    }
}
