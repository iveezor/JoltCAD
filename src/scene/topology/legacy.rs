//! Boundary to ordinary Scene edits. The control cage and its derived mesh
//! cannot silently diverge, especially when another tool reindexes UV seams.
use super::*;

fn snapshot(s: &mut Scene, src: &str, dest: &str) {
    let source = s.linked.get(src).map_or(src, String::as_str);
    if let Some(m) = s.topology.models.get(source).cloned() {
        let mut snapshot = (*m).clone();
        snapshot.input = None;
        snapshot.cuts.clear();
        snapshot.skin = None;
        Arc::make_mut(&mut s.topology)
            .models
            .insert(dest.into(), Arc::new(snapshot));
    }
}

fn copy_corner_meta(dst: &mut Corner, src: &Corner, copy_custom_normal: bool) {
    dst.mask = src.mask;
    dst.color = src.color;
    dst.weights = src.weights;
    dst.custom = src.custom;
    if copy_custom_normal && src.custom {
        dst.normal = src.normal;
    }
}

pub(super) fn sync(s: &mut Scene, fields: &[&str]) -> Res<()> {
    // A live cut stores a reference surface for subsequent transfers. When
    // the artist edits a binding, the new weights become authoritative.
    let painted = match fields {
        ["pin" | "unpin", region, ..] => s.regions.get(*region).map(|r| r.object.as_str()),
        [
            "skin" | "bind" | "unbind" | "geoskin" | "weightedit" | "weightbrush",
            name,
            ..,
        ] => Some(*name),
        ["weighttransfer", _, name, ..] => Some(*name),
        _ => None,
    };
    if let Some(selector) = painted {
        let targets = s
            .topology
            .models
            .iter()
            .filter(|(name, m)| {
                !m.cuts.is_empty()
                    && selector
                        .strip_suffix('*')
                        .map_or(name.as_str() == selector, |prefix| name.starts_with(prefix))
            })
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>();
        for name in targets {
            let reference = transfer::SkinBase::capture(s, &name)?;
            let model = Arc::make_mut(&mut s.topology)
                .models
                .get_mut(&name)
                .unwrap();
            Arc::make_mut(model).skin = reference;
        }
    }
    match fields {
        ["copy" | "mirror", src, dest, ..] => snapshot(s, src, dest),
        ["array" | "radial", src, n, ..] if model(s, src).is_some() => {
            let count = index(n)?;
            if count > MAX_OBJECTS {
                return Err("instance limit".into());
            }
            for i in 1..count {
                snapshot(s, src, &format!("{src}.{i}"));
            }
        }
        ["unlink", id] => {
            // An independent copy may share the same display allocation
            // while having different selections or delivery settings.
            if let Some(src) = s.topology.links.get(*id).cloned() {
                snapshot(s, &src, id);
            }
        }
        _ => (),
    }
    if !Arc::ptr_eq(&s.topology.links, &s.linked) {
        Arc::make_mut(&mut s.topology).links = s.linked.clone();
    }
    if s.topology
        .models
        .keys()
        .any(|name| !s.objects.contains_key(name))
    {
        Arc::make_mut(&mut s.topology)
            .models
            .retain(|k, _| s.objects.contains_key(k));
    }
    if let Some(name) = s
        .topology
        .drafts
        .keys()
        .find(|id| s.objects.contains_key(*id))
    {
        return Err(format!(
            "name {name} is a repair draft, choose another object ID"
        ));
    }
    let mut changed = Vec::new();
    let mut labels = Vec::new();
    for (id, m) in &s.topology.models {
        let o = &s.objects[id];
        if o.mat != m.base_name && !s.atlas_mats.contains(&o.mat) {
            labels.push((id.clone(), o.mat.clone()));
        }
        if !Arc::ptr_eq(&o.mesh, &m.output.mesh) {
            changed.push(id.clone());
        }
        for (slot, _) in &m.output.slots {
            if !slot.is_empty() {
                s.mat(slot)?;
            }
        }
    }
    for (id, label) in labels {
        let m = Arc::make_mut(&mut s.topology).models.get_mut(&id).unwrap();
        Arc::make_mut(m).base_name = label;
    }
    for id in changed {
        let mut m = (*s.topology.models[&id]).clone();
        let mesh = s.objects[&id].mesh.clone();
        let op = fields[0];
        // The ordinary unwrap transfers one host texture set. Replacing
        // per-slot UVs there would silently remap an authored second set.
        if op == "unwrap"
            && let Some((slot, _)) =
                m.output.slots.iter().find(|(slot, _)| {
                    !slot.is_empty() && s.materials[slot].textures().next().is_some()
                })
        {
            return Err(format!(
                "unwrap {id} before adding textures to slot {slot}. Use slot_bake {id} to repack all slots for Studio"
            ));
        }
        if op == "reshape" && fields.get(1) == Some(&id.as_str()) {
            let mut c = Cage::from_mesh(&mesh, "planes")?;
            let old = m.input.as_ref().unwrap_or(&m.base);
            // Preserve semantics across dimension changes, reject remapping
            // named or painted IDs to a differently connected source.
            for (&k, f) in &old.faces {
                if f.slot.is_empty()
                    && f.strength == 1.
                    && !f.corners().any(|p| {
                        p.custom || p.mask != 0. || p.color != Vec3::ONE || p.weights != Vec4::X
                    })
                {
                    continue;
                }
                let g = c
                    .faces
                    .get_mut(&k)
                    .ok_or_else(|| format!("reshape invalidates f{k}"))?;
                if f.edges().collect::<EdgeSet>() != g.edges().collect() {
                    return Err(format!("reshape would reassign f{k}"));
                }
                g.slot = f.slot.clone();
                g.strength = f.strength;
                for c in g.loops.iter_mut().flatten() {
                    if let Some(a) = f.corners().find(|a| a.v == c.v) {
                        copy_corner_meta(c, a, true);
                    }
                }
            }
            for (&e, &x) in &old.marks {
                if x.is_empty() {
                    continue;
                }
                if c.adj.contains_key(&e) {
                    c.marks.insert(e, x);
                } else if x.crease > 0. || x.weight > 0. {
                    return Err(format!("reshape invalidates {}", label(e)));
                }
            }
            for (&v, &weight) in &old.corners {
                if weight <= 0. {
                    continue;
                }
                if v >= c.p.len() {
                    return Err(format!("reshape invalidates v{v}"));
                }
                c.corners.insert(v, weight);
            }
            if m.input.is_some() {
                m.input = Some(Arc::new(c));
                m.recut(s, &id)?;
            } else {
                m.base = Arc::new(c);
            }
            for (label, selection) in m.selections.iter() {
                selection
                    .check(&m.base)
                    .map_err(|e| format!("selection @{label}: {e}"))?;
            }
            m.evaluate(s, &id)?;
            commit(s, &id, m)?;
        } else if op == "uv" && fields.get(1) == Some(&id.as_str()) {
            // Relative UV transforms are also applied to any future generated
            // walls, bevel bands and export-only subdivision levels.
            let values = fields[2..]
                .iter()
                .map(|x| scalar(x))
                .collect::<Res<Vec<_>>>()?;
            let scale = Vec2::new(values[0], values[1]);
            let offset = if values.len() == 4 {
                Vec2::new(values[2], values[3])
            } else {
                Vec2::ZERO
            };
            m.uv_scale *= scale;
            m.uv_offset = m.uv_offset * scale + offset;
            m.evaluate(s, &id)?;
            commit(s, &id, m)?;
        } else {
            if !m.cuts.is_empty()
                || m.membrane.is_some()
                || m.fillet.is_some()
                || m.levels != [0; 3]
            {
                return Err(format!(
                    "{op} would overwrite live modifiers on {id}, use cage_apply {id} first"
                ));
            }
            let old = &m.output.mesh;
            if old.indices.len() != mesh.indices.len() {
                return Err(format!(
                    "{op} replaces cage topology on {id}, use cage_release {id} first"
                ));
            }
            let c = Arc::make_mut(&mut m.base);
            let positions = c.vertex_lookup();
            let mut updated = HashMap::new();
            let mut coords = HashMap::new();
            let mut tri_verts = Vec::with_capacity(old.indices.len());
            let mut split = false;
            for (i, (&prev, &next)) in old.indices.iter().zip(&mesh.indices).enumerate() {
                let (a, b) = (prev as usize, next as usize);
                let source = old.positions[a];
                let point = mesh.positions[b];
                if source != point && !matches!(op, "deform" | "origin" | "offset" | "cagewarp") {
                    return Err(format!(
                        "{op} changes indexed corners on {id}, use cage_release {id} first"
                    ));
                }
                let v = *positions
                    .get(&surface::key(source))
                    .ok_or_else(|| format!("lost vertex on {id}"))?;
                tri_verts.push(v);
                if coords.insert(v, point).is_some_and(|p| p != point) {
                    return Err(format!("would tear v{v} on {id}"));
                }
                let key = (m.output.faces[i / 3], v);
                let value = (mesh.uvs[b], mesh.normals[b]);
                split |= updated.insert(key, value).is_some_and(|p| p != value);
            }
            if split {
                if !m.selections.is_empty() {
                    return Err(format!(
                        "{op} splits a selected polygon on {id}. Unpick before this chart edit"
                    ));
                }
                let mut replacement = Cage::from_mesh(&mesh, "triangles")?;
                replacement.sheet = c.sheet;
                for ((f, &k), verts) in replacement
                    .faces
                    .values_mut()
                    .zip(&m.output.faces)
                    .zip(tri_verts.as_chunks::<3>().0)
                {
                    let src = &c.faces[&k];
                    f.slot = src.slot.clone();
                    f.owner = src.owner.clone();
                    f.source = src.source;
                    f.strength = src.strength;
                    for (p, &v) in f.loops[0].iter_mut().zip(verts) {
                        if let Some(src_c) = src.corners().find(|c| c.v == v) {
                            copy_corner_meta(p, src_c, false);
                        }
                    }
                }
                let reverse = replacement.vertex_lookup();
                let remap = |i: usize| {
                    coords
                        .get(&i)
                        .and_then(|&pt| reverse.get(&surface::key(pt)).copied())
                };
                for (&(a, b), &mark) in &c.marks {
                    if !mark.is_empty()
                        && let (Some(x), Some(y)) = (remap(a), remap(b))
                        && x != y
                    {
                        replacement.marks.insert(edge(x, y), mark);
                    }
                }
                for (&v, &w) in &c.corners {
                    if w > 0.
                        && let Some(i) = remap(v)
                    {
                        replacement.corners.insert(i, w);
                    }
                }
                *c = replacement;
            } else {
                for (v, p) in coords {
                    c.p[v] = p.into();
                }
                for (&k, f) in &mut c.faces {
                    for point in f.loops.iter_mut().flatten() {
                        let (uv, n) = updated
                            .get(&(k, point.v))
                            .ok_or_else(|| format!("missing f{k} v{}", point.v))?;
                        point.uv = (*uv).into();
                        point.normal = (*n).into();
                    }
                }
            }
            c.rebuild()?;
            c.check()?;
            m.uv_scale = Vec2::ONE;
            m.uv_offset = Vec2::ZERO;
            m.weighting = None;
            m.evaluate(s, &id)?;
            commit(s, &id, m)?;
        }
    }
    refresh_cuts(s)
}

pub(super) fn apply(s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
    if !args.is_empty() {
        return Err("cage_apply id".into());
    }
    let m = need(s, name)?;
    let c = m.surface(authored_slot(s, name)?)?.0;
    let mut applied = Model::new(Arc::unwrap_or_clone(c))?;
    applied.selections = m.selections.clone();
    applied.studio_bake = m.studio_bake;
    commit(s, name, applied)
}
pub(super) fn release(s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
    s.independent(name)?;
    let m = need(s, name)?;
    if m.output.sheet {
        return Err("give a sheet thickness before releasing the cage".into());
    }
    if !matches!(args, [] | ["flatten"]) {
        return Err("cage_release id [flatten]".into());
    }
    if args.is_empty()
        && (m.output.slots.iter().any(|(slot, _)| !slot.is_empty()) || m.output.tags.is_some())
    {
        return Err(format!(
            "cage_release {name} flatten discards slot and corner metadata"
        ));
    }
    Arc::make_mut(&mut s.topology).models.remove(name);
    Ok(())
}
