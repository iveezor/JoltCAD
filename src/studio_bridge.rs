//! Companion files for native, editable Studio effects. The GLB stays standard.
use crate::{
    Draw, Scene,
    effects::{Effect, Face, Kind, Mode, Sheet},
    studio::Prepared,
};
use glam::Vec3;
use serde_json::{Value, json};
use std::collections::HashMap;

const M_PER_STUD: f32 = 0.28;
// Studio has no runtime Luau compiler. Embed the same trusted motion helpers
// as Edit functions and as literal source for the generated Play script.
macro_rules! studio_effects_source {
    () => {
        concat!(
            include_str!("../scripts/StudioMotion.luau"),
            "\nlocal joltMotionSource = [==[\n",
            include_str!("../scripts/StudioMotion.luau"),
            "\n]==]\n",
            include_str!("../scripts/StudioEffects.luau")
        )
    };
}
pub(crate) use studio_effects_source;
const APPLY: &str = studio_effects_source!();
type Bundle = Vec<(String, Vec<u8>)>;

fn y_up(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.z, -p.y)
}

pub(crate) fn studs(p: Vec3) -> [f32; 3] {
    (y_up(p) / M_PER_STUD).to_array()
}

// Roblox CFrame.new expects translation followed by a row-major rotation.
pub(crate) fn frame(center: Vec3, right: Vec3, up: Vec3) -> [f32; 12] {
    let [x, y, z] = studs(center);
    let r = y_up(right).normalize();
    let u = y_up(up).normalize();
    let n = r.cross(u);
    [x, y, z, r.x, u.x, n.x, r.y, u.y, n.y, r.z, u.z, n.z]
}

fn bounds(draw: &Draw, baked: bool) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for p in &draw.mesh.positions {
        let mut p = Vec3::from(*p);
        if baked {
            p = draw.matrix.transform_point3(p);
        }
        lo = lo.min(p);
        hi = hi.max(p);
    }
    ((lo + hi) * 0.5, hi - lo)
}

// MeshPart.CFrame describes the mesh centre, which can differ from the node
// pivot. Bound meshes have already had their transforms baked in by glTF.
fn anchor(name: &str, draw: &Draw, baked: bool) -> Value {
    let (center, size) = bounds(draw, baked);
    let (center, right, up, size) = if baked {
        (center, Vec3::X, Vec3::Z, size)
    } else {
        let m = draw.matrix;
        let scale = Vec3::new(m.x_axis.length(), m.y_axis.length(), m.z_axis.length());
        (
            m.transform_point3(center),
            m.x_axis.truncate(),
            m.z_axis.truncate(),
            size * scale,
        )
    };
    json!({"name":name, "frame":frame(center,right,up), "size":y_up(size).abs().to_array().map(|x| x/M_PER_STUD)})
}

fn panel(draw: &Draw, face: Face) -> Result<Value, String> {
    let (center, size) = bounds(draw, false);
    let (right, up) = match face {
        Face::Front => (Vec3::X, Vec3::Z),
        Face::Back => (-Vec3::X, Vec3::Z),
        Face::Right => (Vec3::Y, Vec3::Z),
        Face::Left => (-Vec3::Y, Vec3::Z),
        Face::Top => (Vec3::X, Vec3::Y),
        Face::Bottom => (Vec3::X, -Vec3::Y),
    };
    let normal = right.cross(up);
    let m = draw.matrix;
    let center = m.transform_point3(center + size * normal * 0.5);
    let mut right = m.transform_vector3(right * size);
    let up = m.transform_vector3(up * size);
    if right.cross(up).dot(m.transform_vector3(normal)) < 0. {
        right = -right;
    }
    let width = right.length() / M_PER_STUD;
    let height = up.length() / M_PER_STUD;
    if !(0.001..=2048.).contains(&width) || !(0.001..=2048.).contains(&height) {
        return Err("panel dimensions must fit 0.001..2048 studs".into());
    }
    Ok(json!({"frame":frame(center,right,up),"width":width,"height":height}))
}

fn sheet(s: &Sheet) -> Value {
    json!({"file":s.image.file,"cols":s.cols,"rows":s.rows,"fps":s.fps})
}

/// Returns self-contained Command Bar code plus data-only JSON and the original
/// PNG bytes. No uploads or Studio mutation happen during export.
pub fn files(scene: &Scene, plan: &Prepared) -> Result<Bundle, String> {
    let staged = scene.fx_studio_scene()?;
    let scene = staged.as_ref();
    let effects = &scene.effects;
    if effects.items.is_empty() && effects.mode != Mode::Studio {
        return Ok(vec![]);
    }
    let mut files = vec![];
    let mut assets = Vec::new();
    for (name, image) in effects.images() {
        let png = format!("Effect{:03}.png", assets.len() + 1);
        let id = effects
            .assets
            .get(name)
            .map(u64::to_string)
            .unwrap_or_default();
        assets
            .push(json!({"file":name,"png":png,"id":id,"width":image.width,"height":image.height}));
        files.push((png, image.png.clone()));
    }

    // Prefer a static, right-handed reference part. A model's WorldPivot can
    // be reset or recentered by Studio, so never use it for scene placement.
    let mut targets = HashMap::new();
    let mut primary = None;
    for (n, ((name, draw), source)) in plan.draws.iter().zip(&plan.sources).enumerate() {
        targets.entry(source.as_str()).or_insert(n);
        let bound = scene.rig().is_bound(source);
        let rank = if bound {
            1
        } else if draw.matrix.determinant() > 0. {
            2
        } else {
            0
        };
        if primary.as_ref().is_none_or(|(before, _)| rank > *before) {
            primary = Some((rank, anchor(name, draw, bound)));
        }
    }
    let (_, reference) = primary.ok_or("Studio effects need a reference part")?;
    let originals: HashMap<_, _> = scene.draws().into_iter().collect();
    let mut items = vec![];
    for (id, fx) in &effects.items {
        let mut item = match fx {
            Effect::Panel {
                target,
                face,
                sheet: s,
                opacity,
            } => {
                let index = *targets
                    .get(target.as_str())
                    .ok_or_else(|| format!("{id}: panel target missing"))?;
                let (name, draw) = &plan.draws[index];
                if scene.rig().is_bound(target) {
                    return Err(format!("{id}: panels require a static mesh"));
                }
                let original = originals.get(target).ok_or("missing panel mesh")?;
                // Cover the original face once, even when it was split for Studio.
                json!({"kind":"panel","name":id,"target":target,"host":anchor(name,draw,false),
                    "surface":panel(original,*face).map_err(|e|format!("{id}: {e}"))?,
                    "sheet":sheet(s),"opacity":opacity})
            }
            Effect::Hologram {
                position,
                width,
                height,
                color,
                sheet: s,
            } => {
                json!({"kind":"hologram","name":id,"position":studs(*position),"width":width/M_PER_STUD,"height":height/M_PER_STUD,"color":color,"sheet":sheet(s)})
            }
            Effect::Light {
                position,
                color,
                range,
                brightness,
            } => {
                json!({"kind":"light","name":id,"position":studs(*position),"range":range/M_PER_STUD,"brightness":brightness,"color":color})
            }
            Effect::Beam {
                from,
                to,
                width,
                end_width,
                bend,
                color,
                end_color,
                opacity,
                speed,
            } => {
                // Speed is in cycles per second, independent of the stud scale.
                json!({"kind":"beam","name":id,"from":studs(*from),"to":studs(*to),
                    "width":width/M_PER_STUD,"end_width":end_width/M_PER_STUD,"bend":bend/M_PER_STUD,
                    "color":color,"end_color":end_color,"opacity":opacity,"speed":speed})
            }
            Effect::Wave {
                position,
                radius,
                width,
                duration,
                delay,
                period,
                color,
                opacity,
            } => {
                json!({"kind":"wave","name":id,"position":studs(*position),"radius":radius/M_PER_STUD,
                    "width":width/M_PER_STUD,"duration":duration,"delay":delay,"period":period,
                    "color":color,"opacity":opacity})
            }
            Effect::Particles {
                position,
                kind,
                rate,
                lifetime,
                speed,
                size,
                color,
                sprite,
            } => {
                let preset = match kind {
                    Kind::Fire => "fire",
                    Kind::Smoke => "smoke",
                    Kind::Sparks => "sparks",
                };
                json!({"kind":"particles","name":id,"position":studs(*position),"preset":preset,"rate":rate,"life":lifetime,"speed":speed/M_PER_STUD,"size":size/M_PER_STUD,"color":color,"sprite":sprite.as_ref().map(|i| &i.file)})
            }
        };
        scene.fx_native_item(id, &mut item, |target| {
            let index = *targets
                .get(target)
                .ok_or_else(|| format!("{id}: missing FX host"))?;
            let (name, draw) = &plan.draws[index];
            Ok(anchor(name, draw, scene.rig().is_bound(target)))
        })?;
        items.push(item);
    }
    // Export the same envelope used by the live perspective fit, including
    // effect motion. MeshPart bounds alone can lose a rotated silhouette.
    let (lo, hi) = crate::view::studio_bounds(&scene.items(), Some(effects));
    let data = json!({
        "camera":{"center":studs((hi+lo)*0.5),"half":y_up((hi-lo)*0.5).abs().to_array().map(|v|v/M_PER_STUD),
                  "verticalFov":50,"fit":0.81},
        "schema":"joltcad.effects.v1","unit":"stud","anchor":reference,"items":items,"assets":assets,
        "lighting":{"enabled":effects.mode==Mode::Studio,"clock":effects.clock,"brightness":effects.brightness,"ambient":effects.ambient}
    });
    let source = format!(
        r#"-- Select one imported JoltCAD Model in Studio Edit mode. Review, then run in Command Bar.
-- Optional ID overrides use ["Effect001.png"] = "1234567890" in assets.
-- Change lighting to true only if this scene should set global place lighting.
local options = {{ assets = {{}}, lighting = false }}
{APPLY}
local selected = game:GetService("Selection"):Get()
assert(#selected == 1, "Select one imported Model")
local data = game:GetService("HttpService"):JSONDecode({})
applyJoltEffects(selected[1], data, options)
print("Applied JoltCAD effects", #data.items, selected[1].Name)
"#,
        serde_json::to_string(&data.to_string()).map_err(|e| e.to_string())?
    );
    files.push((
        "Effects.json".into(),
        serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
    ));
    files.push(("ApplyEffects.luau".into(), source.into_bytes()));
    Ok(files)
}
