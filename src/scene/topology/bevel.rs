//! Offset the selected supports on each face, sweep a profile along their
//! shared edges, then stitch the remaining vertex fans in half-edge order.
//! This route makes no global convexity or valence-three assumption.
use super::*;
use glam::{DMat3, DVec3};

#[derive(Clone, Debug)]
pub(super) struct Fillet {
    pub radius: f32,
    pub segments: usize,
    pub edges: String,
    pub width: bool,
    pub profile: f32,
    harden: bool,
    end: bool,
    outer: bool,
    inner: bool,
    slot: Option<String>,
}
#[derive(Default, Clone, Debug)]
pub(super) struct FilletStats {
    pub selected: usize,
    pub limit: f32,
    pub junctions: usize,
    pub concave: usize,
}
#[derive(Clone, Copy)]
struct Offset {
    width: f32,
    angle: f32,
    sign: f32,
}

impl Fillet {
    pub fn parse(s: &Scene, args: &[&str]) -> Res<Self> {
        let [size, rest @ ..] = args else {
            return Err("fillet id radius [segments] [key=value ...]".into());
        };
        let radius = scalar(size)?;
        if radius <= 0. {
            return Err("expected positive bevel size".into());
        }
        let (segments, opts) = match rest {
            [n, more @ ..] if !n.contains('=') => (index(n)?, more),
            _ => (3, rest),
        };
        if !(1..=32).contains(&segments) {
            return Err("segments must be 1..32".into());
        }
        let mut p = Self {
            radius,
            segments,
            edges: "angle:30".into(),
            width: false,
            profile: 0.5,
            harden: true,
            end: false,
            outer: true,
            inner: false,
            slot: None,
        };
        p.options(s, opts, false)?;
        Ok(p)
    }
    pub fn change(&mut self, s: &Scene, opts: &[&str]) -> Res<()> {
        self.options(s, opts, true)
    }
    fn options(&mut self, s: &Scene, opts: &[&str], edit: bool) -> Res<()> {
        // help fillet documents [segments=3] on the initial call too, not only
        // via fillet_edit; accept it here so the two stay consistent.
        let base = [
            "segments", "edges", "measure", "profile", "harden", "end", "inner", "outer", "slot",
        ];
        let full = [
            "segments", "radius", "width", "edges", "measure", "profile", "harden", "end", "inner",
            "outer", "slot",
        ];
        let parsed = crate::parse::Options::parse(opts, if edit { &full } else { &base })?;
        if ["radius", "width", "measure"]
            .into_iter()
            .filter(|k| parsed.get(k).is_some())
            .count()
            > 1
        {
            return Err("duplicate fillet option measure".into());
        }
        let style = |v: &str| match v {
            "arc" => Ok(true),
            "flat" => Ok(false),
            _ => Err("expected arc or flat".to_string()),
        };
        for (k, v) in parsed.0 {
            match k {
                "segments" => {
                    self.segments = index(v)?;
                    if !(1..=32).contains(&self.segments) {
                        return Err("segments must be 1..32".into());
                    }
                }
                "radius" | "width" => {
                    self.radius = scalar(v)?;
                    if self.radius <= 0. {
                        return Err("expected positive bevel size".into());
                    }
                    self.width = k == "width";
                }
                "edges" if v.len() <= 8192 => self.edges = v.into(),
                "measure" => {
                    self.width = match v {
                        "radius" => false,
                        "width" => true,
                        _ => return Err("measure=width or radius".into()),
                    }
                }
                "profile" => self.profile = crate::parse::bounded(v, 0.05, 0.95, "profile")?,
                "harden" => {
                    self.harden = match v {
                        "on" => true,
                        "off" => false,
                        _ => return Err("harden=on or off".into()),
                    }
                }
                "end" => self.end = style(v)?,
                "inner" => self.inner = style(v)?,
                "outer" => self.outer = style(v)?,
                "slot" if edit && v == "-" => self.slot = None,
                "slot" => {
                    s.mat(v)?;
                    self.slot = Some(v.into());
                }
                _ => return Err(format!("unsupported fillet option {k:.40}")),
            }
        }
        Ok(())
    }
    pub fn evaluate(&self, src: &Cage, names: &Selections, base: &str) -> Res<(Cage, FilletStats)> {
        src.check()?;
        if src.adj.values().any(|h| h.len() != 2) {
            return Err("give a sheet thickness before beveling".into());
        }
        let Selection::Edges(selected) = src.selection(names, base, "edge", &self.edges)? else {
            unreachable!()
        };
        if selected
            .len()
            .saturating_mul(self.segments)
            .saturating_mul(10)
            + src.adj.len() * 2
            > MAX_CORNERS
        {
            return Err(
                "fillet exceeds the cage corner budget, reduce segments or selection".into(),
            );
        }
        let ns = src.normals();
        let mut offsets = BTreeMap::new();
        let mut selected_degree = BTreeMap::<usize, usize>::new();
        let mut incident_edges = BTreeMap::<usize, Vec<Edge>>::new();
        let mut stats = FilletStats {
            limit: f32::INFINITY,
            ..FilletStats::default()
        };
        for e in selected {
            let h = &src.adj[&e];
            let (x, y) = (h[0], h[1]);
            let angle = src.dihedral(x, y, &ns);
            if angle.abs() < 0.0001 {
                continue;
            }
            if angle.abs() > std::f32::consts::PI - 0.001 {
                return Err(format!("folded {}", label(e)));
            }
            let weight = src
                .marks
                .get(&e)
                .map_or(1., |m| if m.weight == 0. { 1. } else { m.weight });
            let width = weight
                * if self.width {
                    1.
                } else {
                    (angle.abs() * 0.5).tan()
                };
            offsets.insert(
                e,
                Offset {
                    width,
                    angle: angle.abs(),
                    sign: angle.signum(),
                },
            );
            stats.concave += usize::from(angle < 0.);
            for v in [x.a, x.b] {
                *selected_degree.entry(v).or_default() += 1;
                incident_edges.entry(v).or_default().push(e);
            }
        }
        if offsets.is_empty() {
            return Err("fillet selection contains no nonflat edges".into());
        }
        stats.selected = offsets.len();
        stats.junctions = selected_degree.values().filter(|&&n| n > 2).count();
        let mut both = BTreeMap::new();
        let mut distances = BTreeMap::<(usize, usize), (f32, usize)>::new();
        let mut fallback = BTreeMap::<usize, f32>::new();
        for (&f, face) in &src.faces {
            for r in &face.loops {
                for i in 0..r.len() {
                    let v = r[i].v;
                    if !selected_degree.contains_key(&v) {
                        continue;
                    }
                    let (a, b) = (r[(i + r.len() - 1) % r.len()].v, r[(i + 1) % r.len()].v);
                    let unit = |u: Vec3, kind: &str| {
                        u.try_normalize()
                            .ok_or_else(|| format!("{kind} at v{v} on f{f}"))
                    };
                    let l = unit(src.p[a] - src.p[v], "collapsed edge")?;
                    let h = unit(src.p[b] - src.p[v], "collapsed edge")?;
                    let x = unit(l.cross(ns[&f]), "degenerate face")?;
                    let y = unit(ns[&f].cross(h), "degenerate face")?;
                    let ea = offsets.get(&edge(a, v));
                    let eb = offsets.get(&edge(v, b));
                    let mut slide = |q: usize, w: f32, d: f32| -> Res<()> {
                        if !d.is_finite() || d <= 1e-5 {
                            return Err(format!(
                                "ambiguous fillet termination at v{v} on f{f}, select its adjacent edge"
                            ));
                        }
                        let s = distances.entry((v, q)).or_default();
                        s.0 += w / d;
                        s.1 += 1;
                        fallback.entry(v).and_modify(|k| *k = k.min(w)).or_insert(w);
                        Ok(())
                    };
                    match (ea, eb) {
                        (Some(e), Some(g)) => {
                            let dot = x.dot(y).clamp(-1., 1.);
                            let step = if dot > 0.99999 {
                                if (e.width - g.width).abs() > 0.001 * (e.width + g.width) {
                                    return Err(format!(
                                        "weight discontinuity on straight corner v{v}"
                                    ));
                                }
                                (x + y)
                                    .try_normalize()
                                    .ok_or_else(|| format!("collapsed miter at v{v}"))?
                                    * (e.width + g.width)
                                    * 0.5
                            } else if dot < -0.99999 {
                                return Err(format!("collapsed miter at v{v}"));
                            } else {
                                (x * (e.width - dot * g.width) + y * (g.width - dot * e.width))
                                    / (1. - dot * dot)
                            };
                            if !step.is_finite() {
                                return Err(format!("invalid miter v{v}"));
                            }
                            both.insert((f, v), step);
                        }
                        (Some(e), None) => slide(b, e.width, x.dot(h))?,
                        (None, Some(g)) => slide(a, g.width, y.dot(l))?,
                        _ => (),
                    }
                }
            }
        }
        // Every shortened support has the same endpoint on both incident
        // faces. This prevents hairline cracks at unequal or tilted miters.
        let slide = |v: usize, q: usize| -> Vec3 {
            if !selected_degree.contains_key(&v) {
                return Vec3::ZERO;
            }
            let d = distances.get(&(v, q)).map_or_else(
                || fallback.get(&v).copied().unwrap_or(0.),
                |(sum, n)| *sum / *n as f32,
            );
            (src.p[q] - src.p[v]).normalize_or_zero() * d
        };
        let mut limiting = (0, 0);
        for (&e, hs) in &src.adj {
            for h in hs {
                let r = &src.faces[&h.f].loops[h.l];
                let m = r[(h.i + r.len() - 1) % r.len()].v;
                let n = r[(h.i + 2) % r.len()].v;
                let (a, b) = (h.a, h.b);
                let (pa, pb) = if offsets.contains_key(&e) {
                    (
                        both.get(&(h.f, a)).copied().unwrap_or_else(|| slide(a, m)),
                        both.get(&(h.f, b)).copied().unwrap_or_else(|| slide(b, n)),
                    )
                } else {
                    (slide(a, b), slide(b, a))
                };
                let delta = src.p[b] - src.p[a];
                let dir = delta
                    .try_normalize()
                    .ok_or_else(|| format!("collapsed {}", label(e)))?;
                let shrink = dir.dot(pa - pb);
                if !shrink.is_finite() {
                    return Err(format!("invalid bevel offset on {}", label(e)));
                }
                if shrink > 0. {
                    let limit = delta.length() / shrink;
                    if limit < stats.limit {
                        stats.limit = limit;
                        limiting = e;
                    }
                }
            }
        }
        if self.radius >= stats.limit * 0.99999 {
            return Err(format!(
                "bevel overlap edge={} limit_m={:.8}. Safe {} < {:.8} m",
                label(limiting),
                stats.limit * 0.99999,
                if self.width { "width" } else { "radius" },
                stats.limit * 0.99999
            ));
        }
        let mut out = src.clone();
        let mut roots = HashMap::new();
        let mut slide_ids = HashMap::new();
        let mut ends = HashMap::new();
        for (&f, face) in &mut out.faces {
            for r in &mut face.loops {
                let mut row = Vec::new();
                for i in 0..r.len() {
                    let c = r[i];
                    let v = c.v;
                    if !selected_degree.contains_key(&v) {
                        row.push(c);
                        continue;
                    }
                    let (a, b) = (r[(i + r.len() - 1) % r.len()], r[(i + 1) % r.len()]);
                    let (ea, eb) = (
                        offsets.contains_key(&edge(a.v, v)),
                        offsets.contains_key(&edge(v, b.v)),
                    );
                    let mut add = |delta: Vec3| {
                        let id = out.p.len();
                        out.p.push(src.p[v] + delta * self.radius);
                        roots.insert(id, v);
                        id
                    };
                    if let Some(&d) = both.get(&(f, v)) {
                        let j = add(d);
                        ends.insert((f, v), j);
                        let x = src.p[a.v] - src.p[v];
                        let y = src.p[b.v] - src.p[v];
                        let n = x.cross(y);
                        let mut cn = c.at(j);
                        if n.length_squared() > 1e-16 {
                            let tx = d.cross(y).dot(n) * self.radius / n.length_squared();
                            let ty = x.cross(d).dot(n) * self.radius / n.length_squared();
                            cn.uv = c.uv + (a.uv - c.uv) * tx + (b.uv - c.uv) * ty;
                        } else {
                            // A collinear border is a support vertex left by a cut.
                            cn.uv += Vec2::new(
                                d.dot(ns[&f].any_orthonormal_vector()),
                                d.dot(ns[&f].any_orthonormal_vector().cross(ns[&f])),
                            ) * self.radius;
                        }
                        row.push(cn);
                    } else {
                        for (other, selected) in [(a, ea), (b, eb)] {
                            if selected {
                                continue;
                            }
                            let step = slide(v, other.v);
                            let id = *slide_ids.entry((v, other.v)).or_insert_with(|| add(step));
                            let t = step.length() * self.radius / src.p[v].distance(src.p[other.v]);
                            row.push(c.mix(other, t, id));
                            if ea || eb {
                                ends.insert((f, v), id);
                            }
                        }
                    }
                }
                *r = row;
            }
            if face.n(&out.p).dot(ns[&f]) <= 0. {
                return Err(format!(
                    "bevel inverts f{f}, reduce size below {:.8}",
                    self.radius
                ));
            }
        }
        let mut profiles = BTreeMap::<(usize, Edge), Vec<usize>>::new();
        for (&e, op) in &offsets {
            let hs = &src.adj[&e];
            let (x, y) = (hs[0], hs[1]);
            let (a, b) = (x.a, x.b);
            let axis = (src.p[b] - src.p[a])
                .try_normalize()
                .ok_or_else(|| format!("collapsed {}", label(e)))?;
            let length = src.p[a].distance(src.p[b]);
            let mut profile = |v| -> Res<Vec<usize>> {
                let i = ends[&(x.f, v)];
                let j = ends[&(y.f, v)];
                let key = (v, edge(i, j));
                if let Some(cache) = profiles.get(&key) {
                    let mut chain = cache.clone();
                    if chain[0] != i {
                        chain.reverse();
                    }
                    return Ok(chain);
                }
                let mut chain = vec![i];
                let p = out.p[i] - src.p[v];
                let q = out.p[j] - src.p[v];
                let denom = (op.angle * 0.5).sin();
                for k in 1..self.segments {
                    let t = k as f32 / self.segments as f32;
                    let coef = |s: f32| {
                        let circular = ((op.angle * s * 0.5).sin() / denom).powi(2);
                        if self.profile < 0.5 {
                            circular + (s - circular) * (1. - 2. * self.profile)
                        } else {
                            circular.powf(1. + (self.profile - 0.5) * 2.)
                        }
                    };
                    let mut w = p * coef(1. - t) + q * coef(t);
                    if selected_degree[&v] != 2 {
                        w += axis * (p.lerp(q, t) - w).dot(axis);
                    }
                    let id = out.vertex(src.p[v] + w);
                    roots.insert(id, v);
                    chain.push(id);
                }
                chain.push(j);
                profiles.insert(key, chain.clone());
                Ok(chain)
            };
            let (left, right) = (profile(a)?, profile(b)?);
            let ((a0, b0), (b1, a1)) = (src.directed(x), src.directed(y));
            let strip = |k: usize, end: bool| {
                let t = k as f32 / self.segments as f32;
                let mut c = if end {
                    b0.mix(b1, t, right[k])
                } else {
                    a0.mix(a1, t, left[k])
                };
                c.uv = Vec2::new(if end { length } else { 0. }, t * self.radius * op.width);
                c.normal = if self.harden && self.segments > 1 {
                    ns[&x.f].lerp(ns[&y.f], t).normalize_or_zero()
                } else {
                    Vec3::ZERO
                };
                c
            };
            for k in 0..self.segments {
                let row = vec![
                    strip(k, true),
                    strip(k, false),
                    strip(k + 1, false),
                    strip(k + 1, true),
                ];
                let mut f = Face::single(row);
                let source = &src.faces[&if 2 * k < self.segments { x.f } else { y.f }];
                f.slot = self.slot.clone().unwrap_or_else(|| source.slot.clone());
                f.owner = "fillet".into();
                f.strength = 0.5;
                f.source = source.source;
                out.add(f);
            }
        }
        out.rebuild()?;
        let mut boundaries = BTreeMap::new();
        let mut from = BTreeMap::new();
        for h in out.adj.values() {
            if let [x] = h[..] {
                let (mut a, mut b) = out.directed(x);
                a.normal = Vec3::ZERO;
                a.custom = false;
                b.normal = Vec3::ZERO;
                b.custom = false;
                if boundaries.insert(b.v, (b, a.v)).is_some() {
                    return Err(format!("branching bevel patch v{}", b.v));
                }
                from.insert(b.v, x.f);
            }
        }
        for r in trace(boundaries)? {
            let v = *roots
                .get(&r[0].v)
                .ok_or("bevel produced an unowned opening")?;
            if r.iter().any(|c| roots.get(&c.v) != Some(&v)) {
                return Err(format!("incomplete bevel along v{v}"));
            }
            let degree = selected_degree[&v];
            let incident = incident_edges[&v].iter().map(|e| (e, &offsets[e]));
            let inward = incident.clone().any(|(_, d)| d.sign < 0.);
            let round = if degree == 1 {
                self.end
            } else if inward {
                self.inner
            } else {
                self.outer
            };
            // At a terminating edge, an adjacent flat face may already
            // occupy the arc segment (notably the outside of a hole).
            // Replace its chord by the actual profile rather than overlaying
            // a second coplanar patch with reversed winding.
            let chords: Vec<_> = r
                .iter()
                .enumerate()
                .filter(|(_, c)| src.faces.contains_key(&from[&c.v]))
                .map(|(i, c)| (i, from[&c.v]))
                .collect();
            if let [(i, k)] = chords[..] {
                let start = r[(i + 1) % r.len()].v;
                let end = r[i].v;
                let face = out.faces.get_mut(&k).unwrap();
                let n = ns[&k];
                let origin = out.p[start];
                let same_plane = r
                    .iter()
                    .all(|c| (out.p[c.v] - origin).dot(n).abs() < (self.radius * 1e-4).max(1e-7));
                let x = out.p[end] - origin;
                let boundary = face
                    .loops
                    .iter_mut()
                    .find(|row| pairs(row).any(|(a, b)| a.v == start && b.v == end))
                    .ok_or("missing termination chord")?;
                let at = boundary.iter().position(|c| c.v == start).unwrap();
                let (a, b) = (boundary[at], boundary[(at + 1) % boundary.len()]);
                let q = boundary[(at + 2) % boundary.len()];
                let y = out.p[q.v] - origin;
                let det = x.cross(y).dot(n);
                if same_plane && det.abs() > 1e-14 && (!round || det < 0.) {
                    let mut arc = Vec::new();
                    for j in 2..r.len() {
                        let idx = r[(i + j) % r.len()].v;
                        let d = out.p[idx] - origin;
                        let mut point = a.mix(b, (j - 1) as f32 / (r.len() - 1) as f32, idx);
                        point.uv = a.uv
                            + ((b.uv - a.uv) * d.cross(y).dot(n)
                                + (q.uv - a.uv) * x.cross(d).dot(n))
                                / det;
                        arc.push(point);
                    }
                    boundary.splice(at + 1..at + 1, arc);
                    continue;
                }
            }
            let source = out.faces[&from[&r[0].v]].clone();
            let mut face = source.generated(r.clone(), "fillet", &out.p);
            if let Some(mat) = &self.slot {
                face.slot = mat.clone();
            }
            if !round && face.triangulate(&out.p).is_ok() {
                out.add(face);
                continue;
            }
            let mean = r.iter().map(|c| out.p[c.v]).sum::<Vec3>() / r.len() as f32;
            let mut center = mean;
            let mut sphere = None;
            if round && degree >= 3 && !self.width {
                // Least-squares intersection of the inward support planes.
                // A regular five-way junction is just as well-defined as a
                // trihedral corner. Mixed signs fall back to the fan mean.
                let mut a = DMat3::ZERO;
                let mut b = DVec3::ZERO;
                let mut signs = BTreeSet::new();
                let mut seen_faces = FaceSet::new();
                for (e, o) in incident {
                    signs.insert(o.sign > 0.);
                    for h in &src.adj[e] {
                        if seen_faces.insert(h.f) {
                            let n = ns[&h.f].as_dvec3();
                            a += DMat3::from_cols(n * n.x, n * n.y, n * n.z);
                            b -= n * ((self.radius * o.sign) as f64);
                        }
                    }
                }
                if a.determinant().abs() > 1e-10 && signs.len() == 1 {
                    let q = src.p[v] + (a.inverse() * b).as_vec3();
                    let point = q + (mean - q).normalize_or_zero() * self.radius;
                    if point.distance(mean) < self.radius && point.is_finite() {
                        center = point;
                        sphere = Some(q);
                    }
                }
            } else if round && degree == 1 {
                // A point drawn toward the old sharp corner can escape a
                // circular arc and fold the cap. Keep the projection inside
                // the profile, sizing the end relief by its closest support.
                let n = face.n(&out.p);
                let clearance = pairs(&r)
                    .map(|(a, b)| {
                        let ab = out.p[b.v] - out.p[a.v];
                        ab.normalize_or_zero().cross(mean - out.p[a.v]).dot(n)
                    })
                    .fold(self.radius, f32::min);
                if clearance > 0. {
                    center = mean - n * clearance * 0.25;
                }
            }
            let mid = out.vertex(center);
            let center_c = Corner::average(&r, mid);
            for (a, b) in pairs(&r) {
                let mut tri = vec![a, b, center_c];
                if let Some(q) = sphere.filter(|_| self.harden) {
                    for c in &mut tri {
                        c.normal =
                            (out.p[c.v] - q).normalize_or_zero() * if inward { -1. } else { 1. };
                    }
                }
                out.add(face.generated(tri, "fillet", &out.p));
            }
        }
        if self.harden {
            // A later weighted-normal pass must not bend the shoulder of
            // a broad plane into the fillet. Explicit source normals take
            // precedence, and each rounded strip keeps its own profile.
            for (&id, face) in &mut out.faces {
                let support = ns.get(&id);
                for p in face.loops.iter_mut().flatten() {
                    if !p.custom
                        && roots.contains_key(&p.v)
                        && let Some(n) = support
                    {
                        p.normal = *n;
                        p.custom = true;
                    } else if support.is_none() && p.normal != Vec3::ZERO {
                        p.custom = true;
                    }
                }
            }
        }
        out.rebuild()?;
        out.check()?;
        Ok((out, stats))
    }
}
