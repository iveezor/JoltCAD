//! Local UV edits share topology by exact position *and* UV, independently
//! of split normals. Each named island is retained by its first stable face.
use super::*;
type Position = [u32; 3];
type Key = [Position; 2];
type Node = (Position, [u32; 2]);
fn node(m: &Mesh, v: u32) -> Node {
    (
        surface::key(m.positions[v as usize]),
        m.uvs[v as usize].map(crate::parse::f32_key),
    )
}
fn edge(m: &Mesh, f: usize, i: usize) -> (Key, [u32; 2]) {
    let t = m.indices.as_chunks::<3>().0[f];
    let ids = [t[i], t[(i + 1) % 3]];
    let key = ids.map(|v| surface::key(m.positions[v as usize]));
    if key[0] < key[1] {
        (key, ids)
    } else {
        ([key[1], key[0]], [ids[1], ids[0]])
    }
}
fn parse_edge(m: &Mesh, value: &str) -> Res<(usize, usize)> {
    let [f, i] = tuple::<2>(value)?;
    Ok((
        integer(f, "face", 0, (m.indices.len() / 3 - 1) as u32)? as usize,
        integer(i, "edge", 0, 2)? as usize,
    ))
}
fn index(m: &Mesh, value: &str) -> Res<u32> {
    integer(value, "vertex", 0, (m.positions.len() - 1) as u32)
}
#[derive(Clone, Default, Debug)]
pub(super) struct Marks {
    pins: BTreeSet<u32>,
    seams: BTreeSet<Key>,
}
impl Marks {
    pub(super) fn clear_edges(&mut self) {
        self.seams.clear()
    }
    pub(super) fn history_cost(&self) -> usize {
        128 + self.pins.len() * 24 + self.seams.len() * 48
    }
}
pub(super) fn list(s: &Scene, name: &str, args: &[&str]) -> Res<String> {
    let m = &s.get(name)?.mesh;
    let (labels, count) = atlas::islands(m);
    let offset = match args {
        [] => 0,
        [i] => integer(i, "island offset", 0, count as u32)? as usize,
        _ => return Err("uvislands id [offset]".into()),
    };
    let marks = s.texturing.marks.get(name);
    let slots = s
        .texturing
        .slots
        .get(name)
        .map(|slot| slot.keys().copied().collect::<Vec<_>>())
        .unwrap_or_default();
    let mut result = format!(
        "{name} islands={count} pinned={} marked_edges={} channels={slots:?}",
        marks.map_or(0, |v| v.pins.len()),
        marks.map_or(0, |v| v.seams.len())
    );
    let end = (offset + 24).min(count);
    let mut rows = vec![(usize::MAX, 0, Vec2::INFINITY, Vec2::NEG_INFINITY); end - offset];
    for (f, &label) in labels.iter().enumerate() {
        if !(offset..end).contains(&label) {
            continue;
        }
        let row = &mut rows[label - offset];
        row.0 = row.0.min(f);
        row.1 += 1;
        for &v in &m.indices[f * 3..f * 3 + 3] {
            let uv = Vec2::from(m.uvs[v as usize]);
            row.2 = row.2.min(uv);
            row.3 = row.3.max(uv);
        }
    }
    for (i, (f, len, lo, hi)) in rows.into_iter().enumerate() {
        let index = i + offset;
        result += &format!(
            "\n{} index={index} first_face={f} faces={len} corners={:?} min={:.5},{:.5} max={:.5},{:.5}",
            island_name(s, name, index),
            &m.indices[f * 3..f * 3 + 3],
            lo.x,
            lo.y,
            hi.x,
            hi.y
        );
    }
    if end < count {
        result += &format!("\nnext={end}")
    }
    Ok(result)
}
pub(super) fn rename(s: &mut Scene, name: &str, island: &str, label: &str) -> Res<()> {
    let m = &s.get(name)?.mesh;
    let (_, count) = atlas::islands(m);
    let i = island_index(s, name, island, count)?;
    id(label)?;
    if label.parse::<usize>().is_ok() {
        return Err("island name may not be an index".into());
    }
    let aliases = Arc::make_mut(&mut s.texturing)
        .labels
        .entry(name.into())
        .or_default();
    if aliases.iter().any(|(&j, v)| j != i && v == label) {
        return Err(format!("{name}: island name in use"));
    }
    if label == "-" {
        aliases.remove(&i);
    } else {
        aliases.insert(i, label.to_owned());
    }
    Ok(())
}
pub(super) fn mark(s: &mut Scene, name: &str, op: &str, args: &[&str]) -> Res<()> {
    let m = s.get(name)?.mesh.clone();
    let marks = Arc::make_mut(&mut s.texturing)
        .marks
        .entry(name.into())
        .or_default();
    if args.is_empty() {
        return Err(format!("{op} needs indices or clear"));
    }
    if op == "uvpin" {
        if args == ["clear"] {
            marks.pins.clear()
        } else {
            for v in args {
                marks.pins.insert(index(&m, v)?);
            }
        }
    } else if args == ["clear"] {
        marks.seams.clear()
    } else {
        for arg in args {
            let (f, i) = parse_edge(&m, arg)?;
            marks.seams.insert(edge(&m, f, i).0);
        }
    }
    if marks.seams.len() + marks.pins.len() > 131072 {
        return Err("too many UV marks on object".into());
    }
    Ok(())
}

struct Chart<'a> {
    mesh: &'a Mesh,
    labels: Vec<usize>,
    count: usize,
    uv: Vec<Vec2>,
    pinned: HashSet<Node>,
}
impl<'a> Chart<'a> {
    fn new(m: &'a Mesh, marks: &Marks) -> Res<Self> {
        if m.indices.len() / 3 > 262144 {
            return Err("UV edit exceeds 262144 faces".into());
        }
        let (labels, count) = atlas::islands(m);
        if marks.pins.iter().any(|&i| i as usize >= m.positions.len()) {
            return Err("stale pins, uvpin id clear".into());
        }
        let pinned = marks.pins.iter().map(|&i| node(m, i)).collect();
        let uv = m
            .indices
            .iter()
            .map(|&i| Vec2::from(m.uvs[i as usize]))
            .collect();
        Ok(Self {
            mesh: m,
            labels,
            count,
            uv,
            pinned,
        })
    }
    fn pinned(&self, corner: usize) -> bool {
        !self.pinned.is_empty()
            && self
                .pinned
                .contains(&node(self.mesh, self.mesh.indices[corner]))
    }
    fn transform(&mut self, label: usize, mut op: impl FnMut(Vec2, Node) -> Vec2) {
        for i in 0..self.uv.len() {
            if self.labels[i / 3] == label && !self.pinned(i) {
                self.uv[i] = op(self.uv[i], node(self.mesh, self.mesh.indices[i]));
            }
        }
    }
    fn cut(&mut self, seams: &BTreeSet<Key>, delta: Vec2) -> Res<()> {
        if seams.is_empty() {
            return Err("mark a cutting boundary with uvseam first".into());
        }
        let mut connections = HashMap::new();
        let mut graph = vec![Vec::new(); self.labels.len()];
        let mut parents: Vec<_> = (0..self.labels.len()).collect();
        fn join(parents: &mut [usize], f: usize, g: usize) -> bool {
            fn root(v: &mut [usize], mut i: usize) -> usize {
                while v[i] != i {
                    v[i] = v[v[i]];
                    i = v[i]
                }
                i
            }
            let a = root(parents, f);
            let b = root(parents, g);
            parents[a] = b;
            a != b
        }
        let mut seen = HashSet::new();
        for f in 0..self.labels.len() {
            for i in 0..3 {
                let (key, ids) = edge(self.mesh, f, i);
                let edge = ids.map(|v| node(self.mesh, v));
                if let Some(g) = connections.insert(edge, f) {
                    join(&mut parents, f, g);
                    if seams.contains(&key) {
                        seen.insert(key);
                        continue;
                    }
                    graph[f].push(g);
                    graph[g].push(f);
                }
            }
        }
        // Match atlas::islands on charts joined only by a single UV
        // corner. Keep those original bridges without bridging new cuts.
        let mut vertices = HashMap::new();
        for (i, &v) in self.mesh.indices.iter().enumerate() {
            let f = i / 3;
            let other = *vertices.entry(node(self.mesh, v)).or_insert(f);
            if join(&mut parents, f, other) {
                graph[f].push(other);
                graph[other].push(f);
            }
        }
        if seen.len() != seams.len() {
            return Err("marked edge disappeared, clear and mark seam again".into());
        }
        let mut parts = vec![0usize; self.count];
        let mut done = vec![false; self.labels.len()];
        let mut cuts = 0;
        for seed in 0..done.len() {
            if done[seed] {
                continue;
            }
            let index = self.labels[seed];
            let displacement = parts[index] as f32 * delta;
            if parts[index] != 0 {
                cuts += 1
            }
            parts[index] += 1;
            let mut stack = vec![seed];
            while let Some(f) = stack.pop() {
                if done[f] {
                    continue;
                }
                done[f] = true;
                for k in 3 * f..3 * f + 3 {
                    if displacement != Vec2::ZERO && self.pinned(k) {
                        return Err("cut would move a pinned vertex".into());
                    }
                    self.uv[k] += displacement;
                }
                stack.extend(&graph[f]);
            }
        }
        if cuts == 0 {
            return Err(
                "seam does not divide an island, complete the cut or use stripmap seam=".into(),
            );
        }
        Ok(())
    }
    fn stitch(&mut self, token: &str) -> Res<()> {
        let (f, i) = parse_edge(self.mesh, token)?;
        let (key, a) = edge(self.mesh, f, i);
        let mut adjacent = None;
        for g in 0..self.labels.len() {
            if g == f {
                continue;
            }
            for j in 0..3 {
                let (other, b) = edge(self.mesh, g, j);
                if key == other && adjacent.replace((g, b)).is_some() {
                    return Err("nonmanifold seam".into());
                }
            }
        }
        let (g, b) = adjacent.ok_or("cannot stitch a boundary without a mate")?;
        if self.labels[f] == self.labels[g] {
            return Err("edge already belongs to one island".into());
        }
        let uv = |i: u32| Vec2::from(self.mesh.uvs[i as usize]);
        let [u, v] = a.map(uv);
        let [x, y] = b.map(uv);
        let [k0, k1] = b.map(|v| node(self.mesh, v));
        if self.pinned.contains(&k0) || self.pinned.contains(&k1) {
            return Err("seam endpoints pinned, select opposite side".into());
        }
        let d = y - x;
        let q = v - u;
        if q.length_squared() == 0. || d.length_squared() == 0. {
            return Err("collapsed seam edge".into());
        }
        let r = Vec2::new(d.dot(q), d.perp_dot(q)) / d.length_squared();
        self.transform(self.labels[g], |p, key| {
            if key == k0 {
                u
            } else if key == k1 {
                v
            } else {
                u + r.rotate(p - x)
            }
        });
        Ok(())
    }
    fn straighten(&mut self, label: usize, args: &[&str]) -> Res<()> {
        if args.len() < 3 {
            return Err("straighten requires at least three vertex indices".into());
        }
        let verts = args
            .iter()
            .map(|v| index(self.mesh, v))
            .collect::<Res<Vec<_>>>()?;
        let keys: HashSet<_> = verts.iter().map(|&v| node(self.mesh, v)).collect();
        let members: HashSet<_> = self
            .mesh
            .indices
            .iter()
            .enumerate()
            .filter(|(i, _)| self.labels[i / 3] == label)
            .map(|(_, &v)| node(self.mesh, v))
            .collect();
        if !keys.is_subset(&members) {
            return Err("vertex outside selected island".into());
        }
        let uv = |i: u32| Vec2::from(self.mesh.uvs[i as usize]);
        let a = uv(verts[0]);
        let b = uv(*verts.last().unwrap());
        let axis = (b - a)
            .try_normalize()
            .ok_or("straighten needs distinct endpoints")?;
        self.transform(label, |p, key| {
            if keys.contains(&key) {
                a + axis * axis.dot(p - a)
            } else {
                p
            }
        });
        Ok(())
    }
    fn relax(&mut self, label: usize, iterations: u32, scale: Vec3) -> Res<()> {
        // Weld UV duplicates at split normals. Spring lengths target world-
        // metric edge lengths and preserve the chart's initial RMS density.
        let mut lookup = HashMap::new();
        let mut coords = Vec::new();
        let mut fixed = Vec::new();
        let mut edges = Vec::new();
        let mut physical = 0f64;
        let mut mapped = 0f64;
        for (f, t) in self.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            if self.labels[f] != label {
                continue;
            }
            let nodes = t.map(|i| {
                let key = node(self.mesh, i);
                *lookup.entry(key).or_insert_with(|| {
                    coords.push(Vec2::from(self.mesh.uvs[i as usize]));
                    fixed.push(self.pinned.contains(&key));
                    coords.len() - 1
                })
            });
            let xyz = t.map(|v| Vec3::from(self.mesh.positions[v as usize]) * scale);
            for i in 0..3 {
                let j = (i + 1) % 3;
                let len = xyz[i].distance(xyz[j]);
                let (a, b) = (nodes[i], nodes[j]);
                edges.push((a, b, len));
                physical += (len as f64).powi(2);
                mapped += coords[a].distance_squared(coords[b]) as f64;
            }
        }
        if edges.len() * iterations as usize > 20_000_000 {
            return Err("reduce iterations or select smaller island".into());
        }
        let ratio = (mapped / physical).sqrt() as f32;
        let mut delta = vec![Vec2::ZERO; coords.len()];
        let mut degree = vec![0f32; coords.len()];
        for &(a, b, _) in &edges {
            degree[a] += 1.;
            degree[b] += 1.
        }
        for _ in 0..iterations {
            delta.fill(Vec2::ZERO);
            for &(a, b, len) in &edges {
                let d = coords[b] - coords[a];
                let force = 0.45 * (d - d.normalize_or_zero() * (len * ratio));
                delta[a] += force;
                delta[b] -= force;
            }
            for i in 0..coords.len() {
                if !fixed[i] {
                    coords[i] += delta[i] / degree[i]
                }
            }
        }
        self.transform(label, |_, key| coords[lookup[&key]]);
        Ok(())
    }
}
pub(super) fn apply(s: &mut Scene, name: &str, op: &str, args: &[&str]) -> Res<()> {
    let obj = s.get(name)?.clone();
    let m = &obj.mesh;
    let empty = Marks::default();
    let marks = s.texturing.marks.get(name).unwrap_or(&empty);
    let mut chart = Chart::new(m, marks)?;
    let mut mirrored = None;
    match (op, args) {
        ("uvcut", delta) => {
            let shift = match delta {
                [] => Vec2::X,
                [u, v] => Vec2::new(scalar(u)?, scalar(v)?),
                _ => return Err("uvcut id [du dv]".into()),
            };
            if shift == Vec2::ZERO {
                return Err("cut needs nonzero island offset".into());
            }
            chart.cut(&marks.seams, shift)?;
        }
        ("uvstitch", [anchor]) => chart.stitch(anchor)?,
        ("uvedit", [target, action, opts @ ..]) => {
            let label = island_index(s, name, target, chart.count)?;
            let mut low = Vec2::INFINITY;
            let mut high = Vec2::NEG_INFINITY;
            for (i, &p) in chart.uv.iter().enumerate() {
                if chart.labels[i / 3] == label {
                    low = low.min(p);
                    high = high.max(p)
                }
            }
            let center = (low + high) * 0.5;
            match (*action, opts) {
                ("move", [u, v]) => {
                    let delta = Vec2::new(scalar(u)?, scalar(v)?);
                    chart.transform(label, |p, _| p + delta);
                }
                ("rotate", [degrees]) => {
                    let rot = Vec2::from_angle(scalar(degrees)?.to_radians());
                    chart.transform(label, |p, _| center + rot.rotate(p - center));
                }
                ("mirror", [axis @ ("u" | "v")]) => {
                    let mut flip = Vec2::ONE;
                    flip[usize::from(*axis == "v")] = -1.;
                    chart.transform(label, |p, _| center + (p - center) * flip);
                    mirrored = Some(label);
                }
                ("align", [axis @ ("u" | "v"), token]) => {
                    let (f, i) = parse_edge(m, token)?;
                    if chart.labels[f] != label {
                        return Err("alignment edge outside selected island".into());
                    }
                    let a = chart.uv[3 * f + i];
                    let b = chart.uv[3 * f + (i + 1) % 3];
                    let desired = if *axis == "u" { Vec2::X } else { Vec2::Y };
                    let delta = (b - a).try_normalize().ok_or("collapsed grain edge")?;
                    let rot = Vec2::new(delta.dot(desired), delta.perp_dot(desired));
                    chart.transform(label, |p, _| center + rot.rotate(p - center));
                }
                ("straighten", ids) => chart.straighten(label, ids)?,
                ("relax", [n]) => {
                    chart.relax(label, integer(n, "iterations", 1, 100)?, obj.scale)?
                }
                _ => return Err("unknown island operation, use help uvedit".into()),
            }
        }
        _ => return Err(format!("invalid {op} arguments")),
    }
    for (f, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = t.map(|i| Vec2::from(m.uvs[i as usize]));
        let [p, q, r] = [0, 1, 2].map(|j| chart.uv[3 * f + j]);
        let flip = (b - a).perp_dot(c - a).signum() != (q - p).perp_dot(r - p).signum();
        if flip != (mirrored == Some(chart.labels[f])) {
            return Err(format!(
                "UV edit would fold face {f}, reduce adjustment or release pins"
            ));
        }
    }
    let new_uv = chart
        .uv
        .into_iter()
        .map(|v| v.to_array())
        .collect::<Vec<_>>();
    let mesh = mapping::with_uvs(m, &new_uv)?;
    let (_, count) = atlas::islands(&mesh);
    if op == "uvcut" && count <= chart.count {
        return Err("cut left coincident UVs, increase offset".into());
    }
    if op == "uvstitch" && count >= chart.count {
        return Err("stitch did not join islands".into());
    }
    mapping::update(s, name, mesh)
}

pub(super) fn reassign(s: &mut Scene, name: &str, mesh: &Mesh) -> Res<()> {
    if let Some(aliases) = s.texturing.labels.get(name) {
        let old_ids = atlas::islands(&s.get(name)?.mesh).0;
        let labels = atlas::islands(mesh).0;
        if old_ids.len() != labels.len() {
            return Err("UV edit changed the face count".into());
        }
        let mut renamed = BTreeMap::new();
        let mut seen = HashSet::new();
        for (f, &old) in old_ids.iter().enumerate() {
            if let Some(alias) = aliases.get(&old)
                && seen.insert(old)
                && renamed.insert(labels[f], alias.clone()).is_some()
            {
                return Err(
                    "named islands would merge, remove a name with uvname id island - first".into(),
                );
            }
        }
        Arc::make_mut(&mut s.texturing)
            .labels
            .insert(name.to_owned(), renamed);
    }
    Ok(())
}
