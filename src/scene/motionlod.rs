//! Independent levels made from the master. Collapse only to original
//! vertices, so skin and corrective membership never need spatial guessing.
use super::*;
use crate::{
    delivery,
    view::inspection::{self as film, Projection},
};
use finishes::number;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) const HELP:&str="motionlod S NEW_FOLDER targetsCSV clip|rest [samples=9 cameras=A,B error_mm=2 pixels=1 pop_mm=2 sharp=35 keep=A,B*]
lodcheck S target clip|rest [motionlod options]";
struct Settings<'a> {
    clip: Option<&'a str>,
    times: Vec<f32>,
    cameras: Vec<Projection>,
    error: f32,
    pixels: f32,
    pop: f32,
    sharp: f32,
    keep: BTreeSet<String>,
}
impl<'a> Settings<'a> {
    fn parse(s: &Scene, name: &'a str, args: &[&str]) -> Res<Self> {
        let clip = (name != "rest").then_some(name);
        let mut count = 9;
        let mut seen = BTreeSet::new();
        let mut opt = Self {
            clip,
            times: vec![],
            cameras: vec![],
            error: 2.,
            pixels: 1.,
            pop: 2.,
            sharp: 35.,
            keep: BTreeSet::new(),
        };
        for arg in args {
            let (k, v) = arg.split_once('=').ok_or("expected key=value after clip")?;
            if !seen.insert(k) {
                return Err(format!("duplicate motionlod option {k}"));
            }
            match k {
                "samples" => {
                    count = v
                        .parse()
                        .ok()
                        .filter(|c| (2..=64).contains(c))
                        .ok_or("samples must be 2..64")?
                }
                "cameras" => {
                    for name in v.split(',') {
                        if opt.cameras.len() == 8 {
                            return Err("motionlod accepts up to 8 saved cameras".into());
                        }
                        let c = *s
                            .cameras
                            .get(name)
                            .ok_or_else(|| format!("unknown camera {name}"))?;
                        let (w, h) = film::size(c);
                        opt.cameras
                            .push(Projection::camera(c, (w, h), [0, 0, w, h], 0., None, 1.))
                    }
                }
                "keep" => {
                    for id in v.split(',') {
                        opt.keep.extend(s.select(id)?);
                    }
                }
                "sharp" => opt.sharp = number(k, v, 0., 180.)?,
                "error_mm" => opt.error = number(k, v, 0., 1e6)?,
                "pixels" => opt.pixels = number(k, v, 0., 1e6)?,
                "pop_mm" => opt.pop = number(k, v, 0., 1e6)?,
                _ => return Err(format!("unknown motionlod option {k}")),
            }
        }
        opt.sharp = opt.sharp.to_radians().cos();
        if let Some(name) = clip {
            opt.times = s.rig.motion_phases(name, count)?;
        }
        Ok(opt)
    }
    fn visible(&self, p: Vec3) -> bool {
        self.cameras
            .iter()
            .any(|c| c.project(p).is_some_and(|q| in_frame(*c, q)))
    }
    fn poses(&self) -> impl Iterator<Item = Option<(&str, f32)>> {
        std::iter::once(None).chain(self.times.iter().map(|&t| self.clip.map(|c| (c, t))))
    }
}
fn in_frame(c: Projection, q: Vec3) -> bool {
    q.x >= -0.5 && q.y >= -0.5 && q.x < c.size.0 as f32 - 0.5 && q.y < c.size.1 as f32 - 0.5
}
fn posed(s: &Scene, id: &str, d: &Draw, time: Option<(&str, f32)>) -> Res<Draw> {
    match time {
        Some((clip, t)) if s.rig.is_bound(id) => Ok(s
            .rig
            .pose_exact(&[(id.into(), d.clone())], clip, t)?
            .remove(0)
            .1),
        _ => Ok(d.clone()),
    }
}
fn point(d: &Draw, i: usize) -> Vec3 {
    d.matrix.transform_point3(d.mesh.positions[i].into())
}
fn uv(m: &Mesh, i: usize) -> glam::Vec2 {
    m.uvs[i].into()
}
fn normal(m: &Mesh, i: usize) -> Vec3 {
    m.normals[i].into()
}
fn corners(m: &Mesh) -> impl Iterator<Item = [usize; 3]> {
    m.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|face| face.map(|v| v as usize))
}

// Per-welded-position locks survive UV splits. Weight changes, pose stretch,
// emissive markings and projected coverage steer the remaining costs.
fn importance(s: &Scene, id: &str, d: &Draw, opt: &Settings) -> Res<Vec<f32>> {
    let m = &d.mesh;
    let mut importance = vec![1f32; m.positions.len()];
    let mut first = HashMap::new();
    for (i, &p) in m.positions.iter().enumerate() {
        let j = *first.entry(surface::key(p)).or_insert(i);
        if uv(m, i) != uv(m, j) || normal(m, i).dot(normal(m, j)) < opt.sharp {
            importance[i] = f32::INFINITY;
            importance[j] = f32::INFINITY;
        }
    }
    let mut edges = HashMap::<(usize, usize), Vec3>::new();
    for face in corners(m) {
        let [a, b, c] = face.map(|i| point(d, i));
        let n = (b - a).cross(c - a).normalize_or_zero();
        let canonical = face.map(|i| first[&surface::key(m.positions[i])]);
        for i in 0..3 {
            let a = canonical[i];
            let b = canonical[(i + 1) % 3];
            if let Some(other) = edges.insert((a.min(b), a.max(b)), n)
                && other.dot(n) < opt.sharp
            {
                importance[a] = f32::INFINITY;
                importance[b] = f32::INFINITY;
            }
        }
    }
    for r in s.regions.values().filter(|r| r.object == id) {
        for &i in r.corners.iter() {
            importance[i] = f32::INFINITY
        }
    }
    if let Some(masks) = s.rig.corrective_masks(id, d) {
        for (i, bits) in masks.into_iter().enumerate() {
            if bits != 0 {
                importance[i] = f32::INFINITY;
            }
        }
    }
    if let Some(weights) = s.rig.surface_weights(id, d) {
        for tri in corners(m) {
            for j in 0..3 {
                let a = tri[j];
                let b = tri[(j + 1) % 3];
                let wa = weights[a];
                let wb = weights[b];
                let mut common = 0.;
                for (i, joint) in wa.0.iter().enumerate() {
                    if let Some(k) = wb.0.iter().position(|other| other == joint) {
                        common += wa.1[i].min(wb.1[k]);
                    }
                }
                let change = (1. - common).clamp(0., 1.);
                let value = if change > 0.85 {
                    f32::INFINITY
                } else {
                    1. + change * change * 100.
                };
                importance[a] = importance[a].max(value);
                importance[b] = importance[b].max(value);
            }
        }
    }
    for time in opt.poses() {
        crate::operation::checkpoint()?;
        let pose = posed(s, id, d, time)?;
        if !opt.cameras.is_empty() {
            for (i, v) in importance.iter_mut().enumerate() {
                if opt.visible(point(&pose, i)) {
                    *v = v.max(3.)
                }
            }
        }
        if time.is_none() || Arc::ptr_eq(m, &pose.mesh) {
            continue;
        }
        for tri in corners(m) {
            for j in 0..3 {
                let a = tri[j];
                let b = tri[(j + 1) % 3];
                let rest = point(d, a).distance(point(d, b));
                let changed = point(&pose, a).distance(point(&pose, b));
                let stretch = ((changed - rest) / rest.max(1e-9)).abs();
                let value = 1. + 100. * stretch.min(10.).powi(2);
                importance[a] = importance[a].max(value);
                importance[b] = importance[b].max(value);
            }
        }
    }
    Ok(importance)
}
#[derive(Default)]
struct Measured {
    locked: usize,
    max_mm: f32,
    max_pixels: f32,
    max_pop: f32,
    comparisons: usize,
    retained: usize,
    reduced: usize,
}
struct Stencil {
    ids: [usize; 3],
    w: Vec3,
}
impl Stencil {
    fn position(&self, d: &Draw) -> Vec3 {
        let [a, b, c] = self.ids.map(|i| point(d, i));
        a * self.w.x + b * self.w.y + c * self.w.z
    }
}
fn validate(
    old: &Scene,
    new: &Scene,
    id: &str,
    before: &Draw,
    after: &Draw,
    opt: &Settings,
    result: &mut Measured,
) -> Res<()> {
    // Compare all distinct master vertices and triangle centroids, not just
    // surviving vertices, which would hide a collapsed crest. Freeze closest
    // points from bind space and follow those same barycentrics through time.
    let mut unique = BTreeSet::new();
    let mut source = Vec::new();
    for (i, &p) in before.mesh.positions.iter().enumerate() {
        if unique.insert(surface::key(p)) {
            source.push(Stencil {
                ids: [i; 3],
                w: Vec3::X,
            })
        }
    }
    source.extend(corners(&before.mesh).map(|ids| Stencil {
        ids,
        w: Vec3::splat(1. / 3.),
    }));
    if source.len() > 750000 || after.mesh.indices.len() / 3 > 250000 {
        return Err(format!(
            "{id}: geometry too large for motion verification, split first"
        ));
    }
    let pts = source
        .iter()
        .map(|v| v.position(before))
        .collect::<Vec<_>>();
    let mut world = (*after.mesh).clone();
    for v in &mut world.positions {
        *v = after.matrix.transform_point3((*v).into()).into();
    }
    let dest = organics::closest_samples(&world, &pts)?
        .into_iter()
        .map(|(ids, w, _)| Stencil {
            ids: ids.map(|i| i as usize),
            w,
        })
        .collect::<Vec<_>>();
    let mut previous = vec![Vec3::ZERO; source.len()];
    for (frame, time) in opt.poses().enumerate() {
        crate::operation::checkpoint()?;
        let a = posed(old, id, before, time)?;
        let b = posed(new, id, after, time)?;
        for (index, (u, v)) in source.iter().zip(&dest).enumerate() {
            let original = u.position(&a);
            let approx = v.position(&b);
            let delta = (original - approx) * 1000.;
            let dist = delta.length();
            let pop = if frame >= 2 {
                previous[index].distance(delta)
            } else {
                0.
            };
            previous[index] = delta;
            if !dist.is_finite() || dist > opt.error || pop > opt.pop {
                return Err(format!(
                    "{id} sample={index} pose={time:?} error_mm={dist:.6} pop_mm={pop:.6}. Raise target or protect this part"
                ));
            }
            result.max_mm = result.max_mm.max(dist);
            result.max_pop = result.max_pop.max(pop);
            result.comparisons += 1;
            for c in &opt.cameras {
                let (p, q) = (c.project(original), c.project(approx));
                if !p.is_some_and(|x| in_frame(*c, x)) && !q.is_some_and(|x| in_frame(*c, x)) {
                    continue;
                }
                let error = p
                    .zip(q)
                    .map_or(f32::INFINITY, |(p, q)| p.truncate().distance(q.truncate()));
                if !error.is_finite() || error > opt.pixels {
                    return Err(format!(
                        "{id} pose={time:?} sample={index} error_px={error:.5}, visible motionlod limit exceeded"
                    ));
                }
                result.max_pixels = result.max_pixels.max(error);
            }
        }
    }
    Ok(())
}

fn target(v: &str) -> Res<usize> {
    v.parse()
        .ok()
        .filter(|n| (4..=MAX_TRIS).contains(n))
        .ok_or("expected per-mesh triangle target 4..2000000".into())
}
fn evaluate(s: &Scene, selection: &str, limit: usize, opt: &Settings) -> Res<(Scene, Value)> {
    let mut level = s.clone();
    let mut measured = Measured::default();
    let names = s.select(selection)?;
    let mut budget = 48_000_000usize;
    for id in &names {
        crate::operation::checkpoint()?;
        let obj = s.get(id)?;
        let d = obj.draw(s);
        let typed = s.topology_level(id);
        let (original, hidden) = typed.unwrap_or((obj.tris(), false));
        if hidden {
            continue;
        }
        let protected = opt.keep.contains(id)
            || s.has_surface_fx_on(id)
            || typed.is_some()
            || d.mat
                .finish
                .as_ref()
                .is_some_and(|f| f.strength > 0. && f.emission != [0.; 3]);
        if original <= limit || opt.keep.contains(id) {
            measured.retained += 1;
            continue;
        }
        if protected {
            return Err(format!(
                "{id}: target {limit} would change a protected material, emitter, cage or FX anchor. Use keep={id} or raise target"
            ));
        }
        let work = (d.mesh.positions.len() + original)
            .saturating_mul((opt.times.len() + 1) * (1 + opt.cameras.len()));
        budget = budget
            .checked_sub(work)
            .ok_or("motionlod exceeds 48M samples. Reduce selection, camera or pose count")?;
        let importance = importance(s, id, &d, opt)?;
        let locked = importance.iter().filter(|v| !v.is_finite()).count();
        measured.locked += locked;
        let mesh = optimize::guided(&d.mesh, limit, &importance)
            .map_err(|e| format!("{id}: {e} ({locked} locked render vertices)"))?;
        if mesh.indices.len() / 3 > limit || surface::audit(&mesh) != [0; 3] {
            return Err(format!("{id} topology or budget failed after reduction"));
        }
        let mut simplified = d.clone();
        simplified.mesh = Arc::new(mesh);
        let mut source = HashMap::new();
        for (i, &p) in d.mesh.positions.iter().enumerate() {
            source.insert(surface::key(p), i);
        }
        let retained: Vec<usize> = simplified
            .mesh
            .positions
            .iter()
            .map(|p| source[&surface::key(*p)])
            .collect();
        let flags = s.rig.deformation_flags(id);
        if flags.2
            && let Some(masks) = s.rig.corrective_masks(id, &d)
        {
            let filtered: Vec<_> = retained.iter().map(|&i| masks[i]).collect();
            level.rig.set_corrective_masks(id, &simplified, &filtered)?;
        }
        if let Some(weights) = s.rig.surface_weights(id, &d) {
            let expected: Vec<_> = retained.iter().map(|&i| weights[i]).collect();
            let actual = level
                .rig
                .surface_weights(id, &simplified)
                .ok_or("missing reduced binding")?;
            if expected != actual {
                return Err(format!("{id} retained skin weights changed"));
            }
        }
        let mesh = simplified.mesh.clone();
        level.tris = level.tris - obj.tris() + mesh.indices.len() / 3;
        Arc::make_mut(&mut level.objects).get_mut(id).unwrap().mesh = mesh;
        validate(s, &level, id, &d, &simplified, opt, &mut measured)?;
        measured.reduced += 1;
    }
    let triangles = level
        .objects
        .iter()
        .map(|(id, o)| match level.topology_level(id) {
            Some((_, true)) => 0,
            Some((n, false)) => n,
            None => o.tris(),
        })
        .sum::<usize>();
    let data = json!({"target":limit,"triangles":triangles,"reduced":measured.reduced,"retained":measured.retained,
        "locked_render_vertices":measured.locked,"max_error_mm":measured.max_mm,"max_error_px":measured.max_pixels,
        "max_pop_mm":measured.max_pop,"points_evaluated":measured.comparisons,"times":opt.times,
        "cameras":opt.cameras.len(),"explicit_exemptions":opt.keep.len()});
    Ok((level, data))
}
pub(super) fn check(s: &Scene, args: &[&str]) -> Res<String> {
    let [_, selection, limit, name, opts @ ..] = args else {
        return Err("lodcheck S targetTris clip|rest [options]".into());
    };
    let settings = Settings::parse(s, name, opts)?;
    Ok(evaluate(s, selection, target(limit)?, &settings)?
        .1
        .to_string())
}
pub(super) fn write(s: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    let [_, selection, folder, targets, name, opts @ ..] = fields else {
        return Err("motionlod S NEW_FOLDER targets clip|rest [options]".into());
    };
    if !delivery::safe(folder) {
        return Err("expected unused sibling folder".into());
    }
    let levels = targets
        .split(',')
        .map(target)
        .collect::<Res<Vec<usize>>>()?;
    if levels.len() > 6 || levels.windows(2).any(|pair| pair[0] <= pair[1]) {
        return Err("supply 1..6 decreasing triangle targets".into());
    }
    let settings = Settings::parse(s, name, opts)?;
    delivery::bundle(&dir.join(folder), |out| {
        let mut report = Vec::new();
        for (i, &limit) in levels.iter().enumerate() {
            let (level, mut metrics) = evaluate(s, selection, limit, &settings)?;
            let path = format!("Level{i}.glb");
            let export = level.export_glb(settings.clip.as_slice())?;
            out.put(&path, &export)?;
            metrics["file"] = json!(path);
            metrics["bytes"] = json!(export.len());
            report.push(metrics);
        }
        out.put(
            "levels.json",
            json!({"schema":"joltcad.motionlod.v1","clip":settings.clip,"levels":report})
                .to_string()
                .as_bytes(),
        )?;
        Ok(format!("{} verified levels", levels.len()))
    })
}
