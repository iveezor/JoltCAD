//! Closest points on the actual triangles, with deterministic ties at seams.
//! A median BVH and a traversal budget bound degenerate or adversarial inputs.
use super::*;
use glam::{DVec3, Vec2};
use std::{cell::Cell, ops::Range};

#[derive(Clone, Copy, Debug)]
pub(super) struct Anchor {
    pub tri: [u32; 3],
    pub bary: Vec3,
    face: usize,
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
    /// Subdivision preserves the old render corners, but its displaced child
    /// faces no longer lie on their parent triangle. Reproject onto a real face.
    /// Retain the authoring anchor so returning to the base is bit-exact.
    pub fn reproject(&self, tree: &Tree) -> Res<Self> {
        if self.matches(tree.mesh) {
            return Ok(*self);
        }
        let p = if tree.mesh.positions.len() >= self.corners {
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
}

#[derive(Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    range: Range<usize>,
    children: Option<[usize; 2]>,
}
impl Node {
    fn dist2(&self, p: Vec3) -> f32 {
        p.distance_squared(p.clamp(self.lo, self.hi))
    }
}

pub(super) struct Tree<'a> {
    pub mesh: &'a Mesh,
    order: Vec<usize>,
    nodes: Vec<Node>,
    remaining: Cell<usize>,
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
        let mut tree = Self {
            mesh: m,
            order: (0..size).collect(),
            nodes: Vec::new(),
            remaining: Cell::new(48_000_000),
        };
        tree.split(0..size)?;
        Ok(tree)
    }
    fn split(&mut self, range: Range<usize>) -> Res<usize> {
        let id = self.nodes.len();
        if id.is_multiple_of(2048) {
            crate::operation::checkpoint()?;
        }
        let tris = self.mesh.indices.as_chunks::<3>().0;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let slice = &mut self.order[range.clone()];
        for &f in slice.iter() {
            for p in points(self.mesh, tris[f]) {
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
            let centroid = |&f: &usize| {
                tris[f]
                    .iter()
                    .map(|&i| self.mesh.positions[i as usize][axis])
                    .sum::<f32>()
            };
            let mid = range.len() / 2;
            slice.select_nth_unstable_by(mid, |a, b| {
                centroid(a).total_cmp(&centroid(b)).then(a.cmp(b))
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
    fn spend(&self, count: usize) -> Res<()> {
        let remaining = self.remaining.get();
        self.remaining.set(
            remaining
                .checked_sub(count)
                .ok_or("surface search budget, use a smaller region or fewer samples")?,
        );
        if remaining >> 14 != self.remaining.get() >> 14 {
            crate::operation::checkpoint()?;
        }
        Ok(())
    }
    pub fn nearest(&self, p: Vec3) -> Res<Hit> {
        if !valid(p) {
            return Err("projection outside coordinate range".into());
        }
        let mut best = (f32::INFINITY, usize::MAX, Vec3::ZERO);
        self.search(0, p, &mut best)?;
        let (d2, face, bary) = best;
        if face == usize::MAX {
            return Err("no surface within finite distance".into());
        }
        let tri = self.mesh.indices.as_chunks::<3>().0[face];
        let original = interpolate(points(self.mesh, tri), bary);
        let anchor = Anchor {
            tri,
            bary,
            face,
            corners: self.mesh.positions.len(),
            original,
        };
        Ok(Hit {
            anchor,
            face,
            point: original,
            distance: d2.sqrt(),
        })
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
        let (bary, distance2) = closest(hit.point.as_dvec3(), verts.map(|v| v.as_dvec3()));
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
    fn search(&self, id: usize, p: Vec3, best: &mut (f32, usize, Vec3)) -> Res<()> {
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
            self.search(a, p, best)?;
            self.search(b, p, best)?;
        } else {
            self.spend(node.range.len())?;
            for &f in &self.order[node.range.clone()] {
                let t = self.mesh.indices.as_chunks::<3>().0[f];
                let p3 = points(self.mesh, t);
                let (bary, d2) = closest(p.as_dvec3(), p3.map(|p| p.as_dvec3()));
                if d2 < best.0 || d2 == best.0 && f < best.1 {
                    *best = (d2, f, bary)
                }
            }
        }
        Ok(())
    }

    /// Query all triangles intersecting a box, aborting on the first positive predicate.
    pub fn any_box(
        &self,
        lo: Vec3,
        hi: Vec3,
        mut test: impl FnMut(usize, [Vec3; 3]) -> bool,
    ) -> Res<bool> {
        self.visit(0, lo, hi, &mut test)
    }
    fn visit(
        &self,
        id: usize,
        lo: Vec3,
        hi: Vec3,
        test: &mut impl FnMut(usize, [Vec3; 3]) -> bool,
    ) -> Res<bool> {
        let node = &self.nodes[id];
        if node.hi.cmplt(lo).any() || node.lo.cmpgt(hi).any() {
            return Ok(false);
        }
        if let Some([a, b]) = node.children {
            return Ok(self.visit(a, lo, hi, test)? || self.visit(b, lo, hi, test)?);
        }
        self.spend(node.range.len())?;
        for &f in &self.order[node.range.clone()] {
            if test(
                f,
                points(self.mesh, self.mesh.indices.as_chunks::<3>().0[f]),
            ) {
                return Ok(true);
            }
        }
        Ok(false)
    }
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
                let a = p[(i + 1) % 3] - p[i];
                let b = p[(i + 2) % 3] - p[i];
                *out.vertex.entry(k[i]).or_default() += n * a.cross(b).length().atan2(a.dot(b));
                let mut pair = [k[i], k[(i + 1) % 3]];
                pair.sort_unstable();
                *out.edge.entry(pair).or_default() += n;
            }
        }
        Ok(out)
    }
    pub fn signed(&self, m: &Mesh, p: Vec3, h: Hit) -> f32 {
        let w = h.anchor.bary;
        let tri = h.anchor.tri;
        let n = if w.max_element() > 1. - 1e-6 {
            self.vertex[&surface::key(m.positions[tri[w.max_position()] as usize])]
        } else if w.min_element() < 1e-6 {
            let k = w.min_position();
            let mut pair = [1, 2].map(|j| surface::key(m.positions[tri[(k + j) % 3] as usize]));
            pair.sort_unstable();
            self.edge[&pair]
        } else {
            area(points(m, tri))
        };
        if n.dot(p - h.point) < 0. {
            -h.distance
        } else {
            h.distance
        }
    }
}

/// Voronoi regions in f64, with a segment fallback for nearly collinear triangles.
fn closest(p: DVec3, [a, b, c]: [DVec3; 3]) -> (Vec3, f32) {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    let finish = |w: DVec3, q: DVec3| (w.as_vec3(), p.distance_squared(q) as f32);
    if d1 <= 0. && d2 <= 0. {
        return finish(DVec3::X, a);
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return finish(DVec3::Y, b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. && d1 > d3 {
        let t = d1 / (d1 - d3);
        return finish(DVec3::new(1. - t, t, 0.), a + t * ab);
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return finish(DVec3::Z, c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. && d2 > d6 {
        let t = d2 / (d2 - d6);
        return finish(DVec3::new(1. - t, 0., t), a + t * ac);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 >= d3 && d5 >= d6 && d4 - d3 + d5 - d6 > 0. {
        let t = (d4 - d3) / (d4 - d3 + d5 - d6);
        return finish(DVec3::new(0., 1. - t, t), b + t * (c - b));
    }
    let sum = va + vb + vc;
    if sum <= 0. {
        return [
            (a, b, DVec3::X, DVec3::Y),
            (b, c, DVec3::Y, DVec3::Z),
            (c, a, DVec3::Z, DVec3::X),
        ]
        .map(|(u, v, i, j)| {
            let t = ((p - u).dot(v - u) / u.distance_squared(v)).clamp(0., 1.);
            finish(i.lerp(j, t), u.lerp(v, t))
        })
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    }
    let w = DVec3::new(va, vb, vc) / sum;
    finish(w, a + ab * w.y + ac * w.z)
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
    closest(p.as_dvec3(), tri.map(|p| p.as_dvec3())).1.sqrt()
}
