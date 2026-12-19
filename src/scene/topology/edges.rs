//! Edge and vertex operations use geometric IDs. A split adds one shared
//! position, interpolating each incident face's corner data independently.
use super::*;
type Splits = BTreeMap<Edge, (usize, f32)>;

pub(super) fn interior(x: &str) -> Res<f32> {
    let t = fraction(x)?;
    if t == 0. || t == 1. {
        return Err("split fraction must be strictly inside (0,1)".into());
    }
    Ok(t)
}
impl Cage {
    pub fn divide_edges(&mut self, splits: &Splits) -> Res<()> {
        let mut touched = FaceSet::new();
        for (&e, &(v, t)) in splits {
            let h = self
                .adj
                .get(&e)
                .ok_or_else(|| format!("missing {}", label(e)))?;
            if !t.is_finite() || t <= 0. || t >= 1. || v >= self.p.len() {
                return Err(format!("invalid split of {}", label(e)));
            }
            touched.extend(h.iter().map(|x| x.f));
            if let Some(mark) = self.marks.remove(&e) {
                for i in [e.0, e.1] {
                    self.marks.insert(edge(i, v), mark);
                }
            }
        }
        for k in touched {
            let f = self.faces.get_mut(&k).unwrap();
            for row in &mut f.loops {
                let mut out = Vec::new();
                for (a, b) in pairs(row) {
                    out.push(a);
                    if let Some(&(v, t)) = splits.get(&edge(a.v, b.v)) {
                        out.push(a.mix(b, if a.v < b.v { t } else { 1. - t }, v));
                    }
                }
                *row = out;
            }
        }
        Ok(())
    }
    fn split(&mut self, selected: &EdgeSet, t: f32) -> Res<()> {
        let mut splits = BTreeMap::new();
        for &(a, b) in selected {
            let v = self.vertex(self.p[a].lerp(self.p[b], t));
            splits.insert((a, b), (v, t));
        }
        self.divide_edges(&splits)
    }
    fn knife(&mut self, face: usize, ends: [&str; 2]) -> Res<()> {
        let target = self
            .faces
            .get(&face)
            .ok_or_else(|| format!("missing f{face}"))?;
        let boundary = target.edges().collect::<EdgeSet>();
        let mut points = [0; 2];
        let mut splits = Splits::new();
        for (out, endpoint) in points.iter_mut().zip(ends) {
            if let Some((token, fraction)) = endpoint.split_once(':') {
                let e = edge_id(token)?;
                if !boundary.contains(&e) {
                    return Err(format!("{} is not on f{face}", label(e)));
                }
                if splits.contains_key(&e) {
                    return Err("knife endpoints need distinct supports".into());
                }
                let t = interior(fraction)?;
                *out = self.vertex(self.p[e.0].lerp(self.p[e.1], t));
                splits.insert(e, (*out, t));
            } else {
                *out = vertex_id(endpoint)?;
            }
        }
        self.divide_edges(&splits)?;
        self.slice_face(face, points[0], points[1])
    }
    fn slice_face(&mut self, k: usize, a: usize, b: usize) -> Res<()> {
        let f = self.faces.get(&k).ok_or_else(|| format!("missing f{k}"))?;
        if f.loops.len() != 1 {
            return Err(format!("f{k} has a hole, choose a simple face"));
        }
        let r = &f.loops[0];
        let index = |v: usize| {
            r.iter()
                .position(|p| p.v == v)
                .ok_or_else(|| format!("missing v{v} on f{k}"))
        };
        let (lo, hi) = edge(index(a)?, index(b)?);
        if hi - lo < 2 || hi - lo + 1 >= r.len() {
            return Err(format!("v{a} and v{b} coincide or are neighbors on f{k}"));
        }
        let mut one = f.clone();
        let mut two = f.clone();
        one.loops = vec![r[lo..=hi].to_vec()];
        two.loops = vec![r[hi..].iter().chain(&r[..=lo]).copied().collect()];
        let n = f.n(&self.p);
        if one.n(&self.p).dot(n) <= 0. || two.n(&self.p).dot(n) <= 0. {
            return Err(format!("knife leaves f{k}"));
        }
        self.faces.insert(k, one);
        self.add(two);
        Ok(())
    }
    fn loopcut(&mut self, seed: Edge, t: f32) -> Res<()> {
        if !self.adj.contains_key(&seed) {
            return Err(format!("missing {}", label(seed)));
        }
        let mut queue = vec![seed];
        let mut oriented = BTreeMap::from([(seed, false)]);
        let mut faces = BTreeMap::new();
        while let Some((a, b)) = queue.pop() {
            let e = edge(a, b);
            for h in &self.adj[&e] {
                let f = &self.faces[&h.f];
                let r = &f.loops[0];
                if f.loops.len() != 1 || r.len() != 4 {
                    return Err(format!(
                        "loopcut stopped at nonquad f{} by {}",
                        h.f,
                        label(e)
                    ));
                }
                if faces.contains_key(&h.f) {
                    continue;
                }
                let mut other = (r[(h.i + 3) % 4].v, r[(h.i + 2) % 4].v);
                if a != h.a {
                    other = (other.1, other.0);
                }
                let opposite = edge(other.0, other.1);
                faces.insert(h.f, (e, opposite));
                let reverse = other.0 > other.1;
                if let Some(old) = oriented.insert(opposite, reverse) {
                    if old != reverse {
                        return Err(format!("twisted ring through f{}", h.f));
                    }
                } else {
                    queue.push(other);
                }
            }
        }
        let mut splits = BTreeMap::new();
        for ((a, b), reverse) in oriented {
            let f = if reverse { 1. - t } else { t };
            let v = self.vertex(self.p[a].lerp(self.p[b], f));
            splits.insert((a, b), (v, f));
        }
        self.divide_edges(&splits)?;
        for (k, (e, q)) in faces {
            self.slice_face(k, splits[&e].0, splits[&q].0)?;
        }
        Ok(())
    }
    fn bisect(&mut self, fs: &FaceSet, i: usize, value: f32) -> Res<()> {
        let mut splits = BTreeMap::new();
        let mut lines = vec![];
        for &k in fs {
            let mut hits = FaceSet::new();
            let mut above = false;
            let mut below = false;
            let f = &self.faces[&k];
            if f.loops.len() != 1 {
                return Err(format!("bisect expects simple polygon f{k}"));
            }
            for (a, b) in f.edges() {
                let (x, y) = (self.p[a][i] - value, self.p[b][i] - value);
                above |= x > 0. || y > 0.;
                below |= x < 0. || y < 0.;
                if x == 0. {
                    hits.insert(a);
                }
                if y == 0. {
                    hits.insert(b);
                }
                if x * y < 0. {
                    let (v, _) = *splits.entry((a, b)).or_insert_with(|| {
                        let t = x / (x - y);
                        let mut p = self.p[a].lerp(self.p[b], t);
                        p[i] = value;
                        let v = self.p.len();
                        self.p.push(p);
                        (v, t)
                    });
                    hits.insert(v);
                }
            }
            if above && below {
                if hits.len() != 2 {
                    return Err(format!(
                        "ambiguous bisect f{k}, {} intersections",
                        hits.len()
                    ));
                }
                lines.push((k, *hits.first().unwrap(), *hits.last().unwrap()));
            }
        }
        if lines.is_empty() {
            return Err("bisect plane misses all selected faces".into());
        }
        self.divide_edges(&splits)?;
        for (k, a, b) in lines {
            self.slice_face(k, a, b)?;
        }
        Ok(())
    }
    pub fn fill(&mut self, fs: &EdgeSet, slot: Option<&str>) -> Res<()> {
        let mut arcs = BTreeMap::new();
        let mut inherited = String::new();
        for &e in fs {
            let [h] = self
                .adj
                .get(&e)
                .ok_or_else(|| format!("missing {}", label(e)))?[..]
            else {
                return Err(format!("{} is not open", label(e)));
            };
            let (_, mut b) = self.directed(h);
            b.normal = Vec3::ZERO;
            b.custom = false;
            if arcs.insert(h.b, (b, h.a)).is_some() {
                return Err(format!("branch at v{}", h.b));
            }
            inherited = self.faces[&h.f].slot.clone();
        }
        for row in trace(arcs)? {
            let mut f = Face::single(row).mapped(&self.p);
            f.owner = "fill".into();
            f.slot = slot.unwrap_or(&inherited).into();
            self.add(f);
        }
        Ok(())
    }
    fn guard_seam(&self, e: Edge) -> Res<[Half; 2]> {
        let [a, b] = self.adj[&e][..] else {
            return Err(format!("{} requires two incident faces", label(e)));
        };
        let (x, y) = (&self.faces[&a.f], &self.faces[&b.f]);
        let ((p, q), (s, r)) = (self.directed(a), self.directed(b));
        if x.slot != y.slot
            || x.owner != y.owner
            || x.strength != y.strength
            || p != r
            || q != s
            || self
                .marks
                .get(&e)
                .is_some_and(|m| m.sharp || m.crease > 0. || m.weight > 0.)
        {
            return Err(format!("{} crosses a protected seam or crease", label(e)));
        }
        Ok([a, b])
    }
    fn rotate_edge(&mut self, e: Edge) -> Res<()> {
        let [x, y] = self.guard_seam(e)?;
        let (a, b) = self.directed(x);
        let third = |h: Half| -> Res<Corner> {
            let f = &self.faces[&h.f];
            if f.loops.len() != 1 || f.loops[0].len() != 3 {
                return Err(format!("f{} must be triangular", h.f));
            }
            Ok(f.loops[0][(h.i + 2) % 3])
        };
        let (p, q) = (third(x)?, third(y)?);
        if self.adj.contains_key(&edge(p.v, q.v)) {
            return Err("opposite diagonal already exists".into());
        }
        for (f, row) in [(x.f, vec![p, a, q]), (y.f, vec![q, b, p])] {
            let face = self.faces.get_mut(&f).unwrap();
            let n = face.n(&self.p);
            face.loops = vec![row];
            if face.n(&self.p).dot(n) <= 0. {
                return Err(format!("rotation folds f{f}"));
            }
        }
        Ok(())
    }
    fn dissolve(&mut self, fs: &EdgeSet) -> Res<()> {
        let mut links = BTreeMap::<usize, Vec<usize>>::new();
        for &e in fs {
            let [a, b] = self.guard_seam(e)?;
            links.entry(a.f).or_default().push(b.f);
            links.entry(b.f).or_default().push(a.f);
        }
        while let Some((&i, _)) = links.first_key_value() {
            let mut group = FaceSet::from([i]);
            let mut q = vec![i];
            while let Some(f) = q.pop() {
                for j in links.remove(&f).unwrap_or_default() {
                    if group.insert(j) {
                        q.push(j);
                    }
                }
            }
            let f = self.join_group(&group)?;
            for i in group.iter().skip(1) {
                self.faces.remove(i);
            }
            self.faces.insert(i, f);
        }
        Ok(())
    }
    pub fn edge_op(
        &mut self,
        op: &str,
        args: &[&str],
        names: &Selections,
        mat: &str,
        s: &Scene,
    ) -> Res<()> {
        let edges = |token: &str| -> Res<EdgeSet> {
            let Selection::Edges(es) = self.selection(names, mat, "edge", token)? else {
                unreachable!()
            };
            Ok(es)
        };
        match (op, args) {
            ("loopcut", [e, t]) => self.loopcut(edge_id(e)?, interior(t)?)?,
            ("split", [expr, t]) => self.split(&edges(expr)?, interior(t)?)?,
            ("knife", [f, a, b]) => self.knife(face_id(f)?, [a, b])?,
            ("bisect", [expr, ax, l]) => {
                let Selection::Faces(fs) = self.selection(names, mat, "face", expr)? else {
                    unreachable!()
                };
                self.bisect(&fs, axis(ax)?, scalar(l)?)?;
            }
            ("rotate", [e]) => {
                let e = edge_id(e)?;
                if !self.adj.contains_key(&e) {
                    return Err(format!("missing {}", label(e)));
                }
                self.rotate_edge(e)?;
            }
            ("fill", [expr, opts @ ..]) if opts.len() <= 1 => {
                let slot = opts.first().copied();
                if let Some(k) = slot {
                    s.mat(k)?;
                }
                self.fill(&edges(expr)?, slot)?;
            }
            ("dissolve", [expr]) => self.dissolve(&edges(expr)?)?,
            _ => return Err("invalid edge operation or values, see help edge_edit".into()),
        }
        self.rebuild()?;
        self.check()
    }
    pub fn merge(&mut self, points: &FaceSet, distance: f32) -> Res<()> {
        if points.len() > 4096 {
            return Err("limit merge selection to 4096 points".into());
        }
        if distance < 0. {
            return Err("negative merge distance".into());
        }
        let mut map = BTreeMap::new();
        for &v in points {
            for &other in points.range(..v) {
                if !map.contains_key(&other) && self.p[v].distance(self.p[other]) <= distance {
                    map.insert(v, other);
                    break;
                }
            }
        }
        if map.is_empty() {
            return Err("no vertices within merge distance".into());
        }
        for (&k, f) in &mut self.faces {
            for r in &mut f.loops {
                for c in &mut *r {
                    if let Some(&v) = map.get(&c.v) {
                        c.v = v;
                    }
                }
                r.dedup_by_key(|c| c.v);
                if r.first().unwrap().v == r.last().unwrap().v {
                    r.pop();
                }
                if r.len() < 3 {
                    return Err(format!("merge collapses f{k}"));
                }
            }
        }
        self.loose.retain(|v| !map.contains_key(v));
        for c in self.faces.values().flat_map(Face::corners) {
            self.loose.remove(&c.v);
        }
        // The lower vertex ID survives a weld. Carry its incident marks
        // and retain the stronger value if two marked supports coincide.
        let remap = |v| map.get(&v).copied().unwrap_or(v);
        for ((a, b), mark) in std::mem::take(&mut self.marks) {
            let e = edge(remap(a), remap(b));
            if e.0 == e.1 {
                continue;
            }
            let dest = self.marks.entry(e).or_default();
            dest.sharp |= mark.sharp;
            dest.crease = dest.crease.max(mark.crease);
            dest.weight = dest.weight.max(mark.weight);
        }
        for (v, weight) in std::mem::take(&mut self.corners) {
            let dest = self.corners.entry(remap(v)).or_default();
            *dest = dest.max(weight);
        }
        Ok(())
    }
    pub fn vertex_op(&mut self, op: &str, vs: &FaceSet, args: &[&str]) -> Res<()> {
        let mut changes = BTreeMap::new();
        match (op, args) {
            ("move", [x, y, z]) => {
                let d = vec3(&[x, y, z])?;
                for &v in vs {
                    changes.insert(v, self.p[v] + d);
                }
            }
            ("slide" | "constrain", [dir, value]) => {
                let ax = axis(dir.trim_start_matches(['+', '-']))?;
                let sign = if dir.starts_with('-') { -1. } else { 1. };
                let neighbors = self.incident();
                let amount = if op == "slide" {
                    interior(value)?
                } else {
                    scalar(value)?
                };
                for &v in vs {
                    let p = self.p[v];
                    let mut candidates = Vec::new();
                    for &j in neighbors.get(&v).ok_or_else(|| format!("loose v{v}"))? {
                        if vs.contains(&j) {
                            continue;
                        }
                        let d = self.p[j] - p;
                        let dot = d.normalize_or_zero()[ax] * sign;
                        if dot > 1e-6 {
                            candidates.push((dot, j));
                        }
                    }
                    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
                    if candidates.is_empty() {
                        return Err(format!("no slide edge from v{v} toward {dir}"));
                    }
                    if candidates.len() > 1 && (candidates[0].0 - candidates[1].0).abs() < 1e-6 {
                        return Err(format!(
                            "ambiguous slide at v{v} toward v{} or v{}",
                            candidates[0].1, candidates[1].1
                        ));
                    }
                    let q = self.p[candidates[0].1];
                    let t = if op == "slide" {
                        amount
                    } else {
                        (amount - p[ax]) / (q[ax] - p[ax])
                    };
                    if t <= 0. || t >= 1. {
                        return Err(format!("constraint outside support from v{v}"));
                    }
                    let mut q = p.lerp(q, t);
                    if op == "constrain" {
                        q[ax] = amount;
                    }
                    changes.insert(v, q);
                }
            }
            ("merge", [distance]) => self.merge(vs, scalar(distance)?)?,
            _ => return Err("invalid vertex operation or values, see help vertex_edit".into()),
        }
        if !changes.is_empty() {
            let before = self.normals();
            for (v, p) in changes {
                self.p[v] = p;
            }
            for (&k, f) in &mut self.faces {
                if !f.corners().any(|c| vs.contains(&c.v)) {
                    continue;
                }
                let n = f.n(&self.p);
                if n.dot(before[&k]) <= 0. {
                    return Err(format!("edit inverts f{k}"));
                }
                if n.distance_squared(before[&k]) > 1e-10 {
                    for c in f.loops.iter_mut().flatten() {
                        if !c.custom {
                            c.normal = Vec3::ZERO;
                        }
                    }
                }
            }
        }
        self.rebuild()?;
        self.check()
    }
}
