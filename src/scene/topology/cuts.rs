//! Live CSG in target-local coordinates. Pass a value for every face corner
//! through the kernel. This keeps both sides of a seam distinct and gives
//! each emitted triangle an auditable source face even after tessellation.
use super::*;
use boolmesh::prelude::{Manifold, OpType, compute_boolean};
use glam::{DVec2, DVec3, DVec4, Mat3};
use std::sync::Weak;

#[derive(Clone, Debug)]
pub(super) struct Cut {
    pub feature: String,
    pub op: String,
    pub tool: String,
    pub slot: Option<String>,
    planar: bool,
    relative: Mat4,
    mesh: Weak<Mesh>,
    material: String,
}
impl Cut {
    pub fn parse(s: &Scene, target: &str, args: &[&str]) -> Res<Self> {
        let [feature, op, tool, opts @ ..] = args else {
            return Err("cutlive id feature union|difference|intersect cutter [slot=...] [map=planar|source]".into());
        };
        id(feature)?;
        s.get(tool)?;
        if *tool == target || s.linked.get(*tool).is_some_and(|t| t == target) {
            return Err(format!("cyclic cutter {target} -> {tool}"));
        }
        if !matches!(*op, "union" | "difference" | "intersect") {
            return Err("expected union, difference or intersect".into());
        }
        let mut parsed = crate::parse::Options::parse(opts, &["slot", "map"])?;
        let slot = parsed
            .take("slot")
            .map(|mat| -> Res<String> {
                s.mat(mat)?;
                Ok(mat.into())
            })
            .transpose()?;
        let planar = match parsed.take("map") {
            None | Some("source") => false,
            Some("planar") => true,
            Some(_) => return Err("map=source or planar".into()),
        };
        Ok(Self {
            feature: (*feature).into(),
            op: (*op).into(),
            tool: (*tool).into(),
            slot,
            planar,
            relative: Mat4::ZERO,
            mesh: Weak::new(),
            material: String::new(),
        })
    }
    fn frame(&self, s: &Scene, target: &str) -> Res<Mat4> {
        let a = object_matrix(s.get(target)?);
        let b = object_matrix(
            s.get(&self.tool)
                .map_err(|_| format!("{} still needs cutter {}", self.feature, self.tool))?,
        );
        let rel = a.inverse() * b;
        if !rel.is_finite() || rel.determinant() == 0. {
            return Err(format!("singular cutter {}", self.feature));
        }
        Ok(rel)
    }
    pub fn dirty(&self, s: &Scene, target: &str) -> Res<bool> {
        let relative = self.frame(s, target)?;
        let o = s.get(&self.tool)?;
        Ok(relative != self.relative
            || self
                .mesh
                .upgrade()
                .is_none_or(|m| !Arc::ptr_eq(&m, &o.mesh))
            || self.material != o.mat)
    }
    fn apply(&mut self, s: &Scene, target: &str, input: &Cage) -> Res<Cage> {
        self.relative = self.frame(s, target)?;
        let o = s.get(&self.tool)?;
        self.mesh = Arc::downgrade(&o.mesh);
        self.material = o.mat.clone();
        let tool_slot = authored_slot(s, &self.tool)?;
        let mut tool = if let Some(m) = model(s, &self.tool) {
            (*m.surface(tool_slot)?.0).clone()
        } else {
            Cage::from_mesh(&o.mesh, "planes")?
        };
        if tool.sheet || input.sheet {
            return Err("cutting needs closed operands".into());
        }
        let normal = Mat3::from_mat4(self.relative).inverse().transpose();
        for p in &mut tool.p {
            *p = self.relative.transform_point3(*p);
        }
        for f in tool.faces.values_mut() {
            if self.relative.determinant() < 0. {
                for r in &mut f.loops {
                    r.reverse();
                }
            }
            f.owner = self.feature.clone();
            if let Some(slot) = &self.slot {
                f.slot = slot.clone();
            } else if f.slot.is_empty() {
                f.slot = tool_slot.into();
            }
            for c in f.loops.iter_mut().flatten() {
                c.normal = (normal * c.normal).normalize_or_zero();
                if self.op == "difference" {
                    c.normal = -c.normal;
                }
            }
            if self.planar {
                f.project(&tool.p);
            }
        }
        tool.rebuild()?;
        tool.check()?;
        let (lo, hi) = input.bounds().ok_or("empty target cage")?;
        let (min, max) = tool.bounds().ok_or("empty cutter cage")?;
        let tolerance = ((hi - lo).max_element().max((max - min).max_element()) * 1e-6).max(1e-8);
        let overlap = hi.min(max) - lo.max(min);
        if overlap.min_element() >= -tolerance && overlap.min_element() <= tolerance {
            return Err(format!(
                "near-tangent bounds, offset cutter more than {tolerance:.8} m"
            ));
        }
        if self.op != "union" && overlap.min_element() < -tolerance {
            return Err("cutter misses target".into());
        }
        let op = match self.op.as_str() {
            "union" => OpType::Add,
            "difference" => OpType::Subtract,
            _ => OpType::Intersect,
        };
        let result = std::panic::catch_unwind(|| {
            let a = operand(input, false)?;
            let b = operand(&tool, true)?;
            compute_boolean(&a, &b, op)
        })
        .map_err(|_| "near-tangent or invalid boolean, separate the supports")??;
        if result.nf == 0 || result.nh > MAX_CORNERS || result.vals.len() != result.nh {
            return Err("empty, oversized or untraceable cut".into());
        }
        let mut out = Cage {
            p: input.p.clone(),
            ..Cage::default()
        };
        let mut vertices = input.vertex_lookup();
        let mut ids = vec![0; result.ps.len()];
        let mut order: Vec<_> = (0..ids.len()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (result.ps[a], result.ps[b]);
            a.x.total_cmp(&b.x)
                .then(a.y.total_cmp(&b.y))
                .then(a.z.total_cmp(&b.z))
        });
        let point = |i: usize| Vec3::from_array(result.ps[i].as_vec3().to_array());
        let corners: Vec<_> = result.hs.iter().map(|h| h.tail).collect();
        let ends = weld(&corners, &order, point, tolerance, |p| {
            vertices.contains_key(&surface::key(p.into()))
        });
        for i in order {
            if ends[i] != i {
                continue;
            }
            let p = point(i);
            ids[i] = *vertices
                .entry(surface::key(p.into()))
                .or_insert_with(|| out.vertex(p));
        }
        for i in 0..ids.len() {
            ids[i] = ids[ends[i]];
        }
        // Kernel arithmetic may renormalize untouched corners. Use the
        // original record wherever both the face and position survived.
        let exact: HashMap<_, _> = input
            .faces
            .iter()
            .flat_map(|(&k, f)| f.corners().map(move |&v| ((k, v.v), v)))
            .collect();
        let mut original = BTreeMap::new();
        for (i, t) in result.hs.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = [0, 1, 2].map(|k| ids[t[k].tail]);
            if a == b || b == c || c == a {
                continue;
            }
            let tags = &result.vals[3 * i..3 * i + 3];
            let origin = tags[0].origin;
            if origin == 0 || tags.iter().any(|v| v.origin != origin) {
                return Err(format!("ambiguous face provenance on triangle {i}"));
            }
            let k = origin.unsigned_abs() as usize - 1;
            let src = if origin > 0 {
                &input.faces[&k]
            } else {
                &tool.faces[&k]
            };
            let row = t
                .iter()
                .zip(tags)
                .map(|(h, v)| {
                    let id = ids[h.tail];
                    if origin > 0
                        && let Some(&c) = exact.get(&(k, id))
                    {
                        return c;
                    }
                    v.corner(id)
                })
                .collect();
            let mut f = Face::single(row);
            f.slot = src.slot.clone();
            f.owner = src.owner.clone();
            f.strength = src.strength;
            // Join kernel tessellation within a single input polygon only,
            // even when two local edits have the same ancestor face ID.
            f.source = Some(k * 2 + usize::from(origin < 0));
            let id = out.add(f);
            original.insert(id, origin);
        }
        out.rebuild()?;
        out.join_planes(false, false)?;
        preserve_marks(&mut out, &original, input, &tool, tolerance)?;
        let mut faces = BTreeMap::new();
        let mut next = input.next;
        for (i, mut f) in out.faces {
            let origin = original[&i];
            let k = origin.unsigned_abs() as usize - 1;
            let id = if origin > 0 && !faces.contains_key(&k) {
                k
            } else {
                let j = next;
                next += 1;
                j
            };
            f.source = if origin > 0 {
                input.faces[&k].source
            } else {
                Some(id)
            };
            faces.insert(id, f);
        }
        out.faces = faces;
        out.next = next;
        out.unfold();
        out.rebuild()?;
        let live = out.live_mask();
        for (&v, &w) in &input.corners {
            if w > 0. && live.get(v).copied().unwrap_or(false) {
                out.corners.insert(v, w);
            }
        }
        for (&v, &w) in &tool.corners {
            if w > 0.
                && let Some(&nv) = vertices.get(&surface::key(tool.p[v].into()))
                && live.get(nv).copied().unwrap_or(false)
            {
                out.corners
                    .entry(nv)
                    .and_modify(|cur| *cur = cur.max(w))
                    .or_insert(w);
            }
        }
        out.check()?;
        let short = out
            .adj
            .keys()
            .find(|&&(a, b)| out.p[a].distance(out.p[b]) < tolerance);
        if let Some(&e) = short {
            return Err(format!(
                "near-tangent cut creates {} below {tolerance:.8} m",
                label(e)
            ));
        }
        reject_overlap(&out.render()?)?;
        Ok(out)
    }
}

/// The point that stands for each one once edges too short to matter are
/// closed. Rims that pass within a hair of a corner leave such slivers.
/// Corners of the target stay where they are.
fn weld(
    corners: &[usize],
    order: &[usize],
    point: impl Fn(usize) -> Vec3,
    tolerance: f32,
    fixed: impl Fn(Vec3) -> bool,
) -> Vec<usize> {
    let mut to: Vec<usize> = (0..order.len()).collect();
    fn end(to: &[usize], mut i: usize) -> usize {
        while to[i] != i {
            i = to[i];
        }
        i
    }
    let mut short = false;
    for t in corners.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a < b && point(a).distance(point(b)) < tolerance * 1.5 {
                let (a, b) = (end(&to, a), end(&to, b));
                to[b] = a;
                short = true;
            }
        }
    }
    if !short {
        return to;
    }
    let all: Vec<_> = (0..to.len()).map(|i| end(&to, i)).collect();
    let mut chosen: BTreeMap<usize, (bool, usize)> = BTreeMap::new();
    for &i in order {
        let kept = fixed(point(i));
        let best = chosen.entry(all[i]).or_insert((kept, i));
        if kept && !best.0 {
            *best = (true, i);
        }
    }
    all.into_iter().map(|i| chosen[&i].1).collect()
}

// A cut may split a marked edge into several disjoint surviving pieces.
// First match its two incident face IDs, then require both endpoints to lie
// on the original support. This excludes the newly exposed cutter perimeter.
fn preserve_marks(
    out: &mut Cage,
    origins: &BTreeMap<usize, i64>,
    target: &Cage,
    tool: &Cage,
    tolerance: f32,
) -> Res<()> {
    let mut supports = BTreeMap::new();
    let key = |a: i64, b: i64| (a.min(b), a.max(b));
    for (mesh, sign) in [(target, 1i64), (tool, -1)] {
        for (&(a, b), &mark) in &mesh.marks {
            let Some([x, y]) = mesh.adj.get(&(a, b)).map(Vec::as_slice) else {
                continue;
            };
            let pair = key(sign * (x.f as i64 + 1), sign * (y.f as i64 + 1));
            supports
                .entry(pair)
                .or_insert_with(Vec::new)
                .push((mesh.p[a], mesh.p[b], mark));
        }
    }
    let mut comparisons = 0usize;
    for (&e, h) in &out.adj {
        let [x, y] = h[..] else {
            continue;
        };
        let Some(candidates) = supports.get(&key(origins[&x.f], origins[&y.f])) else {
            continue;
        };
        for &(a, b, mark) in candidates {
            comparisons += 1;
            if comparisons > 4_000_000 {
                return Err("too many overlapping marked supports in a cut".into());
            }
            if comparisons.trailing_zeros() >= 12 {
                crate::operation::checkpoint()?;
            }
            let len2 = (b - a).length_squared();
            if len2 <= 0. {
                continue;
            }
            let on_support = |v: usize| {
                let t = (out.p[v] - a).dot(b - a) / len2;
                out.p[v].distance(a.lerp(b, t.clamp(0., 1.))) <= tolerance
            };
            if on_support(e.0) && on_support(e.1) {
                out.marks.insert(e, mark);
                break;
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct Tag {
    // Positive on target, negative on cutter. The scalar interpolation
    // operators intentionally leave this categorical field unscaled.
    origin: i64,
    uv: DVec2,
    n: DVec3,
    custom: f64,
    color: DVec3,
    mask: f64,
    weights: DVec4,
}
impl Tag {
    fn corner(self, v: usize) -> Corner {
        let mut weights = self.weights.as_vec4().max(Vec4::ZERO);
        if weights.element_sum() > 0. {
            weights /= weights.element_sum();
        }
        Corner {
            v,
            custom: self.custom > 0.,
            uv: self.uv.as_vec2(),
            normal: self.n.as_vec3().normalize_or_zero(),
            color: self.color.as_vec3().clamp(Vec3::ZERO, Vec3::ONE),
            mask: self.mask.clamp(0., 1.) as f32,
            weights,
        }
    }
}
impl std::ops::Mul<f64> for Tag {
    type Output = Self;
    fn mul(self, x: f64) -> Self {
        Self {
            origin: self.origin,
            uv: self.uv * x,
            n: self.n * x,
            custom: self.custom * x,
            color: self.color * x,
            mask: self.mask * x,
            weights: self.weights * x,
        }
    }
}
impl std::ops::Add for Tag {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self {
            origin: if self.origin == b.origin {
                self.origin
            } else {
                0
            },
            uv: self.uv + b.uv,
            n: self.n + b.n,
            custom: self.custom + b.custom,
            color: self.color + b.color,
            mask: self.mask + b.mask,
            weights: self.weights + b.weights,
        }
    }
}
fn operand(c: &Cage, tool: bool) -> Res<Manifold<Tag>> {
    let mut indices = vec![];
    let mut tags = vec![];
    let mut points = vec![];
    for (&i, f) in &c.faces {
        let corners: Vec<_> = f.corners().collect();
        for t in f.triangulate(&c.p)? {
            if indices.len() >= 60_000 {
                return Err("boolean operand exceeds 20k triangles".into());
            }
            for j in t {
                let v = corners[j];
                indices.push(indices.len());
                points.extend(
                    c.p[v.v]
                        .to_array()
                        .map(|x| if x == 0. { 0. } else { x as f64 }),
                );
                tags.push(Tag {
                    origin: (i as i64 + 1) * if tool { -1 } else { 1 },
                    uv: v.uv.as_dvec2(),
                    n: v.normal.as_dvec3(),
                    custom: f64::from(v.custom),
                    color: v.color.as_dvec3(),
                    mask: v.mask as f64,
                    weights: v.weights.as_dvec4(),
                });
            }
        }
    }
    Manifold::new_with_values(&points, &indices, &tags)
}

impl Model {
    pub fn recut(&mut self, s: &Scene, name: &str) -> Res<()> {
        let Some(input) = &self.input else {
            return Ok(());
        };
        let mut c = input.clone();
        for cut in &mut self.cuts {
            c = Arc::new(
                cut.apply(s, name, &c)
                    .map_err(|err| format!("{name}.{} cutter {}: {err}", cut.feature, cut.tool))?,
            );
        }
        self.base = c;
        if self.cuts.is_empty() {
            self.input = None;
        }
        Ok(())
    }
    pub fn cut_edit(&mut self, s: &Scene, name: &str, op: &str, args: &[&str]) -> Res<()> {
        match (op, args) {
            ("cutlive", args) => {
                let cut = Cut::parse(s, name, args)?;
                if self.cuts.len() >= 32 || self.cuts.iter().any(|x| x.feature == cut.feature) {
                    return Err("use new cut feature name, maximum 32 per target".into());
                }
                let mut stack = vec![cut.tool.as_str()];
                let mut visited = HashSet::new();
                while let Some(k) = stack.pop() {
                    let k = s.linked.get(k).map_or(k, String::as_str);
                    if k == name {
                        return Err(format!("cyclic live cut {name} -> {}", cut.tool));
                    }
                    if visited.insert(k)
                        && let Some(m) = model(s, k)
                    {
                        stack.extend(m.cuts.iter().map(|x| x.tool.as_str()));
                    }
                }
                if self.input.is_none() {
                    self.input = Some(self.base.clone());
                }
                self.cuts.push(cut);
            }
            ("cutstack", ["apply"]) if !self.cuts.is_empty() => {
                self.cuts.clear();
                self.input = None;
                return Ok(());
            }
            ("cutstack", [feature, action]) => {
                let i = self
                    .cuts
                    .iter()
                    .position(|x| x.feature == *feature)
                    .ok_or("unknown cut feature")?;
                match *action {
                    "up" if i > 0 => self.cuts.swap(i, i - 1),
                    "down" if i + 1 < self.cuts.len() => self.cuts.swap(i, i + 1),
                    "remove" => {
                        self.cuts.remove(i);
                    }
                    _ => return Err("cutstack target feature up|down|remove (check order)".into()),
                }
            }
            _ => {
                return Err(
                    "cutstack target feature up|down|remove or cutstack target apply".into(),
                );
            }
        }
        self.recut(s, name)
    }
}
pub(super) fn refresh_cuts(s: &mut Scene) -> Res<()> {
    let mut targets = Vec::new();
    let mut hide = BTreeSet::new();
    for (id, m) in &s.topology.models {
        if !m.cuts.is_empty() {
            targets.push(id.clone());
            hide.extend(m.cuts.iter().map(|x| x.tool.clone()));
        }
    }
    if hide != s.topology.hidden {
        Arc::make_mut(&mut s.topology).hidden = hide;
    }
    let mut jobs = 0;
    loop {
        let mut changed = false;
        for name in &targets {
            let m = &s.topology.models[name];
            for cut in &m.cuts {
                if cut.dirty(s, name)? {
                    jobs += 1;
                    if jobs > 1024 {
                        return Err("cyclic or excessive cutter dependencies".into());
                    }
                    let mut m = (**m).clone();
                    m.recut(s, name)?;
                    m.evaluate(s, name)?;
                    commit(s, name, m)?;
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Ok(())
}
