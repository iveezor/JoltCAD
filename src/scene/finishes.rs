//! Finish edits are ordinary replayable transactions. Texture names have
//! the same document-relative safety and decoded budget as other PBR maps.
use super::*;
use crate::{Alpha, Finish, parse};
use serde_json::json;

/// Units and value types for every finish setting.
pub(super) const GUIDE: &str = "finish material key=value ... | off. mat or dress the material first.
0..1: coat coat_rough transmission opacity cutoff sheen_rough iridescence flakes membrane anisotropy.
Colors RRGGBB: sheen attenuation. Metres: thickness (solid glass depth), distance (where attenuation reaches its color), scatter=R,G,B.
alpha=opaque|blend|mask. ior 1.45 glass, 1.33 water. film_nm 100..1000. angle degrees. Sibling PNG: brush polish coat_normal coat_map thickness_map.
Glass: transmission=1 ior=1.45 thickness=.004. Car paint: coat=1 coat_rough=.05 flakes=.3. Velvet: sheen=8090A0 sheen_rough=.4. Wax: scatter=.01,.004,.002.";
pub(super) const HELP:&str="emission material RRGGBB strength [map.png|-] | off
finish material key=value ... | off (anisotropy angle brush polish coat coat_rough coat_normal coat_map alpha cutoff opacity transmission ior thickness thickness_map attenuation distance scatter membrane sheen sheen_rough iridescence film_nm flakes grain triplanar)
finish_info material";

fn map(dir: &Path, v: &str) -> Res<Option<Arc<Texture>>> {
    if v == "-" {
        return Ok(None);
    }
    Ok(Some(Arc::new(surface::read_texture(dir, v)?)))
}
fn settings(f: &mut Finish, opts: &[&str], dir: &Path) -> Res<()> {
    if opts.is_empty() {
        return Err("finish material key=value ... or off".into());
    }
    let mut parsed = parse::Options::parse(opts, &[])?;
    let has_alpha = parsed.get("alpha").is_some();
    let has_opacity = parsed.get("opacity").is_some();
    for (key, v) in std::mem::take(&mut parsed.0) {
        let unit = || parse::bounded(v, 0., 1., key);
        match key {
            "anisotropy" => f.anisotropy = unit()?,
            "angle" => f.angle = scalar(v)?.to_radians(),
            "brush" => f.brush = map(dir, v)?,
            "polish" => f.polish = map(dir, v)?,
            "coat" => f.coat = unit()?,
            "coat_rough" => f.coat_rough = unit()?,
            "coat_normal" => f.coat_normal = map(dir, v)?,
            "coat_map" => f.coat_map = map(dir, v)?,
            "alpha" => {
                f.alpha = match v {
                    "opaque" => Alpha::Opaque,
                    "blend" => Alpha::Blend,
                    "mask" => Alpha::Mask,
                    _ => return Err("alpha=opaque|blend|mask".into()),
                }
            }
            "cutoff" => f.cutoff = unit()?,
            "opacity" => f.opacity = unit()?,
            "transmission" => f.transmission = unit()?,
            "ior" => f.ior = parse::bounded(v, 1., 4., key)?,
            "thickness" => f.thickness = parse::bounded(v, 0., 1000., key)?,
            "thickness_map" => f.thickness_map = map(dir, v)?,
            "attenuation" => f.attenuation = parse::hex_linear(v)?,
            "distance" => f.distance = parse::bounded(v, 0.000001, 1e6, key)?,
            "scatter" => {
                let vals = parse::split::<3>(v, "scatter")?;
                if !vals.iter().all(|x| (0.000001..=100.).contains(x)) {
                    return Err("scatter=R,G,B mean free paths in meters (1e-6..100)".into());
                }
                f.scatter = vals;
            }
            "membrane" => f.membrane = unit()?,
            "sheen" => f.sheen = parse::hex_linear(v)?,
            "sheen_rough" => f.sheen_rough = unit()?,
            "iridescence" => f.iridescence = unit()?,
            "film_nm" => f.film_nm = parse::bounded(v, 0., 2000., key)?,
            "flakes" => f.flakes = unit()?,
            "grain" => f.grain = parse::bounded(v, 0.001, 1e6, key)?,
            "triplanar" => f.triplanar = parse::bounded(v, 0., 1e6, key)?,
            _ => return Err(format!("unknown finish setting {key:.32}, use help finish")),
        }
    }
    if !has_alpha && has_opacity && f.opacity < 1. && f.alpha == Alpha::Opaque {
        f.alpha = Alpha::Blend
    }
    if f.polish.as_ref().is_some_and(|t| !surface::is_rgb_gray(t)) {
        return Err("polish requires a grayscale data map".into());
    }
    Ok(())
}

pub(super) fn apply(s: &mut Scene, fields: &[&str], dir: &Path) -> Res<()> {
    let [op, id, args @ ..] = fields else {
        return Err("expected material name and finish settings".into());
    };
    let mat = std::sync::Arc::make_mut(&mut s.materials)
        .get_mut(*id)
        .ok_or("unknown material")?;
    let mut f = mat.finish.as_deref().cloned().unwrap_or_default();
    match (*op, args) {
        ("emission", ["off"]) => {
            f.emission = [0.; 3];
            f.strength = 0.;
            f.emitter = None;
        }
        ("emission", [rgb, strength, opt @ ..]) if opt.len() <= 1 => {
            f.emission = parse::hex_linear(rgb)?;
            f.strength = parse::bounded(strength, 0., 10000., "strength")?;
            f.emitter = map(dir, opt.first().copied().unwrap_or("-"))?;
        }
        ("finish", ["off"]) => {
            // Coating edits leave the independent emissive layer alone.
            f = Finish {
                emission: f.emission,
                strength: f.strength,
                emitter: f.emitter,
                ..Default::default()
            };
        }
        ("finish", settings_) => settings(&mut f, settings_, dir)?,
        _ => return Err("emission material RRGGBB strength [map.png|-] | off".into()),
    }
    f.validate()?;
    mat.finish = (f.factors() != Finish::default().factors()).then(|| Arc::new(f));
    s.texture_budget()
}
pub(super) fn report(s: &Scene, id: &str) -> Res<String> {
    let m = s.materials.get(id).ok_or("unknown material")?;
    let default = Finish::default();
    let f = m.finish.as_deref().unwrap_or(&default);
    let mut losses = Vec::new();
    if f.triplanar > 0. {
        losses.push("triplanar uses authored UVs in GLB, bake first")
    }
    if f.flakes > 0. {
        losses.push("flake sparkle preview only")
    }
    if f.scatter != [0.; 3] || m.subsurface.weight > 0. || f.membrane > 0. {
        losses.push("scattering, membrane in GLB extras")
    }
    if m.finish.is_some() {
        losses.push("Studio sidecars include base PBR only")
    }
    Ok(json!({"id":id,"emission":f.emission,"strength":f.strength,"anisotropy":f.anisotropy,"angle":f.angle.to_degrees(),
        "coat":f.coat,"coat_rough":f.coat_rough,"alpha":format!("{:?}",f.alpha),"opacity":f.opacity,"transmission":f.transmission,"ior":f.ior,
        "thickness":f.thickness,"distance":f.distance,"attenuation":f.attenuation,"membrane":f.membrane,"scatter":f.scatter,"sheen":f.sheen,
        "iridescence":f.iridescence,"film_nm":f.film_nm,"flakes":f.flakes,"grain":f.grain,"triplanar":f.triplanar,
        "map_bytes":m.textures().map(|t|t.rgb.len()).sum::<usize>(),"fallbacks":losses}).to_string())
}

impl Scene {
    pub(crate) fn finish_warnings(&self, target: &str) -> String {
        let mut issues: BTreeMap<&str, usize> = BTreeMap::new();
        let mut mark = |label| *issues.entry(label).or_default() += 1;
        for mat in self.materials.values() {
            if target == "studio" && (mat.finish.is_some() || mat.subsurface.weight > 0.) {
                mark("base_PBR_only");
                continue;
            }
            if !matches!(target, "glb" | "static") {
                continue;
            }
            let Some(f) = &mat.finish else {
                if mat.subsurface.weight > 0. {
                    mark("scattering_metadata_only")
                }
                continue;
            };
            if f.membrane > 0. || f.scatter != [0.; 3] || mat.subsurface.weight > 0. {
                mark("scattering_metadata_only")
            }
            if f.triplanar > 0. {
                mark("triplanar_needs_layerbake")
            }
            if f.flakes > 0. {
                mark("flakes_metadata_only")
            }
            if f.thickness_map.is_some() && f.transmission == 0. {
                mark("thickness_map_omitted")
            }
        }
        if issues.is_empty() {
            return String::new();
        }
        format!(
            "material_fallbacks={}",
            issues
                .into_iter()
                .map(|(k, v)| format!("{k}:{v}"))
                .collect::<Vec<_>>()
                .join(",")
        )
    }
}
