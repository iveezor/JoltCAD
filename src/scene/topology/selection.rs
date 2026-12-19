//! Selections store identities, not mutable render indices. A modifier can
//! alternatively store a predicate and re-resolve it on every evaluation.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Selection {
    Faces(FaceSet),
    Edges(EdgeSet),
    Vertices(FaceSet),
}
pub(super) type Selections = BTreeMap<String, Selection>;
pub(super) fn index(s: &str) -> Res<usize> {
    s.parse()
        .map_err(|_| format!("expected nonnegative index, got {s:.30}"))
}
pub(super) fn vertex_id(s: &str) -> Res<usize> {
    index(s.strip_prefix('v').unwrap_or(s))
}
pub(super) fn face_id(s: &str) -> Res<usize> {
    index(s.strip_prefix('f').unwrap_or(s))
}
pub(super) fn edge_id(s: &str) -> Res<Edge> {
    let (a, b) = s
        .strip_prefix('e')
        .unwrap_or(s)
        .split_once('-')
        .ok_or("edge requires eA-B")?;
    Ok(edge(index(a)?, index(b)?))
}
pub(super) fn axis(s: &str) -> Res<usize> {
    match s {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        _ => Err("expected x, y or z".into()),
    }
}
fn list<T: Ord>(expr: &str, parse: fn(&str) -> Res<T>) -> Res<BTreeSet<T>> {
    expr.split(',').map(parse).collect()
}
impl Selection {
    pub fn len(&self) -> usize {
        match self {
            Self::Faces(s) | Self::Vertices(s) => s.len(),
            Self::Edges(s) => s.len(),
        }
    }
    pub fn ids(&self, skip: usize) -> String {
        let names: Vec<_> = match self {
            Self::Faces(s) => s
                .iter()
                .skip(skip)
                .take(32)
                .map(|v| format!("f{v}"))
                .collect(),
            Self::Edges(s) => s.iter().skip(skip).take(32).map(|&e| label(e)).collect(),
            Self::Vertices(s) => s
                .iter()
                .skip(skip)
                .take(32)
                .map(|v| format!("v{v}"))
                .collect(),
        };
        format!(
            "count={} {}{}",
            self.len(),
            names.join(" "),
            if self.len().saturating_sub(skip) > 32 {
                " ..."
            } else {
                ""
            }
        )
    }
    fn combine(&mut self, other: Self, op: &str) -> Res<()> {
        fn apply<T: Ord>(a: &mut BTreeSet<T>, mut b: BTreeSet<T>, op: &str) -> Res<()> {
            match op {
                "or" => a.append(&mut b),
                "and" => a.retain(|v| b.contains(v)),
                "minus" => a.retain(|v| !b.contains(v)),
                _ => return Err("use or, and, minus or invert".into()),
            }
            Ok(())
        }
        match (self, other) {
            (Self::Faces(a), Self::Faces(b)) | (Self::Vertices(a), Self::Vertices(b)) => {
                apply(a, b, op)
            }
            (Self::Edges(a), Self::Edges(b)) => apply(a, b, op),
            _ => Err("selection kind mismatch".into()),
        }
    }
    pub fn check(&self, c: &Cage) -> Res<()> {
        if self.len() == 0 {
            return Err("empty selection".into());
        }
        let absent: Vec<String> = match self {
            Self::Faces(s) => s
                .iter()
                .filter(|v| !c.faces.contains_key(v))
                .take(12)
                .map(|v| format!("f{v}"))
                .collect(),
            Self::Edges(s) => s
                .iter()
                .filter(|v| !c.adj.contains_key(v))
                .take(12)
                .map(|&e| label(e))
                .collect(),
            Self::Vertices(s) => {
                let valid = c.incident();
                s.iter()
                    .filter(|x| !valid.contains_key(x) && !c.loose.contains(*x))
                    .take(12)
                    .map(|v| format!("v{v}"))
                    .collect()
            }
        };
        if absent.is_empty() {
            Ok(())
        } else {
            Err(format!("broken selection, missing {}", absent.join(" ")))
        }
    }
}

impl Cage {
    pub fn plane(&self, ax: usize, value: &str) -> Res<f32> {
        let pos = self
            .adj
            .keys()
            .flat_map(|&(a, b)| [self.p[a][ax], self.p[b][ax]]);
        match value {
            "min" => Ok(pos.fold(f32::INFINITY, f32::min)),
            "max" => Ok(pos.fold(f32::NEG_INFINITY, f32::max)),
            n => scalar(n),
        }
    }
    fn walk(&self, seed: Edge, ring: bool) -> Res<EdgeSet> {
        if !self.adj.contains_key(&seed) {
            return Err(format!("missing {}", label(seed)));
        }
        let mut found = EdgeSet::from([seed]);
        let mut queue = vec![seed];
        let incident = self.incident();
        while let Some((x, y)) = queue.pop() {
            let mut visit = |e: Edge| {
                if found.insert(e) {
                    queue.push(e);
                }
            };
            let sides = &self.adj[&(x, y)];
            if ring {
                for h in sides {
                    let f = &self.faces[&h.f];
                    if f.loops.len() != 1 || f.loops[0].len() != 4 {
                        return Err(format!("ambiguous ring at f{} by {}", h.f, label((x, y))));
                    }
                    let r = &f.loops[0];
                    visit(edge(r[(h.i + 2) % 4].v, r[(h.i + 3) % 4].v));
                }
            } else {
                for (a, b) in [(x, y), (y, x)] {
                    let next: Vec<_> = incident[&a]
                        .iter()
                        .filter(|&&v| v != b)
                        .map(|&v| edge(a, v))
                        .filter(|e| {
                            if sides.len() == 1 {
                                self.adj[e].len() == 1
                            } else {
                                self.adj[e]
                                    .iter()
                                    .all(|face| sides.iter().all(|h| face.f != h.f))
                            }
                        })
                        .collect();
                    match next.as_slice() {
                        [] => (),
                        [e] => visit(*e),
                        _ => {
                            return Err(format!(
                                "ambiguous loop at v{a}, {}",
                                Selection::Edges(next.into_iter().collect()).ids(0)
                            ));
                        }
                    }
                }
            }
        }
        Ok(found)
    }
    fn island(&self, seed: usize) -> Res<FaceSet> {
        if !self.faces.contains_key(&seed) {
            return Err(format!("missing f{seed}"));
        }
        let mut found = FaceSet::from([seed]);
        let mut queue = vec![seed];
        while let Some(k) = queue.pop() {
            for e in self.faces[&k].edges() {
                for h in &self.adj[&e] {
                    if found.insert(h.f) {
                        queue.push(h.f);
                    }
                }
            }
        }
        Ok(found)
    }
    pub fn selection(
        &self,
        names: &Selections,
        base: &str,
        kind: &str,
        expr: &str,
    ) -> Res<Selection> {
        use Selection::*;
        let tokens = expr.split(':').take(8).collect::<Vec<_>>();
        let named = |key: &str| -> Res<&Selection> {
            let s = names
                .get(key.trim_start_matches('@'))
                .ok_or_else(|| format!("unknown selection {key:.50}"))?;
            s.check(self)?;
            Ok(s)
        };
        if let Some(key) = expr.strip_prefix('@') {
            let s = named(key)?;
            if !matches!(
                (kind, s),
                ("face", Faces(_)) | ("edge", Edges(_)) | ("vertex", Vertices(_))
            ) {
                return Err(format!("selection {key} is not {kind}"));
            }
            return Ok(s.clone());
        }
        let result = match (kind, tokens.as_slice()) {
            ("face", ["all"]) => Faces(self.faces.keys().copied().collect()),
            ("edge", ["all"]) => Edges(self.adj.keys().copied().collect()),
            ("vertex", ["all"]) => Vertices(
                self.incident()
                    .into_keys()
                    .chain(self.loose.iter().copied())
                    .collect(),
            ),
            (k, [ax @ ("x" | "y" | "z"), level]) => {
                let i = axis(ax)?;
                let t = self.plane(i, level)?;
                let test = |v: usize| (self.p[v][i] - t).abs() <= (1e-6f32).max(t.abs() * 1e-6);
                match k {
                    "face" => Faces(
                        self.faces
                            .iter()
                            .filter(|(_, f)| f.corners().all(|c| test(c.v)))
                            .map(|(&i, _)| i)
                            .collect(),
                    ),
                    "edge" => Edges(
                        self.adj
                            .keys()
                            .copied()
                            .filter(|&(a, b)| test(a) && test(b))
                            .collect(),
                    ),
                    "vertex" => {
                        Vertices(self.incident().into_keys().filter(|&x| test(x)).collect())
                    }
                    _ => return Err("selection kind must be face, edge or vertex".into()),
                }
            }
            ("face", ["material", slot]) => Faces(
                self.faces
                    .iter()
                    .filter(|(_, f)| {
                        if f.slot.is_empty() {
                            base == *slot
                        } else {
                            f.slot == *slot
                        }
                    })
                    .map(|(&i, _)| i)
                    .collect(),
            ),
            ("face", ["owner", owner]) => Faces(
                self.faces
                    .iter()
                    .filter(|(_, f)| f.owner == *owner)
                    .map(|(&i, _)| i)
                    .collect(),
            ),
            ("face", ["source", id]) => {
                let k = face_id(id)?;
                Faces(
                    self.faces
                        .iter()
                        .filter(|(_, f)| f.source == Some(k))
                        .map(|(&i, _)| i)
                        .collect(),
                )
            }
            ("face", ["island", id]) => Faces(self.island(face_id(id)?)?),
            ("face", ["normal", dir]) => {
                let i = axis(dir.trim_start_matches(['-', '+']))?;
                let sign = if dir.starts_with('-') { -1. } else { 1. };
                Faces(
                    self.faces
                        .iter()
                        .filter(|(_, f)| f.n(&self.p)[i] * sign > 0.99999)
                        .map(|(&k, _)| k)
                        .collect(),
                )
            }
            ("face", ["incident", name]) => {
                let Edges(selected) = named(name)? else {
                    return Err("incident expects named edges".into());
                };
                Faces(
                    selected
                        .iter()
                        .flat_map(|e| self.adj[e].iter().map(|h| h.f))
                        .collect(),
                )
            }
            ("edge", ["boundary", name]) => {
                let Faces(selected) = named(name)? else {
                    return Err("boundary expects named faces".into());
                };
                Edges(
                    self.adj
                        .iter()
                        .filter(|(_, h)| h.iter().filter(|x| selected.contains(&x.f)).count() == 1)
                        .map(|(&e, _)| e)
                        .collect(),
                )
            }
            ("edge", ["rim", owner]) => Edges(
                self.adj
                    .iter()
                    .filter(|(_, h)| {
                        h.iter()
                            .filter(|x| self.faces[&x.f].owner == *owner)
                            .count()
                            == 1
                    })
                    .map(|(&e, _)| e)
                    .collect(),
            ),
            ("edge", ["open"]) => Edges(
                self.adj
                    .iter()
                    .filter(|(_, h)| h.len() == 1)
                    .map(|(&e, _)| e)
                    .collect(),
            ),
            ("edge", ["sharp"]) => Edges(
                self.marks
                    .iter()
                    .filter(|(_, m)| m.sharp)
                    .map(|(&e, _)| e)
                    .collect(),
            ),
            ("edge", ["weighted"]) => Edges(
                self.marks
                    .iter()
                    .filter(|(_, m)| m.weight > 0.)
                    .map(|(&e, _)| e)
                    .collect(),
            ),
            ("edge", [k @ ("loop" | "ring"), e]) => Edges(self.walk(edge_id(e)?, *k == "ring")?),
            ("edge", [k @ ("angle" | "curvature"), lo, hi @ ..]) if hi.len() <= 1 => {
                let lo = scalar(lo)?;
                let hi = scalar(hi.first().unwrap_or(&"180"))?;
                if lo > hi || hi > 180. || lo < if *k == "angle" { 0. } else { -180. } {
                    return Err("angle 0..180 or signed curvature -180..180".into());
                }
                let ns = self.normals();
                Edges(
                    self.adj
                        .iter()
                        .filter(|(_, h)| {
                            let [x, y] = h[..] else {
                                return false;
                            };
                            let (m, n) = (ns[&x.f], ns[&y.f]);
                            let d = (self.p[x.b] - self.p[x.a]).normalize_or_zero();
                            let mut angle = m.cross(n).dot(d).atan2(m.dot(n)).to_degrees();
                            if *k == "angle" {
                                angle = angle.abs();
                            }
                            angle >= lo && angle <= hi
                        })
                        .map(|(&e, _)| e)
                        .collect(),
                )
            }
            ("vertex", ["of", name]) => match named(name)? {
                Faces(fs) => Vertices(
                    fs.iter()
                        .flat_map(|i| self.faces[i].corners().map(|c| c.v))
                        .collect(),
                ),
                Edges(es) => Vertices(es.iter().flat_map(|&(a, b)| [a, b]).collect()),
                Vertices(v) => Vertices(v.clone()),
            },
            ("edge", [ids]) => Edges(list(ids, edge_id)?),
            ("face", [ids]) => Faces(list(ids, face_id)?),
            ("vertex", [ids]) => Vertices(list(ids, vertex_id)?),
            _ => return Err(format!("unknown {kind} predicate {expr:.60}")),
        };
        result.check(self)?;
        Ok(result)
    }
    pub fn pick(
        &self,
        names: &Selections,
        base: &str,
        kind: &str,
        terms: &[&str],
    ) -> Res<Selection> {
        let (first, mut rest) = terms.split_first().ok_or("missing predicate")?;
        if terms.len() > 65 {
            return Err("at most 65 selection tokens".into());
        }
        let mut result = self.selection(names, base, kind, first)?;
        while !rest.is_empty() {
            match rest {
                ["invert", more @ ..] => {
                    let mut all = self.selection(names, base, kind, "all")?;
                    all.combine(result, "minus")?;
                    result = all;
                    rest = more;
                }
                [op, expr, more @ ..] => {
                    result.combine(self.selection(names, base, kind, expr)?, op)?;
                    rest = more;
                }
                _ => return Err("expected operation and predicate or invert".into()),
            }
        }
        result.check(self)?;
        Ok(result)
    }
}
