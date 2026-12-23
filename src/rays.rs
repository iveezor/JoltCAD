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
}

pub(crate) struct Contact {
    pub distance: f32,
    pub object: usize,
    pub face: usize,
    pub weights: Vec3,
    pub normal: Vec3,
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
        let total: usize = items.iter().map(|d| d.mesh.indices.len() / 3).sum();
        if total == 0 {
            return Err("ray query needs geometry".into());
        }
        let mut tree = Self {
            tris: Vec::with_capacity(total),
            nodes: Vec::with_capacity(total / 2 + 1),
            normal: Vec::with_capacity(items.len()),
        };
        for (object, d) in items.iter().enumerate() {
            tree.normal.push(d.normal_matrix());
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
        tree.split(0..tree.tris.len());
        Ok(tree)
    }
    /// Nodes, then the object and face of every triangle in leaf order.
    #[cfg(feature = "gpu")]
    pub fn into_parts(self) -> (Vec<Node>, Vec<(u32, u32)>) {
        let order = self.tris.iter().map(|t| (t.object, t.face)).collect();
        (self.nodes, order)
    }
    fn split(&mut self, range: Range<usize>) -> usize {
        let index = self.nodes.len();
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        let span = &mut self.tris[range.clone()];
        for t in span.iter() {
            min = min.min(t.p).min(t.p + t.ab).min(t.p + t.ac);
            max = max.max(t.p).max(t.p + t.ab).max(t.p + t.ac);
        }
        let pad = (min.abs().max(max.abs()) + 1.) * 1e-6;
        self.nodes.push(Node {
            min: (min - pad).to_array(),
            first: range.start as u32,
            max: (max + pad).to_array(),
            count: span.len() as u32,
        });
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
