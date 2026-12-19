//! A surface shares a UV set but keeps its data maps separate from base color.
use super::{Path, Res, Scene, surface};
use crate::{SurfaceMaps, Texture};
use glam::{Vec2, Vec3};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub(crate) const GUIDE: &str = "pbr material|@S rough.png|- metal.png|- normal.png|-  (S = object, prefix* or *). Use opaque grayscale roughness and metalness of equal size, OpenGL +Y tangent normals. - restores scalar or geometric normal. Finish UVs first. Keep light out of albedo. Use roughness for wet patches, metal only for exposed metal. pbrcheck S [strict] checks data ranges and normals. preview=material compares day, dusk, roughness and metalness.";

fn gray(dir: &Path, name: &str, strict: bool) -> Res<Option<Arc<Texture>>> {
    if name == "-" {
        return Ok(None);
    }
    let mut tex = surface::read_texture(dir, name)?;
    if strict
        && tex
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .any(|[r, g, b]| r != g || r != b)
    {
        return Err(format!("{name} needs a grayscale data map"));
    }
    tex.compact_red();
    Ok(Some(Arc::new(tex)))
}

pub(super) fn apply(scene: &mut Scene, args: &[&str], dir: &Path) -> Res<()> {
    let [target, rough, metal, normal] = args else {
        return Err("pbr material|@S rough.png|- metal.png|- normal.png|-".into());
    };
    let selection = if let Some(s) = target.strip_prefix('@') {
        Some(scene.select(s)?)
    } else {
        scene.mat(target)?;
        None
    };
    let maps = load_maps(dir, rough, metal, normal, true)?;
    if let Some(ids) = selection {
        // One new material per distinct source, even for a large instance family.
        let mut assigned = HashMap::<String, String>::new();
        let mut next = 1usize;
        for id in ids {
            let obj = Arc::make_mut(&mut scene.objects).get_mut(&id).unwrap();
            if let Some(name) = assigned.get(&obj.mat) {
                obj.mat = name.clone();
                continue;
            }
            let mut mat = scene.materials[&obj.mat].clone();
            if !maps.active() && !mat.maps.active() {
                continue;
            }
            mat.maps = maps.clone();
            while scene.materials.contains_key(&format!("surface_{next}")) {
                next += 1;
            }
            let name = format!("surface_{next}");
            mat.name = Some(Arc::from(name.as_str()));
            std::sync::Arc::make_mut(&mut scene.materials).insert(name.clone(), mat);
            scene.atlas_mats.insert(name.clone());
            assigned.insert(obj.mat.clone(), name.clone());
            obj.mat = name;
        }
        scene.prune_generated()
    } else {
        std::sync::Arc::make_mut(&mut scene.materials)
            .get_mut(*target)
            .unwrap()
            .maps = maps;
        scene.texture_budget()
    }
}

#[derive(Default)]
struct Span(Option<(u8, u8)>);
impl Span {
    fn take(&mut self, x: u8) {
        let (lo, hi) = self.0.unwrap_or((x, x));
        self.0 = Some((lo.min(x), hi.max(x)));
    }
    fn show(&self) -> String {
        self.0
            .map(|(lo, hi)| format!("{lo}..{hi}"))
            .unwrap_or_else(|| "none".to_string())
    }
}

pub(super) fn check(scene: &Scene, selector: &str, opts: &[&str]) -> Res<String> {
    if !matches!(opts, [] | ["strict"]) {
        return Err("pbrcheck S [strict]".into());
    }
    let ids = scene.select(selector)?;
    let mut unique = HashSet::new();
    let mut normal_maps = HashSet::new();
    let mut seen = [HashSet::new(), HashSet::new()];
    let mut spans = [Span::default(), Span::default()];
    let mut normals = 0;
    let mut bad = 0;
    let mut flat_uv = 0;
    let mut meshes = HashSet::new();
    for id in &ids {
        let o = &scene.objects[id];
        let m = &scene.materials[&o.mat];
        if m.maps.normal.is_some() && meshes.insert(Arc::as_ptr(&o.mesh)) {
            let v = &o.mesh.uvs;
            for tri in o.mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = tri.map(|i| Vec2::from(v[i as usize]));
                if (b - a).perp_dot(c - a).abs() <= 1e-12 {
                    flat_uv += 1;
                }
            }
        }
        if !unique.insert(&o.mat) {
            continue;
        }
        for (i, (map, factor)) in [
            (&m.maps.roughness, m.roughness),
            (&m.maps.metallic, m.metallic),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(t) = map {
                if seen[i].insert(Arc::as_ptr(t)) {
                    for &c in &t.rgb {
                        spans[i].take(c);
                    }
                }
            } else {
                spans[i].take((factor * 255.).round() as u8);
            }
        }
        if let Some(t) = &m.maps.normal
            && normal_maps.insert(Arc::as_ptr(t))
        {
            for c in t.rgb.as_chunks::<3>().0 {
                normals += 1;
                let vector = Vec3::from(c.map(|x| x as f32 / 127.5 - 1.));
                if c[2] < 127 || !(0.81..=1.21).contains(&vector.length_squared()) {
                    bad += 1;
                }
            }
        }
    }
    let report = format!(
        "materials={} rough8={} metal8={} normal_maps={} bad_normal_texels={bad}/{normals} collapsed_uv_faces={flat_uv}",
        unique.len(),
        spans[0].show(),
        spans[1].show(),
        normal_maps.len()
    );
    if !opts.is_empty() && (bad > 0 || flat_uv > 0) {
        return Err(format!("{report} check +Y normals and UVs"));
    }
    Ok(report)
}

pub(crate) fn load_maps(
    dir: &Path,
    rough: &str,
    metal: &str,
    normal: &str,
    strict: bool,
) -> Res<SurfaceMaps> {
    let roughness = gray(dir, rough, strict)?;
    let metallic = if metal == rough {
        roughness.clone()
    } else {
        gray(dir, metal, strict)?
    };
    if let (Some(r), Some(m)) = (&roughness, &metallic)
        && (r.width, r.height) != (m.width, m.height)
    {
        return Err("roughness and metalness need matching dimensions for GLB".into());
    }
    let normal = if normal == "-" {
        None
    } else {
        Some(Arc::new(surface::read_texture(dir, normal)?))
    };
    Ok(SurfaceMaps {
        fixed_uv: strict && (roughness.is_some() || metallic.is_some() || normal.is_some()),
        roughness,
        metallic,
        normal,
    })
}
