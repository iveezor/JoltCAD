//! Portable, reusable surface recipes. A bake is an explicit operation.
//! Keep only weak links to inputs and outputs for local re-evaluation.
use super::*;
use crate::{SurfaceMaps, view};
use finishes::number;
use glam::{Mat3, Vec2};
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::Weak;

pub(super) const HELP:&str="layer name baseMat detailMat [amount=1 edge=0 cavity=0 radius_mm=1 noise=0 frequency=20 direction=x,y,z height=z0,z1 contact=id,mm paint=file.png material=id seed=0]
layerbake name S size [padding=4]
layercheck name S size [padding=4]
heightnormal material height.png strength [repeat|clamp]
microdisplace id height.png distance_m [levels=0 [mid=0.5]]";

#[derive(Default, Debug, Clone)]
pub(super) struct State {
    recipes: BTreeMap<String, Arc<Recipe>>,
    bindings: BTreeMap<String, Binding>,
}
#[derive(Debug)]
struct Recipe {
    base: String,
    detail: String,
    amount: f32,
    edge: f32,
    cavity: f32,
    radius: f32,
    noise: f32,
    frequency: f32,
    direction: Option<Vec3>,
    height: Option<(f32, f32)>,
    contact: Option<(String, f32)>,
    paint: Option<Arc<Texture>>,
    material: Option<String>,
    seed: u32,
}
#[derive(Clone, Debug)]
struct Binding {
    recipe: Weak<Recipe>,
    mesh: Weak<Mesh>,
    matrix: Mat4,
    contact: Option<(Weak<Mesh>, Mat4)>,
    base_id: String,
    inputs: Vec<[u8; 32]>,
    output: Option<Output>,
    size: u32,
    padding: u32,
}
// A manual edit to a generated material must invalidate its binding even
// when the albedo is still shared. Weak handles do not retain image data.
#[derive(Clone, Debug)]
struct Output {
    maps: [Option<Weak<Texture>>; 4],
    finish: Option<Weak<crate::Finish>>,
    color: [f32; 3],
    roughness: f32,
    metallic: f32,
    subsurface: crate::Subsurface,
}
impl Output {
    fn from(m: &Material) -> Self {
        Self {
            maps: m.channels().map(|t| t.map(Arc::downgrade)),
            finish: m.finish.as_ref().map(Arc::downgrade),
            color: m.color,
            roughness: m.roughness,
            metallic: m.metallic,
            subsurface: m.subsurface,
        }
    }
    fn same(&self, m: &Material) -> bool {
        self.roughness == m.roughness
            && self.metallic == m.metallic
            && self.color == m.color
            && self.subsurface == m.subsurface
            && self.finish.as_ref().map(Weak::as_ptr) == m.finish.as_ref().map(Arc::as_ptr)
            && self.maps.each_ref().map(|t| t.as_ref().map(Weak::as_ptr))
                == m.channels().map(|t| t.map(Arc::as_ptr))
    }
}
pub(super) fn history_cost(old: &Scene, new: &Scene) -> usize {
    if Arc::ptr_eq(&old.layers, &new.layers) {
        return 0;
    }
    let mut bytes = old.layers.bindings.len() * (std::mem::size_of::<Binding>() + 224);
    for (key, r) in &old.layers.recipes {
        if !new
            .layers
            .recipes
            .get(key)
            .is_some_and(|n| Arc::ptr_eq(r, n))
        {
            bytes += 384 + r.paint.as_ref().map_or(0, |t| t.rgb.capacity());
        }
    }
    bytes
}
pub(super) fn images(s: &Scene) -> impl Iterator<Item = &Arc<Texture>> {
    s.layers.recipes.values().filter_map(|r| r.paint.as_ref())
}
pub(super) fn forget(s: &mut Scene, name: &str) {
    if s.layers.bindings.contains_key(name) {
        Arc::make_mut(&mut s.layers).bindings.remove(name);
    }
}
fn recipe(
    s: &mut Scene,
    name: &str,
    base: &str,
    detail: &str,
    args: &[&str],
    dir: &Path,
) -> Res<()> {
    id(name)?;
    if s.layers.recipes.len() >= 128 && !s.layers.recipes.contains_key(name) {
        return Err("128 layer recipes maximum".into());
    }
    s.mat(base)?;
    s.mat(detail)?;
    let mut r = Recipe {
        base: base.into(),
        detail: detail.into(),
        amount: 1.,
        edge: 0.,
        cavity: 0.,
        radius: 1.,
        noise: 0.,
        frequency: 20.,
        direction: None,
        height: None,
        contact: None,
        paint: None,
        material: None,
        seed: 0,
    };
    let mut seen = BTreeSet::new();
    for a in args {
        let (k, v) = a.split_once('=').ok_or("expected layer key=value")?;
        if !seen.insert(k) {
            return Err(format!("duplicate layer setting {k}"));
        }
        let pair = || v.split_once(',').ok_or("expected comma-separated pair");
        let unit = || number(k, v, 0., 1.);
        match k {
            "amount" => r.amount = unit()?,
            "edge" => r.edge = number(k, v, 0., 10.)?,
            "cavity" => r.cavity = number(k, v, 0., 10.)?,
            "radius_mm" => r.radius = number(k, v, 0.001, 1e6)?,
            "noise" => r.noise = unit()?,
            "frequency" => r.frequency = number(k, v, 0.001, 1e6)?,
            "direction" => {
                r.direction = Some(
                    vec3(&v.split(',').collect::<Vec<_>>())?
                        .try_normalize()
                        .ok_or("direction must be nonzero")?,
                )
            }
            "height" => {
                let (a, b) = pair()?;
                let range = (scalar(a)?, scalar(b)?);
                if range.0 == range.1 {
                    return Err("height endpoints must differ".into());
                }
                r.height = Some(range);
            }
            "contact" => {
                let (other, mm) = pair()?;
                s.get(other)?;
                r.contact = Some((other.into(), number(k, mm, 0.001, 1e6)? * 0.001));
            }
            "paint" => r.paint = Some(Arc::new(surface::read_texture(dir, v)?)),
            "material" => {
                s.mat(v)?;
                r.material = Some(v.into());
            }
            "seed" => r.seed = v.parse().map_err(|_| "expected unsigned seed")?,
            _ => return Err(format!("unknown layer setting {k:.32}")),
        }
    }
    Arc::make_mut(&mut s.layers)
        .recipes
        .insert(name.into(), Arc::new(r));
    s.texture_budget()
}
fn hash(m: &Material) -> [u8; 32] {
    use ring::digest::{Context, SHA256};
    let mut h = Context::new(&SHA256);
    h.update(bytemuck::cast_slice(&m.color));
    h.update(&m.metallic.to_le_bytes());
    h.update(&m.roughness.to_le_bytes());
    h.update(bytemuck::cast_slice(&m.subsurface.key()));
    if let Some(f) = m.finish.as_ref() {
        h.update(bytemuck::cast_slice(&f.factors()));
    }
    for (i, t) in m
        .channels()
        .into_iter()
        .chain(m.finish.iter().flat_map(|f| f.channels()))
        .enumerate()
    {
        if let Some(t) = t {
            h.update(&[i as u8]);
            h.update(&t.width.to_le_bytes());
            h.update(&t.height.to_le_bytes());
            h.update(&t.rgb);
        }
    }
    h.finish().as_ref().try_into().unwrap()
}
struct Plan<'a> {
    recipe: &'a Arc<Recipe>,
    inputs: Vec<[u8; 32]>,
    params: (u32, u32),
    contact: Option<Draw>,
    names: Vec<String>,
    channels: usize,
}
impl<'a> Plan<'a> {
    fn new(s: &'a Scene, name: &str, selection: &str, size: &str, opts: &[&str]) -> Res<Self> {
        let r = s.layers.recipes.get(name).ok_or("unknown layer recipe")?;
        let padding = match opts {
            [] => "4",
            [v] => v,
            _ => return Err("expected size [padding]".into()),
        };
        let (size, padding) = atlas_params(&[size, padding])?;
        if !(64..=4096).contains(&size) || padding > 32 || padding * 2 >= size {
            return Err("layer requires size 64..4096 and padding 0..32 below half size".into());
        }
        let mut inputs = Vec::new();
        let mut normals = false;
        let mut emission = false;
        for k in [&r.base, &r.detail] {
            let m = s.materials.get(k).ok_or("layer source material missing")?;
            inputs.push(hash(m));
            normals |= m.maps.normal.is_some();
            emission |= m.finish.as_ref().is_some_and(|f| f.strength > 0.);
        }
        let names = s.select(selection)?;
        let contact = r
            .contact
            .as_ref()
            .map(|(k, _)| s.get(k).map(|o| o.draw(s)))
            .transpose()?;
        Ok(Self {
            recipe: r,
            inputs,
            params: (size, padding),
            contact,
            names,
            channels: 5 + 3 * usize::from(normals) + 3 * usize::from(emission),
        })
    }
    fn binding(&self, s: &Scene, name: &str) -> (Binding, bool) {
        let obj = &s.objects[name];
        let material = &s.materials[&obj.mat];
        let matrix = Mat4::from_scale_rotation_translation(obj.scale, obj.rotation, obj.position);
        let mut base_id = obj.mat.clone();
        let contact = self
            .contact
            .as_ref()
            .map(|d| (Arc::downgrade(&d.mesh), d.matrix));
        if let Some(b) = s.layers.bindings.get(name)
            && let Some(output) = &b.output
            && output.maps[0].as_ref().map(Weak::as_ptr)
                == material.texture.as_ref().map(Arc::as_ptr)
        {
            base_id = b.base_id.clone();
            let same_contact = match (&contact, &b.contact) {
                (None, None) => true,
                (Some((a, x)), Some((b, y))) => a.ptr_eq(b) && x == y,
                _ => false,
            };
            if same_contact
                && output.same(material)
                && b.inputs == self.inputs
                && b.matrix == matrix
                && std::ptr::eq(b.mesh.as_ptr(), Arc::as_ptr(&obj.mesh))
                && std::ptr::eq(b.recipe.as_ptr(), Arc::as_ptr(self.recipe))
                && self.params == (b.size, b.padding)
            {
                return (b.clone(), true);
            }
        }
        (
            Binding {
                recipe: Arc::downgrade(self.recipe),
                mesh: Arc::downgrade(&obj.mesh),
                matrix,
                contact,
                base_id,
                inputs: self.inputs.clone(),
                output: None,
                size: self.params.0,
                padding: self.params.1,
            },
            false,
        )
    }
    fn jobs(&self, s: &Scene) -> Vec<(String, Binding)> {
        self.names
            .iter()
            .filter_map(|name| {
                let (binding, hit) = self.binding(s, name);
                (!hit).then(|| (name.clone(), binding))
            })
            .collect()
    }
    fn bytes(&self, count: usize) -> u64 {
        self.params.0 as u64 * self.params.0 as u64 * self.channels as u64 * count as u64
    }
}
pub(super) fn check(s: &Scene, args: &[&str]) -> Res<String> {
    let [_, name, selection, size, options @ ..] = args else {
        return Err("layercheck recipe S size [padding]".into());
    };
    let plan = Plan::new(s, name, selection, size, options)?;
    let jobs = plan.jobs(s);
    Ok(json!({"recipe":name,"objects":plan.names.len(),"dirty":jobs.len(),"cached":plan.names.len()-jobs.len(),
       "output_bytes":plan.bytes(plan.names.len()),"rebuild_bytes":plan.bytes(jobs.len()),"dirty_ids":jobs.iter().take(16).map(|j|&j.0).collect::<Vec<_>>()}).to_string())
}
fn noise(p: Vec3, seed: u32) -> f32 {
    let cell = p.floor();
    let a = p - cell;
    let w = a * a * (3. - 2. * a);
    let base = cell.to_array().map(|x| x as i32 as u32);
    let value = |x, y, z| {
        let mut h = base[0].wrapping_add(x).wrapping_mul(0x9e3779b9)
            ^ base[1].wrapping_add(y).wrapping_mul(0x85ebca6b)
            ^ base[2].wrapping_add(z).wrapping_mul(0xc2b2ae35)
            ^ seed;
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
        (h ^ (h >> 16)) as f32 / u32::MAX as f32
    };
    let row = |y, z| value(0, y, z) * (1. - w.x) + value(1, y, z) * w.x;
    let plane = |z| row(0, z) * (1. - w.y) + row(1, z) * w.y;
    plane(0) * (1. - w.z) + plane(1) * w.z
}
fn byte(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}
fn pixel(tex: &mut Texture, index: usize, color: [u8; 3]) {
    tex.rgb[3 * index..3 * index + 3].copy_from_slice(&color)
}
fn face_uv(m: &Mesh, face: usize, w: Vec3) -> Vec2 {
    let [a, b, c] = m.indices.as_chunks::<3>().0[face].map(|j| Vec2::from(m.uvs[j as usize]));
    a * w.x + b * w.y + c * w.z
}
struct Texel {
    color: Vec3,
    rough: f32,
    metal: f32,
    normal: Vec3,
    emission: Vec3,
}
fn texel(m: &Material, uv: Vec2, p: Vec3, n: Vec3) -> Texel {
    let f = m.finish.as_deref();
    let scale = f.map_or(0., |f| f.triplanar);
    let sample = |tex: &Texture, srgb: bool| {
        if scale > 0. {
            view::optics::triplanar(tex, p * scale, n, srgb)
        } else {
            view::sample_map(tex, uv, srgb)
        }
    };
    let mut rough = m
        .maps
        .roughness
        .as_ref()
        .map_or(m.roughness, |t| sample(t, false).x);
    if let Some(t) = f.and_then(|f| f.polish.as_ref()) {
        rough *= 1. - 0.9 * sample(t, false).x;
    }
    Texel {
        color: Vec3::from(m.color) * m.texture.as_ref().map_or(Vec3::ONE, |t| sample(t, true)),
        rough,
        metal: m
            .maps
            .metallic
            .as_ref()
            .map_or(m.metallic, |t| sample(t, false).x),
        normal: m
            .maps
            .normal
            .as_ref()
            .map_or(Vec3::Z, |t| sample(t, false) * 2. - 1.),
        emission: f.map_or(Vec3::ZERO, |f| {
            Vec3::from(f.emission)
                * f.strength
                * f.emitter.as_ref().map_or(Vec3::ONE, |t| sample(t, true))
        }),
    }
}
type Contact = ([Draw; 1], crate::rays::Tree);
fn bake(
    s: &Scene,
    name: &str,
    r: &Recipe,
    binding: &Binding,
    contact: Option<&Contact>,
) -> Res<Material> {
    crate::operation::checkpoint()?;
    let (size, padding) = (binding.size, binding.padding);
    let obj = s.get(name)?;
    let draw = obj.draw(s);
    let data = [(name.to_string(), draw)];
    let d = &data[0].1;
    let m = &d.mesh;
    let [lo, hi] = [&r.base, &r.detail].map(|key| &s.materials[key]);
    let signed = if r.edge > 0. || r.cavity > 0. {
        Some(atlas::cavity(&data, size, 0, r.radius, 2.)?)
    } else {
        atlas::preflight(&data, size, padding)?;
        None
    };
    let normal = Mat3::from_mat4(d.matrix).inverse().transpose();
    let mut color = atlas::empty(size);
    let mut packed = atlas::empty(size);
    let mut norm =
        (lo.maps.normal.is_some() || hi.maps.normal.is_some()).then(|| atlas::empty(size));
    let power = [lo, hi]
        .map(|m| m.finish.as_ref().map_or(0., |f| f.strength))
        .into_iter()
        .fold(0., f32::max);
    let mut emit = (power > 0.).then(|| atlas::empty(size));
    let mut mask = vec![0; size as usize * size as usize];
    let select = r.material.as_ref().is_none_or(|id| id == &binding.base_id);
    let stop = crate::operation::token();
    let mut cancelled = false;
    let mut count = 0usize;
    atlas::raster(&data, None, size, &mut mask, |_, i, face, w, _| {
        count += 1;
        if count.is_multiple_of(1024) {
            cancelled = stop.cancelled()
        }
        if cancelled {
            return;
        }
        let blend = |a: &[[f32; 3]]| {
            let [a, b, c] = m.indices.as_chunks::<3>().0[face].map(|j| Vec3::from(a[j as usize]));
            a * w.x + b * w.y + c * w.z
        };
        let uv = face_uv(m, face, w);
        let p = d.matrix.transform_point3(blend(&m.positions));
        let n = (normal * blend(&m.normals)).normalize_or(Vec3::Z);
        let mut factor = if select { r.amount } else { 0. };
        if let Some(t) = &signed {
            let pixel = &t.rgb[i * 3..][..3];
            factor *= ((pixel[0] as f32 * r.cavity + pixel[1] as f32 * r.edge) / 255.).min(1.);
        }
        if r.noise > 0. {
            let q = p * r.frequency;
            let grain = 0.7 * noise(q, r.seed) + 0.3 * noise(q * 3., r.seed ^ 37);
            factor *= 1. - r.noise + r.noise * grain;
        }
        if let Some(axis) = r.direction {
            factor *= n.dot(axis).max(0.)
        }
        if let Some((a, b)) = r.height {
            factor *= ((p.z - a) / (b - a)).clamp(0., 1.)
        }
        if let Some(tex) = &r.paint {
            factor *= view::sample_map(tex, uv, false).x;
        }
        if let Some((draws, tree)) = contact {
            let range = r.contact.as_ref().unwrap().1;
            let closest = [n, -n]
                .into_iter()
                .filter_map(|dir| tree.cast(draws, p - dir * 1e-6, dir, range))
                .map(|h| h.distance)
                .fold(range, f32::min);
            factor *= 1. - closest / range;
        }
        let a = texel(lo, uv, p, n);
        let b = texel(hi, uv, p, n);
        pixel(&mut color, i, atlas::srgb(a.color.lerp(b.color, factor)));
        pixel(
            &mut packed,
            i,
            [
                byte(a.rough + (b.rough - a.rough) * factor),
                byte(a.metal + (b.metal - a.metal) * factor),
                0,
            ],
        );
        if let Some(dst) = norm.as_mut() {
            pixel(
                dst,
                i,
                (a.normal.lerp(b.normal, factor).normalize_or(Vec3::Z) * 0.5 + 0.5)
                    .to_array()
                    .map(byte),
            );
        }
        if let Some(dst) = emit.as_mut() {
            pixel(
                dst,
                i,
                atlas::srgb(a.emission.lerp(b.emission, factor) / power),
            );
        }
    })?;
    stop.check()?;
    for t in [&mut color, &mut packed]
        .into_iter()
        .chain(norm.iter_mut())
        .chain(emit.iter_mut())
    {
        atlas::bleed(t, mask.clone(), padding);
        stop.check()?;
    }
    let scalar = |k| {
        Some(Arc::new(Texture {
            width: size,
            height: size,
            rgb: packed.rgb.iter().skip(k).step_by(3).copied().collect(),
        }))
    };
    let mut out = lo.clone();
    out.color = [1.; 3];
    out.texture = Some(Arc::new(color));
    out.maps = SurfaceMaps {
        fixed_uv: true,
        roughness: scalar(0),
        metallic: scalar(1),
        normal: norm.map(Arc::new),
    };
    if out.finish.is_some() || emit.is_some() {
        let mut f = out.finish.as_deref().cloned().unwrap_or_default();
        f.triplanar = 0.;
        f.polish = None;
        if let Some(t) = emit {
            f.emitter = Some(Arc::new(t));
            f.strength = power;
            f.emission = [1.; 3];
        }
        out.finish = (f.factors() != crate::Finish::default().factors()).then(|| Arc::new(f));
    }
    Ok(out)
}

fn apply(s: &mut Scene, name: &str, selection: &str, size: &str, opts: &[&str]) -> Res<()> {
    let plan = Plan::new(s, name, selection, size, opts)?;
    let jobs = plan.jobs(s);
    if plan.bytes(jobs.len()) > crate::resources::texture_limit() as u64 {
        return Err(format!(
            "layer bake exceeds {} MiB, reduce resolution or selection",
            crate::resources::texture_limit() >> 20
        ));
    }
    let recipe = plan.recipe.clone();
    if [&recipe.base, &recipe.detail]
        .iter()
        .any(|id| s.atlas_mats.contains(*id))
    {
        return Err("use named persistent source materials".into());
    }
    let contact = plan
        .contact
        .map(|d| {
            let draws = [d];
            crate::rays::Tree::new(&draws).map(|tree| (draws, tree))
        })
        .transpose()?;
    for (id, mut binding) in jobs {
        if recipe
            .contact
            .as_ref()
            .is_some_and(|(other, _)| other == &id)
        {
            return Err("contact source cannot be its own target".into());
        }
        let mut material = bake(s, &id, &recipe, &binding, contact.as_ref())?;
        binding.output = Some(Output::from(&material));
        let key = (1..=MAX_MATERIALS)
            .map(|i| format!("layer_{i}"))
            .find(|key| !s.materials.contains_key(key))
            .ok_or("512 material limit")?;
        material.name = Some(Arc::from(key.as_str()));
        std::sync::Arc::make_mut(&mut s.materials).insert(key.clone(), material);
        s.atlas_mats.insert(key.clone());
        Arc::make_mut(&mut s.objects).get_mut(&id).unwrap().mat = key;
        Arc::make_mut(&mut s.layers).bindings.insert(id, binding);
        s.prune_generated()?;
        if s.materials.len() > MAX_MATERIALS {
            return Err("512 material limit".into());
        }
    }
    Ok(())
}
fn read_height(dir: &Path, name: &str) -> Res<Texture> {
    let mut tex = surface::read_texture(dir, name)?;
    if tex
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .any(|p| p[0] != p[1] || p[1] != p[2])
    {
        return Err("height map must be grayscale".into());
    }
    tex.compact_red();
    Ok(tex)
}
fn normal(s: &mut Scene, id: &str, file: &str, strength: &str, wrap: &str, dir: &Path) -> Res<()> {
    let mat = std::sync::Arc::make_mut(&mut s.materials)
        .get_mut(id)
        .ok_or("unknown height material")?;
    let strength = number("strength", strength, -64., 64.)?;
    let repeat = match wrap {
        "repeat" => true,
        "clamp" => false,
        _ => return Err("heightnormal wrap must be repeat or clamp".into()),
    };
    let tex = read_height(dir, file)?;
    let w = tex.width as i32;
    let h = tex.height as i32;
    let index = |i: i32, n: i32| {
        if repeat {
            i.rem_euclid(n)
        } else {
            i.clamp(0, n - 1)
        }
    };
    let sample = |x, y| tex.rgb[(index(y, h) * w + index(x, w)) as usize] as f32 / 255.;
    let mut rgb = Vec::with_capacity(tex.rgb.len() * 3);
    for y in 0..h {
        if y % 32 == 0 {
            crate::operation::checkpoint()?;
        }
        for x in 0..w {
            let dx = (sample(x + 1, y) - sample(x - 1, y)) * 0.5;
            let dy = (sample(x, y + 1) - sample(x, y - 1)) * 0.5;
            let n = Vec3::new(-strength * dx, strength * dy, 1.).normalize();
            rgb.extend((n * 0.5 + 0.5).to_array().map(byte));
        }
    }
    mat.maps.normal = Some(Arc::new(Texture {
        width: tex.width,
        height: tex.height,
        rgb,
    }));
    mat.maps.fixed_uv = true;
    s.texture_budget()
}
fn displace(
    s: &mut Scene,
    id: &str,
    file: &str,
    distance: &str,
    options: &[&str],
    dir: &Path,
) -> Res<()> {
    let depth = number("distance_m", distance, -1000., 1000.)?;
    let levels = options.first().copied().unwrap_or("0");
    let mid = number("mid", options.get(1).copied().unwrap_or(".5"), 0., 1.)?;
    if options.len() > 2 {
        return Err("microdisplace id height.png distance_m [levels [mid]]".into());
    }
    let tex = read_height(dir, file)?;
    let obj = s.get(id)?;
    let world = obj.draw(s).matrix;
    let inv = Mat3::from_mat4(world).inverse();
    let cap = (MAX_TRIS - s.tris) / (s.instances(id).count() + 1) + obj.tris();
    let mut m = if levels == "0" {
        (*obj.mesh).clone()
    } else {
        optimize::edit_in_budget(&obj.mesh, "subdivide", &[levels, "0"], cap)?.into_owned()
    };
    let mut offsets = HashMap::new();
    // One shared displacement per geometric point, including seams. Retain
    // the original split UVs and sharp face groups after changing positions.
    for (i, &p) in m.positions.iter().enumerate() {
        if i % 1024 == 0 {
            crate::operation::checkpoint()?;
        }
        let value = view::sample_map(&tex, m.uvs[i].into(), false).x - mid;
        let normal = (inv.transpose() * Vec3::from(m.normals[i])).normalize_or_zero();
        let accum = offsets
            .entry(surface::key(p))
            .or_insert((Vec3::ZERO, 0., 0usize));
        accum.0 += normal;
        accum.1 += value;
        accum.2 += 1;
    }
    let initial = std::mem::take(&mut m.positions);
    m.positions = initial
        .iter()
        .map(|&p| {
            let (normal, height, count) = offsets[&surface::key(p)];
            let delta = inv * normal.normalize_or_zero() * (depth * height / count as f32);
            (Vec3::from(p) + delta).to_array()
        })
        .collect();
    for (i, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        let n = |v: &[[f32; 3]]| {
            let [a, b, c] = tri.map(|k| Vec3::from(v[k as usize]));
            (b - a).cross(c - a)
        };
        if n(&initial).dot(n(&m.positions)) <= 0. {
            return Err(format!("displacement flips face {i}, reduce distance_m"));
        }
    }
    let m = surface::shade(&m, 60.)?;
    if surface::audit(&m) != [0; 3] {
        return Err("displacement failed mesh checks".into());
    }
    s.replace(id, Arc::new(m))
}
pub(super) fn edit(s: &mut Scene, fields: &[&str], dir: &Path) -> Res<()> {
    match fields {
        ["layer", name, base, detail, args @ ..] => recipe(s, name, base, detail, args, dir),
        ["layerbake", name, selection, size, opts @ ..] => apply(s, name, selection, size, opts),
        ["heightnormal", mat, file, strength, opts @ ..] if opts.len() <= 1 => normal(
            s,
            mat,
            file,
            strength,
            opts.first().copied().unwrap_or("repeat"),
            dir,
        ),
        ["microdisplace", id, file, depth, opts @ ..] => displace(s, id, file, depth, opts, dir),
        _ => Err("expected layer, layerbake, heightnormal or microdisplace, see help".into()),
    }
}
