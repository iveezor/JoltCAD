//! The editable mesh stores loops of face corners. Half-edge handles name the
//! face, boundary and corner, with successors implicit in that boundary.
//! Vertex/face IDs are monotone. An undirected edge is its ordered vertex pair.
use super::*;
use glam::DVec2;

pub(super) type Edge = (usize, usize);
pub(super) type Loop = Vec<Corner>;
pub(super) type FaceSet = BTreeSet<usize>;
pub(super) type EdgeSet = BTreeSet<Edge>;
pub(super) const MAX_CORNERS: usize = 524_288;
pub(super) const MAX_LOOP: usize = 2048;

pub(super) fn edge(a: usize, b: usize) -> Edge {
    (a.min(b), a.max(b))
}
pub(super) fn label((a, b): Edge) -> String {
    format!("e{a}-{b}")
}
pub(super) fn pairs(r: &[Corner]) -> impl Iterator<Item = (Corner, Corner)> + '_ {
    r.iter().copied().zip(r.iter().copied().cycle().skip(1))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Corner {
    pub v: usize,
    pub uv: Vec2,
    pub custom: bool,
    pub normal: Vec3, // ZERO means use face normal
    pub color: Vec3,
    pub mask: f32,
    pub weights: Vec4,
}
impl Corner {
    pub fn new(v: usize) -> Self {
        Self {
            v,
            custom: false,
            uv: Vec2::ZERO,
            normal: Vec3::ZERO,
            color: Vec3::ONE,
            mask: 0.,
            weights: Vec4::X,
        }
    }
    pub fn at(mut self, v: usize) -> Self {
        self.v = v;
        self
    }
    pub fn blend(iter: impl Iterator<Item = (Self, f32)>, v: usize) -> Self {
        let mut c = Self {
            color: Vec3::ZERO,
            weights: Vec4::ZERO,
            ..Self::new(v)
        };
        let mut white = true;
        let mut unit = true;
        for (p, w) in iter {
            white &= p.color == Vec3::ONE;
            unit &= p.weights == Vec4::X;
            c.uv += p.uv * w;
            c.normal += p.normal * w;
            c.color += p.color * w;
            c.mask += p.mask * w;
            c.weights += p.weights * w;
        }
        c.normal = c.normal.normalize_or_zero();
        if white {
            c.color = Vec3::ONE;
        } else {
            c.color = c.color.clamp(Vec3::ZERO, Vec3::ONE);
        }
        if unit {
            c.weights = Vec4::X;
        } else if c.weights.element_sum() > 0. {
            c.weights /= c.weights.element_sum();
        }
        c
    }
    pub fn mix(self, b: Self, t: f32, v: usize) -> Self {
        Self::blend([(self, 1. - t), (b, t)].into_iter(), v)
    }
    pub fn average(r: &[Self], v: usize) -> Self {
        Self::blend(r.iter().map(|&p| (p, 1. / r.len() as f32)), v)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Face {
    pub loops: Vec<Loop>,
    pub slot: String,
    pub owner: String,
    pub strength: f32,
    pub source: Option<usize>,
}
impl Face {
    pub fn single(r: Loop) -> Self {
        Self {
            loops: vec![r],
            strength: 1.,
            ..Self::default()
        }
    }
    pub fn corners(&self) -> impl Iterator<Item = &Corner> {
        self.loops.iter().flatten()
    }
    pub fn edges(&self) -> impl Iterator<Item = Edge> + '_ {
        self.loops
            .iter()
            .flat_map(|r| pairs(r).map(|(a, b)| edge(a.v, b.v)))
    }
    pub fn area(&self, p: &[Vec3]) -> Vec3 {
        let o = p[self.loops[0][0].v].as_dvec3();
        self.loops
            .iter()
            .flat_map(|r| pairs(r))
            .map(|(a, b)| (p[a.v].as_dvec3() - o).cross(p[b.v].as_dvec3() - o))
            .sum::<glam::DVec3>()
            .as_vec3()
            * 0.5
    }
    pub fn n(&self, p: &[Vec3]) -> Vec3 {
        self.area(p).normalize_or_zero()
    }
    pub fn project(&mut self, p: &[Vec3]) {
        let n = self.n(p);
        if n == Vec3::ZERO {
            return;
        }
        let u = n.any_orthonormal_vector();
        let v = u.cross(n);
        let base = p[self.loops[0][0].v];
        for c in self.loops.iter_mut().flatten() {
            let q = p[c.v] - base;
            c.uv = Vec2::new(q.dot(u), q.dot(v));
        }
    }
    pub fn mapped(mut self, p: &[Vec3]) -> Self {
        self.project(p);
        self
    }
    pub fn generated(&self, r: Loop, owner: &str, p: &[Vec3]) -> Self {
        Self {
            loops: vec![r],
            owner: owner.into(),
            slot: self.slot.clone(),
            source: self.source,
            strength: self.strength,
        }
        .mapped(p)
    }
    pub fn remap(&mut self, mut map: impl FnMut(Corner) -> Corner) {
        for c in self.loops.iter_mut().flatten() {
            *c = map(*c);
        }
    }
    pub fn flip(&mut self) {
        for r in &mut self.loops {
            r.reverse();
            for c in r {
                c.normal = -c.normal;
            }
        }
    }
    pub fn triangulate(&self, p: &[Vec3]) -> Res<Vec<[usize; 3]>> {
        if self.loops.is_empty() || self.loops.iter().any(|r| r.len() < 3) {
            return Err("each boundary needs three corners".into());
        }
        let n = self.n(p);
        if n == Vec3::ZERO || !n.is_finite() {
            return Err("zero-area polygon".into());
        }
        let len = self.corners().count();
        if len == 3 {
            return Ok(vec![[0, 1, 2]]);
        }
        if len > MAX_LOOP {
            return Err(format!("polygon exceeds {MAX_LOOP} corners"));
        }
        // Dropping the dominant component preserves collinearity on axis-aligned
        // faces. For quads, keep the original diagonal when it is admissible.
        let axis = n.abs().max_position();
        let uv: Vec<Vec2> = self
            .corners()
            .map(|c| {
                let v = p[c.v];
                Vec2::new(v[(axis + 1) % 3], v[(axis + 2) % 3] * n[axis].signum())
            })
            .collect();
        let orient = |a: usize, b: usize, c: usize| {
            let (p, q, r): (DVec2, DVec2, DVec2) = (uv[a].into(), uv[b].into(), uv[c].into());
            (q - p).perp_dot(r - p)
        };
        if len == 4 {
            for tr in [[[0, 1, 2], [0, 2, 3]], [[1, 2, 3], [1, 3, 0]]] {
                if tr.iter().all(|&[a, b, c]| orient(a, b, c) > 0.) {
                    return Ok(tr.to_vec());
                }
            }
            return Err("collapsed or folded quad".into());
        }
        let mut start = 0;
        let mut borders = Vec::with_capacity(len);
        for r in &self.loops {
            let end = start + r.len();
            let area: f64 = (start + 1..end - 1).map(|i| orient(start, i, i + 1)).sum();
            if (start == 0 && area <= 0.) || (start != 0 && area >= 0.) {
                return Err("hole must wind opposite the exterior".into());
            }
            borders.extend((start..end).map(|i| [i, if i + 1 == end { start } else { i + 1 }]));
            start = end;
        }
        let triangles = crate::surface::cdt_triangulate(&uv, &borders, &[], MAX_LOOP * 2)?;
        if triangles.len() != len + 2 * (self.loops.len() - 1) - 2 {
            return Err("uncontained hole or incomplete polygon".into());
        }
        Ok(triangles)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mark {
    pub crease: f32,
    pub sharp: bool,
    pub weight: f32,
}
impl Mark {
    pub fn is_empty(self) -> bool {
        !self.sharp && self.crease == 0. && self.weight == 0.
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Half {
    pub f: usize,
    pub l: usize,
    pub i: usize,
    pub a: usize,
    pub b: usize,
}
#[derive(Clone, Debug, Default)]
pub(super) struct Cage {
    pub p: Vec<Vec3>,
    pub faces: BTreeMap<usize, Face>,
    pub adj: BTreeMap<Edge, Vec<Half>>,
    pub marks: BTreeMap<Edge, Mark>,
    pub corners: BTreeMap<usize, f32>,
    pub sheet: bool,
    pub next: usize,
    pub loose: FaceSet,
    pub corner_count: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Output {
    pub display: std::sync::OnceLock<Vec<(Arc<Mesh>, std::ops::Range<usize>)>>,
    pub mesh: Arc<Mesh>,
    // Sorted material runs with ranges in the index stream.
    pub slots: Vec<(String, std::ops::Range<usize>)>,
    pub faces: Vec<usize>,
    pub tags: Option<Arc<Vec<Corner>>>,
    pub sheet: bool,
}
impl Cage {
    pub fn add(&mut self, mut f: Face) -> usize {
        let k = self.next;
        self.next += 1;
        if f.source.is_none() {
            f.source = Some(k);
        }
        self.faces.insert(k, f);
        k
    }
    pub fn vertex(&mut self, p: Vec3) -> usize {
        let v = self.p.len();
        self.p.push(p);
        v
    }
    pub fn rebuild(&mut self) -> Res<()> {
        let count = self
            .faces
            .values()
            .flat_map(|f| &f.loops)
            .map(Vec::len)
            .sum::<usize>();
        self.corner_count = count;
        if count > MAX_CORNERS || self.p.len() > MAX_CORNERS || self.faces.is_empty() {
            return Err(format!(
                "cage needs faces and at most {MAX_CORNERS} corners or vertices"
            ));
        }
        if let Some(i) = self
            .p
            .iter()
            .position(|p| !p.is_finite() || p.abs().max_element() > 1e6)
        {
            return Err(format!("v{i} outside ±1e6"));
        }
        self.adj.clear();
        for (&f, face) in &self.faces {
            if face.loops.is_empty() {
                return Err(format!("empty f{f}"));
            }
            let mut used = BTreeSet::new();
            for (l, r) in face.loops.iter().enumerate() {
                if r.len() < 3 || r.len() > MAX_LOOP {
                    return Err(format!("f{f} loop must contain 3..{MAX_LOOP} corners"));
                }
                for (i, (a, b)) in pairs(r).enumerate() {
                    if a.v >= self.p.len() || !used.insert(a.v) {
                        return Err(format!("missing or repeated v{} on f{f}", a.v));
                    }
                    if !a.uv.is_finite()
                        || a.uv.abs().max_element() > 1e8
                        || !a.normal.is_finite()
                        || !a.color.is_finite()
                        || !a.mask.is_finite()
                        || !a.weights.is_finite()
                    {
                        return Err(format!("invalid corner v{} on f{f}", a.v));
                    }
                    self.adj.entry(edge(a.v, b.v)).or_default().push(Half {
                        f,
                        l,
                        i,
                        a: a.v,
                        b: b.v,
                    });
                }
            }
        }
        self.marks
            .retain(|k, m| !m.is_empty() && self.adj.contains_key(k));
        self.corners.retain(|_, w| *w > 0.);
        Ok(())
    }
    pub fn live_mask(&self) -> Vec<bool> {
        let mut live = vec![false; self.p.len()];
        for &(a, b) in self.adj.keys() {
            live[a] = true;
            live[b] = true;
        }
        for &v in &self.loose {
            if v < live.len() {
                live[v] = true;
            }
        }
        live
    }
    pub fn live_vertex_count(&self) -> usize {
        self.live_mask().into_iter().filter(|&x| x).count()
    }
    pub fn live_vertices(&self) -> FaceSet {
        self.live_mask()
            .into_iter()
            .enumerate()
            .filter_map(|(v, ok)| ok.then_some(v))
            .collect()
    }
    pub fn vertex_lookup(&self) -> HashMap<[u32; 3], usize> {
        let live = self.live_mask();
        let mut map = HashMap::with_capacity(live.len());
        for (v, &ok) in live.iter().enumerate() {
            if ok {
                map.insert(surface::key(self.p[v].into()), v);
            }
        }
        map
    }
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut lo = Vec3::INFINITY;
        let mut hi = Vec3::NEG_INFINITY;
        let mut any = false;
        for (v, &ok) in self.live_mask().iter().enumerate() {
            if ok {
                lo = lo.min(self.p[v]);
                hi = hi.max(self.p[v]);
                any = true;
            }
        }
        any.then_some((lo, hi))
    }
    pub fn dihedral(&self, x: Half, y: Half, ns: &BTreeMap<usize, Vec3>) -> f32 {
        let axis = (self.p[x.b] - self.p[x.a]).normalize_or_zero();
        let (a, b) = (ns[&x.f], ns[&y.f]);
        a.cross(b).dot(axis).atan2(a.dot(b))
    }
    pub fn has_open_edges(&self) -> bool {
        self.adj.values().any(|h| h.len() == 1)
    }
    pub fn finish_edit(&mut self) -> Res<()> {
        self.rebuild()?;
        if self.sheet && !self.has_open_edges() {
            self.sheet = false;
            repair::volume_check(self)?;
        }
        self.check()
    }
    // Each oriented manifold vertex has one fan. Starting on its outgoing
    // boundary edge (if any) and crossing predecessor edges visits every face
    // exactly once. Edge multiplicity alone cannot detect pinched shells.
    pub fn disconnected_fans(&self) -> Vec<usize> {
        let mut starts = vec![usize::MAX; self.p.len()];
        let mut counts = vec![0usize; self.p.len()];
        let mut skip = vec![false; self.p.len()];
        for (&(a, b), sides) in &self.adj {
            if sides.len() > 2 || matches!(sides.as_slice(), [x, y] if x.a != y.b) {
                skip[a] = true;
                skip[b] = true;
                continue;
            }
            for h in sides {
                if starts[h.a] == usize::MAX || sides.len() == 1 {
                    starts[h.a] = h.b;
                }
                counts[h.a] += 1;
            }
        }
        let mut bad = Vec::new();
        for (v, &start) in starts.iter().enumerate() {
            if start == usize::MAX || skip[v] {
                continue;
            }
            let mut dest = start;
            let mut visited = 0;
            while visited < counts[v] {
                let Some(h) = self.adj[&edge(v, dest)].iter().find(|h| h.a == v) else {
                    break;
                };
                visited += 1;
                let row = &self.faces[&h.f].loops[h.l];
                dest = row[(h.i + row.len() - 1) % row.len()].v;
                if dest == start {
                    break;
                }
            }
            if visited != counts[v] {
                bad.push(v);
            }
        }
        bad
    }
    pub fn check(&self) -> Res<()> {
        for (&e, h) in &self.adj {
            match h.as_slice() {
                [x, y] if x.a == y.b => (),
                [_] if self.sheet => (),
                _ => {
                    return Err(format!(
                        "{} on {:?} is open, nonmanifold or inconsistently wound",
                        label(e),
                        h.iter().take(8).map(|s| s.f).collect::<Vec<_>>()
                    ));
                }
            }
        }
        if let Some(v) = self.disconnected_fans().first() {
            return Err(format!(
                "nonmanifold_vertex v{v} has disconnected face fans"
            ));
        }
        let mut seen = vec![false; self.p.len()];
        for &(a, b) in self.adj.keys() {
            seen[a] = true;
            seen[b] = true;
        }
        let mut positions = HashMap::with_capacity(self.p.len());
        for (v, &ok) in seen.iter().enumerate() {
            if !ok {
                continue;
            }
            if let Some(old) = positions.insert(surface::key(self.p[v].into()), v) {
                return Err(format!(
                    "coincident v{old} v{v}, use a shared vertex with independent corners"
                ));
            }
        }
        Ok(())
    }
    pub fn directed(&self, h: Half) -> (Corner, Corner) {
        let r = &self.faces[&h.f].loops[h.l];
        (r[h.i], r[(h.i + 1) % r.len()])
    }
    pub fn normals(&self) -> BTreeMap<usize, Vec3> {
        self.faces
            .iter()
            .map(|(&f, face)| (f, face.n(&self.p)))
            .collect()
    }
    pub fn incident(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut result = BTreeMap::<usize, Vec<usize>>::new();
        for &(a, b) in self.adj.keys() {
            result.entry(a).or_default().push(b);
            result.entry(b).or_default().push(a);
        }
        result
    }
    pub fn render(&self) -> Res<Output> {
        let cap = self.corner_count;
        let tagged = self.faces.values().any(|f| {
            f.corners()
                .any(|c| c.color != Vec3::ONE || c.mask != 0. || c.weights != Vec4::X)
        });
        let mut m = Mesh {
            positions: Vec::with_capacity(cap),
            normals: Vec::with_capacity(cap),
            uvs: Vec::with_capacity(cap),
            indices: Vec::with_capacity(cap * 3),
        };
        let mut faces = Vec::with_capacity(cap);
        let mut slots: Vec<(String, std::ops::Range<usize>)> = vec![];
        let mut tags = Vec::with_capacity(if tagged { cap } else { 0 });
        let mut order: Vec<_> = self.faces.iter().collect();
        order.sort_by(|(_, a), (_, b)| a.slot.cmp(&b.slot));
        for (&k, f) in order {
            let triangles = f.triangulate(&self.p).map_err(|e| format!("f{k}: {e}"))?;
            let n = f.n(&self.p);
            let start = m.positions.len() as u32;
            for c in f.corners() {
                m.positions.push(self.p[c.v].into());
                m.uvs.push(c.uv.into());
                m.normals
                    .push(if c.normal == Vec3::ZERO { n } else { c.normal }.into());
                if tagged {
                    tags.push(*c);
                }
            }
            if slots.last().is_none_or(|(s, _)| s != &f.slot) {
                let i = m.indices.len();
                slots.push((f.slot.clone(), i..i));
            }
            for ids in triangles {
                let ids = ids.map(|i| start + i as u32);
                let [a, b, c] = ids.map(|i| Vec3::from(m.positions[i as usize]));
                let [u, v, w] = ids.map(|i| Vec2::from(m.uvs[i as usize]));
                let area = (b - a).cross(c - a);
                if !area.is_finite() || area.length_squared() == 0. || area.dot(n) <= 0. {
                    return Err(format!("collapsed or folded triangle on f{k}"));
                }
                if (v - u).perp_dot(w - u) == 0. {
                    return Err(format!("collapsed UV on f{k}"));
                }
                m.indices.extend(ids);
                faces.push(k);
            }
            slots.last_mut().unwrap().1.end = m.indices.len();
        }
        Ok(Output {
            display: Default::default(),
            mesh: Arc::new(m),
            slots,
            faces,
            tags: tagged.then(|| Arc::new(tags)),
            sheet: self.sheet,
        })
    }
    pub fn from_mesh(m: &Mesh, mode: &str) -> Res<Self> {
        if m.indices.len() > MAX_CORNERS {
            return Err(format!("cage import exceeds {MAX_CORNERS} indexed corners"));
        }
        let mut out = Cage::default();
        let mut cache = HashMap::new();
        for t in m.indices.as_chunks::<3>().0 {
            let corners = t
                .iter()
                .map(|&i| {
                    let i = i as usize;
                    let p = m.positions[i];
                    let v = *cache
                        .entry(surface::key(p))
                        .or_insert_with(|| out.vertex(p.into()));
                    Corner {
                        uv: m.uvs[i].into(),
                        normal: m.normals[i].into(),
                        ..Corner::new(v)
                    }
                })
                .collect();
            out.add(Face::single(corners));
        }
        out.rebuild()?;
        if mode != "triangles" {
            out.join_planes(mode == "quads", true)?;
        }
        out.unfold();
        for (&e, h) in &out.adj {
            if let [a, b] = h[..] {
                let ((p, q), (s, r)) = (out.directed(a), out.directed(b));
                if p.normal.distance_squared(r.normal) > 1e-8
                    || q.normal.distance_squared(s.normal) > 1e-8
                {
                    out.marks.insert(
                        e,
                        Mark {
                            sharp: true,
                            ..Mark::default()
                        },
                    );
                }
            }
        }
        Ok(out)
    }
    /// Lay faces out again where a sliver lost its place in the texture.
    pub fn unfold(&mut self) {
        let p = &self.p;
        for f in self.faces.values_mut() {
            let uvs: Vec<_> = f.corners().map(|c| c.uv).collect();
            let lost = |t: &[usize; 3]| {
                let [u, v, w] = t.map(|i| uvs[i]);
                (v - u).perp_dot(w - u) == 0.
            };
            if f.triangulate(p).is_ok_and(|t| t.iter().any(lost)) {
                let (n, base) = (f.n(p), p[f.loops[0][0].v]);
                f.remap(|c| Corner {
                    uv: surface::along(n, p[c.v] - base),
                    ..c
                });
            }
        }
    }
    // Collapse only internal tessellation. UV islands, color breaks, normal
    // splits, handles in the interior and mapped slots are never discarded.
    pub fn join_planes(&mut self, quads: bool, compact: bool) -> Res<()> {
        let ns = self.normals();
        let mut links = BTreeMap::<usize, Vec<(usize, f32)>>::new();
        for (&(a, b), h) in &self.adj {
            let [x, y] = h[..] else { continue };
            let (fa, fb) = (&self.faces[&x.f], &self.faces[&y.f]);
            if (!compact && fa.source != fb.source)
                || x.a != y.b
                || fa.slot != fb.slot
                || fa.owner != fb.owner
                || self.marks.get(&(a, b)).is_some_and(|m| !m.is_empty())
            {
                continue;
            }
            let ((p, q), (s, r)) = (self.directed(x), self.directed(y));
            let compatible = |a: Corner, b: Corner| {
                a.uv.distance_squared(b.uv) < 1e-12
                    && a.normal.distance_squared(b.normal) < 1e-8
                    && a.color.distance_squared(b.color) < 1e-10
                    && (a.mask - b.mask).abs() < 1e-6
                    && a.weights.distance_squared(b.weights) < 1e-10
            };
            if !compatible(p, r)
                || !compatible(q, s)
                || ns[&x.f].distance_squared(ns[&y.f]) > if quads { 0.35 } else { 1e-9 }
            {
                continue;
            }
            let d = self.p[a].distance_squared(self.p[b]);
            links.entry(x.f).or_default().push((y.f, d));
            links.entry(y.f).or_default().push((x.f, d));
        }
        let mut seen = FaceSet::new();
        let mut result = BTreeMap::new();
        let mut changed = false;
        for &k in self.faces.keys() {
            if seen.contains(&k) {
                continue;
            }
            let mut group = FaceSet::from([k]);
            let mut todo = vec![k];
            while let Some(i) = todo.pop() {
                if let Some(list) = links.get(&i) {
                    if quads {
                        if let Some(&(j, _)) = list
                            .iter()
                            .filter(|(j, _)| !seen.contains(j))
                            .max_by(|a, b| a.1.total_cmp(&b.1))
                        {
                            group.insert(j);
                        }
                        break;
                    }
                    for &(j, _) in list {
                        if !seen.contains(&j) && group.insert(j) {
                            todo.push(j);
                        }
                    }
                }
            }
            seen.extend(&group);
            let merged = if group.len() > 1 {
                self.join_group(&group).ok()
            } else {
                None
            };
            if let Some(face) = merged {
                changed = true;
                result.insert(k, face);
            } else {
                for j in group {
                    result.insert(j, self.faces[&j].clone());
                }
            }
        }
        if compact {
            self.next = result.len();
            result = result
                .into_values()
                .enumerate()
                .map(|(k, mut f)| {
                    f.source = Some(k);
                    (k, f)
                })
                .collect();
        } else if !changed {
            return Ok(());
        }
        self.faces = result;
        self.rebuild()
    }
    pub fn join_group(&self, group: &FaceSet) -> Res<Face> {
        let mut face = self.faces[&group.first().copied().ok_or("empty group")?].clone();
        let mut arcs = BTreeMap::new();
        let mut used = FaceSet::new();
        for i in group {
            for r in &self.faces[i].loops {
                for (a, b) in pairs(r) {
                    used.insert(a.v);
                    let h = &self.adj[&edge(a.v, b.v)];
                    if (h.len() != 2 || !h.iter().all(|x| group.contains(&x.f)))
                        && arcs.insert(a.v, (a, b.v)).is_some()
                    {
                        return Err(format!("branch at v{}", a.v));
                    }
                }
            }
        }
        if arcs.len() != used.len() || arcs.len() > MAX_LOOP {
            return Err("interior or excess vertices".into());
        }
        face.loops = trace(arcs)?;
        let n = self.faces[group.first().unwrap()].n(&self.p).as_dvec3();
        face.loops.sort_by(|a, b| {
            let area = |r: &Loop| {
                let o = self.p[r[0].v].as_dvec3();
                pairs(r)
                    .map(|(a, b)| {
                        (self.p[a.v].as_dvec3() - o)
                            .cross(self.p[b.v].as_dvec3() - o)
                            .dot(n)
                    })
                    .sum::<f64>()
            };
            area(b).total_cmp(&area(a))
        });
        face.triangulate(&self.p)?;
        Ok(face)
    }
}

pub(super) fn trace(mut arcs: BTreeMap<usize, (Corner, usize)>) -> Res<Vec<Loop>> {
    let mut loops = vec![];
    while let Some((&v, _)) = arcs.first_key_value() {
        let mut r = vec![];
        let mut k = v;
        loop {
            let (c, next) = arcs
                .remove(&k)
                .ok_or_else(|| format!("open boundary v{k}"))?;
            r.push(c);
            k = next;
            if k == v {
                break;
            }
        }
        if r.len() < 3 {
            return Err(format!("invalid loop v{v}"));
        }
        loops.push(r);
    }
    Ok(loops)
}
