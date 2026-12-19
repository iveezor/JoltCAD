//! Closest points on the actual triangles, with deterministic ties at seams.
//! A median BVH and a traversal budget bound degenerate or adversarial inputs.
use super::*;
use glam::{DVec3, Vec2};
use rayon::prelude::*;
use std::{
    ops::Range,
    sync::atomic::{AtomicUsize, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Feature {
    Face,
    Edge(u8),
    Vertex(u8),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Anchor {
    pub tri: [u32; 3],
    pub bary: Vec3,
    face: usize,
    faces: usize,
    corners: usize,
    original: Vec3,
}
impl Anchor {
    pub fn in_frame(self, inverse: Mat4) -> Self {
        Self {
            original: inverse.transform_point3(self.original),
            ..self
        }
    }
    fn matches(&self, m: &Mesh) -> bool {
        m.indices.as_chunks::<3>().0.get(self.face) == Some(&self.tri)
    }
    /// Verify uniform 4^L `refine::split` lineage (positive or reflected winding)
    /// before trusting stale corner indices `self.tri` on a topology change.
    fn subdivided_match(&self, m: &Mesh) -> bool {
        if m.positions.len() < self.corners || self.faces == 0 {
            return false;
        }
        let tris = m.indices.as_chunks::<3>().0;
        let mut factor = 4usize;
        for _ in 0..5 {
            if let Some(expected) = self.faces.checked_mul(factor)
                && tris.len() == expected
            {
                let base = self.face * factor;
                let step = (factor - 1) / 3;
                let a = tris[base][0];
                let b = tris[base + step][1];
                let c = tris[base + 2 * step][2];
                let b_flip = tris[base + 2 * step][1];
                let c_flip = tris[base + step][2];
                return [a, b, c] == self.tri || [a, b_flip, c_flip] == self.tri;
            }
            factor = factor.saturating_mul(4);
        }
        false
    }
    /// Subdivision preserves the old render corners, but its displaced child
    /// faces no longer lie on their parent triangle. Reproject onto a real face.
    /// Retain the authoring anchor so returning to the base is bit-exact.
    pub fn reproject(&self, tree: &Tree) -> Res<Self> {
        if self.matches(tree.mesh) {
            return Ok(*self);
        }
        let p = if self.subdivided_match(tree.mesh) {
            self.point(tree.mesh)?
        } else {
            self.original
        };
        Ok(tree.nearest(p)?.anchor)
    }
    pub fn resolve<'a>(&self, m: &'a Mesh, cache: &mut Option<Tree<'a>>) -> Res<Self> {
        if self.matches(m) {
            return Ok(*self);
        }
        if cache.is_none() {
            *cache = Some(Tree::new(m)?)
        }
        self.reproject(cache.as_ref().unwrap())
    }
    pub fn point(&self, m: &Mesh) -> Res<Vec3> {
        if self.tri.iter().any(|&i| i as usize >= m.positions.len()) {
            return Err("surface guide needs reanchoring after topology change".into());
        }
        Ok(interpolate(points(m, self.tri), self.bary))
    }
    pub fn normal(&self, m: &Mesh) -> Res<Vec3> {
        self.point(m)?;
        let n = interpolate(
            self.tri.map(|i| Vec3::from(m.normals[i as usize])),
            self.bary,
        );
        unit(n, "interpolated surface normal")
    }
    pub fn uv(&self, m: &Mesh) -> [f32; 2] {
        let [a, b, c] = self.tri.map(|i| Vec2::from(m.uvs[i as usize]));
        (a * self.bary.x + b * self.bary.y + c * self.bary.z).into()
    }
    pub fn skin(&self, w: &[Skin]) -> Skin {
        mix_skin([0, 1, 2].map(|i| (w[self.tri[i] as usize], self.bary[i])))
    }
}
fn interpolate([a, b, c]: [Vec3; 3], w: Vec3) -> Vec3 {
    // Avoid rounding a point away from the original vertex at a pole.
    if w.x == 1. {
        a
    } else if w.y == 1. {
        b
    } else if w.z == 1. {
        c
    } else {
        a * w.x + b * w.y + c * w.z
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    pub anchor: Anchor,
    pub face: usize,
    pub point: Vec3,
    pub distance: f32,
    pub feature: Feature,
}

#[derive(Clone, Copy)]
pub(super) struct Tri {
    pub p: [Vec3; 3],
    pub face: usize,
}

#[derive(Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    range: Range<usize>,
    children: Option<[usize; 2]>,
}
impl Node {
    #[inline]
    fn dist2(&self, p: Vec3) -> f32 {
        p.distance_squared(p.clamp(self.lo, self.hi))
    }
    #[inline]
    fn pair_dist2(a: &Self, b: &Self) -> f32 {
        (a.lo - b.hi)
            .max(b.lo - a.hi)
            .max(Vec3::ZERO)
            .length_squared()
    }
}

pub(super) struct Tree<'a> {
    pub mesh: &'a Mesh,
    tris: Vec<Tri>,
    nodes: Vec<Node>,
    remaining: AtomicUsize,
}

impl<'a> Tree<'a> {
    pub fn new(m: &'a Mesh) -> Res<Self> {
        crate::operation::checkpoint()?;
        let size = m.indices.len() / 3;
        if size == 0
            || size > MAX_SURFACE
            || !m.indices.len().is_multiple_of(3)
            || m.positions.len() > 3 * MAX_SURFACE
        {
            return Err("projection needs a nonempty, bounded surface".into());
        }
        check_positions(m)?;
        let tris = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .map(|(face, &t)| Tri {
                p: points(m, t),
                face,
            })
            .collect();
        let mut tree = Self {
            mesh: m,
            tris,
            nodes: Vec::with_capacity(size / 2 + 1),
            remaining: AtomicUsize::new(48_000_000),
        };
        tree.split(0..size)?;
        Ok(tree)
    }
    pub fn reset_budget(&self, budget: usize) {
        self.remaining.store(budget, Ordering::Relaxed);
    }
    pub fn root_bounds(&self) -> (Vec3, Vec3) {
        let root = &self.nodes[0];
        (root.lo, root.hi)
    }
    fn split(&mut self, range: Range<usize>) -> Res<usize> {
        let id = self.nodes.len();
        if id.is_multiple_of(2048) {
            crate::operation::checkpoint()?;
        }
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let slice = &mut self.tris[range.clone()];
        for t in slice.iter() {
            for p in t.p {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        self.nodes.push(Node {
            lo,
            hi,
            range: range.clone(),
            children: None,
        });
        if range.len() > 6 {
            let axis = (hi - lo).max_position();
            let centroid = |t: &Tri| t.p[0][axis] + t.p[1][axis] + t.p[2][axis];
            let mid = range.len() / 2;
            slice.select_nth_unstable_by(mid, |a, b| {
                centroid(a)
                    .total_cmp(&centroid(b))
                    .then(a.face.cmp(&b.face))
            });
            let pivot = range.start + mid;
            let children = [
                self.split(range.start..pivot)?,
                self.split(pivot..range.end)?,
            ];
            self.nodes[id].children = Some(children);
        }
        Ok(id)
    }
    pub(super) fn spend(&self, count: usize) -> Res<()> {
        if count == 0 {
            return Ok(());
        }
        let prev = self
            .remaining
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |rem| {
                rem.checked_sub(count)
            });
        match prev {
            Ok(before) => {
                if before >> 14 != (before - count) >> 14 {
                    crate::operation::checkpoint()?;
                }
                Ok(())
            }
            Err(_) => {
                self.remaining.store(0, Ordering::Relaxed);
                Err("surface search budget, use a smaller region or fewer samples".into())
            }
        }
    }
    pub(super) fn budget_snapshot(&self) -> usize {
        self.remaining.load(Ordering::Relaxed)
    }
    pub(super) fn nearest_local(&self, p: Vec3, spent: &mut usize, limit: usize) -> Res<Hit> {
        if !valid(p) {
            return Err("projection outside coordinate range".into());
        }
        let mut best = (f32::INFINITY, usize::MAX, Vec3::ZERO, Feature::Face);
        self.search(0, p, p.as_dvec3(), &mut best, spent, limit)?;
        let (d2, face, bary, feature) = best;
        if face == usize::MAX {
            return Err("no surface within finite distance".into());
        }
        let tris = self.mesh.indices.as_chunks::<3>().0;
        let tri = tris[face];
        let original = interpolate(points(self.mesh, tri), bary);
        let anchor = Anchor {
            tri,
            bary,
            face,
            faces: tris.len(),
            corners: self.mesh.positions.len(),
            original,
        };
        Ok(Hit {
            anchor,
            face,
            point: original,
            distance: d2.sqrt(),
            feature,
        })
    }
    pub fn nearest(&self, p: Vec3) -> Res<Hit> {
        let limit = self.budget_snapshot();
        let mut spent = 0;
        let res = self.nearest_local(p, &mut spent, limit);
        self.spend(spent)?;
        res
    }
    pub fn nearest_batch(&self, query: &[Vec3]) -> Res<Vec<Hit>> {
        if query.len() < 256 {
            return query.iter().map(|&p| self.nearest(p)).collect();
        }
        let chunks: Res<Vec<Vec<Hit>>> = query
            .par_chunks(256)
            .map(|chunk| {
                crate::operation::checkpoint()?;
                let limit = self.budget_snapshot();
                let mut spent = 0;
                let mut out = Vec::with_capacity(chunk.len());
                for &p in chunk {
                    out.push(self.nearest_local(p, &mut spent, limit)?);
                }
                self.spend(spent)?;
                Ok(out)
            })
            .collect();
        let chunks = chunks?;
        let mut out = Vec::with_capacity(query.len());
        for c in chunks {
            out.extend(c);
        }
        Ok(out)
    }
    pub fn max_distance(&self, query: &[Vec3]) -> Res<f32> {
        if query.len() < 256 {
            let mut peak = 0f32;
            for &p in query {
                peak = peak.max(self.nearest(p)?.distance);
            }
            return Ok(peak);
        }
        let peaks: Res<Vec<f32>> = query
            .par_chunks(256)
            .map(|chunk| {
                crate::operation::checkpoint()?;
                let limit = self.budget_snapshot();
                let mut spent = 0;
                let mut peak = 0f32;
                for &p in chunk {
                    peak = peak.max(self.nearest_local(p, &mut spent, limit)?.distance);
                }
                self.spend(spent)?;
                Ok(peak)
            })
            .collect();
        Ok(peaks?.into_iter().fold(0f32, f32::max))
    }
    /// Choose the incident chart on the low face's side of a hard/UV seam.
    /// A small inward probe disambiguates exact ties but never changes the
    /// snapped point, or the shared geometric skin assignment.
    pub fn corner(&self, hit: Hit, interior: Vec3) -> Res<Anchor> {
        if hit.anchor.bary.min_element() > 1e-5 {
            return Ok(hit.anchor);
        }
        let probe = self.nearest(hit.point.lerp(interior, 0.001))?;
        if probe.face == hit.face {
            return Ok(hit.anchor);
        }
        let verts = points(self.mesh, probe.anchor.tri);
        let (bary, distance2, _) = closest(hit.point.as_dvec3(), verts.map(Vec3::as_dvec3));
        let scale2 = verts[0]
            .distance_squared(verts[1])
            .max(verts[0].distance_squared(verts[2]));
        if distance2 > 1e-12 * scale2 {
            return Ok(hit.anchor);
        }
        Ok(Anchor {
            bary,
            original: hit.point,
            ..probe.anchor
        })
    }
    fn search(
        &self,
        id: usize,
        p: Vec3,
        pd: DVec3,
        best: &mut (f32, usize, Vec3, Feature),
        spent: &mut usize,
        limit: usize,
    ) -> Res<()> {
        let node = &self.nodes[id];
        if node.dist2(p) > best.0 * (1. + 2e-6) {
            return Ok(());
        }
        if let Some([a, b]) = node.children {
            let (a, b) = if self.nodes[a].dist2(p) <= self.nodes[b].dist2(p) {
                (a, b)
            } else {
                (b, a)
            };
            self.search(a, p, pd, best, spent, limit)?;
            self.search(b, p, pd, best, spent, limit)?;
        } else {
            let count = node.range.len();
            *spent += count;
            if *spent > limit {
                self.remaining.store(0, Ordering::Relaxed);
                return Err("surface search budget, use a smaller region or fewer samples".into());
            }
            for &t in &self.tris[node.range.clone()] {
                let (bary, d2, feat) = closest(pd, t.p.map(Vec3::as_dvec3));
                if d2 < best.0 || (d2 == best.0 && t.face < best.1) {
                    *best = (d2, t.face, bary, feat);
                }
            }
        }
        Ok(())
    }

    /// Dual-BVH closest-pair traversal between `self` and `other`.
    /// Aborts immediately and returns `Ok(true)` if `leaf_pair` returns `true`.
    pub fn dual_search(
        &self,
        other: &Self,
        best_d2: &mut f64,
        work: &mut usize,
        mut leaf_pair: impl FnMut(Tri, Tri, &mut f64) -> bool,
    ) -> Res<bool> {
        let mut stack = Vec::with_capacity(128);
        stack.push((0usize, 0usize));
        let mut step = 0usize;
        while let Some((ia, ib)) = stack.pop() {
            if *work == 0 {
                return Err(
                    "contact search limit, simplify operands or reduce sample count".into(),
                );
            }
            *work -= 1;
            step += 1;
            if step.is_multiple_of(4096) {
                crate::operation::checkpoint()?;
            }
            let (na, nb) = (&self.nodes[ia], &other.nodes[ib]);
            if (Node::pair_dist2(na, nb) as f64) > *best_d2 * (1. + 1e-5) + 1e-14 {
                continue;
            }
            let mut pairs = match (na.children, nb.children) {
                (Some([x, y]), None) => [(x, ib), (y, ib)],
                (Some([x, y]), Some(_)) if na.range.len() >= nb.range.len() => [(x, ib), (y, ib)],
                (_, Some([x, y])) => [(ia, x), (ia, y)],
                (None, None) => {
                    for &ta in &self.tris[na.range.clone()] {
                        for &tb in &other.tris[nb.range.clone()] {
                            if *work == 0 {
                                return Err(
                                    "contact search limit, simplify operands or reduce sample count"
                                        .into(),
                                );
                            }
                            *work -= 1;
                            if leaf_pair(ta, tb, best_d2) {
                                return Ok(true);
                            }
                        }
                    }
                    continue;
                }
            };
            let d0 = Node::pair_dist2(&self.nodes[pairs[0].0], &other.nodes[pairs[0].1]);
            let d1 = Node::pair_dist2(&self.nodes[pairs[1].0], &other.nodes[pairs[1].1]);
            if d0 < d1 {
                pairs.swap(0, 1);
            }
            stack.extend(pairs);
        }
        Ok(false)
    }
}

/// Single-point linear nearest-triangle scan (avoids O(T log T) BVH build for 1 query).
#[cfg(feature = "sculpt")]
pub(super) fn nearest_linear(m: &Mesh, p: Vec3) -> Res<Hit> {
    if !valid(p) {
        return Err("projection outside coordinate range".into());
    }
    let pd = p.as_dvec3();
    let tris = m.indices.as_chunks::<3>().0;
    let mut best = (f32::INFINITY, usize::MAX, Vec3::ZERO, Feature::Face);
    for (face, &t) in tris.iter().enumerate() {
        let p3 = points(m, t);
        let (bary, d2, feat) = closest(pd, p3.map(Vec3::as_dvec3));
        if d2 < best.0 || (d2 == best.0 && face < best.1) {
            best = (d2, face, bary, feat);
        }
    }
    let (d2, face, bary, feature) = best;
    if face == usize::MAX {
        return Err("no surface within finite distance".into());
    }
    let tri = tris[face];
    let original = interpolate(points(m, tri), bary);
    Ok(Hit {
        anchor: Anchor {
            tri,
            bary,
            face,
            faces: tris.len(),
            corners: m.positions.len(),
            original,
        },
        face,
        point: original,
        distance: d2.sqrt(),
        feature,
    })
}

/// Signs at a triangle interior, edge and corner use the face normal, edge
/// bisector and angle-weighted vertex pseudonormal respectively. This avoids
/// classifying thin cavities by the mesh's artist-authored shading normals.
pub(super) struct Pseudo {
    vertex: HashMap<Point, Vec3>,
    edge: HashMap<[Point; 2], Vec3>,
}
impl Pseudo {
    pub fn new(m: &Mesh) -> Res<Self> {
        let mut out = Self {
            vertex: HashMap::new(),
            edge: HashMap::new(),
        };
        for &t in m.indices.as_chunks::<3>().0 {
            let p = points(m, t);
            let n = unit(area(p), "field triangle")?;
            let k = t.map(|i| surface::key(m.positions[i as usize]));
            for i in 0..3 {
                *out.vertex.entry(k[i]).or_default() += corner_angle_normal(p, i, n);
                let mut pair = [k[i], k[(i + 1) % 3]];
                pair.sort_unstable();
                *out.edge.entry(pair).or_default() += n;
            }
        }
        Ok(out)
    }
    pub fn signed(&self, m: &Mesh, p: Vec3, h: Hit) -> f32 {
        let tri = h.anchor.tri;
        let n = match h.feature {
            Feature::Vertex(k) => self.vertex[&surface::key(m.positions[tri[k as usize] as usize])],
            Feature::Edge(k) => {
                let a = tri[(k as usize + 1) % 3];
                let b = tri[(k as usize + 2) % 3];
                self.edge[&edge_key(m, a, b)]
            }
            Feature::Face => area(points(m, tri)),
        };
        if n.dot(p - h.point) < 0. {
            -h.distance
        } else {
            h.distance
        }
    }
}

/// Voronoi regions in f64, with an explicit feature tag and safe degenerate fallback.
fn closest(p: DVec3, [a, b, c]: [DVec3; 3]) -> (Vec3, f32, Feature) {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    let finish = |w: DVec3, q: DVec3, f: Feature| (w.as_vec3(), p.distance_squared(q) as f32, f);
    let edge_feat = |t: f64, vi: u8, vj: u8, opp: u8| {
        if t <= 0. {
            Feature::Vertex(vi)
        } else if t >= 1. {
            Feature::Vertex(vj)
        } else {
            Feature::Edge(opp)
        }
    };
    if d1 <= 0. && d2 <= 0. {
        return finish(DVec3::X, a, Feature::Vertex(0));
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return finish(DVec3::Y, b, Feature::Vertex(1));
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. && d1 > d3 {
        let t = d1 / (d1 - d3);
        return finish(DVec3::new(1. - t, t, 0.), a + t * ab, edge_feat(t, 0, 1, 2));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return finish(DVec3::Z, c, Feature::Vertex(2));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. && d2 > d6 {
        let t = d2 / (d2 - d6);
        return finish(DVec3::new(1. - t, 0., t), a + t * ac, edge_feat(t, 0, 2, 1));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 >= d3 && d5 >= d6 && d4 - d3 + d5 - d6 > 0. {
        let t = (d4 - d3) / (d4 - d3 + d5 - d6);
        return finish(
            DVec3::new(0., 1. - t, t),
            b + t * (c - b),
            edge_feat(t, 1, 2, 0),
        );
    }
    let sum = va + vb + vc;
    if sum <= 0. {
        return [
            (a, b, DVec3::X, DVec3::Y, 0u8, 1u8, 2u8),
            (b, c, DVec3::Y, DVec3::Z, 1, 2, 0),
            (c, a, DVec3::Z, DVec3::X, 2, 0, 1),
        ]
        .map(|(u, v, i, j, vi, vj, opp)| {
            let t = ((p - u).dot(v - u) / u.distance_squared(v).max(1e-30)).clamp(0., 1.);
            finish(i.lerp(j, t), u.lerp(v, t), edge_feat(t, vi, vj, opp))
        })
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    }
    let w = DVec3::new(va, vb, vc) / sum;
    let feat = if va <= 0. && vb <= 0. {
        Feature::Vertex(2)
    } else if vb <= 0. && vc <= 0. {
        Feature::Vertex(0)
    } else if vc <= 0. && va <= 0. {
        Feature::Vertex(1)
    } else if va <= 0. {
        Feature::Edge(0)
    } else if vb <= 0. {
        Feature::Edge(1)
    } else if vc <= 0. {
        Feature::Edge(2)
    } else {
        Feature::Face
    };
    finish(w, a + ab * w.y + ac * w.z, feat)
}

#[derive(Clone, Debug)]
pub(super) struct Guide {
    pub host: String,
    pub anchors: Arc<[Anchor]>,
    pub ring: bool,
}
impl Guide {
    pub fn resolved(&self, m: &Mesh) -> Res<Vec<Anchor>> {
        let mut cache = None;
        self.anchors
            .iter()
            .map(|a| a.resolve(m, &mut cache))
            .collect()
    }
    pub fn path(&self, m: &Mesh) -> Res<Vec<Vec3>> {
        self.resolved(m)?.iter().map(|a| a.point(m)).collect()
    }
}
#[derive(Clone, Debug)]
pub(super) struct Mask {
    pub host: String,
    pub center: Anchor,
    pub radius: f32,
    pub strength: f32,
    pub invert: bool,
}
#[derive(Clone, Copy)]
pub(super) struct Zone {
    pub center: Vec3,
    pub radius: f32,
    pub strength: f32,
    pub invert: bool,
}
impl Zone {
    pub fn influence(self, p: Vec3) -> f32 {
        let t = falloff(p.distance(self.center) / self.radius);
        self.strength * if self.invert { 1. - t } else { t }
    }
    pub fn excludes(self, p: Vec3, r: f32) -> bool {
        let d = self.center.distance(p);
        self.strength > 0.
            && if self.invert {
                d + r > self.radius
            } else {
                d < self.radius + r
            }
    }
}

impl State {
    pub(super) fn guide(&self, name: &str, host: &str) -> Res<&Guide> {
        self.guides
            .get(name)
            .filter(|g| g.host == host)
            .ok_or_else(|| format!("expected guide {name:.64} on {host:.64}"))
    }
    pub(super) fn zones(&self, names: &[String], host: &str, m: &Mesh) -> Res<Vec<Zone>> {
        let mut cache = None;
        names
            .iter()
            .map(|name| {
                let mask = self
                    .masks
                    .get(name)
                    .filter(|x| x.host == host)
                    .ok_or_else(|| format!("expected mask {name:.64} on {host:.64}"))?;
                Ok(Zone {
                    center: mask.center.resolve(m, &mut cache)?.point(m)?,
                    radius: mask.radius,
                    strength: mask.strength,
                    invert: mask.invert,
                })
            })
            .collect()
    }
    pub(super) fn create_guide(
        &mut self,
        s: &Scene,
        name: &str,
        host: &str,
        kind: &str,
        coords: &[&str],
    ) -> Res<()> {
        let ring = match kind {
            "loop" => true,
            "path" => false,
            _ => return Err("expected path or loop".into()),
        };
        if coords.len() < if ring { 3 } else { 2 } || coords.len() > 256 {
            return Err("guide needs 2..256 points (loop at least 3)".into());
        }
        let m = world_source(s, host)?;
        let tree = Tree::new(&m)?;
        let anchors = coords
            .iter()
            .map(|x| Ok(tree.nearest(xyz(x)?)?.anchor))
            .collect::<Res<Vec<_>>>()?;
        let g = Guide {
            host: host.into(),
            anchors: anchors.into(),
            ring,
        };
        let path = g.path(&m)?;
        if path.windows(2).any(|p| p[0].distance(p[1]) <= 1e-7)
            || ring && path[0].distance(*path.last().unwrap()) <= 1e-7
        {
            return Err("guide points project to the same position".into());
        }
        self.guides.insert(name.into(), g);
        Ok(())
    }
    pub(super) fn create_mask(
        &mut self,
        s: &Scene,
        name: &str,
        host: &str,
        p: &str,
        r: &str,
        opts: &[&str],
    ) -> Res<()> {
        let o = Options::new(opts, &["strength", "invert"])?;
        let m = world_source(s, host)?;
        let center = Tree::new(&m)?.nearest(xyz(p)?)?.anchor;
        let mask = Mask {
            host: host.into(),
            center,
            radius: length(r)?,
            strength: o.num("strength", 1., 0., 1.)?,
            invert: o.flag("invert", false)?,
        };
        self.masks.insert(name.into(), mask);
        Ok(())
    }
}

pub(super) fn triangle_distance(p: Vec3, tri: [Vec3; 3]) -> f32 {
    closest(p.as_dvec3(), tri.map(Vec3::as_dvec3)).1.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b7_pseudo_signed_uses_exact_face_feature_near_vertex() {
        // Large triangle in XY plane (normal +Z) meeting steep inverted-normal wings
        // at vertex 0 so vertex 0's pseudonormal points along -Z.
        let m = Mesh {
            positions: vec![
                [0., 0., 0.],
                [10., 0., 0.],
                [0., 10., 0.],
                [-10., -1., -10.],
                [-1., -10., -10.],
            ],
            normals: vec![[0., 0., 1.]; 5],
            uvs: vec![[0., 0.]; 5],
            indices: vec![
                0, 1, 2, // face 0: normal +Z
                0, 4, 3, // wide angle at vertex 0 with strongly negative Z normal
                0, 2, 4, // negative Z contribution
                0, 3, 1, // negative Z contribution
            ],
        };
        let tree = Tree::new(&m).unwrap();
        let pseudo = Pseudo::new(&m).unwrap();
        // Query strictly above face 0 interior with barycentric (0.9999995, 2.5e-7, 2.5e-7).
        let q = Vec3::new(2.5e-6, 2.5e-6, 1e-4);
        let hit = tree.nearest(q).unwrap();
        assert_eq!(hit.face, 0);
        assert_eq!(hit.feature, Feature::Face);
        assert!(
            pseudo.signed(&m, q, hit) > 0.,
            "interior face hit near vertex flipped sign"
        );
    }
}
