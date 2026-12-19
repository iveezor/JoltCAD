//! Quarantine damaged input outside the render graph. A repair addresses
//! explicit IDs only. A draft is promoted to a new object only after audit.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Draft {
    pub cage: Arc<Cage>,
    previous: Option<Arc<Cage>>,
}
fn projection(c: &Cage, (a, b): Edge, v: usize, tol: f32) -> Option<f32> {
    if a == v || b == v {
        return None;
    }
    let (x, y, q) = (c.p[a].as_dvec3(), c.p[b].as_dvec3(), c.p[v].as_dvec3());
    let t = (q - x).dot(y - x) / (y - x).length_squared();
    if t > 1e-7 && t < 1. - 1e-7 && x.lerp(y, t).distance(q) <= tol as f64 {
        Some(t as f32)
    } else {
        None
    }
}
fn shell(c: &Cage, start: usize) -> Res<(BTreeMap<usize, bool>, bool, f64)> {
    if !c.faces.contains_key(&start) {
        return Err(format!("missing f{start}"));
    }
    let mut queue = vec![start];
    let mut flip = BTreeMap::from([(start, false)]);
    let mut closed = true;
    let mut volume = 0.;
    let origin = c.p[c.faces[&start].loops[0][0].v].as_dvec3();
    while let Some(i) = queue.pop() {
        let f = &c.faces[&i];
        for e in f.edges() {
            let h = &c.adj[&e];
            let [a, b] = h[..] else {
                closed = false;
                continue;
            };
            let j = if a.f == i { b.f } else { a.f };
            let reversed = flip[&i] ^ (a.a == b.a);
            if let Some(&old) = flip.get(&j) {
                if old != reversed {
                    return Err(format!("non-orientable f{i} and f{j} at {}", label(e)));
                }
            } else {
                queue.push(j);
                flip.insert(j, reversed);
            }
        }
        for r in &f.loops {
            let pos = |j: usize| c.p[r[j].v].as_dvec3() - origin;
            let vol: f64 = (1..r.len() - 1)
                .map(|j| pos(0).dot(pos(j).cross(pos(j + 1))) / 6.)
                .sum();
            volume += if flip[&i] { -vol } else { vol };
        }
    }
    Ok((flip, closed, volume))
}
fn absolute_tolerance(c: &Cage) -> f32 {
    let span = c.bounds().map_or(0., |(lo, hi)| (hi - lo).max_element());
    (span * 2e-7).max(1e-9)
}
fn face_renderable(f: &Face, p: &[Vec3], tris: &[[usize; 3]]) -> bool {
    let n = f.n(p);
    let corners: Vec<_> = f.corners().collect();
    tris.iter().all(|&ids| {
        let [a, b, c] = ids.map(|i| p[corners[i].v]);
        let [u, v, w] = ids.map(|i| corners[i].uv);
        let area = (b - a).cross(c - a);
        area.is_finite()
            && area.length_squared() > 0.
            && area.dot(n) > 0.
            && (v - u).perp_dot(w - u) != 0.
    })
}
fn load_object(s: &Scene, name: &str) -> Res<Arc<Cage>> {
    if let Some(m) = model(s, name) {
        return Ok(m.base.clone());
    }
    Ok(Arc::new(Cage::from_mesh(&s.get(name)?.mesh, "planes")?))
}
pub(super) fn volume_check(c: &Cage) -> Res<()> {
    if c.sheet {
        return Ok(());
    }
    let mut todo: FaceSet = c.faces.keys().copied().collect();
    while let Some(k) = todo.pop_first() {
        let (shell, closed, v) = shell(c, k)?;
        if closed && v <= 0. {
            return Err(format!("inverted or collapsed shell at f{k}"));
        }
        for id in shell.keys() {
            todo.remove(id);
        }
    }
    Ok(())
}

fn report(c: &Cage) -> Res<Vec<String>> {
    let mut problems = vec![];
    let mut positions = HashMap::new();
    let ids = c.live_vertices();
    for &i in &ids {
        if let Some(j) = positions.insert(surface::key(c.p[i].into()), i) {
            problems.push(format!("duplicate_vertex v{j} v{i}"));
        }
        if c.loose.contains(&i) {
            problems.push(format!("loose v{i}"));
        }
    }
    for v in c.disconnected_fans() {
        problems.push(format!("nonmanifold_vertex v{v}"));
    }
    let mut faces = HashMap::new();
    let mut valid = Vec::new();
    for (&id, f) in &c.faces {
        let mut key: Vec<_> = f.corners().map(|x| surface::key(c.p[x.v].into())).collect();
        key.sort_unstable();
        if let Some(j) = faces.insert(key, id) {
            problems.push(format!("duplicate_face f{j} f{id}"));
        }
        let longest = f
            .edges()
            .map(|(a, b)| c.p[a].distance_squared(c.p[b]))
            .fold(0., f32::max);
        let sliver = f.area(&c.p).length() <= 1e-6 * longest;
        if sliver {
            problems.push(format!("sliver f{id}"));
        }
        match f.triangulate(&c.p) {
            Err(e) => problems.push(format!("invalid f{id} {e}")),
            Ok(tris) => valid.push((id, sliver, tris)),
        }
    }
    let mut remaining: FaceSet = c.faces.keys().copied().collect();
    while let Some(k) = remaining.pop_first() {
        match shell(c, k) {
            Ok((component, closed, volume)) => {
                if closed && volume <= 0. {
                    problems.push(format!("inverted_shell f{k} volume={volume:.8}"));
                }
                for id in component.keys() {
                    remaining.remove(id);
                }
            }
            Err(msg) => {
                problems.push(msg.replacen("non-orientable", "non_orientable", 1));
                for id in c.island(k)? {
                    remaining.remove(&id);
                }
            }
        }
    }
    let (lo, hi) = c.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let span = hi - lo;
    let tol = (span.max_element() * 2e-7).max(1e-9);
    let mut order: Vec<usize> = ids.iter().copied().collect();
    let ax = span.max_position();
    order.sort_by(|&a, &b| c.p[a][ax].total_cmp(&c.p[b][ax]));
    let mut work = 0usize;
    let mut edges_open = EdgeSet::new();
    for (&e, h) in &c.adj {
        match h.as_slice() {
            [a, b] if a.a != b.b => {
                problems.push(format!("winding {} f{} f{}", label(e), a.f, b.f))
            }
            [_, _] => (),
            [_] => {
                edges_open.insert(e);
            }
            _ => problems.push(format!(
                "nonmanifold {} faces={:?}",
                label(e),
                h.iter().take(16).map(|x| x.f).collect::<Vec<_>>()
            )),
        }
        let (x, y) = (c.p[e.0][ax], c.p[e.1][ax]);
        let lo = order.partition_point(|&i| c.p[i][ax] < x.min(y) - tol);
        for &v in &order[lo..] {
            if c.p[v][ax] > x.max(y) + tol {
                break;
            }
            work += 1;
            if work > 8_000_000 {
                return Err("junction search exceeds budget, split the repair draft".into());
            }
            if work.trailing_zeros() >= 12 {
                crate::operation::checkpoint()?;
            }
            if projection(c, e, v, tol).is_some() {
                problems.push(format!("t_junction {} v{v}", label(e)));
            }
            if problems.len() >= 8192 {
                return Err("more than 8192 issues, split the repair draft".into());
            }
        }
    }
    if !c.sheet && !edges_open.is_empty() {
        match c.boundaries() {
            Ok(loops) => {
                for row in loops {
                    problems.push(format!(
                        "hole {} edges={}",
                        label(edge(row[0].v, row[1].v)),
                        row.len()
                    ));
                }
            }
            Err(_) => {
                for e in edges_open {
                    problems.push(format!("open {}", label(e)));
                }
            }
        }
    }
    // Invalid UVs are separately reported. Use a private projected copy for
    // contact tests so one invalid chart cannot hide unrelated collisions.
    let mut usable = Cage {
        p: c.p.clone(),
        sheet: true,
        ..Cage::default()
    };
    for (k, sliver, tris) in valid {
        let mut f = c.faces[&k].clone();
        f.project(&c.p);
        if face_renderable(&f, &c.p, &tris) {
            usable.faces.insert(k, f);
        } else if !sliver {
            problems.push(format!("invalid f{k} collapsed or folded triangle"));
        }
    }
    if !usable.faces.is_empty() {
        let out = usable.render()?;
        for (a, b, flat) in intersections(&out, 1024)? {
            problems.push(format!(
                "{} f{a} f{b}",
                if flat {
                    "coplanar_overlap"
                } else {
                    "self_intersection"
                }
            ));
        }
    }
    problems.sort();
    problems.dedup();
    Ok(problems)
}
fn selected_vertices(c: &Cage, expr: &str) -> Res<FaceSet> {
    let ids = c.live_vertices();
    let mut selected = FaceSet::new();
    for name in expr.split(',') {
        let v = vertex_id(name)?;
        if !ids.contains(&v) {
            return Err(format!("missing v{v}"));
        }
        selected.insert(v);
    }
    Ok(selected)
}
fn fix(c: &mut Cage, args: &[&str]) -> Res<()> {
    let mut filled = false;
    match args {
        ["drop", expr] => {
            let before = c.live_vertices();
            let mut selected = FaceSet::new();
            for item in expr.split(',') {
                let k = face_id(item)?;
                if !selected.insert(k) || c.faces.remove(&k).is_none() {
                    return Err(format!("missing or repeated f{k}"));
                }
            }
            let used: FaceSet = c
                .faces
                .values()
                .flat_map(|f| f.corners().map(|p| p.v))
                .collect();
            c.loose = before.difference(&used).copied().collect();
        }
        ["loose", expr] => {
            for v in selected_vertices(c, expr)? {
                if !c.loose.remove(&v) {
                    return Err(format!("v{v} is still in use"));
                }
            }
        }
        ["weld", a, b] => {
            let vs = selected_vertices(c, &format!("{a},{b}"))?;
            if vs.len() != 2 {
                return Err("weld expects two distinct vertex IDs".into());
            }
            c.merge(&vs, absolute_tolerance(c))?;
        }
        ["junction", e, j] => {
            let e = edge_id(e)?;
            if !c.adj.contains_key(&e) {
                return Err(format!("missing {}", label(e)));
            }
            let v = vertex_id(j)?;
            if !c.live_vertices().contains(&v) {
                return Err(format!("missing v{v}"));
            }
            let t = projection(c, e, v, absolute_tolerance(c))
                .ok_or_else(|| format!("v{v} is not inside {}", label(e)))?;
            c.divide_edges(&BTreeMap::from([(e, (v, t))]))?;
            c.loose.remove(&v);
        }
        ["orient", seed] => {
            let (flips, closed, volume) = shell(c, face_id(seed)?)?;
            for (i, flip) in flips {
                if flip ^ (closed && volume < 0.) {
                    c.faces.get_mut(&i).unwrap().flip();
                }
            }
        }
        ["flip", f] => c.faces.get_mut(&face_id(f)?).ok_or("missing face")?.flip(),
        ["fill", e] => {
            let e = edge_id(e)?;
            let r = c
                .boundaries()?
                .into_iter()
                .find(|r| pairs(r).any(|(a, b)| edge(a.v, b.v) == e))
                .ok_or("edge is not on an unbranched boundary")?;
            c.fill(&pairs(&r).map(|(a, b)| edge(a.v, b.v)).collect(), None)?;
            filled = true;
        }
        ["move", expr, x, y, z] => {
            let points = selected_vertices(c, expr)?;
            let d = vec3(&[x, y, z])?;
            for &v in &points {
                c.p[v] += d;
            }
            for f in c.faces.values_mut() {
                if f.corners().any(|p| points.contains(&p.v)) {
                    for p in f.loops.iter_mut().flatten() {
                        if !p.custom {
                            p.normal = Vec3::ZERO;
                        }
                    }
                    if f.triangulate(&c.p)
                        .is_ok_and(|tris| !face_renderable(f, &c.p, &tris))
                    {
                        f.project(&c.p);
                    }
                }
            }
        }
        _ => return Err("invalid repair operation or values, see help repair".into()),
    }
    c.rebuild()?;
    if filled && c.sheet && !c.has_open_edges() {
        c.sheet = false;
    }
    Ok(())
}
pub(super) fn query(s: &Scene, op: &str, name: &str, args: &[&str]) -> Res<String> {
    let source = if let Some(d) = s.topology.drafts.get(name) {
        d.cage.clone()
    } else {
        load_object(s, name)?
    };
    let before = report(&source)?;
    let (issues, skip, header) = if op == "repair_preview" {
        let mut c = (*source).clone();
        fix(&mut c, args)?;
        let mut after = report(&c)?;
        let header = format!("preview issues={}->{} ", before.len(), after.len());
        let a: BTreeSet<_> = before.iter().collect();
        let b: BTreeSet<_> = after.iter().collect();
        let removed = a.difference(&b).map(|x| format!("removed {x}"));
        let added = b.difference(&a).map(|x| format!("added {x}"));
        after = removed.chain(added).collect();
        (after, 0, header)
    } else {
        let n = before.len();
        (before, offset(args)?, format!("issues={n} "))
    };
    Ok(format!("{name} {header}{}", paginate(issues, skip)))
}
pub(super) fn edit(s: &mut Scene, op: &str, name: &str, args: &[&str]) -> Res<()> {
    id(name)?;
    match (op, args) {
        ("repair_stage", args) => {
            if s.objects.contains_key(name) || s.topology.drafts.contains_key(name) {
                return Err("use a new draft ID".into());
            }
            let c = match args {
                ["from", src] => load_object(s, src)?,
                [kind @ ("sheet" | "solid"), rest @ ..] => {
                    Arc::new(input::parse(rest, *kind == "sheet")?)
                }
                _ => {
                    return Err(
                        "repair_stage newID from source | sheet|solid vertices / faces".into(),
                    );
                }
            };
            let mut size = c.p.len() + c.adj.len();
            for d in s.topology.drafts.values() {
                size += d.cage.p.len() + d.cage.adj.len();
            }
            if size > MAX_CORNERS || s.topology.drafts.len() >= 128 {
                return Err("repair draft storage budget".into());
            }
            Arc::make_mut(&mut s.topology).drafts.insert(
                name.into(),
                Draft {
                    cage: c,
                    previous: None,
                },
            );
        }
        ("repair", args) => {
            let d = Arc::make_mut(&mut s.topology)
                .drafts
                .get_mut(name)
                .ok_or("use repair_stage first")?;
            let mut c = (*d.cage).clone();
            fix(&mut c, args)?;
            d.previous = Some(std::mem::replace(&mut d.cage, Arc::new(c)));
        }
        ("repair_back", []) => {
            let d = Arc::make_mut(&mut s.topology)
                .drafts
                .get_mut(name)
                .ok_or("missing repair draft")?;
            let prev = d.previous.take().ok_or("no previous repair")?;
            d.previous = Some(std::mem::replace(&mut d.cage, prev));
        }
        ("repair_apply", suffix) => {
            let d = Arc::make_mut(&mut s.topology)
                .drafts
                .remove(name)
                .ok_or("missing repair draft")?;
            if let Some(problem) = report(&d.cage)?.first() {
                return Err(format!("unresolved {problem}"));
            }
            input::insert(s, name, Arc::unwrap_or_clone(d.cage), suffix)?;
        }
        ("repair_discard", []) => {
            Arc::make_mut(&mut s.topology)
                .drafts
                .remove(name)
                .ok_or("missing repair draft")?;
        }
        _ => return Err(format!("invalid arguments for {op}")),
    }
    Ok(())
}

impl Draft {
    pub(super) fn history_cost(&self) -> usize {
        cage_cost(&self.cage) + self.previous.as_deref().map_or(0, cage_cost)
    }
}
