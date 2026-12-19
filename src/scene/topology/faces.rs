//! Local face tools. Retain the selected face IDs on the working surface,
//! allocate fresh IDs only to newly exposed sides, and share boundary points.
use super::*;

fn inward(a: Vec3, b: Vec3, n: Vec3) -> Res<Vec3> {
    n.cross(b - a)
        .try_normalize()
        .ok_or_else(|| "collapsed inset edge".into())
}
fn miter(a: Vec3, b: Vec3, width: f32) -> Res<Vec3> {
    let d = 1. + a.dot(b);
    if d < 1e-6 {
        return Err("collapsed inset miter".into());
    }
    Ok((a + b) * (width / d))
}

impl Cage {
    pub fn face_op(&mut self, op: &str, fs: &FaceSet, args: &[&str], s: &Scene) -> Res<()> {
        let count = args
            .iter()
            .position(|x| x.contains('=') || matches!(*x, "individual" | "region"))
            .unwrap_or(args.len());
        let (args, opts) = args.split_at(count);
        let mut individual = None;
        let mut slot = None;
        for t in opts {
            if let Some(mat) = t.strip_prefix("slot=")
                && slot.is_none()
            {
                s.mat(mat)?;
                slot = Some(mat);
            } else if matches!(*t, "individual" | "region") && individual.is_none() {
                individual = Some(*t == "individual");
            } else {
                return Err(format!("invalid or repeated face option {t:.40}"));
            }
        }
        match (op, args) {
            ("subdivide", []) if opts.is_empty() => *self = self.refine(Some(fs))?,
            ("poke", v) if v.len() <= 1 && opts.is_empty() => {
                self.poke(fs, scalar(v.first().unwrap_or(&"0"))?)?
            }
            ("inset", [width]) => {
                self.push(fs, scalar(width)?, 0., individual.unwrap_or(false), slot)?
            }
            ("extrude", [amount]) => {
                self.push(fs, 0., scalar(amount)?, individual.unwrap_or(false), slot)?
            }
            ("recess", [width, depth]) => {
                let depth = scalar(depth)?;
                if depth <= 0. {
                    return Err("recess needs positive depth".into());
                }
                self.push(fs, scalar(width)?, 0., individual.unwrap_or(false), slot)?;
                self.rebuild()?;
                self.push(fs, 0., -depth, individual.unwrap_or(false), slot)?;
            }
            ("bridge", v) if v.len() <= 1 && individual.is_none() => {
                let twist = v
                    .first()
                    .unwrap_or(&"0")
                    .parse::<i32>()
                    .map_err(|_| "bridge twist is a signed integer")?;
                self.bridge(fs, twist, slot)?;
            }
            ("rip", [x, y, z]) if opts.is_empty() => {
                let d = vec3(&[x, y, z])?;
                if d == Vec3::ZERO {
                    return Err("rip requires nonzero offset".into());
                }
                let mut cut = BTreeMap::new();
                for k in fs {
                    let face = self.faces.get_mut(k).unwrap();
                    for c in face.loops.iter_mut().flatten() {
                        let v = *cut.entry(c.v).or_insert_with(|| {
                            let v = self.p.len();
                            self.p.push(self.p[c.v] + d);
                            v
                        });
                        c.v = v;
                    }
                }
                for (&(a, b), &mark) in &self.marks.clone() {
                    if let (Some(&na), Some(&nb)) = (cut.get(&a), cut.get(&b)) {
                        self.marks.insert(edge(na, nb), mark);
                    }
                }
                for (&v, &w) in &self.corners.clone() {
                    if let Some(&nv) = cut.get(&v) {
                        self.corners.insert(nv, w);
                    }
                }
                self.rebuild()?;
                if self.has_open_edges() {
                    self.sheet = true;
                }
                return self.check();
            }
            _ => return Err("invalid face operation or values, see help face_edit".into()),
        }
        self.finish_edit()
    }
    fn push(
        &mut self,
        fs: &FaceSet,
        width: f32,
        depth: f32,
        individual: bool,
        slot: Option<&str>,
    ) -> Res<()> {
        if width < 0. || (width == 0. && depth == 0.) {
            return Err("positive inset width or signed extrusion distance required".into());
        }
        let size = self
            .faces
            .values()
            .map(|f| f.corners().count())
            .sum::<usize>();
        if size
            + 4 * fs
                .iter()
                .map(|i| self.faces[i].corners().count())
                .sum::<usize>()
            > MAX_CORNERS
        {
            return Err("face edit exceeds corner budget".into());
        }
        let ns = self.normals();
        let mut todo = fs.clone();
        while let Some(seed) = todo.pop_first() {
            let mut group = FaceSet::from([seed]);
            let mut q = vec![seed];
            while let Some(k) = q.pop() {
                if individual {
                    break;
                }
                for e in self.faces[&k].edges() {
                    for h in &self.adj[&e] {
                        if todo.remove(&h.f) {
                            q.push(h.f);
                            group.insert(h.f);
                        }
                    }
                }
            }
            let mut normals = BTreeMap::<usize, Vec3>::new();
            let mut boundary = BTreeMap::new();
            let mut arrivals = BTreeMap::new();
            for &k in &group {
                let f = &self.faces[&k];
                for r in &f.loops {
                    for (a, b) in pairs(r) {
                        *normals.entry(a.v).or_default() += ns[&k];
                        let e = edge(a.v, b.v);
                        let h = &self.adj[&e];
                        if h.len() == 2 && h.iter().all(|x| group.contains(&x.f)) {
                            continue;
                        }
                        if individual
                            && width == 0.
                            && h.len() == 2
                            && h.iter().all(|x| fs.contains(&x.f))
                        {
                            return Err(format!(
                                "individual walls would overlap {}, inset first",
                                label(e)
                            ));
                        }
                        if arrivals.insert(b.v, (a.v, k)).is_some()
                            || boundary.insert(a.v, (b.v, k, a, b)).is_some()
                        {
                            return Err(format!("ambiguous region at v{}", a.v));
                        }
                    }
                }
            }
            if boundary.is_empty() {
                return Err(format!("region around f{seed} has no boundary"));
            }
            let mut dest = BTreeMap::new();
            for (&v, &n) in &normals {
                let n = n
                    .try_normalize()
                    .ok_or_else(|| format!("opposed normals at v{v}"))?;
                let mut p = self.p[v] + n * depth;
                if width != 0.
                    && let Some(&(b, k, _, _)) = boundary.get(&v)
                {
                    let &(a, f) = arrivals.get(&v).ok_or("incomplete region boundary")?;
                    let x = inward(self.p[a], self.p[v], ns[&f])?;
                    let y = inward(self.p[v], self.p[b], ns[&k])?;
                    p += miter(x, y, width).map_err(|e| format!("{e} at v{v}"))?;
                }
                let id = if boundary.contains_key(&v) {
                    self.vertex(p)
                } else {
                    self.p[v] = p;
                    v
                };
                dest.insert(v, id);
            }
            for (&v, &(b, k, ca, cb)) in &boundary {
                let (x, y) = (dest[&v], dest[&b]);
                if (self.p[b] - self.p[v]).dot(self.p[y] - self.p[x]) <= 0. {
                    return Err(format!(
                        "inset crosses {} on f{k}, reduce width",
                        label(edge(v, b))
                    ));
                }
                let mut row = vec![ca, cb, cb.at(y), ca.at(x)];
                let d = self.p[b].distance(self.p[v]);
                let h = (depth.abs() + width).max(1e-8);
                for (corner, uv) in row.iter_mut().zip([[0., 0.], [d, 0.], [d, -h], [0., -h]]) {
                    corner.uv = uv.into();
                    corner.normal = Vec3::ZERO;
                    corner.custom = false;
                }
                let mut f = Face::single(row);
                f.slot = slot.unwrap_or(&self.faces[&k].slot).into();
                f.owner = if depth < 0. {
                    "recess"
                } else if depth > 0. {
                    "extrude"
                } else {
                    "inset"
                }
                .into();
                f.source = self.faces[&k].source;
                self.add(f);
                let mut mark = self.marks.get(&edge(v, b)).copied().unwrap_or_default();
                if depth != 0. {
                    mark.sharp = true;
                    self.marks.entry(edge(v, b)).or_default().sharp = true;
                }
                if !mark.is_empty() {
                    self.marks.insert(edge(x, y), mark);
                }
            }
            for &k in &group {
                let f = self.faces.get_mut(&k).unwrap();
                f.remap(|c| c.at(dest[&c.v]));
                if f.n(&self.p).dot(ns[&k]) <= 0. {
                    return Err(format!("face operation folds f{k}"));
                }
            }
        }
        Ok(())
    }
    fn poke(&mut self, fs: &FaceSet, depth: f32) -> Res<()> {
        let added: usize = fs
            .iter()
            .map(|i| self.faces[i].corners().count().saturating_mul(2))
            .sum();
        if self.corner_count.saturating_add(added) > MAX_CORNERS {
            return Err("poke exceeds corner budget".into());
        }
        for &k in fs {
            let f = self.faces[&k].clone();
            if f.loops.len() != 1 {
                return Err(format!("poke f{k} contains a hole"));
            }
            let row = &f.loops[0];
            let n = f.n(&self.p);
            let q = row.iter().map(|c| self.p[c.v]).sum::<Vec3>() / row.len() as f32 + n * depth;
            let mut center = Corner::average(row, self.vertex(q));
            center.normal = Vec3::ZERO;
            center.custom = false;
            for (i, (mut a, mut b)) in pairs(row).enumerate() {
                if depth != 0. {
                    a.normal = Vec3::ZERO;
                    a.custom = false;
                    b.normal = Vec3::ZERO;
                    b.custom = false;
                }
                let mut tri = Face::single(vec![a, b, center]);
                tri.slot = f.slot.clone();
                tri.strength = f.strength;
                tri.source = f.source;
                tri.owner = "poke".into();
                if tri.n(&self.p).dot(n) <= 0. {
                    return Err(format!("poke center falls outside f{k}"));
                }
                if i == 0 {
                    self.faces.insert(k, tri);
                } else {
                    self.add(tri);
                }
            }
        }
        Ok(())
    }
    fn bridge(&mut self, fs: &FaceSet, twist: i32, slot: Option<&str>) -> Res<()> {
        if fs.len() != 2 {
            return Err(format!(
                "bridge requires exactly two faces, got {}",
                Selection::Faces(fs.clone()).ids(0)
            ));
        }
        let (i, j) = (*fs.first().unwrap(), *fs.last().unwrap());
        let f = self.faces.remove(&i).unwrap();
        let g = self.faces.remove(&j).unwrap();
        if f.loops.len() != 1 || g.loops.len() != 1 || f.loops[0].len() != g.loops[0].len() {
            return Err(format!("f{i} and f{j} need one equal-length boundary each"));
        }
        let (a, b) = (&f.loops[0], &g.loops[0]);
        let n = a.len();
        let rev = |x: usize, k: usize| b[(k + n - x % n) % n];
        let score = |k: usize| {
            a.iter()
                .enumerate()
                .map(|(x, c)| self.p[c.v].distance_squared(self.p[rev(x, k).v]))
                .sum::<f32>()
        };
        let best = (0..n)
            .min_by(|&k, &l| score(k).total_cmp(&score(l)))
            .unwrap();
        let start = (best + twist.rem_euclid(n as i32) as usize) % n;
        for (x, (l, r)) in pairs(a).enumerate() {
            let mut row = vec![l, r, rev(x + 1, start), rev(x, start)];
            for (c, uv) in row
                .iter_mut()
                .zip([[0., 0.], [1., 0.], [1., -1.], [0., -1.]])
            {
                c.uv = uv.into();
                c.normal = Vec3::ZERO;
                c.custom = false;
            }
            let mut face = Face::single(row);
            face.slot = slot.unwrap_or(&f.slot).into();
            face.owner = "bridge".into();
            face.source = f.source;
            self.add(face);
        }
        Ok(())
    }
}
