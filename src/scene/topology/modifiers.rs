//! Polygon-only modifier operations. Render tessellation never feeds a later
//! subdivision level. Explicit sheets can be closed by a reversible shell.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Membrane {
    depth: f32,
    offset: f32,
    rim: Option<String>,
}
#[derive(Clone, Debug)]
pub(super) struct Weighting {
    pub area: f32,
    pub angle: f32,
    pub limit: f32,
}

impl Cage {
    pub fn boundaries(&self) -> Res<Vec<Loop>> {
        let mut arcs = BTreeMap::new();
        for h in self.adj.values() {
            if let [x] = h[..] {
                let (a, b) = self.directed(x);
                if arcs.insert(a.v, (a, b.v)).is_some() {
                    return Err(format!("branching boundary at v{}", a.v));
                }
            }
        }
        trace(arcs)
    }
    pub fn thicken(&self, spec: &Membrane) -> Res<Cage> {
        if !self.sheet || self.boundaries()?.is_empty() {
            return Err("membrane requires an open sheet".into());
        }
        if self.p.len() * 2 > MAX_CORNERS || self.adj.len() * 8 > MAX_CORNERS {
            return Err("membrane exceeds corner limit".into());
        }
        self.check()?;
        let mut out = self.clone();
        let count = self.p.len();
        let ns = self.normals();
        let mut normals = vec![Vec3::ZERO; count];
        for (&i, f) in &self.faces {
            for c in f.corners() {
                normals[c.v] += ns[&i];
            }
        }
        for (i, p) in self.p.iter().enumerate() {
            let normal = normals[i].normalize_or_zero();
            out.p[i] = *p + normal * spec.depth * spec.offset;
            out.vertex(*p + normal * (spec.offset - 1.) * spec.depth);
        }
        for (&i, f) in &self.faces {
            let mut bottom = f.clone();
            bottom.flip();
            bottom.remap(|c| c.at(c.v + count));
            if out.faces[&i].n(&out.p).dot(ns[&i]) <= 0. || bottom.n(&out.p).dot(ns[&i]) >= 0. {
                return Err(format!("thickness inverts f{i}, reduce membrane depth"));
            }
            bottom.owner = "back".into();
            out.add(bottom);
        }
        for (&(a, b), &mark) in &self.marks {
            out.marks.insert(edge(a + count, b + count), mark);
        }
        for (&v, &w) in &self.corners {
            out.corners.insert(v + count, w);
        }
        for (&e, h) in &self.adj {
            if let [x] = h[..] {
                let (a, b) = self.directed(x);
                let mut row = vec![b, a, a.at(a.v + count), b.at(b.v + count)];
                let w = self.p[a.v].distance(self.p[b.v]);
                for (c, uv) in
                    row.iter_mut()
                        .zip([[w, 0.], [0., 0.], [0., spec.depth], [w, spec.depth]])
                {
                    c.uv = uv.into();
                    c.normal = Vec3::ZERO;
                    c.custom = false;
                }
                let mut face = Face::single(row);
                face.owner = "rim".into();
                face.slot = spec
                    .rim
                    .clone()
                    .unwrap_or_else(|| self.faces[&x.f].slot.clone());
                out.add(face);
                for e in [e, edge(a.v + count, b.v + count)] {
                    out.marks.entry(e).or_default().sharp = true;
                }
            }
        }
        out.sheet = false;
        out.rebuild()?;
        out.check()?;
        Ok(out)
    }
    pub fn refine(&self, local: Option<&FaceSet>) -> Res<Cage> {
        let smooth = local.is_none();
        if self
            .faces
            .iter()
            .any(|(k, f)| f.loops.len() > 1 && local.is_none_or(|s| s.contains(k)))
        {
            // Holes are decomposed only in this transient copy. The original
            // loop and its corner data stay addressable on the control cage.
            let mut split = self.clone();
            let mut chosen = local.cloned().unwrap_or_default();
            for (&k, f) in &self.faces {
                if f.loops.len() == 1 || local.is_some_and(|fs| !fs.contains(&k)) {
                    continue;
                }
                let corners: Vec<_> = f.corners().copied().collect();
                for (j, t) in f.triangulate(&self.p)?.into_iter().enumerate() {
                    let mut new = f.clone();
                    new.loops = vec![t.map(|i| corners[i]).to_vec()];
                    if j == 0 {
                        split.faces.insert(k, new);
                    } else {
                        chosen.insert(split.add(new));
                    }
                }
            }
            split.rebuild()?;
            return split.refine(if smooth { None } else { Some(&chosen) });
        }
        self.check()?;
        let selected = |i: &usize| local.is_none_or(|s| s.contains(i));
        let cost = self
            .faces
            .iter()
            .map(|(i, f)| f.corners().count() * if selected(i) { 4 } else { 2 })
            .sum::<usize>();
        if cost > MAX_CORNERS || self.p.len() + self.adj.len() + self.faces.len() > MAX_CORNERS {
            return Err("subdivision exceeds cage budget, reduce levels".into());
        }
        let mut out = Cage {
            p: self.p.clone(),
            next: self.next,
            sheet: self.sheet,
            corners: self.corners.clone(),
            ..Cage::default()
        };
        let mut centers = BTreeMap::new();
        for (&k, f) in &self.faces {
            if selected(&k) {
                let row = &f.loops[0];
                let mid = row.iter().map(|c| self.p[c.v]).sum::<Vec3>() / (row.len() as f32);
                centers.insert(k, out.vertex(mid));
            }
        }
        let mut halves = BTreeMap::new();
        for (&e, h) in &self.adj {
            let (a, b) = e;
            let Some(_) = h.iter().find(|x| selected(&x.f)) else {
                if let Some(&mark) = self.marks.get(&e) {
                    out.marks.insert(e, mark);
                }
                continue;
            };
            let mark = self.marks.get(&e).copied().unwrap_or_default();
            let mut p = (self.p[a] + self.p[b]) * 0.5;
            if smooth && let [x, y] = h[..] {
                let smoothed = p * 0.5 + (out.p[centers[&x.f]] + out.p[centers[&y.f]]) * 0.25;
                p = smoothed.lerp(p, mark.crease);
            }
            let k = out.vertex(p);
            halves.insert(e, k);
            if self.marks.contains_key(&e) {
                for q in [a, b] {
                    out.marks.insert(edge(k, q), mark);
                }
            }
        }
        if smooth {
            for (v, neighbors) in self.incident() {
                let p = self.p[v];
                let n = neighbors.len() as f32;
                let mut incident = FaceSet::new();
                let mut hard = Vec::new();
                let mut sum = Vec3::ZERO;
                for &j in &neighbors {
                    let e = edge(v, j);
                    let h = &self.adj[&e];
                    incident.extend(h.iter().map(|x| x.f));
                    let w = if h.len() == 1 {
                        1.
                    } else {
                        self.marks.get(&e).map_or(0., |m| m.crease)
                    };
                    if w > 0. {
                        hard.push((w, j));
                    }
                    sum += self.p[j];
                }
                let f = incident.iter().map(|k| out.p[centers[k]]).sum::<Vec3>()
                    / incident.len() as f32;
                let mut moved = (f + sum / n + (n - 2.) * p) / n;
                hard.sort_by(|a, b| b.0.total_cmp(&a.0));
                if hard.len() >= 2 {
                    let h = (p * 6. + self.p[hard[0].1] + self.p[hard[1].1]) * 0.125;
                    moved = moved.lerp(h, hard[1].0);
                    if hard.len() > 2 {
                        moved = moved.lerp(p, hard[2].0);
                    }
                }
                out.p[v] = moved.lerp(p, self.corners.get(&v).copied().unwrap_or(0.));
            }
        }
        for (&k, f) in &self.faces {
            if !selected(&k) {
                let mut face = f.clone();
                for row in &mut face.loops {
                    let mut new = Vec::new();
                    for (a, b) in pairs(row) {
                        new.push(a);
                        if let Some(&v) = halves.get(&edge(a.v, b.v)) {
                            new.push(a.mix(b, 0.5, v));
                        }
                    }
                    *row = new;
                }
                out.faces.insert(k, face);
                continue;
            }
            let row = &f.loops[0];
            let center = Corner::average(row, centers[&k]);
            for (i, (c, next)) in pairs(row).enumerate() {
                let prev = row[(i + row.len() - 1) % row.len()];
                let mut r = vec![
                    c,
                    c.mix(next, 0.5, halves[&edge(c.v, next.v)]),
                    center,
                    c.mix(prev, 0.5, halves[&edge(c.v, prev.v)]),
                ];
                if smooth {
                    for x in &mut r {
                        x.normal = Vec3::ZERO;
                        x.custom = false;
                    }
                }
                let mut face = f.clone();
                face.loops = vec![r];
                if i == 0 {
                    out.faces.insert(k, face);
                } else {
                    out.add(face);
                }
            }
        }
        out.rebuild()?;
        out.check()?;
        Ok(out)
    }
    // Traverse a corner fan only across smoothed edges. Sharp creases cut
    // the fan even if positions and UVs happen to coincide on its two sides.
    pub fn weighted(&mut self, spec: &Weighting) -> Res<()> {
        let ns = self.normals();
        let mut links = HashMap::<(usize, usize), Vec<usize>>::new();
        let limit = spec.limit.to_radians().cos();
        for (&e, h) in &self.adj {
            let [x, y] = h[..] else {
                continue;
            };
            if self.marks.get(&e).is_some_and(|m| m.sharp) || ns[&x.f].dot(ns[&y.f]) < limit {
                continue;
            }
            for v in [e.0, e.1] {
                links.entry((v, x.f)).or_default().push(y.f);
                links.entry((v, y.f)).or_default().push(x.f);
            }
        }
        let mut weighted = HashMap::with_capacity(self.corner_count);
        let mut order = Vec::with_capacity(self.corner_count);
        for (&k, f) in &self.faces {
            let scale = f.area(&self.p).length().powf(spec.area) * f.strength;
            let fn_ = ns[&k];
            for r in &f.loops {
                for (i, c) in r.iter().enumerate() {
                    let a = self.p[r[(i + r.len() - 1) % r.len()].v] - self.p[c.v];
                    let b = self.p[r[(i + 1) % r.len()].v] - self.p[c.v];
                    let mut angle = a.cross(b).length().atan2(a.dot(b));
                    if b.cross(a).dot(fn_) < 0. {
                        angle = std::f32::consts::TAU - angle;
                    }
                    if weighted
                        .insert((c.v, k), fn_ * scale * angle.powf(spec.angle))
                        .is_none()
                    {
                        order.push((c.v, k));
                    }
                }
            }
        }
        let mut assigned = HashMap::with_capacity(order.len());
        for (v, k) in order {
            if assigned.contains_key(&(v, k)) {
                continue;
            }
            let mut todo = vec![k];
            let mut seen = FaceSet::from([k]);
            let mut sum = Vec3::ZERO;
            while let Some(i) = todo.pop() {
                sum += weighted[&(v, i)];
                if let Some(next) = links.get(&(v, i)) {
                    for &j in next {
                        if seen.insert(j) {
                            todo.push(j);
                        }
                    }
                }
            }
            for i in seen {
                let n = sum.try_normalize().unwrap_or(ns[&i]);
                assigned.insert((v, i), if n.dot(ns[&i]) > 1e-6 { n } else { ns[&i] });
            }
        }
        for (&k, f) in &mut self.faces {
            for c in f.loops.iter_mut().flatten() {
                if !c.custom {
                    c.normal = assigned[&(c.v, k)];
                }
            }
        }
        Ok(())
    }
}
impl Model {
    pub fn at_level(&self, base: &str, level: usize) -> Res<(Arc<Cage>, FilletStats)> {
        let mut c = if let Some(spec) = &self.membrane {
            Arc::new(self.base.thicken(spec)?)
        } else {
            self.base.clone()
        };
        let mut stats = FilletStats::default();
        if let Some(spec) = &self.fillet {
            let (fillet, result) = spec.evaluate(&c, &self.selections, base)?;
            c = Arc::new(fillet);
            stats = result;
        }
        for _ in 0..level {
            crate::operation::checkpoint()?;
            c = Arc::new(c.refine(None)?);
        }
        if let Some(spec) = &self.weighting {
            Arc::make_mut(&mut c).weighted(spec)?;
        } else if level > 0 {
            Arc::make_mut(&mut c).weighted(&Weighting {
                area: 0.,
                angle: 1.,
                limit: 180.,
            })?;
        }
        if self.uv_scale != Vec2::ONE || self.uv_offset != Vec2::ZERO {
            for f in Arc::make_mut(&mut c).faces.values_mut() {
                for corner in f.loops.iter_mut().flatten() {
                    corner.uv = corner.uv * self.uv_scale + self.uv_offset;
                    if !corner.uv.is_finite() || corner.uv.abs().max_element() > 1e8 {
                        return Err("UV exceeds ±1e8".into());
                    }
                }
            }
        }
        Ok((c, stats))
    }
    pub fn modifier(&mut self, s: &Scene, op: &str, mat: &str, args: &[&str]) -> Res<()> {
        match (op, args) {
            ("membrane", ["off"]) => {
                self.membrane.take().ok_or("no live membrane")?;
            }
            ("membrane", [depth, rest @ ..]) => {
                let depth = scalar(depth)?;
                if depth <= 0. {
                    return Err("require positive thickness".into());
                }
                let (offset, opts) = match rest {
                    ["center", opts @ ..] => (0.5, opts),
                    ["outside", opts @ ..] => (1., opts),
                    ["inside", opts @ ..] => (0., opts),
                    _ => (0.5, rest),
                };
                let rim = match opts {
                    [] => None,
                    [v] => {
                        let mat = v.strip_prefix("rim=").ok_or("expected rim=material")?;
                        s.mat(mat)?;
                        Some(mat.into())
                    }
                    _ => {
                        return Err(
                            "membrane id depth [inside|center|outside] [rim=material]".into()
                        );
                    }
                };
                self.membrane = Some(Membrane { depth, offset, rim });
            }
            ("subsurf", [a, b, c]) => {
                let levels = [index(a)?, index(b)?, index(c)?];
                if levels.iter().any(|&n| n > 5) {
                    return Err("subsurf levels must be 0..5".into());
                }
                self.levels = levels;
            }
            ("cage_level", [v]) => {
                self.sculpt = match *v {
                    "preview" => false,
                    "sculpt" => true,
                    _ => return Err("expected preview or sculpt".into()),
                }
            }
            ("corner_crease", [expr, value]) => {
                let Selection::Vertices(vs) =
                    self.base.selection(&self.selections, mat, "vertex", expr)?
                else {
                    unreachable!()
                };
                let x = fraction(value)?;
                let c = Arc::make_mut(&mut self.base);
                for v in vs {
                    if x == 0. {
                        c.corners.remove(&v);
                    } else {
                        c.corners.insert(v, x);
                    }
                }
            }
            ("normals_weighted", ["off"]) => self.weighting = None,
            ("normals_weighted", list) if list.len() != 1 && list.len() <= 3 => {
                let [a, b, rest @ ..] = (if list.is_empty() { &["1", "1"] } else { list }) else {
                    unreachable!()
                };
                let (area, angle) = (scalar(a)?, scalar(b)?);
                let limit = scalar(rest.first().unwrap_or(&"180"))?;
                if !(0.0..=2.).contains(&area)
                    || !(0.0..=2.).contains(&angle)
                    || !(0.0..=180.).contains(&limit)
                {
                    return Err("expected exponents 0..2 and angle threshold 0..180".into());
                }
                self.weighting = Some(Weighting { area, angle, limit });
            }
            ("face_strength", [expr, value]) => {
                let Selection::Faces(fs) =
                    self.base.selection(&self.selections, mat, "face", expr)?
                else {
                    unreachable!()
                };
                let x = scalar(value)?;
                if !(0.0..=10000.).contains(&x) {
                    return Err("strength requires 0..10000".into());
                }
                let c = Arc::make_mut(&mut self.base);
                for f in fs {
                    c.faces.get_mut(&f).unwrap().strength = x;
                }
            }
            _ => return Err(format!("invalid arguments for {op}")),
        }
        Ok(())
    }
}
