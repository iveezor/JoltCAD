//! Hierarchical instance layout. Ordinals are stable through exceptions and
//! shared rule changes. Instances link directly to the underlying mesh owner,
//! even when their template is itself a generated group.
use super::*;
use layout::{Domain, Pose};

#[derive(Clone, Debug)]
struct Member {
    source: String,
    p: Vec3,
    rotation: Quat,
    scale: Vec3,
    mat: String,
}
impl Member {
    fn same(&self, s: &Scene, k: &str) -> bool {
        s.linked.get(k) == Some(&self.source)
            && s.objects.get(k).is_some_and(|o| {
                (o.position, o.rotation, o.scale, &o.mat)
                    == (self.p, self.rotation, self.scale, &self.mat)
            })
    }
}
#[derive(Clone, Debug)]
pub(super) struct Group {
    source: String,
    mode: String,
    target: String,
    opts: Opts,
    overrides: BTreeMap<usize, Opts>,
    members: BTreeMap<String, Member>,
    ordinal: usize,
    wanted: usize,
    placed: usize,
    parent: Option<String>,
    surface: Option<(std::sync::Weak<Mesh>, Mat4)>,
}

use crate::parse::{euler_xyz_deg, mix32};

fn rotation(v: Vec3) -> Quat {
    euler_xyz_deg(v).normalize()
}
struct Placement {
    i: usize,
    pose: Pose,
    delta: Opts,
}
impl Group {
    fn placements(&self, s: &Scene) -> Res<(usize, Vec<Placement>)> {
        let o = &self.opts;
        let mut allowed = vec![
            "rule",
            "count",
            "spacing",
            "factor",
            "margin",
            "footprint",
            "gap",
            "variants",
            "skip",
            "avoid",
            "seed",
            "align",
            "origin",
            "offset",
            "rotate",
            "onhit",
        ];
        match self.mode.as_str() {
            "path" => allowed.push("up"),
            "radial" => allowed.extend(["axis", "center", "radius", "arc", "start", "up"]),
            "surface" => allowed.extend(["normal", "cone", "up"]),
            "panel" => allowed.push("up"),
            "boundary" => allowed.push("loop"),
            _ => return Err("unknown patharray layout".into()),
        }
        o.check(&allowed)?;
        let domain = Domain::read(s, &self.mode, &self.target, o)?;
        let (extent, closed) = domain.extent();
        let margin = o.number("margin", 0., 0., 1e6)?;
        let footprint = o.number("footprint", 0., 0., 1e6)?;
        let padding = margin + footprint;
        let min_gap = o.number("gap", 0., 0., 1e6)? + 2. * footprint;
        let border = if closed && margin == 0. { 0. } else { padding };
        let count = match (o.get("rule"), o.get("count"), o.get("spacing")) {
            (Some(rule), None, None) => {
                let base = *s
                    .paths
                    .rules
                    .get(rule)
                    .ok_or_else(|| format!("unknown arrayrule {rule:.64}"))?;
                base * o.count("factor", 1, 1, 256)?
            }
            (None, Some(n), None) if !o.contains_key("factor") => integer(n, 1, 4096)?,
            (None, None, Some(v)) if !o.contains_key("factor") => {
                let step = between(v, 1e-7, 1e6)? as f64;
                let n = if domain.scatter() {
                    extent / (step * step)
                } else {
                    (extent - 2. * border as f64) / step
                };
                if n > 4096. {
                    return Err("pattern spacing implies too many placements".into());
                }
                // Inputs are f32 meters. Do not lose the final placement
                // when an exact multiple lands a few ulps below an integer.
                let n = n + n.abs() * (f32::EPSILON as f64 * 2.);
                n.floor() as usize + usize::from(!domain.scatter() && (!closed || border > 0.))
            }
            _ => return Err("supply one of count, rule [with factor], or spacing".into()),
        };
        if !(1..=4096).contains(&count) {
            return Err("pattern needs 1..4096 placements".into());
        }
        let mut skip = BTreeSet::new();
        if let Some(v) = o.get("skip") {
            for token in v.split(',') {
                skip.insert(integer(token, 0, 4095)?);
            }
        }
        let avoid: Vec<(Vec3, f32)> = o
            .spheres("avoid", 64, 1e-7, 1e6)?
            .into_iter()
            .map(|(p, r)| (p, (r + footprint).powi(2)))
            .collect();
        let seed = o.count("seed", 0, 0, u32::MAX as usize)? as u32;
        let up = o.opt_vec("up")?;
        let align = o.flag("align", true)?;
        let skip_hit = match o.value("onhit", "error") {
            "error" => false,
            "skip" => true,
            _ => return Err("onhit expects error or skip".into()),
        };
        let offset = o.vector("offset", Vec3::ZERO)?;
        let turn = rotation(o.vector("rotate", Vec3::ZERO)?);
        let poses = if domain.scatter() {
            vec![None; count]
        } else {
            domain
                .path_poses(count, border, up)?
                .into_iter()
                .map(Some)
                .collect()
        };
        let mut work = 0;
        let mut seq = mix32(seed) % 1_000_003 + 1;
        let mut outputs: Vec<Placement> = vec![];
        let mut omitted_ids = BTreeSet::new();
        let mut trials = 0;
        let gap_thresh = min_gap * (1. - 1e-6);
        let gap_sq = gap_thresh * gap_thresh;
        let use_grid = min_gap > 1e-6;
        let cell_size = min_gap.max(1e-6);
        let cell_of = |p: Vec3| -> [i64; 3] {
            [
                (p.x / cell_size).floor() as i64,
                (p.y / cell_size).floor() as i64,
                (p.z / cell_size).floor() as i64,
            ]
        };
        let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        for (i, target) in poses.into_iter().enumerate() {
            let delta = self.overrides.get(&i).cloned().unwrap_or_default();
            let omitted = delta.flag("skip", skip.contains(&i))?;
            if omitted && !domain.scatter() {
                continue;
            }
            let move_by = delta.vector("offset", Vec3::ZERO)?;
            let rotate = rotation(delta.vector("rotate", Vec3::ZERO)?);
            loop {
                trials += 1;
                if trials % 128 == 0 {
                    crate::operation::checkpoint()?;
                }
                if trials > 120_000 {
                    return Err("placement search limit; reduce gap, exclusions or count".into());
                }
                let mut pose = if let Some(x) = target {
                    x
                } else {
                    seq += 1;
                    let Some(x) = domain.area_pose(seq, up, padding, &mut work)? else {
                        continue;
                    };
                    x
                };
                if !align {
                    pose.rotation = Quat::IDENTITY;
                }
                pose.rotation = (pose.rotation * turn * rotate).normalize();
                pose.p += offset + move_by;
                if avoid.iter().any(|&(p, r2)| pose.p.distance_squared(p) < r2) {
                    if domain.scatter() {
                        continue;
                    }
                    break;
                }
                if min_gap > 0. {
                    let hit = if use_grid {
                        let [cx, cy, cz] = cell_of(pose.p);
                        let mut found: Option<usize> = None;
                        for dx in -1..=1 {
                            for dy in -1..=1 {
                                for dz in -1..=1 {
                                    if let Some(bucket) = grid.get(&[cx + dx, cy + dy, cz + dz]) {
                                        work += bucket.len();
                                        for &idx in bucket {
                                            if outputs[idx].pose.p.distance_squared(pose.p) < gap_sq
                                            {
                                                found = Some(found.map_or(idx, |f| f.min(idx)));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        found
                    } else {
                        work += outputs.len();
                        outputs
                            .iter()
                            .position(|m| m.pose.p.distance_squared(pose.p) < gap_sq)
                    };
                    if work > 20_000_000 {
                        return Err("pattern collision work limit".into());
                    }
                    if let Some(prev_idx) = hit {
                        if domain.scatter() {
                            continue;
                        }
                        if skip_hit {
                            break;
                        }
                        return Err(format!(
                            "placements {} and {i} violate {min_gap} m spacing",
                            outputs[prev_idx].i
                        ));
                    }
                }
                if !pose.p.is_finite() || !pose.rotation.is_finite() {
                    return Err("invalid placement frame".into());
                }
                // Reserve the sample for an omitted scatter member. Later
                // ordinals keep exactly the same positions and collision tests.
                if omitted {
                    omitted_ids.insert(i);
                }
                if use_grid {
                    grid.entry(cell_of(pose.p)).or_default().push(outputs.len());
                }
                outputs.push(Placement { i, pose, delta });
                break;
            }
        }
        outputs.retain(|p| !omitted_ids.contains(&p.i));
        Ok((count, outputs))
    }
    fn check_current(&self, s: &Scene) -> Res<()> {
        if let Some((name, _)) = self.members.iter().find(|(k, m)| !m.same(s, k)) {
            return Err(format!(
                "{name} changed outside its pattern; arrayrelease before manual edits"
            ));
        }
        Ok(())
    }
    fn build(&mut self, s: &mut Scene, k: &str) -> Res<()> {
        self.check_current(s)?;
        let (want, placements) = self.placements(s)?;
        self.wanted = want;
        self.placed = placements.len();
        let mut choices = vec![self.source.clone()];
        if let Some(v) = self.opts.get("variants") {
            for name in v.split(',') {
                id(name)?;
                s.get(name)?;
                if choices.len() >= 32 {
                    return Err("at most 32 pattern variants".into());
                }
                choices.push(name.to_owned());
            }
        }
        let many = self.source.contains(['*', ',']);
        let src_prefix = many.then(|| prefix(&self.source).unwrap_or(""));
        if src_prefix.is_some() && choices.len() > 1 {
            return Err("named variants need an individual source".into());
        }
        let sources = s.select(&self.source)?;
        if sources.len() * placements.len() > MAX_OBJECTS {
            return Err("pattern exceeds object limit".into());
        }
        let seed = self.opts.count("seed", 0, 0, u32::MAX as usize)? as u32;
        let origin = self.opts.vector(
            "origin",
            if src_prefix.is_some() {
                Vec3::ZERO
            } else {
                s.get(&self.source)?.position
            },
        )?;
        let mut members = BTreeMap::new();
        let mut objects = vec![];
        let mut triangles = 0;
        for Placement { i, pose, delta } in placements {
            let choice = if let Some(v) = delta.get("variant") {
                if !choices.contains(v) {
                    return Err(format!("unlisted variant {v:.64}"));
                }
                v.as_str()
            } else {
                &choices[mix32((i as u32) ^ seed) as usize % choices.len()]
            };
            let scale = delta.number("scale", 1., 0.0001, 1000.)?;
            if let Some(m) = delta.get("mat") {
                s.mat(m)?;
            }
            for part in &sources {
                let (source, suffix) = if let Some(prefix) = src_prefix {
                    (part.as_str(), format!(".{}", &part[prefix.len()..]))
                } else {
                    (choice, String::new())
                };
                let root = s.linked.get(source).map_or(source, String::as_str);
                let name = format!("{k}.{i}{suffix}");
                id(&name)?;
                if s.objects.contains_key(&name) && !self.members.contains_key(&name) {
                    return Err(format!("object {name} exists"));
                }
                if name == root || root.starts_with(&format!("{k}.")) {
                    return Err("cyclic source or variant".into());
                }
                let mut obj = s.get(source)?.clone();
                let pivot = if src_prefix.is_none() && !self.opts.contains_key("origin") {
                    obj.position
                } else {
                    origin
                };
                obj.position = pose.p + pose.rotation * ((obj.position - pivot) * scale);
                obj.rotation = (pose.rotation * obj.rotation).normalize();
                obj.scale *= scale;
                if !obj.scale.is_finite()
                    || obj.scale.abs().min_element() < 1e-5
                    || obj.scale.abs().max_element() > 1e6
                    || !obj.position.is_finite()
                    || obj.position.abs().max_element() > 1e6
                {
                    return Err("array transform exceeds limits".into());
                }
                if let Some(m) = delta.get("mat") {
                    obj.mat = m.to_owned();
                }
                triangles += obj.tris();
                if triangles > MAX_TRIS {
                    return Err("pattern exceeds triangle limit".into());
                }
                members.insert(
                    name.clone(),
                    Member {
                        source: root.into(),
                        p: obj.position,
                        rotation: obj.rotation,
                        scale: obj.scale,
                        mat: obj.mat.clone(),
                    },
                );
                objects.push((name, obj));
            }
        }
        for id in self.members.keys() {
            if !members.contains_key(id) {
                if s.rig.is_bound(id) || s.attachments.contains_key(id) {
                    return Err(format!("cannot drop a bound or snapped instance {id}"));
                }
                s.remove(id)?;
            }
        }
        let old: usize = objects
            .iter()
            .filter_map(|(id, _)| s.objects.get(id).map(Object::tris))
            .sum();
        if s.tris - old + triangles > MAX_TRIS {
            return Err("pattern exceeds 2M scene triangles".into());
        }
        // Apply replacements before insertions so a smaller variant can free
        // space in a scene that was initially at its triangle budget.
        let mut insertions = vec![];
        for (name, mut obj) in objects {
            if let Some(prev) = s.objects.get(&name) {
                if !Arc::ptr_eq(&prev.mesh, &obj.mesh) {
                    s.no_regions(&name)?;
                    if s.rig.has_pins(&name) {
                        return Err(format!("cannot replace pinned {name}"));
                    }
                }
                if s.attachments.contains_key(&name) {
                    return Err(format!("{name} is snapped"));
                }
                obj.sockets = prev.sockets.clone();
                s.tris = s.tris - prev.tris() + obj.tris();
                Arc::make_mut(&mut s.objects).insert(name.clone(), obj);
            } else {
                insertions.push((name, obj));
            }
        }
        for (name, obj) in insertions {
            s.insert(&name, obj)?;
        }
        for (name, m) in &members {
            Arc::make_mut(&mut s.linked).insert(name.clone(), m.source.clone());
        }
        self.members = members;
        if self.mode == "surface" {
            let target = s.get(&self.target)?;
            self.surface = Some((Arc::downgrade(&target.mesh), object_matrix(target)));
        }
        s.audit.take();
        Ok(())
    }
}

fn fetch<'a>(s: &'a Scene, k: &str) -> Res<&'a Group> {
    lookup(&s.paths.groups, k, "patharray")
}
fn values(args: &[&str]) -> Res<Opts> {
    let (pos, o) = options(args)?;
    if !pos.is_empty() || o.is_empty() {
        return Err("expected key=value changes".into());
    }
    Ok(o)
}
pub(super) fn edit(s: &mut Scene, op: &str, k: &str, args: &[&str]) -> Res<()> {
    id(k)?;
    let group = match (op, args) {
        ("arrayrule", [n]) => {
            let value = integer(n, 1, 4096)?;
            if s.paths.rules.len() >= 1024 && !s.paths.rules.contains_key(k) {
                return Err("array rule limit".into());
            }
            Arc::make_mut(&mut s.paths).rules.insert(k.into(), value);
            return Ok(());
        }
        ("patharray", [src, mode, rest @ ..]) => {
            if s.paths.groups.len() >= 1024 {
                return Err("pattern group limit".into());
            }
            let prefix = format!("{k}.");
            if s.paths.groups.contains_key(k)
                || s.objects
                    .keys()
                    .any(|id| id == k || id.starts_with(&prefix))
            {
                return Err(format!("pattern prefix {k} in use"));
            }
            let parent = if let Some(p) = src.strip_suffix(".*") {
                id(p)?;
                if prefix.starts_with(&format!("{p}.")) {
                    return Err("recursive template prefix".into());
                }
                s.paths.groups.get(p).map(|_| p.to_owned())
            } else {
                id(src)?;
                None
            };
            let (target, opts) = if *mode == "radial" {
                ("", values(rest)?)
            } else {
                let [target, tail @ ..] = rest else {
                    return Err("expected layout source and count".into());
                };
                id(target)?;
                (*target, values(tail)?)
            };
            let ordinal = s.paths.next_group;
            Arc::make_mut(&mut s.paths).next_group += 1;
            Group {
                mode: mode.to_string(),
                source: src.to_string(),
                target: target.into(),
                opts,
                overrides: BTreeMap::new(),
                members: BTreeMap::new(),
                ordinal,
                placed: 0,
                wanted: 0,
                parent,
                surface: None,
            }
        }
        ("arrayitem", [i, opts @ ..]) => {
            let mut group = fetch(s, k)?.clone();
            let i = integer(i, 0, group.wanted.saturating_sub(1))?;
            if opts == ["reset"] {
                group
                    .overrides
                    .remove(&i)
                    .ok_or("no override at that placement")?;
            } else {
                let item = group.overrides.entry(i).or_default();
                item.apply_changes(values(opts)?)?;
                item.check(&["skip", "variant", "offset", "rotate", "scale", "mat"])?;
                item.flag("skip", false)?;
                item.vector("offset", Vec3::ZERO)?;
                item.vector("rotate", Vec3::ZERO)?;
                item.number("scale", 1., 0.0001, 1000.)?;
                if let Some(v) = item.get("mat") {
                    s.mat(v)?;
                }
                if let Some(v) = item.get("variant") {
                    id(v)?;
                    if v != &group.source
                        && !group.opts.value("variants", "").split(',').any(|n| n == v)
                    {
                        return Err("variant must be listed".into());
                    }
                }
            }
            group
        }
        ("arraytune", _) => {
            let mut group = fetch(s, k)?.clone();
            group.opts.apply_changes(values(args)?)?;
            group
        }
        ("arrayrelease", []) => {
            if s.paths
                .groups
                .values()
                .any(|g| g.parent.as_deref() == Some(k))
            {
                return Err("release nested dependents first".into());
            }
            Arc::make_mut(&mut s.paths)
                .groups
                .remove(k)
                .ok_or("unknown group")?;
            return Ok(());
        }
        _ => {
            return Err(
                "see help patharray, arrayrule, arrayitem, arraytune or arrayrelease".into(),
            );
        }
    };
    Arc::make_mut(&mut s.paths)
        .groups
        .insert(k.into(), Arc::new(group));
    Ok(())
}

pub(super) fn refresh(s: &mut Scene, fields: &[&str]) -> Res<bool> {
    if s.paths.groups.is_empty() {
        return Ok(false);
    }
    let mut order = s
        .paths
        .groups
        .iter()
        .map(|(k, g)| (g.ordinal, k.clone()))
        .collect::<Vec<_>>();
    order.sort_unstable();
    let mut changed = BTreeSet::<String>::new();
    for (_, k) in order {
        let g = fetch(s, &k)?;
        let mut rebuild = match fields {
            ["patharray" | "arraytune" | "arrayitem", id, ..] => *id == k,
            ["arrayrule", id, ..] => g.opts.get("rule").is_some_and(|rule| rule == id),
            ["curvept" | "curvejoin" | "curveknot", id, ..] => g.mode == "path" && g.target == *id,
            ["sectionpt", id, ..] => {
                matches!(g.mode.as_str(), "panel" | "boundary") && g.target == *id
            }
            _ => false,
        };
        if let Some(parent) = &g.parent {
            rebuild |= changed.contains(parent);
        }
        if let Some((ref mesh, frame)) = g.surface {
            let target = s.get(&g.target)?;
            rebuild |= mesh.as_ptr() != Arc::as_ptr(&target.mesh) || object_matrix(target) != frame;
        }
        if rebuild {
            let mut group = g.clone();
            group
                .build(s, &k)
                .map_err(|e| format!("pattern {k}: {e}"))?;
            Arc::make_mut(&mut s.paths)
                .groups
                .insert(k.clone(), Arc::new(group));
            changed.insert(k);
        } else if !fields.is_empty() {
            g.check_current(s)?;
        }
    }
    if !changed.is_empty() && !s.attachments.is_empty() {
        s.solve_sockets()?;
    }
    Ok(!changed.is_empty())
}
pub(super) fn info(s: &Scene, k: &str) -> Res<String> {
    let g = fetch(s, k)?;
    Ok(format!(
        "{k} layout={} target={} rule={} count={} placed={} parts={} overrides={:?} seed={} parent={}",
        g.mode,
        g.target,
        g.opts.value("rule", "-"),
        g.wanted,
        g.placed,
        g.members.len(),
        g.overrides.keys().collect::<Vec<_>>(),
        g.opts.value("seed", "0"),
        g.parent.as_deref().unwrap_or("-")
    ))
}

impl Group {
    pub(super) fn history_cost(&self) -> usize {
        512 + self.members.len() * 512
            + self
                .overrides
                .values()
                .map(|o| 128 + o.len() * 192)
                .sum::<usize>()
    }
}
