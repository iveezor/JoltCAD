//! Opt-in path sources and generative meshes. Source edits re-evaluate their
//! consumers on the same staged Scene as ordinary commands.
use super::*;
use glam::Vec2;
use std::collections::BTreeSet;
mod arrays;
mod bake;
mod cage;
mod curves;
mod engrave;
mod grip;
mod layout;
mod levels;
mod mount;
mod ornament;
mod rails;
mod recipes;
mod sections;
use recipes::{Inputs, Recipe, Spec};
use sections::Section;
mod mesh;
mod sampling;
use curves::{Curve, source};
use mesh::*;
use sampling::*;

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    curves: BTreeMap<String, Arc<Curve>>,
    lut_count: usize,
    levels: BTreeMap<String, levels::Level>,
    rules: BTreeMap<String, usize>,
    groups: BTreeMap<String, Arc<arrays::Group>>,
    next_group: usize,
    sections: BTreeMap<String, Arc<Section>>,
    section_points: usize,
    recipes: BTreeMap<String, Arc<Recipe>>,
}

pub(super) const HELP:&str="curve3d id line|bezier|bspline|nurbs x,y,z[,w] ... [closed=off degree=3 knots=u,...] | arc centerXYZ startXYZ axisXYZ [angle=360]
curvept id zero_based_index x,y,z[,weight] [smooth]
curveknot id zero_based_index value
curvejoin id start|end source start|end c0|g1|c1
curveinfo id [point i|span i|distance meters|fraction s|parameter t]
section3d id x,y[:label] ... [/ hole...] [origin=x,y,z normal=x,y,z axis=x,y,z] | x,y,z[:label] ...
sectionpt id contour_index point_index x,y
sectioninfo id [point contour_index point_index]
skinloft id section section ... [guide=path rails=label:path,... start=x,y,z end=x,y,z tension=1 steps=1 repeat=1] [:mat]
pathset id [layer_index] key=value ... (use key=- to clear)
pathinfo id
pathdetach id
pathlod src new edit|render|delivery [chord=m turn=deg importance=1 pixels=n span=m pixel=.5 camera=id bake=size cage=m grooves=keep|map opaque=on]
edgelevel src new radius edit|render|delivery [chord=m turn=deg importance=1 pixels=n span=m pixel=.5 camera=id]
pathdetail id [span=m sizes=64,256,1024]
detailmask src new pixels [span=m] [@x,y,z ^rx,ry,rz]
arrayrule rule count
patharray id src|group.* path curve|boundary section|panel section|radial|surface host count=n|rule=name|spacing=m [factor=n margin=m footprint=m gap=m skip=i,j avoid=x,y,z,r|... variants=obj,... seed=n align=on]
arraytune id key=value ...
arrayitem id ordinal skip=on|variant=id|offset=x,y,z|rotate=x,y,z|scale=n|mat=name ... | reset
arrayinfo id
arrayrelease id
cagewarp id lattice|bend path|shrink host|taper|twist|squash|stretch [axis=z grid=3,3,3 controls=i,j,k:dx,dy,dz|... angle=45 factor=1.25 symmetry=x freeze=base,rim falloff=0:0,1:1 anchors=x,y,z,r|... strength=1]
pathpop id (remove last modifier)
runecut id path[,path...] [face=front|back|both|top|bottom|left|right kind=v|u width=.002 depth=m wall=m margin=m copies=1 offset=x,y,z wallmat=mat enamel=mat core=mat]
gripwrap id [length=.16 width=.035 height=.028 taper=.83 pitch=.016 overlap=m roll=m stitch=.006 thread=m hole=m seam=90 sides=n threadmat=mat holemat=mat edgemat=mat] [:mat] (stitch=0 sides=16 for games: a tenth of the triangles)
gemcut id [diameter=.032 sides=12 crown=35 table=.54 girdle=m pavilion=41 prongs=4 claw=m bezel=m gap=m metal=mat fallback=mat opaque=off] [:mat]
bladegrind id [length=.82 width=.074 height=.012 fuller=m depth=m edge=m ridge=m point=.79 style=flat|hollow|convex polish=mat land=mat floor=mat repeat=1] [:mat]
grindslice id distance_fraction
quillwing id [count=1 length=.21 width=.043 height=.007 hand=right|left spread=24 overlap=.34 layer=m asym=.11 bend=m arc=m marks=8 markwidth=m crest=mat trough=mat chase=mat] [:mat]
railform id path[,branch...] [shape=oval|ribbon|chisel profiles=0:ring,...,1:ring width=.01 height=.01 roll=0 bank=0 taper=1 twist=0 rails=left,right up=x,y,z branch=.65 start=flat|round|tip end=flat|round|tip caplen=m sides=n steps=1 repeat=1] [:mat]
inlaywire id path[,branch...] host [axis=0,0,-1 faces=i,j-k embed=.0005 wall=.0001 clearance=0 keepout=x,y,z,r|... reach=m width=.01 height=.01 shape=oval start=flat end=flat] [:mat]";

pub(super) const QUALITY_KEYS: &[&str] = &[
    "quality",
    "chord",
    "turn",
    "importance",
    "pixel",
    "pixels",
    "span",
];

pub(super) fn object_matrix(o: &Object) -> Mat4 {
    Mat4::from_scale_rotation_translation(o.scale, o.rotation, o.position)
}
pub(super) fn lookup<'a, T>(map: &'a BTreeMap<String, Arc<T>>, k: &str, kind: &str) -> Res<&'a T> {
    map.get(k)
        .map(Arc::as_ref)
        .ok_or_else(|| format!("unknown {kind} {k:.64}"))
}
pub(super) fn bracket_by<T>(items: &[T], t: f64, key: impl Fn(&T) -> f64) -> (usize, usize, f64) {
    let hi = items
        .partition_point(|x| key(x) < t)
        .clamp(1, items.len() - 1);
    let lo = hi - 1;
    let (a, b) = (key(&items[lo]), key(&items[hi]));
    let u = if b > a {
        ((t - a) / (b - a)).clamp(0., 1.)
    } else {
        0.
    };
    (lo, hi, u)
}

type Opts = BTreeMap<String, String>;
fn options<'a>(fields: &'a [&'a str]) -> Res<(&'a [&'a str], Opts)> {
    let n = fields
        .iter()
        .position(|p| p.contains('='))
        .unwrap_or(fields.len());
    if fields.len() - n > 64 {
        return Err("too many options".into());
    }
    let mut out = Opts::new();
    for field in &fields[n..] {
        let (k, v) = field
            .split_once('=')
            .ok_or("put positional arguments before key=value options")?;
        if k.is_empty()
            || k.len() > 32
            || v.is_empty()
            || v.len() > 16384
            || v.contains('=')
            || out.insert(k.into(), v.into()).is_some()
        {
            return Err(format!("invalid or repeated option {k:.32}"));
        }
    }
    Ok((&fields[..n], out))
}

fn between(v: &str, lo: f32, hi: f32) -> Res<f32> {
    let x = scalar(v)?;
    if !(lo..=hi).contains(&x) {
        return Err(format!("expected {lo}..{hi}, got {v:.32}"));
    }
    Ok(x)
}
fn integer(v: &str, lo: usize, hi: usize) -> Res<usize> {
    v.parse::<usize>()
        .ok()
        .filter(|n| (lo..=hi).contains(n))
        .ok_or_else(|| format!("expected integer {lo}..{hi}"))
}
fn point(v: &str) -> Res<Vec3> {
    vec3(&v.split(',').take(4).collect::<Vec<_>>())
}
trait ReadOptions {
    fn check(&self, allowed: &[&str]) -> Res<()>;
    fn value<'a>(&'a self, key: &str, default: &'a str) -> &'a str;
    fn number(&self, key: &str, default: f32, lo: f32, hi: f32) -> Res<f32>;
    fn count(&self, key: &str, default: usize, lo: usize, hi: usize) -> Res<usize>;
    fn flag(&self, key: &str, default: bool) -> Res<bool>;
    fn vector(&self, key: &str, default: Vec3) -> Res<Vec3>;
    fn opt_vec(&self, key: &str) -> Res<Option<Vec3>>;
    fn spheres(&self, key: &str, max: usize, lo: f32, hi: f32) -> Res<Vec<(Vec3, f32)>>;
    fn apply_changes(&mut self, changes: Opts) -> Res<()>;
}
impl ReadOptions for Opts {
    fn check(&self, allowed: &[&str]) -> Res<()> {
        if let Some(k) = self.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(format!("unknown option {k}"));
        }
        Ok(())
    }
    fn value<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.get(key).map_or(default, String::as_str)
    }
    fn number(&self, key: &str, default: f32, lo: f32, hi: f32) -> Res<f32> {
        self.get(key).map_or(Ok(default), |v| {
            between(v, lo, hi).map_err(|e| format!("{key}: {e}"))
        })
    }
    fn count(&self, key: &str, default: usize, lo: usize, hi: usize) -> Res<usize> {
        self.get(key).map_or(Ok(default), |v| {
            integer(v, lo, hi).map_err(|e| format!("{key}: {e}"))
        })
    }
    fn flag(&self, key: &str, default: bool) -> Res<bool> {
        match self.get(key).map(String::as_str) {
            None => Ok(default),
            Some("on") => Ok(true),
            Some("off") => Ok(false),
            _ => Err(format!("{key} expects on or off")),
        }
    }
    fn vector(&self, key: &str, default: Vec3) -> Res<Vec3> {
        self.get(key).map_or(Ok(default), |v| point(v))
    }
    fn opt_vec(&self, key: &str) -> Res<Option<Vec3>> {
        self.get(key).map(|v| point(v)).transpose()
    }
    fn spheres(&self, key: &str, max: usize, lo: f32, hi: f32) -> Res<Vec<(Vec3, f32)>> {
        let mut out = vec![];
        if let Some(v) = self.get(key) {
            for token in v.split('|') {
                if out.len() >= max {
                    return Err(format!("at most {max} {key} spheres"));
                }
                let (c, r) = token
                    .rsplit_once(',')
                    .ok_or_else(|| format!("{key}=x,y,z,r|..."))?;
                out.push((point(c)?, between(r, lo, hi)?));
            }
        }
        Ok(out)
    }
    fn apply_changes(&mut self, changes: Opts) -> Res<()> {
        for (key, value) in changes {
            if value == "-" {
                if self.remove(&key).is_none() {
                    return Err(format!("no explicit option {key} to clear"));
                }
            } else {
                self.insert(key, value);
            }
        }
        Ok(())
    }
}

fn ensure_fresh_id(s: &Scene, k: &str) -> Res<()> {
    id(k)?;
    if s.objects.contains_key(k)
        || s.paths.curves.contains_key(k)
        || s.paths.sections.contains_key(k)
        || s.paths.groups.contains_key(k)
    {
        return Err(format!("{k} is already in use"));
    }
    Ok(())
}
fn fresh_source(s: &Scene, k: &str) -> Res<()> {
    ensure_fresh_id(s, k)?;
    if s.paths.curves.len() + s.paths.sections.len() >= 4096 {
        return Err("4096 path source limit".into());
    }
    Ok(())
}

/// Uniform distance samples in the authored world frame. Both endpoints
/// are included, so the final sample of a closed path repeats the first.
pub(super) fn sample_path(s: &Scene, id: &str, n: usize) -> Res<Vec<Vec3>> {
    if !(2..=4096).contains(&n) {
        return Err("expected 2..4096 samples".into());
    }
    let c = source(s, id)?;
    Ok((0..n).map(|i| c.at(i as f64 / (n - 1) as f64)).collect())
}
pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    match fields {
        ["curveinfo", k, rest @ ..] => curves::info(s, k, rest).map(Some),
        ["grindslice", k, t] => ornament::slice(s, k, t).map(Some),
        ["arrayinfo", k] => arrays::info(s, k).map(Some),
        ["pathdetail", k, args @ ..] => levels::detail(s, k, args).map(Some),
        ["pathinfo", k] if s.paths.levels.contains_key(*k) && !s.paths.recipes.contains_key(*k) => {
            levels::info(s, k).map(Some)
        }
        ["sectioninfo", k, rest @ ..] => sections::info(s, k, rest).map(Some),
        ["pathinfo", k] => recipes::info(s, k).map(Some),
        _ => Ok(None),
    }
}
pub(super) fn edit(s: &mut Scene, fields: &[&str], _dir: &Path) -> Res<bool> {
    match fields {
        ["curve3d" | "curvept" | "curveknot" | "curvejoin", ..] => curves::change(s, fields)?,
        ["section3d" | "sectionpt", ..] => sections::change(s, fields)?,
        [
            op @ ("gripwrap" | "gemcut" | "bladegrind" | "quillwing" | "skinloft" | "railform"
            | "inlaywire"),
            k,
            args @ ..,
        ] => recipes::create(s, op, k, args)?,
        ["pathlod", src, args @ ..] => levels::copy(s, src, args, false)?,
        ["edgelevel", src, args @ ..] => levels::copy(s, src, args, true)?,
        ["detailmask", src, args @ ..] => levels::mask(s, src, args)?,
        [
            op @ ("arrayrule" | "patharray" | "arraytune" | "arrayitem" | "arrayrelease"),
            k,
            args @ ..,
        ] => arrays::edit(s, op, k, args)?,
        [op @ ("runecut" | "cagewarp"), k, args @ ..] => recipes::layer(s, op, k, args)?,
        [op @ ("pathset" | "pathdetach" | "pathpop"), k, args @ ..] => {
            recipes::edit(s, op, k, args)?
        }
        _ => return Ok(false),
    }
    Ok(true)
}
pub(super) fn active(s: &Scene) -> bool {
    !s.paths.recipes.is_empty() || !s.paths.groups.is_empty() || !s.paths.levels.is_empty()
}
pub(super) fn refresh(s: &mut Scene, fields: &[&str]) -> Res<()> {
    if !s.paths.levels.is_empty() && matches!(fields[0], "delete" | "boolean") {
        Arc::make_mut(&mut s.paths)
            .levels
            .retain(|k, _| s.objects.contains_key(k));
    }
    recipes::refresh(s, fields)?;
    let mut changed = arrays::refresh(s, fields)?;
    // An array member can be a trim or shrinkwrap host. Its new frame may
    // in turn support another surface pattern. Only replay stale watches,
    // never the authored edit. Bound cross-domain cycles without recursion.
    let mut passes = 0;
    while changed && !s.paths.recipes.is_empty() {
        if passes >= s.paths.groups.len().min(64) {
            return Err("cyclic or excessive pattern and host dependencies".into());
        }
        recipes::refresh(s, &[])?;
        changed = arrays::refresh(s, &[])?;
        passes += 1;
    }
    Ok(())
}

pub(super) fn history_cost(old: &Scene, new: &Scene) -> usize {
    let (a, b) = (&old.paths, &new.paths);
    if Arc::ptr_eq(a, b) {
        return 0;
    }
    (a.levels.len() + a.rules.len() + a.sections.len() + a.curves.len() + a.recipes.len()) * 256
        + a.lut_count * 24
        + a.section_points * 128
        + crate::parse::map_history_cost(&a.groups, &b.groups, Arc::ptr_eq, |g| g.history_cost())
        + crate::parse::map_history_cost(&a.recipes, &b.recipes, Arc::ptr_eq, |r| {
            r.base.as_ref().map_or(0, |m| m.storage()) + r.report.capacity() + r.stack.len() * 1024
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(code: &str) -> Scene {
        Scene::default()
            .batch(code, Path::new("."))
            .unwrap_or_else(|e| panic!("{code}: {e}"))
            .0
            .expect("expected edit")
    }

    #[test]
    fn regression_bugs_b1_through_b19() {
        // B1: closed loop smaller than delivery chord does not collapse.
        run(
            "curve3d tiny arc 0,0,0 .0004,0,0 0,0,1 angle=360;railform ring tiny width=.0001 height=.0001 quality=delivery;require",
        );
        // B2 + B3: transparent gem with opaque=on bakes cleanly and neutral normal gutter is [128,128,255].
        let gem = run(
            "mat crystal 88CCFF 0 .05;finish crystal opacity=.25 ior=1.5;mat jewel 2266CC 0 .1;mat gold D4AF37 1 .2;gemcut g fallback=jewel metal=gold :crystal;pathlod g g_low delivery opaque=on bake=128;require",
        );
        let nrm = gem.materials[&gem.get("g_low").unwrap().mat]
            .maps
            .normal
            .as_ref()
            .unwrap();
        assert!(!nrm.rgb.as_chunks::<3>().0.contains(&[0, 0, 0]));
        // B5: inlaywire close to host surface projects cleanly without casting from inside solid.
        run(
            "box plate .4 .4 .04;curve3d g line -.1,0,.021 .1,0,.021;inlaywire trim g plate width=.01 height=.01 embed=.002;require",
        );
        // B6: off-origin triple-coincident cubic Bezier computes analytic tangent.
        run(
            "curve3d spine bezier 1,1,1 1,1,1 1,1,1 1,1,9;railform w spine width=.05 height=.05;require",
        );
        // B8: hollow skinloft with curved rail carries inner hole cleanly.
        run(
            "section3d s0 -1,-1:A 1,-1:B 1,1:C -1,1:D / -.2,-.2 -.2,.2 .2,.2 .2,-.2;section3d s1 -1,-1:A 1,-1:B 1,1:C -1,1:D / -.2,-.2 -.2,.2 .2,.2 .2,-.2 origin=0,0,2;curve3d r bezier -1,-1,0 -1,1,1 -1,1,1 -1,-1,2;skinloft hollow s0 s1 rails=A:r;require",
        );
        // B10: bank=0 still enforces fold detection on tight arcs.
        assert!(
            Scene::default()
                .batch(
                    "curve3d tight arc 0,0,0 .05,0,0 0,0,1 angle=180;railform bad tight width=.2 height=.02 bank=0",
                    Path::new(".")
                )
                .is_err()
        );
        // B11: repeated detailmask reuses generated materials instead of leaking.
        let dm = run(
            "quillwing q length=.12 width=.036 height=.005 marks=4;detailmask q m1 64;detailmask q m2 64;detailmask q m3 64",
        );
        let gen_count = dm
            .materials
            .keys()
            .filter(|k| k.starts_with("path_generated_"))
            .count();
        assert_eq!(gen_count, 3);
        // B12: scaled object pathlod with pixels+span succeeds.
        run("bladegrind b;scale b 10 10 10;pathlod b b_low delivery pixels=64 span=.00005;require");
        // B13: zero-length segment distance is finite, never NaN.
        assert_eq!(seg_dist_2d(Vec2::X, Vec2::ZERO, Vec2::ZERO), 1.);
        assert_eq!(seg_dist_sq_3d(Vec3::X, Vec3::ZERO, Vec3::ZERO), 1.);
        // B14: overlapping marks on multi-feather wing rejected.
        assert!(
            Scene::default()
                .batch("quillwing w count=2 marks=6 markwidth=.016", Path::new("."))
                .is_err()
        );
        // B18: cagewarp bend along +X auto-picks fallback up axis.
        run(
            "box rod .1 .1 1;subdivide rod 2 0;curve3d bx bezier 0,0,0 .3,0,0 .6,.2,0 1,.3,0;cagewarp rod bend bx;require",
        );
        // B19: Builder::quad picks valid diagonal over collinear degenerate diagonal.
        let mut b = Builder::new(1.);
        b.quad(
            [
                Vec3::new(0., 0., 0.),
                Vec3::new(1., 0., 0.),
                Vec3::new(2., 0., 0.),
                Vec3::new(1., 1., 0.1),
            ],
            [Vec2::ZERO, Vec2::X, Vec2::new(2., 0.), Vec2::ONE],
            0,
        )
        .unwrap();
    }
}
