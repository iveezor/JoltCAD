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
    o.mesh
        .bounds(Some(matrix))
        .map_or(0., |(lo, hi)| (hi - lo).max_element())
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
fn same_material(a: &Material, b: &Material) -> bool {
    a.color == b.color
        && a.metallic == b.metallic
        && a.roughness == b.roughness
        && a.subsurface == b.subsurface
        && a.maps.fixed_uv == b.maps.fixed_uv
        && a.channels().map(|t| t.map(Arc::as_ptr)) == b.channels().map(|t| t.map(Arc::as_ptr))
        && a.finish.as_ref().map(Arc::as_ptr) == b.finish.as_ref().map(Arc::as_ptr)
}
fn material(s: &mut Scene, mut value: Material, reuse_static: bool) -> Res<String> {
    // Reuse identical static mask materials instead of leaking 3 new slots per call.
    if reuse_static
        && let Some((k, _)) = s.materials.iter().find(|(k, m)| {
            k.starts_with("path_generated_")
                && !s.atlas_mats.contains(*k)
                && same_material(m, &value)
        })
    {
        return Ok(k.clone());
    }
    if s.materials.len() >= MAX_MATERIALS {
        s.prune_generated()?;
        if s.materials.len() >= MAX_MATERIALS {
            return Err("material limit".into());
        }
    }
    let k = (1..=MAX_MATERIALS)
        .map(|i| format!("path_generated_{i}"))
        .find(|k| !s.materials.contains_key(k))
        .ok_or("material limit")?;
    value.name = Some(Arc::from(k.as_str()));
    std::sync::Arc::make_mut(&mut s.materials).insert(k.clone(), value);
    s.texture_budget()?;
    Ok(k)
}
fn new_object(s: &Scene, src: &str, dest: &str) -> Res<Object> {
    ensure_fresh_id(s, dest)?;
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
            true,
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
fn quality(s: &Scene, src: &str, level: &str, options: &Opts) -> Res<Quality> {
    let mut out = Opts::new();
    out.insert("quality".into(), level.into());
    for (&key, v) in QUALITY_KEYS[1..]
        .iter()
        .filter_map(|k| options.get(*k).map(|v| (k, v)))
    {
        out.insert(key.into(), v.clone());
    }
    let obj = s.get(src)?;
    let scale = obj.scale.abs().max_element();
    let pixel_span = if let Some(camera) = options.get("camera") {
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
        let mat = object_matrix(obj);
        let near = obj
            .mesh
            .positions
            .iter()
            .map(|&p| (mat.transform_point3(Vec3::from(p)) - eye).dot(forward))
            .fold(f32::INFINITY, f32::min);
        if near <= 0. || !near.is_finite() {
            return Err("object crosses or is behind the camera plane".into());
        }
        let number = |k: &str| data[k].as_f64().ok_or("invalid camera data");
        let width = number("width")? as usize;
        let meters = (near as f64 * number("sensor")? / number("lens")?) as f32;
        Some((width, meters))
    } else if out.contains_key("pixels") {
        let px = out.count("pixels", 0, 1, 32768)?;
        let meters = out.number("span", span(obj), 1e-6, 1e6)?;
        Some((px, meters))
    } else {
        None
    };
    Quality::read_scaled(&out, scale, pixel_span)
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
    let q = quality(s, src, level, &options)?;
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
    if let Some(opaque) = options.get("opaque") {
        if !r.stack.iter().any(|spec| spec.op == "gemcut") {
            return Err("opaque applies to gemcut".into());
        }
        for stack in [&mut r.stack, &mut original.stack] {
            for spec in stack.iter_mut().filter(|spec| spec.op == "gemcut") {
                spec.opts.insert("opaque".into(), opaque.clone());
            }
        }
    }
    if bake.is_some() {
        for spec in &mut r.stack {
            match spec.op.as_str() {
                "quillwing" => {
                    spec.opts.insert("marks".into(), "0".into());
                }
                "gripwrap" => {
                    spec.opts.insert("stitch".into(), "0".into());
                }
                _ => (),
            }
        }
    }
    let mut built = r.evaluate_with(s, src, Some(q))?;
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
        obj.mat = material(s, mat, false)?;
        s.atlas_mats.insert(obj.mat.clone());
        report.push_str(&format!(" {stats}"));
    }
    put(s, target, obj, built, report)
}
