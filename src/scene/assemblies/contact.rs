//! Triangle distance with a balanced world-space hierarchy. AABB proximity is
//! only a lower bound. The leaf calculation includes piercing and coplanar edges.
use super::*;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Weak,
};

// A bounded narrow phase also covers disconnected-component winding tests.
pub(super) struct Budget(usize);
impl Default for Budget {
    fn default() -> Self {
        Self(6_000_000)
    }
}
impl Budget {
    pub(super) fn charge(&mut self, cost: usize) -> Res<()> {
        if self.0 / 1024 != self.0.saturating_sub(cost) / 1024 {
            crate::operation::checkpoint()?;
        }
        self.0 = self
            .0
            .checked_sub(cost)
            .ok_or("contact work limit, narrow the selection or sample range")?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub(super) struct Contact {
    pub a: String,
    pub b: String,
    pub pa: V,
    pub pb: V,
    pub faces: [usize; 2],
    d2: f64,
    pub contained: bool,
}
impl Contact {
    fn new(a: &str, b: &str, d2: f64) -> Self {
        Self {
            a: a.into(),
            b: b.into(),
            pa: V::ZERO,
            pb: V::ZERO,
            faces: [0; 2],
            d2,
            contained: false,
        }
    }
    fn offer(&mut self, a: V, b: V, faces: [usize; 2]) {
        let d2 = a.distance_squared(b);
        if d2 < self.d2 {
            self.pa = a;
            self.pb = b;
            self.d2 = d2;
            self.faces = faces;
        }
    }
    pub fn contact(&self) -> bool {
        self.contained || self.d2 <= 1e-16
    }
    pub fn gap(&self) -> f64 {
        if self.contact() { 0. } else { self.d2.sqrt() }
    }
    pub fn report(&self, min: f64) -> String {
        format!(
            "pair={},{} gap_mm={:.7} surface_mm={:.7} contact={} contained={} min_mm={:.7} pass={} a_m={} b_m={} faces={},{}",
            self.a,
            self.b,
            self.gap() * 1000.,
            self.d2.sqrt() * 1000.,
            self.contact(),
            self.contained,
            min * 1000.,
            !self.contact() && self.gap() + 1e-10 >= min,
            xyz(self.pa),
            xyz(self.pb),
            self.faces[0],
            self.faces[1]
        )
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    lo: V,
    hi: V,
}
impl Bounds {
    fn distance2(self, b: Self) -> f64 {
        (self.lo - b.hi)
            .max(b.lo - self.hi)
            .max(V::ZERO)
            .length_squared()
    }
    fn includes(self, p: V) -> bool {
        p.cmpge(self.lo).all() && p.cmple(self.hi).all()
    }
    fn overlaps(self, lo: V, hi: V) -> bool {
        self.hi.cmpge(lo).all() && self.lo.cmple(hi).all()
    }
}

struct Node {
    bbox: Bounds,
    range: Range<usize>,
    children: Option<[usize; 2]>,
}
#[derive(Clone, Copy)]
struct Tri {
    p: [V; 3],
    center: V,
    face: usize,
}
pub(super) struct Solid {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
    closed: bool,
    seeds: Vec<V>,
}

fn component_seeds(o: &Object) -> Res<Vec<V>> {
    let faces = o.mesh.indices.as_chunks::<3>().0;
    let mut parent = (0..faces.len()).collect::<Vec<_>>();
    let mut by_point = HashMap::with_capacity(o.mesh.positions.len());
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (i, tri) in faces.iter().enumerate() {
        if i.is_multiple_of(4096) {
            crate::operation::checkpoint()?;
        }
        for &idx in tri {
            let key = surface::key(o.mesh.positions[idx as usize]);
            if let Some(&k) = by_point.get(&key) {
                let (a, b) = (root(&mut parent, k), root(&mut parent, i));
                parent[b] = a;
            } else {
                by_point.insert(key, i);
            }
        }
    }
    let mut seeds = Vec::new();
    for (i, &j) in parent.iter().enumerate() {
        if i == j {
            seeds.push(vertex(o, faces[i][0]));
        }
    }
    Ok(seeds)
}

fn is_closed_raw(points: &[Vec3], faces: &[[u32; 3]]) -> bool {
    let mut edges: HashMap<([u32; 3], [u32; 3]), u32> = HashMap::with_capacity(faces.len() * 3 / 2);
    for tri in faces {
        let keys = tri.map(|i| surface::key(points[i as usize].to_array()));
        for k in 0..3 {
            let (a, b) = (keys[k], keys[(k + 1) % 3]);
            let edge = if a <= b { (a, b) } else { (b, a) };
            *edges.entry(edge).or_insert(0) += 1;
        }
    }
    !edges.is_empty() && edges.values().all(|&c| c == 2)
}

fn ray_tri(o: V, d: V, [a, b, c]: [V; 3]) -> (f64, f64, f64, f64, f64) {
    let (e, f) = (b - a, c - a);
    let h = d.cross(f);
    let det = e.dot(h);
    let scale = e.length() * h.length();
    if det == 0. {
        return (0., scale, 0., 0., 0.);
    }
    let s = o - a;
    let q = s.cross(e);
    (det, scale, s.dot(h) / det, d.dot(q) / det, f.dot(q) / det)
}

impl Solid {
    fn from_tris(tris: Vec<Tri>, closed: bool, seeds: Vec<V>) -> Res<Self> {
        let len = tris.len();
        let mut tree = Self {
            nodes: Vec::with_capacity((len / 2).max(1)),
            tris,
            closed,
            seeds,
        };
        tree.build(0..len)?;
        Ok(tree)
    }

    pub fn new(o: &Object) -> Res<Self> {
        if !(1..=250_000).contains(&o.tris()) {
            return Err("contact mesh needs 1..250000 triangles".into());
        }
        let mut tris = Vec::with_capacity(o.tris());
        for (face, &indices) in o.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            if face.is_multiple_of(2048) {
                crate::operation::checkpoint()?;
            }
            let p = triangle(o, indices);
            for q in p {
                checked(q)?;
            }
            if (p[1] - p[0]).cross(p[2] - p[0]).length_squared() == 0. {
                return Err(format!("collapsed face {face}"));
            }
            tris.push(Tri {
                p,
                center: p[0] + p[1] + p[2],
                face,
            });
        }
        Self::from_tris(tris, surface::audit(&o.mesh)[0] == 0, component_seeds(o)?)
    }

    fn from_raw(points: &[Vec3], faces: &[[u32; 3]]) -> Res<Self> {
        if faces.is_empty() || faces.len() > 250_000 {
            return Err("contact needs 1..250000 triangles per object".into());
        }
        let tris = faces
            .iter()
            .enumerate()
            .map(|(face, &tri)| {
                let p = tri.map(|i| points[i as usize].as_dvec3());
                Tri {
                    p,
                    center: p[0] + p[1] + p[2],
                    face,
                }
            })
            .collect();
        Self::from_tris(tris, is_closed_raw(points, faces), Vec::new())
    }

    fn build(&mut self, r: Range<usize>) -> Res<usize> {
        if r.len() > 1024 {
            crate::operation::checkpoint()?;
        }
        let mut lo = V::splat(f64::INFINITY);
        let mut hi = -lo;
        for t in &self.tris[r.clone()] {
            for p in t.p {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            bbox: Bounds { lo, hi },
            range: r.clone(),
            children: None,
        });
        if r.len() > 5 {
            let axis = (hi - lo).max_position();
            let mid = r.len() / 2;
            self.tris[r.clone()].select_nth_unstable_by(mid, |a, b| {
                a.center[axis]
                    .total_cmp(&b.center[axis])
                    .then(a.face.cmp(&b.face))
            });
            let children = [
                self.build(r.start..r.start + mid)?,
                self.build(r.start + mid..r.end)?,
            ];
            self.nodes[id].children = Some(children);
        }
        Ok(id)
    }

    pub fn nearest_with_stack(
        &self,
        p: V,
        stack: &mut Vec<usize>,
        budget: &mut Budget,
    ) -> Res<(f64, V)> {
        let mut best = (f64::INFINITY, V::ZERO);
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            budget.charge(1)?;
            let node = &self.nodes[i];
            let dist = |b: Bounds| (p - p.clamp(b.lo, b.hi)).length_squared();
            if dist(node.bbox) >= best.0 {
                continue;
            }
            if let Some(mut c) = node.children {
                if dist(self.nodes[c[0]].bbox) < dist(self.nodes[c[1]].bbox) {
                    c.swap(0, 1);
                }
                stack.extend(c);
            } else {
                for t in &self.tris[node.range.clone()] {
                    let q = closest(p, t.p);
                    let d = p.distance_squared(q);
                    if d < best.0 {
                        best = (d, q);
                    }
                }
            }
        }
        Ok(best)
    }

    fn search(
        &self,
        b: &Self,
        best: &mut Contact,
        stack: &mut Vec<(usize, usize)>,
        work: &mut Budget,
    ) -> Res<()> {
        stack.clear();
        stack.push((0, 0));
        while let Some((i, j)) = stack.pop() {
            let (a1, b1) = (&self.nodes[i], &b.nodes[j]);
            work.charge(1)?;
            if a1.bbox.distance2(b1.bbox) >= best.d2 {
                continue;
            }
            let mut pairs = match (a1.children, b1.children) {
                (Some([x, y]), c) if c.is_none() || a1.range.len() >= b1.range.len() => {
                    [(x, j), (y, j)]
                }
                (_, Some([x, y])) => [(i, x), (i, y)],
                _ => {
                    work.charge(a1.range.len() * b1.range.len())?;
                    for &ta in &self.tris[a1.range.clone()] {
                        for &tb in &b.tris[b1.range.clone()] {
                            offer_pair(ta, tb, best);
                            if best.d2 <= 1e-18 {
                                return Ok(());
                            }
                        }
                    }
                    continue;
                }
            };
            let dist = |(i, j): (usize, usize)| self.nodes[i].bbox.distance2(b.nodes[j].bbox);
            if dist(pairs[0]) < dist(pairs[1]) {
                pairs.swap(0, 1);
            }
            stack.extend(pairs);
        }
        Ok(())
    }

    fn visit_ray(
        &self,
        o: V,
        d: V,
        cap: f64,
        stack: &mut Vec<usize>,
        work: &mut Budget,
        mut on_tri: impl FnMut([V; 3]) -> bool,
    ) -> Res<bool> {
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            work.charge(1)?;
            let node = &self.nodes[i];
            let (mut lo, mut hi) = (0., cap);
            for axis in 0..3 {
                if d[axis].abs() < 1e-16 {
                    if o[axis] < node.bbox.lo[axis] || o[axis] > node.bbox.hi[axis] {
                        lo = hi + 1.;
                        break;
                    }
                } else {
                    let a = (node.bbox.lo[axis] - o[axis]) / d[axis];
                    let b = (node.bbox.hi[axis] - o[axis]) / d[axis];
                    lo = lo.max(a.min(b));
                    hi = hi.min(a.max(b));
                }
            }
            if hi < lo {
                continue;
            }
            if let Some(c) = node.children {
                stack.extend(c);
            } else if self.tris[node.range.clone()].iter().any(|t| on_tri(t.p)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn ray_parity(
        &self,
        o: V,
        d: V,
        stack: &mut Vec<usize>,
        work: &mut Budget,
    ) -> Res<Option<bool>> {
        let mut count = 0usize;
        let ambiguous = self.visit_ray(o, d, f64::INFINITY, stack, work, |tri| {
            let (det, scale, u, v, t) = ray_tri(o, d, tri);
            if det.abs() <= 1e-10 * scale {
                return true;
            }
            if !(-1e-6..=1. + 1e-6).contains(&u) || v < -1e-6 || u + v > 1. + 1e-6 || t <= -1e-9 {
                return false;
            }
            if u > 1e-6 && v > 1e-6 && u + v < 1. - 1e-6 && t > 1e-9 {
                count += 1;
                false
            } else {
                true
            }
        })?;
        Ok((!ambiguous).then_some(count % 2 == 1))
    }

    fn segment_hits(
        &self,
        o: V,
        d: V,
        hits: &mut Vec<f64>,
        stack: &mut Vec<usize>,
        work: &mut Budget,
    ) -> Res<()> {
        hits.clear();
        self.visit_ray(o, d, 1., stack, work, |tri| {
            let (det, _, u, v, t) = ray_tri(o, d, tri);
            if det.abs() >= 1e-20
                && (0.0..=1.).contains(&u)
                && v >= 0.
                && u + v <= 1.
                && t > 1e-10
                && t < 1. - 1e-10
            {
                hits.push(t);
            }
            false
        })?;
        Ok(())
    }

    // Exact Van Oosterom–Strackee solid-angle winding number. On large closed
    // meshes, try a strictly interior transverse BVH ray first (O(log T)) and
    // fall back to exact solid angle whenever the ray nears any edge/vertex.
    fn inside(&self, p: V, stack: &mut Vec<usize>, work: &mut Budget) -> Res<bool> {
        if !self.closed || !self.nodes[0].bbox.includes(p) {
            return Ok(false);
        }
        if self.tris.len() > 256 {
            for dir in [
                V::new(0.983127, 0.413817, 0.659327).normalize(),
                V::new(-0.371249, 0.892311, 0.256891).normalize(),
            ] {
                if let Some(hit) = self.ray_parity(p, dir, stack, work)? {
                    return Ok(hit);
                }
            }
        }
        work.charge(self.tris.len())?;
        let mut sum = 0.;
        for t in &self.tris {
            let [a, b, c] = t.p.map(|x| (x - p).normalize_or_zero());
            sum += a.dot(b.cross(c)).atan2(1. + a.dot(b) + a.dot(c) + b.dot(c));
        }
        Ok(sum.abs() > std::f64::consts::PI)
    }

    fn encloses(&self, other: &Self, stack: &mut Vec<usize>, work: &mut Budget) -> Res<bool> {
        if !self.closed {
            return Ok(false);
        }
        for &seed in &other.seeds {
            if self.inside(seed, stack, work)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn pierce(a: V, b: V, [p, q, r]: [V; 3]) -> Option<V> {
    let (u, v, d) = (q - p, r - p, b - a);
    let h = d.cross(v);
    let det = u.dot(h);
    if det.abs() < 1e-14 * u.length() * h.length() || det == 0. {
        return None;
    }
    let s = a - p;
    let t = s.cross(u);
    let (x, y, z) = (s.dot(h) / det, d.dot(t) / det, v.dot(t) / det);
    (x >= 0. && y >= 0. && x + y <= 1. && (0.0..=1.).contains(&z)).then_some(a + z * d)
}

fn offer_pair(a: Tri, b: Tri, best: &mut Contact) {
    let faces = [a.face, b.face];
    for i in 0..3 {
        let (p, q) = (a.p[i], b.p[i]);
        if let Some(hit) =
            pierce(p, a.p[(i + 1) % 3], b.p).or_else(|| pierce(q, b.p[(i + 1) % 3], a.p))
        {
            best.offer(hit, hit, faces);
            return;
        }
        best.offer(p, closest(p, b.p), faces);
        best.offer(closest(q, a.p), q, faces);
    }
    // Vertex-to-face distances above include edge endpoints. Only interior
    // stationary points between skew edges remain.
    for i in 0..3 {
        let p = a.p[i];
        let u = a.p[(i + 1) % 3] - p;
        for j in 0..3 {
            let q = b.p[j];
            let v = b.p[(j + 1) % 3] - q;
            let n = u.cross(v);
            let det = n.length_squared();
            if det == 0. {
                continue;
            }
            let d = q - p;
            let (s, t) = (d.cross(v).dot(n) / det, d.cross(u).dot(n) / det);
            if (0.0..=1.).contains(&s) && (0.0..=1.).contains(&t) {
                best.offer(p + s * u, q + t * v, faces);
            }
        }
    }
}

struct CachedSolid {
    mesh: Weak<Mesh>,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
    solid: Solid,
}

#[derive(Default)]
pub(super) struct SolidCache {
    entries: HashMap<String, CachedSolid>,
    pair_stack: Vec<(usize, usize)>,
    node_stack: Vec<usize>,
}

impl SolidCache {
    fn ensure(&mut self, s: &Scene, name: &str) -> Res<()> {
        let o = s.get(name)?;
        let ptr = Arc::as_ptr(&o.mesh);
        let valid = self.entries.get(name).is_some_and(|c| {
            c.mesh.strong_count() > 0
                && c.mesh.as_ptr() == ptr
                && c.position == o.position
                && c.rotation == o.rotation
                && c.scale == o.scale
        });
        if !valid {
            let solid = Solid::new(o)?;
            self.entries.insert(
                name.to_owned(),
                CachedSolid {
                    mesh: Arc::downgrade(&o.mesh),
                    position: o.position,
                    rotation: o.rotation,
                    scale: o.scale,
                    solid,
                },
            );
        }
        Ok(())
    }
}

pub(super) struct Pairs {
    a: Vec<String>,
    b: Vec<String>,
    pub max_poses: usize,
}
impl Pairs {
    pub fn new(s: &Scene, a: &str, b: &str, poses: usize) -> Res<Self> {
        Self::from_lists(s, s.select(a)?, s.select(b)?, poses)
    }
    pub fn from_lists(s: &Scene, a: Vec<String>, b: Vec<String>, poses: usize) -> Res<Self> {
        if a.len() * b.len() > 4096 || a.iter().any(|v| b.contains(v)) {
            return Err("need disjoint selections, up to 4096 pairs".into());
        }
        let tris = a
            .iter()
            .chain(&b)
            .map(|v| s.objects[v].tris())
            .sum::<usize>();
        if tris > 250_000 || tris * poses > 4_000_000 {
            return Err("contact selection exceeds 250k triangles or 4M sampled triangles".into());
        }
        Ok(Self {
            a,
            b,
            max_poses: (4_000_000 / tris.max(1)).min(4096),
        })
    }
    pub fn relative_speed(&self, mut speed: impl FnMut(&str) -> Res<f64>) -> Res<f64> {
        let mut result = 0.;
        for names in [&self.a, &self.b] {
            let mut maximum = 0f64;
            for name in names {
                maximum = maximum.max(speed(name)?);
            }
            result += maximum;
        }
        Ok(result)
    }
    pub fn nearest(&self, s: &Scene, work: &mut Budget) -> Res<Contact> {
        self.nearest_cached(s, &mut SolidCache::default(), work)
    }
    pub fn nearest_cached(
        &self,
        s: &Scene,
        cache: &mut SolidCache,
        work: &mut Budget,
    ) -> Res<Contact> {
        for name in self.a.iter().chain(&self.b) {
            cache.ensure(s, name)?;
        }
        let mut candidates = Vec::with_capacity(self.a.len() * self.b.len());
        for a in &self.a {
            let ba = cache.entries[a].solid.nodes[0].bbox;
            for b in &self.b {
                let d = ba.distance2(cache.entries[b].solid.nodes[0].bbox);
                candidates.push((d, a.as_str(), b.as_str()));
            }
        }
        candidates.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut best = None::<Contact>;
        for (distance, a, b) in candidates {
            if best.as_ref().is_some_and(|prev| distance >= prev.d2) {
                break;
            }
            let sa = &cache.entries[a].solid;
            let sb = &cache.entries[b].solid;
            let seed_d2 = best.as_ref().map_or(f64::INFINITY, |prev| prev.d2);
            let mut hit = Contact::new(a, b, seed_d2);
            sa.search(sb, &mut hit, &mut cache.pair_stack, work)?;
            if !hit.contact() && distance == 0. {
                work.charge(sa.tris.len() + sb.tris.len())?;
                hit.contained = sa.encloses(sb, &mut cache.node_stack, work)?
                    || sb.encloses(sa, &mut cache.node_stack, work)?;
            }
            if hit.contact() {
                return Ok(hit);
            }
            if best.as_ref().is_none_or(|prev| hit.d2 < prev.d2) {
                best = Some(hit);
            }
        }
        best.ok_or_else(|| "no contact candidates".into())
    }
}

pub(super) fn minimum(s: &Scene, v: Option<&&str>) -> Res<f64> {
    let n = length(s, v.copied().unwrap_or("0"))?;
    if n < 0. {
        return Err("expected nonnegative clearance".into());
    }
    Ok(n)
}

impl Scene {
    /// Shared flat-BVH + solid-angle mesh contact kernel used by rig strain sweeps.
    /// Returns `(gap_m, penetration_depth_m, crossing)`.
    pub(crate) fn mesh_contact(
        a: (&[Vec3], &[[u32; 3]]),
        b: (&[Vec3], &[[u32; 3]]),
        work: &mut usize,
    ) -> Res<(f64, f64, bool)> {
        let sa = Solid::from_raw(a.0, a.1)?;
        let sb = Solid::from_raw(b.0, b.1)?;
        let mut budget = Budget(*work);
        let mut pair_stack = Vec::with_capacity(64);
        let mut node_stack = Vec::with_capacity(64);
        let mut hit = Contact::new("", "", f64::INFINITY);
        sa.search(&sb, &mut hit, &mut pair_stack, &mut budget)?;
        let ba = sa.nodes[0].bbox;
        let bb = sb.nodes[0].bbox;
        let bbox_d2 = ba.distance2(bb);
        if bbox_d2 > 0. {
            *work = budget.0;
            let gap = hit.d2.sqrt();
            if !gap.is_finite() {
                return Err("nonfinite surface distance".into());
            }
            return Ok((gap, 0., false));
        }
        let (lo, hi) = (ba.lo.max(bb.lo), ba.hi.min(bb.hi));
        let mut depth = 0.0f64;
        let probe =
            |solid: &Solid, p: V, stack: &mut Vec<usize>, budget: &mut Budget| -> Res<f64> {
                if !solid.closed || !solid.nodes[0].bbox.includes(p) {
                    return Ok(0.);
                }
                let (d2, _) = solid.nearest_with_stack(p, stack, budget)?;
                let d = d2.sqrt();
                if !d.is_finite() {
                    return Err("nonfinite surface distance".into());
                }
                if d < 1e-10 {
                    return Ok(0.);
                }
                Ok(if solid.inside(p, stack, budget)? {
                    d
                } else {
                    0.
                })
            };
        let mut witness = 0.0f64;
        if lo.cmplt(hi).all() {
            let center = (lo + hi) * 0.5;
            let da = probe(&sa, center, &mut node_stack, &mut budget)?;
            let db = if da > 0. {
                probe(&sb, center, &mut node_stack, &mut budget)?
            } else {
                0.
            };
            witness = da.min(db);
        }
        let mut hits = Vec::new();
        for ((points, faces), other) in [(a, &sb), (b, &sa)] {
            if !other.closed {
                continue;
            }
            let mut seen_verts = HashSet::new();
            for p in points {
                let v = p.as_dvec3();
                if v.cmpge(lo).all()
                    && v.cmple(hi).all()
                    && seen_verts.insert(surface::key(p.to_array()))
                {
                    depth = depth.max(probe(other, v, &mut node_stack, &mut budget)?);
                }
            }
            let mut seen_edges = HashSet::new();
            for face in faces {
                let tri = face.map(|i| points[i as usize].as_dvec3());
                let tlo = tri[0].min(tri[1]).min(tri[2]);
                let thi = tri[0].max(tri[1]).max(tri[2]);
                if !(Bounds { lo: tlo, hi: thi }).overlaps(lo, hi) {
                    continue;
                }
                let centroid = (tri[0] + tri[1] + tri[2]) / 3.;
                if centroid.cmpge(lo).all() && centroid.cmple(hi).all() {
                    depth = depth.max(probe(other, centroid, &mut node_stack, &mut budget)?);
                }
                for k in 0..3 {
                    let (ia, ib) = (face[k], face[(k + 1) % 3]);
                    let key = if ia <= ib { (ia, ib) } else { (ib, ia) };
                    if !seen_edges.insert(key) {
                        continue;
                    }
                    let (pa, pb) = (tri[k], tri[(k + 1) % 3]);
                    let elo = pa.min(pb);
                    let ehi = pa.max(pb);
                    if !(Bounds { lo: elo, hi: ehi }).overlaps(lo, hi) {
                        continue;
                    }
                    other.segment_hits(pa, pb - pa, &mut hits, &mut node_stack, &mut budget)?;
                    if !hits.is_empty() {
                        hit.d2 = 0.;
                        hits.extend([0., 1.]);
                        hits.sort_by(f64::total_cmp);
                        for ts in hits.windows(2) {
                            if ts[1] - ts[0] < 1e-10 {
                                continue;
                            }
                            let mid = pa.lerp(pb, (ts[0] + ts[1]) * 0.5);
                            depth = depth.max(probe(other, mid, &mut node_stack, &mut budget)?);
                        }
                    }
                }
            }
        }
        if witness > 0. {
            hit.d2 = 0.;
            depth = depth.max(witness);
        }
        *work = budget.0;
        let crossing = depth > 1e-9;
        let gap = if crossing || depth > 0. {
            0.
        } else {
            hit.d2.sqrt()
        };
        if !gap.is_finite() {
            return Err("nonfinite surface distance".into());
        }
        Ok((gap, depth, crossing))
    }
}
