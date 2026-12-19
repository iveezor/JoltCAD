//! Physical frames are compiled into ordinary corner UVs. This keeps the
//! displayed and exported material scale identical, including on instances.
use super::*;
type Corner = [f32; 2];
type Key = [u32; 3];
#[derive(Clone, Debug)]
pub(super) struct Slot {
    corners: Arc<[Corner]>,
    signature: u64,
}
impl Slot {
    pub(super) fn len(&self) -> usize {
        self.corners.len()
    }
    pub(super) fn history_cost(&self, next: Option<&Self>) -> usize {
        128 + if next.is_some_and(|s| Arc::ptr_eq(&self.corners, &s.corners)) {
            0
        } else {
            std::mem::size_of_val(self.corners.as_ref())
        }
    }
}

fn signature(m: &Mesh) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    for &v in &m.indices {
        surface::key(m.positions[v as usize]).hash(&mut hash)
    }
    hash.finish()
}
pub(super) fn store(s: &mut Scene, name: &str, slot: u32, uv: Vec<Corner>) -> Res<()> {
    let m = &s.get(name)?.mesh;
    if m.indices.len() != uv.len() {
        return Err("UV corner count mismatch".into());
    }
    let signature = signature(m);
    let state = Arc::make_mut(&mut s.texturing);
    let channels = state.slots.entry(name.into()).or_default();
    let count = state.saved_corners + uv.len() - channels.get(&slot).map_or(0, Slot::len);
    if count > 6_000_000 {
        return Err("UV channel budget exceeds 6000000 corners".into());
    }
    state.saved_corners = count;
    state.packing.invalidate(name, slot);
    channels.insert(
        slot,
        Slot {
            signature,
            corners: uv.into(),
        },
    );
    Ok(())
}
pub(super) fn corners(m: &Mesh) -> Vec<Corner> {
    m.indices.iter().map(|&i| m.uvs[i as usize]).collect()
}
pub(super) fn get(s: &Scene, name: &str, id: u32) -> Res<Arc<[Corner]>> {
    let m = &s.get(name)?.mesh;
    let slot = s
        .texturing
        .slots
        .get(name)
        .and_then(|slots| slots.get(&id))
        .ok_or_else(|| format!("{name}: missing UV set {id}"))?;
    if slot.signature != signature(m) || slot.corners.len() != m.indices.len() {
        return Err(format!("{name}: geometry changed, rebuild UV set {id}"));
    }
    Ok(slot.corners.clone())
}
pub(super) fn with_uvs(m: &Mesh, uv: &[Corner]) -> Res<Mesh> {
    if uv.len() != m.indices.len() {
        return Err("UV corner count mismatch".into());
    }
    let mut out = m.clone();
    let mut first = vec![false; m.positions.len()];
    let mut extra = HashMap::new();
    for (n, (&v, &coord)) in m.indices.iter().zip(uv).enumerate() {
        let k = v as usize;
        if coord.iter().any(|c| !c.is_finite() || c.abs() > 1e8) {
            return Err("UVs outside ±1e8, use larger repeats or a closer anchor".into());
        }
        if !first[k] {
            out.uvs[k] = coord;
            first[k] = true
        }
        if out.uvs[k] != coord {
            let key = (v, coord.map(crate::parse::f32_key));
            out.indices[n] = *extra.entry(key).or_insert_with(|| {
                out.positions.push(m.positions[k]);
                out.normals.push(m.normals[k]);
                out.uvs.push(coord);
                (out.positions.len() - 1) as u32
            });
        }
    }
    for (f, t) in uv.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = t.map(Vec2::from);
        if (b - a).perp_dot(c - a).abs() <= 1e-12 {
            return Err(format!(
                "would collapse UV face {f}, adjust scale or anchor"
            ));
        }
    }
    Ok(out)
}
pub(super) fn update(s: &mut Scene, name: &str, m: Mesh) -> Res<()> {
    let old = &s.get(name)?.mesh;
    if m.indices != old.indices {
        s.no_regions(name)?;
        if s.rig.has_pins(name) {
            return Err(format!("UV split would invalidate pins on {name}"));
        }
    } else if m.uvs == old.uvs {
        return Ok(());
    }
    islands::reassign(s, name, &m)?;
    // A per-instance mapping is allowed to differ even between linked
    // instances. No geometry is detached; mesh edits still come from source.
    Arc::make_mut(&mut s.objects).get_mut(name).unwrap().mesh = Arc::new(m);
    s.audit.take();
    Ok(())
}
pub(super) fn channel(s: &mut Scene, selector: &str, op: &str, id: &str) -> Res<()> {
    let id = integer(id, "UV channel", 1, 7)?;
    for name in s.select(selector)? {
        match op {
            "save" => store(s, &name, id, corners(&s.objects[&name].mesh))?,
            "use" => {
                let uv = get(s, &name, id)?;
                let m = with_uvs(&s.objects[&name].mesh, &uv)?;
                update(s, &name, m)?;
                Arc::make_mut(&mut s.texturing).mapping.remove(&name);
            }
            "drop" => {
                let state = Arc::make_mut(&mut s.texturing);
                state.packing.invalidate(&name, id);
                let removed = state
                    .slots
                    .get_mut(&name)
                    .and_then(|m| m.remove(&id))
                    .ok_or("unknown UV set")?;
                state.saved_corners -= removed.len();
            }
            _ => return Err("uvset S save|use|drop 1..7".into()),
        }
    }
    Ok(())
}

/// A simultaneous UV set needs a vertex wherever *any* channel has a seam.
/// Split on a staged copy, then put back the active coordinates so the
/// existing GLB writer uses the primary channel for materials and tangents.
pub(super) fn write(
    s: &Scene,
    selector: &str,
    args: &[&str],
    out: &mut delivery::Output,
) -> Res<String> {
    let opts = Options::parse(args, &["sets"])?;
    let mut sets = Vec::new();
    for id in opts.get("sets").unwrap_or("1").split(',') {
        let id = integer(id, "UV channel", 1, 7)?;
        if sets.contains(&id) {
            return Err(format!("duplicate UV channel {id}"));
        }
        sets.push(id);
    }
    let mut draws = s.selected(selector)?;
    if draws
        .iter()
        .map(|(_, d)| d.mesh.indices.len())
        .sum::<usize>()
        > 3 * 524288
    {
        return Err("UV export exceeds 524288 faces".into());
    }
    let mut channels = Vec::new();
    for (name, d) in &mut draws {
        crate::operation::checkpoint()?;
        single_material(s, name)?;
        let primary = corners(&d.mesh);
        let mut staged = (*d.mesh).clone();
        let mut uv = Vec::new();
        for &id in &sets {
            let coords = get(s, name, id)?;
            staged = with_uvs(&staged, &coords)?;
            uv.push(coords);
        }
        d.mesh = Arc::new(with_uvs(&staged, &primary)?);
        channels.push(uv);
    }
    let mut binary = crate::rig::Binary::from_static(crate::exchange::glb(&draws)?)?;
    for (node, ((_, d), sets)) in draws.iter().zip(channels).enumerate() {
        let mesh = binary.root["nodes"][node]["mesh"]
            .as_u64()
            .ok_or("missing GLB mesh")? as usize;
        for (i, coords) in sets.iter().enumerate() {
            crate::operation::checkpoint()?;
            let mut per_vertex = vec![[0.; 2]; d.mesh.positions.len()];
            for (&index, &coord) in d.mesh.indices.iter().zip(coords.iter()) {
                per_vertex[index as usize] = coord;
            }
            let accessor = binary.floats("VEC2", true, per_vertex.into_iter())?;
            binary.root["meshes"][mesh]["primitives"][0]["attributes"]
                [format!("TEXCOORD_{}", i + 1)] = json!(accessor);
        }
    }
    out.put("channels.glb", &binary.finish()?)?;
    sets.insert(0, 0);
    put_json(
        out,
        "manifest.json",
        &json!({
            "schema":"joltcad.channels.v1","file":"channels.glb","static":true,
            "texcoord_source_sets":sets,"objects":draws.iter().map(|(id,_)|id).collect::<Vec<_>>()
        }),
    )?;
    Ok(format!(
        "static GLB objects={} TEXCOORD sources={sets:?}",
        draws.len()
    ))
}

#[derive(Clone, Debug, PartialEq)]
enum Frame {
    World,
    Object,
    Surface,
    Strip {
        axis: usize,
        seam: usize,
        anchor: Option<usize>,
    },
}
#[derive(Clone, Debug)]
pub(super) struct Mapping {
    frame: Frame,
    angle: f64,
    offset: DVec2,
    anchor: DVec3,
    repeat: DVec2,
}
impl Mapping {
    fn parse(kind: &str, args: &[&str]) -> Res<(Self, u32)> {
        let [repeat, opts @ ..] = args else {
            return Err(format!("{kind} S repeat_mm [options]"));
        };
        let repeat = match repeat.split_once(',') {
            None => DVec2::splat(bounded(repeat, "repeat_mm", 0.001, 1e6)? as f64),
            Some((u, v)) => DVec2::new(
                bounded(u, "repeat U", 0.001, 1e6)? as f64,
                bounded(v, "repeat V", 0.001, 1e6)? as f64,
            ),
        };
        let (frame, anchor, opts) = if kind == "stripmap" {
            let opts = Options::parse(opts, &["axis", "angle", "seam", "anchor", "offset", "set"])?;
            let axis = metrics::axis(opts.get("axis").unwrap_or("z"))?;
            let seam = opts.uint("seam", 0, 0, 65535)? as usize;
            let anchor = match opts.get("anchor").unwrap_or("seam") {
                "seam" => None,
                value => Some(integer(value, "anchor segment", 0, 65535)? as usize),
            };
            (Frame::Strip { axis, seam, anchor }, DVec3::ZERO, opts)
        } else {
            let opts = Options::parse(opts, &["frame", "angle", "anchor", "offset", "set"])?;
            let frame = match opts.get("frame").unwrap_or("object") {
                "object" => Frame::Object,
                "world" => Frame::World,
                "surface" => Frame::Surface,
                _ => return Err("expected frame=world|object|surface".into()),
            };
            let anchor = vec3(&tuple::<3>(opts.get("anchor").unwrap_or("0,0,0"))?)?.as_dvec3();
            (frame, anchor, opts)
        };
        let [x, y] = tuple::<2>(opts.get("offset").unwrap_or("0,0"))?;
        Ok((
            Self {
                frame,
                angle: (opts.number("angle", 0., -1e6, 1e6)? as f64).to_radians(),
                offset: DVec2::new(scalar(x)? as f64, scalar(y)? as f64),
                anchor,
                repeat,
            },
            opts.uint("set", 0, 0, 7)?,
        ))
    }
    fn uv(&self, p: DVec2) -> Corner {
        let (s, c) = self.angle.sin_cos();
        let q = DVec2::new(c * p.x - s * p.y, s * p.x + c * p.y);
        (q * 1000. / self.repeat + self.offset).as_vec2().to_array()
    }
    fn generate(&self, obj: &Object) -> Res<Vec<Corner>> {
        if let Frame::Strip { axis, seam, anchor } = self.frame {
            return self.strip(obj, axis, seam, anchor);
        }
        let m = &obj.mesh;
        let mut out = Vec::with_capacity(m.indices.len());
        for tri in m.indices.as_chunks::<3>().0 {
            let p = tri.map(|i| {
                let scaled = Vec3::from(m.positions[i as usize]).as_dvec3() * obj.scale.as_dvec3();
                if self.frame == Frame::World {
                    obj.rotation.as_dquat() * scaled + obj.position.as_dvec3() - self.anchor
                } else {
                    scaled - self.anchor
                }
            });
            let n = (p[1] - p[0])
                .cross(p[2] - p[0])
                .try_normalize()
                .ok_or("cannot map degenerate surface")?;
            let k = n.abs().max_position();
            let axis = (k + 1) % 3;
            let u = DVec3::AXES[axis];
            let (x, y) = if self.frame == Frame::Surface {
                let x = (u - n * n.dot(u)).normalize();
                (x, n.cross(x))
            } else {
                (u, DVec3::AXES[(k + 2) % 3] * n[k].signum())
            };
            out.extend(p.map(|q| self.uv(DVec2::new(q.dot(x), q.dot(y)))));
        }
        Ok(out)
    }

    // Infer oriented section cycles from side triangles. A side supplies
    // exactly one same-height edge, reversed when its apex is below it.
    // This survives split normals, concave loft caps and uneven stations.
    fn strip(
        &self,
        obj: &Object,
        axis: usize,
        seam: usize,
        anchor: Option<usize>,
    ) -> Res<Vec<Corner>> {
        let m = &obj.mesh;
        let pos = |i: u32| m.positions[i as usize];
        let scaled =
            |k: Key| Vec3::from(k.map(f32::from_bits)).as_dvec3() * obj.scale.abs().as_dvec3();
        let mut sections = HashMap::<u32, (Key, HashMap<Key, Key>)>::new();
        let mut sides = Vec::with_capacity(m.indices.len() / 3);
        for t in m.indices.as_chunks::<3>().0 {
            let keys = t.map(|v| surface::key(pos(v)));
            let h = keys.map(|k| k[axis]);
            if h[0] == h[1] && h[1] == h[2] {
                sides.push(false);
                continue;
            }
            let i = (0..3)
                .find(|&i| h[i] == h[(i + 1) % 3])
                .ok_or("stripmap requires aligned planar stations, check axis or use tilemap")?;
            let (a, b) = (keys[i], keys[(i + 1) % 3]);
            let (a, b) = if f32::from_bits(h[i]) < f32::from_bits(h[(i + 2) % 3]) {
                (a, b)
            } else {
                (b, a)
            };
            let edges = &mut sections
                .entry(h[i])
                .or_insert_with(|| (a, HashMap::new()))
                .1;
            if edges.insert(a, b).is_some_and(|v| v != b) {
                return Err("branching strip, separate disjoint sections".into());
            }
            sides.push(true);
        }
        let mut stations: Vec<_> = sections.into_iter().collect();
        stations.sort_by(|a, b| f32::from_bits(a.0).total_cmp(&f32::from_bits(b.0)));
        if stations.len() < 2 {
            return Err("stripmap requires two or more complete sections".into());
        }
        let n = stations[0].1.1.len();
        if n < 3 || seam >= n || anchor.is_some_and(|i| i >= n) {
            return Err(format!("strip seam and anchor must be in 0..{n}"));
        }
        let mut lookup = HashMap::new();
        let mut along = 0.;
        let mut previous: Option<Vec<DVec3>> = None;
        for (station, (_, (seed, edges))) in stations.into_iter().enumerate() {
            if edges.len() != n {
                return Err(format!(
                    "section {station} has {} edges, expected {n}",
                    edges.len()
                ));
            }
            let mut ring = Vec::with_capacity(n);
            let mut key = seed;
            for _ in 0..n {
                if !ring.is_empty() && key == seed {
                    return Err("disjoint sections, split object first".into());
                }
                ring.push(key);
                key = *edges.get(&key).ok_or("open section or unmatched station")?;
            }
            if key != seed {
                return Err("open section or mismatched winding".into());
            }
            ring.rotate_left(seam);
            let points: Vec<_> = ring.iter().map(|&k| scaled(k)).collect();
            // Arc length is independent of station spacing. Accumulate mean
            // longitudinal distance over corresponding rails at each step.
            if let Some(last) = previous.as_ref() {
                along += points
                    .iter()
                    .zip(last)
                    .map(|(a, b)| a.distance(*b))
                    .sum::<f64>()
                    / n as f64;
            }
            let mut distances = Vec::with_capacity(n + 1);
            distances.push(0.);
            for i in 0..n {
                distances.push(distances[i] + points[i].distance(points[(i + 1) % n]))
            }
            let origin = anchor.map_or(0., |i| 0.5 * (distances[i] + distances[i + 1]));
            for i in 0..n {
                lookup.insert(
                    ring[i],
                    (station, i, distances[i] - origin, distances[n], along),
                );
            }
            previous = Some(points);
        }
        let mut uv = Vec::with_capacity(m.indices.len());
        for (t, side) in m.indices.as_chunks::<3>().0.iter().zip(sides) {
            let keys = t.map(|v| surface::key(pos(v)));
            if !side {
                for k in keys {
                    let p = scaled(k);
                    uv.push(self.uv(DVec2::new(p[(axis + 1) % 3], p[(axis + 2) % 3])))
                }
                continue;
            }
            let [Some(a), Some(b), Some(c)] = keys.map(|k| lookup.get(&k).copied()) else {
                return Err("missing strip station, split off poles first".into());
            };
            let rows = [a, b, c];
            let first = a.0.min(b.0).min(c.0);
            let last = a.0.max(b.0).max(c.0);
            let low = a.1.min(b.1).min(c.1);
            let high = a.1.max(b.1).max(c.1);
            let wrap = low == 0 && high == n - 1;
            if last - first != 1
                || (!wrap && high - low != 1)
                || (wrap && rows.iter().any(|r| r.1 != 0 && r.1 != n - 1))
            {
                return Err(
                    "unmatched ring starts or skipped stations, align corresponding section seams"
                        .into(),
                );
            }
            for (_, i, x, width, y) in rows {
                uv.push(self.uv(DVec2::new(x + if wrap && i == 0 { width } else { 0. }, y)));
            }
        }
        Ok(uv)
    }
}

pub(super) fn apply(s: &mut Scene, kind: &str, selector: &str, args: &[&str]) -> Res<()> {
    let names = s.select(selector)?;
    if args == ["freeze"] {
        for name in names {
            Arc::make_mut(&mut s.texturing)
                .mapping
                .remove(&name)
                .ok_or_else(|| format!("{name}: no live mapping"))?;
        }
        return Ok(());
    }
    let (mapping, slot) = Mapping::parse(kind, args)?;
    if names
        .iter()
        .map(|name| s.objects[name].tris())
        .sum::<usize>()
        > 524288
    {
        return Err("map exceeds 524288 triangles".into());
    }
    for name in names {
        let obj = &s.objects[&name];
        let uv = mapping.generate(obj).map_err(|e| format!("{name}: {e}"))?;
        let mesh = with_uvs(&obj.mesh, &uv)?;
        if slot != 0 {
            store(s, &name, slot, uv)?;
            continue;
        }
        single_material(s, &name)?;
        if s.materials[&obj.mat].maps.fixed_uv {
            return Err(format!(
                "{name}: fixed PBR UVs, store with set=1 or clear maps first"
            ));
        }
        update(s, &name, mesh)?;
        Arc::make_mut(&mut s.texturing)
            .mapping
            .insert(name, mapping.clone());
    }
    Ok(())
}

pub(super) fn refresh(s: &mut Scene, fields: &[&str]) -> Res<()> {
    let [op, selector, ..] = fields else {
        return Ok(());
    };
    // Explicit chart edits end a live mapping. A later transform must never
    // overwrite unique painted UVs or move marks on a newly unwrapped atlas.
    if matches!(
        *op,
        "uv" | "uvflip"
            | "unwrap"
            | "paintmap"
            | "trim"
            | "uvedit"
            | "uvcut"
            | "uvstitch"
            | "uvpin"
            | "stroke"
            | "cavity"
            | "texrepair"
    ) {
        let mut names = if selector.starts_with('@') {
            let id = selector.trim_start_matches('@');
            let parent = s.linked.get(id).map_or(id, String::as_str);
            std::iter::once(parent)
                .chain(s.instances(parent))
                .map(String::from)
                .collect()
        } else {
            s.select(selector)?
        };
        if matches!(*op, "uv" | "uvflip") {
            names.extend(s.instances(selector).map(String::from));
        }
        let state = Arc::make_mut(&mut s.texturing);
        for name in names {
            state.mapping.remove(&name);
            if *op == "unwrap" {
                state.labels.remove(&name);
                state.marks.remove(&name);
            }
        }
        return Ok(());
    }
    let transform = matches!(*op, "scale" | "rotate" | "move" | "at" | "snap" | "unsnap");
    let rebuild = matches!(
        *op,
        "reshape" | "deform" | "shade" | "bevel" | "origin" | "boolean" | "offset"
    ) || optimize::is_edit(op);
    let duplicate = matches!(*op, "copy" | "mirror" | "link" | "array" | "radial");
    if !transform && !rebuild && !duplicate {
        return Ok(());
    }
    let mut targets = BTreeSet::new();
    let mut rebuilt = BTreeSet::new();
    if duplicate {
        let map = s.texturing.mapping.get(*selector).cloned();
        let source = s.texturing.recessed.get(*selector).cloned();
        if map.is_some() || source.is_some() {
            let created = if matches!(*op, "array" | "radial") {
                let count = fields[2]
                    .parse::<usize>()
                    .map_err(|_| "invalid copy count")?;
                (1..count).map(|i| format!("{selector}.{i}")).collect()
            } else {
                vec![fields[2].to_string()]
            };
            for name in created {
                if let Some(base) = &source
                    && base.matches(&s.materials[&s.objects[&name].mat])
                {
                    Arc::make_mut(&mut s.texturing)
                        .recessed
                        .insert(name.clone(), base.clone());
                }
                if let Some(mapping) = &map {
                    Arc::make_mut(&mut s.texturing)
                        .mapping
                        .insert(name.clone(), mapping.clone());
                    targets.insert(name);
                }
            }
        }
    } else {
        let selector = if *op == "offset" {
            s.region(selector)?.object.as_str()
        } else {
            *selector
        };
        for name in s.select(selector)? {
            if rebuild {
                targets.extend(s.instances(&name).map(str::to_owned));
            }
            targets.insert(name);
        }
        if rebuild {
            rebuilt = targets.clone()
        }
        if !s.attachments.is_empty() {
            targets.extend(
                s.attachments
                    .keys()
                    .filter(|id| {
                        s.texturing
                            .mapping
                            .get(*id)
                            .is_some_and(|m| m.frame == Frame::World)
                    })
                    .cloned(),
            );
        }
    }
    for name in targets {
        if rebuilt.contains(&name) {
            // Preserve intentional island IDs on UV-only splits. Replacing
            // a mesh can change face and vertex numbering entirely.
            if matches!(*op, "reshape" | "bevel" | "boolean") || optimize::is_edit(op) {
                if s.texturing.labels.contains_key(&name) {
                    Arc::make_mut(&mut s.texturing).labels.remove(&name);
                }
                if s.texturing.marks.contains_key(&name) {
                    Arc::make_mut(&mut s.texturing).marks.remove(&name);
                }
            } else if s.texturing.marks.contains_key(&name) {
                let marks = &mut Arc::make_mut(&mut s.texturing).marks;
                if *op == "shade" {
                    marks.remove(&name);
                } else if let Some(m) = marks.get_mut(&name) {
                    m.clear_edges();
                }
            }
        }
        let Some(map) = s.texturing.mapping.get(&name) else {
            continue;
        };
        if transform && *op != "scale" && map.frame != Frame::World {
            continue;
        }
        let obj = &s.objects[&name];
        let uv = map.generate(obj).map_err(|e| format!("{name}: {e}"))?;
        let mesh = with_uvs(&obj.mesh, &uv)?;
        update(s, &name, mesh)?;
    }
    Ok(())
}
