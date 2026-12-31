//! Coarser copies of a mesh for the distance.
use super::*;
use crate::surface::key;

pub(in crate::scene) struct Shells {
    /// Shell of each face.
    of: Vec<u32>,
    faces: Vec<u32>,
}
impl Shells {
    pub fn new(m: &Mesh) -> Self {
        let mut spots = HashMap::new();
        let mut up: Vec<u32> = vec![];
        fn root(up: &mut [u32], mut i: u32) -> u32 {
            while up[i as usize] != i {
                up[i as usize] = up[up[i as usize] as usize];
                i = up[i as usize];
            }
            i
        }
        let weld: Vec<u32> = m
            .positions
            .iter()
            .map(|&p| {
                *spots.entry(key(p)).or_insert_with(|| {
                    up.push(up.len() as u32);
                    up.len() as u32 - 1
                })
            })
            .collect();
        for t in m.indices.as_chunks::<3>().0 {
            let a = root(&mut up, weld[t[0] as usize]);
            for &c in &t[1..] {
                let b = root(&mut up, weld[c as usize]);
                up[b as usize] = a;
            }
        }
        let mut names = HashMap::new();
        let mut faces = vec![];
        let of = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let r = root(&mut up, weld[t[0] as usize]);
                let k = *names.entry(r).or_insert_with(|| {
                    faces.push(0);
                    faces.len() as u32 - 1
                });
                faces[k as usize] += 1;
                k
            })
            .collect();
        Self { of, faces }
    }
    pub fn shell(&self, face: usize) -> u32 {
        self.of[face]
    }
    pub fn small(&self, face: usize) -> bool {
        self.faces[self.of[face] as usize] <= 12
    }
    /// Leaves, blades, scales: too small to be simplified one by one.
    pub fn loose(&self) -> bool {
        let small = self.faces.iter().filter(|&&n| n <= 12);
        let (count, tris) = small.fold((0, 0), |a, n| (a.0 + 1, a.1 + *n as usize));
        count >= 40 && tris * 5 > self.of.len() * 2
    }
    /// Without the screws and studs nobody sees from afar.
    fn without_specks(&self, m: &Mesh, share: f32) -> Option<Mesh> {
        let faces = m.indices.as_chunks::<3>().0;
        let none = (Vec3::MAX, Vec3::MIN);
        let grow = |a: (Vec3, Vec3), p: Vec3| (a.0.min(p), a.1.max(p));
        let mut size = vec![none; self.faces.len()];
        for (f, t) in faces.iter().enumerate() {
            let e = &mut size[self.of[f] as usize];
            for &c in t {
                *e = grow(*e, m.positions[c as usize].into());
            }
        }
        let all = size.iter().fold(none, |a, b| (a.0.min(b.0), a.1.max(b.1)));
        let least = share * all.0.distance(all.1);
        let kept: Vec<usize> = (0..faces.len())
            .filter(|&f| {
                let (lo, hi) = size[self.of[f] as usize];
                lo.distance(hi) >= least
            })
            .collect();
        (!kept.is_empty() && kept.len() < faces.len())
            .then(|| pick(m, kept.into_iter().flat_map(|f| faces[f])))
    }
    /// The faces of large or of small shells as a mesh of their own.
    pub fn part(&self, m: &Mesh, small: bool) -> Mesh {
        let faces = m.indices.as_chunks::<3>().0;
        let kept = (0..faces.len()).filter(|&f| self.small(f) == small);
        pick(m, kept.flat_map(|f| faces[f]))
    }
}
/// Whether a mesh is mostly leaves, blades or scales.
pub(in crate::scene) fn loose(m: &Mesh) -> bool {
    Shells::new(m).loose()
}
/// Only the points some faces use.
pub(in crate::scene) fn pick(m: &Mesh, corners: impl Iterator<Item = u32>) -> Mesh {
    let mut out = Mesh::default();
    let mut names = HashMap::new();
    for c in corners {
        let i = *names.entry(c).or_insert_with(|| {
            let k = c as usize;
            out.positions.push(m.positions[k]);
            out.normals.push(m.normals[k]);
            out.uvs.push(m.uvs[k]);
            out.positions.len() as u32 - 1
        });
        out.indices.push(i);
    }
    out
}
pub(in crate::scene) fn join(mut a: Mesh, b: Mesh) -> Mesh {
    let first = a.positions.len() as u32;
    a.positions.extend(b.positions);
    a.normals.extend(b.normals);
    a.uvs.extend(b.uvs);
    a.indices.extend(b.indices.iter().map(|i| i + first));
    a
}
/// Fewer leaves, each larger, so that a crown keeps its body.
fn prune(m: &Mesh, share: f32) -> Mesh {
    let shells = Shells::new(m);
    let kept = |k: u32| crate::parse::mix32(k ^ 0x51f1) as f32 / u32::MAX as f32 <= share;
    let faces = m.indices.as_chunks::<3>().0;
    let mut sum = vec![(Vec3::ZERO, 0f32); shells.faces.len()];
    for (f, t) in faces.iter().enumerate() {
        for &c in t {
            let e = &mut sum[shells.of[f] as usize];
            e.0 += Vec3::from(m.positions[c as usize]);
            e.1 += 1.;
        }
    }
    let grow = share.recip().sqrt().min(2.5);
    let mut out = pick(
        m,
        faces
            .iter()
            .enumerate()
            .filter(|(f, _)| kept(shells.of[*f]))
            .flat_map(|(_, t)| *t),
    );
    // Shells never share a point, so each one grows around its own middle.
    let mut done = vec![false; out.positions.len()];
    let mut at = 0;
    for (f, _) in faces
        .iter()
        .enumerate()
        .filter(|(f, _)| kept(shells.of[*f]))
    {
        let (total, n) = sum[shells.of[f] as usize];
        let mid = total / n;
        for k in 0..3 {
            let i = out.indices[at + k] as usize;
            if !std::mem::replace(&mut done[i], true) {
                let p = Vec3::from(out.positions[i]);
                out.positions[i] = (mid + (p - mid) * grow).into();
            }
        }
        at += 3;
    }
    out
}
/// A copy with about this share of the triangles.
pub(in crate::scene) fn coarser(m: &Arc<Mesh>, share: f32) -> Arc<Mesh> {
    if share >= 1. {
        return m.clone();
    }
    let goal = |n: usize| ((n as f32 * share) as usize).max(8);
    let far = |m: &Mesh| {
        let (lo, hi) = m.bounds(None).unwrap_or_default();
        lo.distance(hi) * (0.012 / share).min(0.08)
    };
    let shells = Shells::new(m);
    if shells.loose() {
        let (big, leaves) = (shells.part(m, false), shells.part(m, true));
        let big = thin::thin(&big, goal(big.indices.len() / 3), far(&big));
        return Arc::new(join(big, prune(&leaves, share)));
    }
    let less = shells.without_specks(m, 0.01 / share);
    let less = less.as_ref().unwrap_or(m);
    Arc::new(thin::thin(less, goal(m.indices.len() / 3), far(m)))
}
