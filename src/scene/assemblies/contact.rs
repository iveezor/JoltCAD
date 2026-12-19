//! Triangle distance with a balanced world-space hierarchy. AABB proximity is
//! only a lower bound. The leaf calculation includes piercing and coplanar edges.
use super::*;
use std::ops::Range;

// A bounded narrow phase also covers disconnected-component winding tests.
pub(super) struct Budget(usize);
impl Default for Budget {
    fn default() -> Self {
        Self(6_000_000)
    }
}
impl Budget {
    pub fn charge(&mut self, cost: usize) -> Res<()> {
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
    fn new(a: &str, b: &str) -> Self {
        Self {
            a: a.into(),
            b: b.into(),
            pa: V::ZERO,
            pb: V::ZERO,
            faces: [0; 2],
            d2: f64::INFINITY,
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
}

struct Node {
    bbox: Bounds,
    range: Range<usize>,
    children: Option<[usize; 2]>,
}
#[derive(Clone, Copy)]
struct Tri {
    p: [V; 3],
    face: usize,
}
pub(super) struct Solid {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
}

impl Solid {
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
            tris.push(Tri { p, face });
        }
        let mut tree = Self {
            tris,
            nodes: vec![],
        };
        tree.build(0..o.tris())?;
        Ok(tree)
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
            let center = |t: &Tri| t.p.iter().map(|p| p[axis]).sum::<f64>();
            self.tris[r.clone()].select_nth_unstable_by(mid, |a, b| {
                center(a).total_cmp(&center(b)).then(a.face.cmp(&b.face))
            });
            let children = [
                self.build(r.start..r.start + mid)?,
                self.build(r.start + mid..r.end)?,
            ];
            self.nodes[id].children = Some(children);
        }
        Ok(id)
    }

    pub fn nearest(&self, p: V, budget: &mut Budget) -> Res<V> {
        let mut best = (f64::INFINITY, V::ZERO);
        let mut stack = vec![0];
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
        Ok(best.1)
    }

    fn search(&self, b: &Self, best: &mut Contact, work: &mut Budget) -> Res<()> {
        let mut stack = vec![(0, 0)];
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
                            if best.d2 == 0. {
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

    // A nonzero winding number catches nested volumes without mistaking
    // bounding-box overlap for solid containment. Only used on closed solids.
    fn inside(&self, p: V, work: &mut Budget) -> Res<bool> {
        if !self.nodes[0].bbox.includes(p) {
            return Ok(false);
        }
        work.charge(self.tris.len())?;
        let mut sum = 0.;
        for t in &self.tris {
            let [a, b, c] = t.p.map(|x| (x - p).normalize_or_zero());
            sum += a.dot(b.cross(c)).atan2(1. + a.dot(b) + a.dot(c) + b.dot(c));
        }
        Ok(sum.abs() > std::f64::consts::PI)
    }

    fn encloses(&self, other: &Object, own: &Object, work: &mut Budget) -> Res<bool> {
        // After ruling out surface intersection, inside/outside is constant
        // on each connected component. Weld split UV/normal corners by position.
        if surface::audit(&own.mesh)[0] != 0 {
            return Ok(false);
        }
        let mut parent = (0..other.tris()).collect::<Vec<_>>();
        let mut by_point = HashMap::new();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        let faces = other.mesh.indices.as_chunks::<3>().0;
        for (i, tri) in faces.iter().enumerate() {
            if i.is_multiple_of(4096) {
                crate::operation::checkpoint()?;
            }
            for &idx in tri {
                let key = surface::key(other.mesh.positions[idx as usize]);
                if let Some(&k) = by_point.get(&key) {
                    let (a, b) = (root(&mut parent, k), root(&mut parent, i));
                    parent[b] = a;
                } else {
                    by_point.insert(key, i);
                }
            }
        }
        for (i, &j) in parent.iter().enumerate() {
            if i == j && self.inside(vertex(other, faces[i][0]), work)? {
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

pub(super) struct Pairs {
    a: Vec<String>,
    b: Vec<String>,
    pub max_poses: usize,
}
impl Pairs {
    pub fn new(s: &Scene, a: &str, b: &str, poses: usize) -> Res<Self> {
        let (a, b) = (s.select(a)?, s.select(b)?);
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
        let meshes = self
            .a
            .iter()
            .chain(&self.b)
            .map(|name| Ok((name, Solid::new(s.get(name)?)?)))
            .collect::<Res<BTreeMap<_, _>>>()?;
        let mut best = None::<Contact>;
        for a in &self.a {
            for b in &self.b {
                let (sa, sb) = (&meshes[a], &meshes[b]);
                let distance = sa.nodes[0].bbox.distance2(sb.nodes[0].bbox);
                if best.as_ref().is_some_and(|prev| distance >= prev.d2) {
                    continue;
                }
                let mut hit = Contact::new(a, b);
                sa.search(sb, &mut hit, work)?;
                if !hit.contact() && distance == 0. {
                    let (oa, ob) = (s.get(a)?, s.get(b)?);
                    work.charge(oa.tris() + ob.tris())?;
                    hit.contained = sa.encloses(ob, oa, work)? || sb.encloses(oa, ob, work)?;
                }
                if hit.contact() {
                    return Ok(hit);
                }
                if best.as_ref().is_none_or(|prev| hit.d2 < prev.d2) {
                    best = Some(hit);
                }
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
