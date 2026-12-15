//! World-space triangle hierarchy shared by baking and offline review.
//! Balanced median splits bound recursion even on coincident geometry.
use crate::Draw;
use glam::{Mat3, Vec3};
use std::ops::Range;

struct Triangle {
    p: Vec3,
    ab: Vec3,
    ac: Vec3,
    object: usize,
    face: usize,
}
struct Node {
    min: Vec3,
    max: Vec3,
    range: Range<usize>,
    children: Option<(usize, usize, usize)>,
}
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

impl Tree {
    pub fn new(items: &[Draw]) -> Result<Self, String> {
        let mut tree = Self {
            tris: Vec::new(),
            nodes: Vec::new(),
            normal: Vec::new(),
        };
        for (object, d) in items.iter().enumerate() {
            tree.normal
                .push(Mat3::from_mat4(d.matrix).inverse().transpose());
            for (face, idx) in d.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
                let [p, b, c] = idx.map(|i| {
                    d.matrix
                        .transform_point3(d.mesh.positions[i as usize].into())
                });
                tree.tris.push(Triangle {
                    object,
                    face,
                    p,
                    ab: b - p,
                    ac: c - p,
                });
            }
        }
        if tree.tris.is_empty() {
            return Err("ray query needs geometry".into());
        }
        tree.split(0..tree.tris.len());
        Ok(tree)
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
            min: min - pad,
            max: max + pad,
            range: range.clone(),
            children: None,
        });
        if span.len() > 6 {
            let axis = (max - min).max_position();
            let center = |t: &Triangle| 3. * t.p[axis] + t.ab[axis] + t.ac[axis];
            let mid = range.len() / 2;
            span.select_nth_unstable_by(mid, |a, b| center(a).total_cmp(&center(b)));
            let pivot = range.start + mid;
            let left = self.split(range.start..pivot);
            let right = self.split(pivot..range.end);
            self.nodes[index].children = Some((left, right, axis));
        }
        index
    }
    fn visit(&self, id: usize, o: Vec3, d: Vec3, inv: Vec3, hit: &mut Contact) {
        let node = &self.nodes[id];
        let (a, b) = ((node.min - o) * inv, (node.max - o) * inv);
        if a.min(b).max_element().max(0.) > b.max(a).min_element().min(hit.distance) {
            return;
        }
        if let Some((l, r, axis)) = node.children {
            let (first, last) = if d[axis] < 0. { (r, l) } else { (l, r) };
            self.visit(first, o, d, inv, hit);
            self.visit(last, o, d, inv, hit);
            return;
        }
        for t in &self.tris[node.range.clone()] {
            let p = d.cross(t.ac);
            let det = p.dot(t.ab);
            if det.abs() < 1e-15 {
                continue;
            }
            let s = o - t.p;
            let u = s.dot(p) / det;
            if !(0.0..=1.).contains(&u) {
                continue;
            }
            let q = s.cross(t.ab);
            let v = d.dot(q) / det;
            if v < 0. || u + v > 1. {
                continue;
            }
            let distance = t.ac.dot(q) / det;
            if distance > 0. && distance < hit.distance {
                hit.distance = distance;
                hit.object = t.object;
                hit.face = t.face;
                hit.weights = Vec3::new(1. - u - v, u, v);
            }
        }
    }
    pub fn cast(&self, items: &[Draw], o: Vec3, d: Vec3, limit: f32) -> Option<Contact> {
        let mut hit = Contact {
            distance: limit,
            object: usize::MAX,
            face: 0,
            weights: Vec3::ZERO,
            normal: Vec3::ZERO,
        };
        self.visit(
            0,
            o,
            d,
            d.map(|x| if x == 0. { 1e30 } else { x.recip() }),
            &mut hit,
        );
        if hit.object == usize::MAX {
            return None;
        }
        let m = &items[hit.object].mesh;
        let [a, b, c] =
            m.indices.as_chunks::<3>().0[hit.face].map(|i| Vec3::from(m.normals[i as usize]));
        let w = hit.weights;
        hit.normal =
            (self.normal[hit.object] * (a * w.x + b * w.y + c * w.z)).normalize_or(Vec3::Z);
        Some(hit)
    }
}
