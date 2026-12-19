//! Static level and review copies. All quality overrides are evaluated on a
//! private recipe; neither the source mesh nor its parameters are replaced.
use super::*;
use std::sync::Weak;

#[derive(Clone, Debug)]
pub(super) struct Level {
    mesh: Weak<Mesh>,
    report: String,
}
pub(super) fn info(s: &Scene, k: &str) -> Res<String> {
    let l = s.paths.levels.get(k).ok_or("unknown level")?;
    let o = s.get(k)?;
    Ok(format!(
        "{k} triangles={} current={} {}",
        o.tris(),
        l.mesh.as_ptr() == Arc::as_ptr(&o.mesh),
        l.report
    ))
}
fn store(s: &mut Scene, name: &str, report: String) -> Res<()> {
    let mesh = Arc::downgrade(&s.get(name)?.mesh);
    Arc::make_mut(&mut s.paths)
        .levels
        .insert(name.into(), Level { mesh, report });
    Ok(())
}
fn span(o: &Object) -> f32 {
    let matrix = Mat4::from_scale_rotation_translation(o.scale, o.rotation, Vec3::ZERO);
    let (lo, hi) =
        o.mesh
            .positions
            .iter()
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), &p| {
                let q = matrix.transform_point3(Vec3::from(p));
                (a.min(q), b.max(q))
            });
    (hi - lo).max_element()
}
fn classify(px: f32) -> usize {
    if px < 1. {
        0
    } else if px < 2. {
        1
    } else {
        2
    }
}
pub(super) fn detail(s: &Scene, k: &str, args: &[&str]) -> Res<String> {
    let (pos, o) = options(args)?;
    if !pos.is_empty() {
        return Err("pathdetail id [span=m sizes=64,256,1024]".into());
    }
    o.check(&["span", "sizes"])?;
    let obj = s.get(k)?;
    let r = recipes::get(s, k)?;
    r.pristine(s, k)?;
    let span = o.number("span", span(obj), 1e-6, 1e6)?;
    let sizes = o
        .value("sizes", "64,256,1024")
        .split(',')
        .take(17)
        .map(|v| integer(v, 1, 32768))
        .collect::<Res<Vec<_>>>()?;
    if sizes.len() > 16 || r.features.is_empty() {
        return Err("expected 1..16 sizes and a recipe with feature widths".into());
    }
    let mut report =
        format!("{k} span_m={span:.8} width estimate (lost <1px, fine <2px, clear >=2px)");
    for feature in r.features.values() {
        report.push_str(&format!("\n{} {:.7}m", feature.name, feature.size));
        for &size in &sizes {
            let pixels = feature.size * obj.scale.abs().min_element() * size as f32 / span;
            report.push_str(&format!(
                " {size}={pixels:.3}px/{}",
                ["lost", "fine", "clear"][classify(pixels)]
            ));
        }
    }
    Ok(report)
}
fn material(s: &mut Scene, mut value: Material) -> Res<String> {
    let k = (1..=512)
        .map(|i| format!("path_generated_{i}"))
        .find(|k| !s.materials.contains_key(k))
        .ok_or("material limit")?;
    value.name = Some(Arc::from(k.as_str()));
    std::sync::Arc::make_mut(&mut s.materials).insert(k.clone(), value);
    s.texture_budget()?;
    Ok(k)
}
fn new_object(s: &Scene, src: &str, dest: &str) -> Res<Object> {
    id(dest)?;
    if s.objects.contains_key(dest)
        || s.paths.curves.contains_key(dest)
        || s.paths.sections.contains_key(dest)
    {
        return Err(format!("{dest} already exists"));
    }
    if s.rig.is_bound(src) {
        return Err("make static detail copies before binding".into());
    }
    let mut o = s.get(src)?.clone();
    o.sockets = Arc::default();
    Ok(o)
}
fn put(s: &mut Scene, k: &str, mut o: Object, b: Built, report: String) -> Res<()> {
    o.mesh = Arc::new(b.mesh);
    s.insert(k, o)?;
    if !b.finishes.is_empty() {
        let slots = b
            .tags
            .iter()
            .map(|tag| b.finishes.get(tag).cloned())
            .collect::<Vec<_>>();
        topology::recipe_slots(s, k, &slots)?;
    }
    store(s, k, report)
}

pub(super) fn mask(s: &mut Scene, k: &str, args: &[&str]) -> Res<()> {
    let [dest, pixels, tail @ ..] = args else {
        return Err("detailmask src dest pixels [span=m]".into());
    };
    let pixels = integer(pixels, 1, 32768)?;
    let mut obj = new_object(s, k, dest)?;
    let (rest, suffix) = split_suffix(tail);
    let (pos, o) = options(rest)?;
    o.check(&["span"])?;
    if !pos.is_empty() || suffix.iter().any(|s| s.starts_with(':')) {
        return Err("mask accepts span, @ and ^".into());
    }
    let extent = o.number("span", span(&obj), 1e-6, 1e6)?;
    let mut r = recipes::get(s, k)?.clone();
    r.pristine(s, k)?;
    let mut b = r.evaluate(s, k)?;
    if b.features.is_empty() {
        return Err("mask needs named feature widths".into());
    }
    s.suffix(&mut obj, suffix)?;
    let mut palette = vec![];
    for color in [[0.85, 0.035, 0.025], [1., 0.43, 0.02], [0.045, 0.64, 0.28]] {
        palette.push(material(
            s,
            Material {
                color,
                roughness: 0.8,
                ..Material::default()
            },
        )?);
    }
    b.finishes.clear();
    for (&tag, f) in &b.features {
        let px = f.size * obj.scale.abs().min_element() * pixels as f32 / extent;
        b.finishes.insert(tag, palette[classify(px)].clone());
    }
    put(
        s,
        dest,
        obj,
        b,
        format!("source={k} overlay={pixels} span_m={extent} red=lost amber=fine green=clear"),
    )
}
const QUALITY_KEYS: &[&str] = &[
    "quality",
    "chord",
    "turn",
    "importance",
    "pixel",
    "pixels",
    "span",
];
fn quality(s: &Scene, src: &str, level: &str, options: &Opts) -> Res<Opts> {
    let mut out = Opts::new();
    out.insert("quality".into(), level.into());
    for (&key, v) in QUALITY_KEYS[1..]
        .iter()
        .filter_map(|k| options.get(*k).map(|v| (k, v)))
    {
        out.insert(key.into(), v.clone());
    }
    if let Some(camera) = options.get("camera") {
        if out.contains_key("pixels") || out.contains_key("span") {
            return Err("use camera or pixels with span".into());
        }
        let camera = s.cameras.get(camera).ok_or("unknown saved camera")?;
        let data =
            serde_json::from_str::<serde_json::Value>(&camera.json()).map_err(|e| e.to_string())?;
        let vector = |key: &str| -> Res<Vec3> {
            let xyz =
                serde_json::from_value::<[f32; 3]>(data[key].clone()).map_err(|e| e.to_string())?;
            Ok(Vec3::from(xyz))
        };
        let eye = vector("eye")?;
        let forward = (vector("target")? - eye).normalize();
        let d = s.get(src)?.draw(s);
        let near = d
            .mesh
            .positions
            .iter()
            .map(|&p| (d.matrix.transform_point3(Vec3::from(p)) - eye).dot(forward))
            .fold(f32::INFINITY, f32::min);
        if near <= 0. || !near.is_finite() {
            return Err("object crosses or is behind the camera plane".into());
        }
        let number = |k: &str| data[k].as_f64().ok_or("invalid camera data");
        let width = number("width")? as usize;
        let meters = near as f64 * number("sensor")? / number("lens")?;
        out.insert("pixels".into(), width.to_string());
        out.insert("span".into(), meters.to_string());
    }
    if out.contains_key("pixels") {
        let obj = s.get(src)?;
        let meters = out.number("span", span(obj), 1e-6, 1e6)? / obj.scale.abs().max_element();
        out.insert("span".into(), meters.to_string());
    }
    Quality::read(&out)?;
    Ok(out)
}
pub(super) fn copy(s: &mut Scene, src: &str, args: &[&str], bevel: bool) -> Res<()> {
    let [target, rest @ ..] = args else {
        return Err("level needs source and new ID".into());
    };
    let mut obj = new_object(s, src, target)?;
    let (radius, rest) = if bevel {
        let [radius, rest @ ..] = rest else {
            return Err("edgelevel src dst radius quality".into());
        };
        (between(radius, 1e-7, 1e6)?, rest)
    } else {
        (0., rest)
    };
    let [level, tail @ ..] = rest else {
        return Err("expected edit, render or delivery".into());
    };
    let (tail, suffix) = split_suffix(tail);
    let (pos, options) = options(tail)?;
    if !pos.is_empty() {
        return Err("expected key=value options".into());
    }
    let mut keys = QUALITY_KEYS[1..].to_vec();
    keys.push("camera");
    if !bevel {
        keys.extend(["bake", "cage", "grooves", "opaque"]);
    }
    options.check(&keys)?;
    let quality = quality(s, src, level, &options)?;
    let q = Quality::read(&quality)?;
    let mut report = format!(
        "source={src} level={level} source_tris={} chord_m={:.8} turn_deg={:.5} pixels_per_m={:.3}",
        obj.tris(),
        q.chord,
        q.angle.to_degrees(),
        q.ppm
    );
    s.suffix(&mut obj, suffix)?;
    if bevel {
        if topology::has_slots(s, src) || s.materials[&obj.mat].maps.fixed_uv {
            return Err("edgelevel needs one material and an unfixed UV layout".into());
        }
        let steps = q.arc(radius, std::f32::consts::FRAC_PI_2, 1, 16)?;
        let mesh = geometry::bevel(&obj.mesh, radius, steps)?;
        if surface::audit(&mesh) != [0; 3] {
            return Err("invalid bevel level".into());
        }
        obj.mesh = Arc::new(mesh);
        s.insert(target, obj)?;
        return store(s, target, format!("{report} bevel_segments={steps}"));
    }
    let mut original = recipes::get(s, src)?.clone();
    original.pristine(s, src)?;
    let mut r = original.clone();
    let bake = options
        .get("bake")
        .map(|v| integer(v, 64, 1024))
        .transpose()?;
    let grooves = match options.value("grooves", "keep") {
        "map" => true,
        "keep" => false,
        _ => return Err("grooves expects keep or map".into()),
    };
    if bake.is_none() && (grooves || options.contains_key("cage")) {
        return Err("grooves=map and cage require bake=size".into());
    }
    if bake.is_some() && suffix.iter().any(|t| t.starts_with(':')) {
        return Err("a bake creates its own material".into());
    }
    if grooves {
        if !r.stack.iter().any(|spec| spec.op == "runecut") {
            return Err("no rune recess to bake".into());
        }
        r.stack.retain(|spec| spec.op != "runecut");
    }
    if options.contains_key("opaque") && !r.stack.iter().any(|spec| spec.op == "gemcut") {
        return Err("opaque applies to gemcut".into());
    }
    for spec in &mut r.stack {
        if spec.op != "cagewarp" {
            spec.opts.retain(|k, _| !QUALITY_KEYS.contains(&k.as_str()));
            spec.opts.extend(quality.clone());
        }
        match spec.op.as_str() {
            "quillwing" if bake.is_some() => {
                spec.opts.insert("marks".into(), "0".into());
            }
            "gripwrap" if bake.is_some() => {
                spec.opts.insert("stitch".into(), "0".into());
            }
            "gemcut" if options.contains_key("opaque") => {
                spec.opts.insert("opaque".into(), options["opaque"].clone());
            }
            _ => (),
        }
    }
    let mut built = r.evaluate(s, src)?;
    report.push_str(&format!(" {}", built.report));
    if let Some(size) = bake {
        let high = original.evaluate(s, src)?;
        let cage = options.number(
            "cage",
            span(&obj) * 0.015 / obj.scale.abs().max_element(),
            1e-6,
            1e4,
        )?;
        let (mat, stats) = bake::transfer(s, src, high, &mut built, size as u32, cage)?;
        obj.mat = material(s, mat)?;
        s.atlas_mats.insert(obj.mat.clone());
        report.push_str(&format!(" {stats}"));
    }
    put(s, target, obj, built, report)
}
