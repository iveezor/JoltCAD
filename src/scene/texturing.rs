//! Physical texture authoring. Editors run on Scene::batch's staged copy.
//! Output-only passes use the same calculations and atomic delivery as UV kits.
use super::*;
use crate::{delivery, view};
use glam::{DVec2, DVec3, Mat3, Vec2};
use serde_json::json;
use std::{
    collections::{BTreeSet, HashSet},
    sync::Weak,
};

mod islands;
mod mapping;
mod metrics;
#[cfg(feature = "gpu")]
mod mip_gpu;
#[cfg(not(feature = "gpu"))]
mod mip_gpu {
    use super::*;
    pub(super) struct Timing {
        pub(super) adapter: String,
        pub(super) times: Vec<u64>,
    }
    pub(super) fn measure(_: &mips::Chain, _: u32) -> Res<Timing> {
        Err("CPU build. Omit gpu=on or rebuild with --features gpu".into())
    }
}
mod mips;
mod pack;
mod paint;
mod projection;
mod recess;
mod repair;
mod review;
mod tangent;

#[derive(Clone, Debug)]
struct Original {
    name: Option<Arc<str>>,
    color: [f32; 3],
    texture: Option<Arc<Texture>>,
    rendered: Weak<Texture>,
}
impl Original {
    fn capture(m: &Material) -> Self {
        Self {
            name: m.name.clone(),
            color: m.color,
            texture: m.texture.clone(),
            rendered: Weak::new(),
        }
    }
    fn matches(&self, m: &Material) -> bool {
        m.texture
            .as_ref()
            .is_some_and(|t| std::ptr::eq(self.rendered.as_ptr(), Arc::as_ptr(t)))
    }
    fn restore(&self, m: &mut Material) {
        m.name = self.name.clone();
        m.color = self.color;
        m.texture = self.texture.clone();
    }
}
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    slots: BTreeMap<String, BTreeMap<u32, mapping::Slot>>,
    saved_corners: usize,
    mapping: BTreeMap<String, mapping::Mapping>,
    recessed: BTreeMap<String, Original>,
    packing: pack::Packing,
    pairs: BTreeMap<String, projection::Pair>,
    strokes: BTreeMap<String, paint::Stack>,
    marks: BTreeMap<String, islands::Marks>,
    labels: BTreeMap<String, BTreeMap<usize, String>>,
}
pub(super) fn sources(state: &State) -> impl Iterator<Item = &Arc<Texture>> {
    state
        .recessed
        .values()
        .filter_map(|base| base.texture.as_ref())
        .chain(
            state
                .strokes
                .values()
                .filter_map(|stack| stack.base.texture.as_ref()),
        )
}
/// Charge only unshared pixel and corner buffers, plus copied editor metadata.
pub(super) fn history_cost(old: &Scene, new: &Scene) -> usize {
    let (a, b) = (&old.texturing, &new.texturing);
    if Arc::ptr_eq(a, b) {
        return 0;
    }
    let mut bytes = (a.mapping.len() + a.recessed.len()) * 256 + a.packing.history_cost(&b.packing);
    for (name, slots) in &a.slots {
        for (channel, slot) in slots {
            bytes += slot.history_cost(b.slots.get(name).and_then(|m| m.get(channel)));
        }
    }
    bytes += a
        .marks
        .values()
        .map(islands::Marks::history_cost)
        .sum::<usize>();
    bytes += a
        .labels
        .values()
        .map(|names| names.len() * 128)
        .sum::<usize>();
    bytes += a
        .pairs
        .values()
        .map(projection::Pair::history_cost)
        .sum::<usize>();
    for (name, stack) in &a.strokes {
        bytes += stack.history_cost(b.strokes.get(name))
    }
    if sources(a).next().is_some() {
        let mut seen: HashSet<_> = sources(b)
            .chain(new.materials.values().flat_map(Material::textures))
            .chain(old.materials.values().flat_map(Material::textures))
            .map(Arc::as_ptr)
            .collect();
        bytes += sources(a)
            .filter(|t| seen.insert(Arc::as_ptr(t)))
            .map(|t| t.rgb.capacity())
            .sum::<usize>();
    }
    bytes
}
pub(super) fn forget(s: &mut Scene, name: &str) {
    if s.texturing.slots.contains_key(name) {
        let state = Arc::make_mut(&mut s.texturing);
        if let Some(slots) = state.slots.remove(name) {
            state.saved_corners -= slots.values().map(mapping::Slot::len).sum::<usize>();
        }
    }
    if s.texturing.mapping.contains_key(name) {
        Arc::make_mut(&mut s.texturing).mapping.remove(name);
    }
    if s.texturing.packing.contains(name) {
        Arc::make_mut(&mut s.texturing).packing.forget(name);
    }
    if s.texturing.pairs.values().any(|p| p.includes(name)) {
        Arc::make_mut(&mut s.texturing)
            .pairs
            .retain(|_, p| !p.includes(name));
    }
    if s.texturing.strokes.contains_key(name) {
        Arc::make_mut(&mut s.texturing).strokes.remove(name);
    }
    if s.texturing.marks.contains_key(name) {
        Arc::make_mut(&mut s.texturing).marks.remove(name);
    }
    if s.texturing.labels.contains_key(name) {
        Arc::make_mut(&mut s.texturing).labels.remove(name);
    }
    if s.texturing.recessed.contains_key(name) {
        Arc::make_mut(&mut s.texturing).recessed.remove(name);
    }
}
pub(super) fn active(s: &Scene) -> bool {
    !s.texturing.mapping.is_empty()
        || !s.texturing.recessed.is_empty()
        || !s.texturing.labels.is_empty()
        || !s.texturing.marks.is_empty()
}
pub(super) fn refresh(s: &mut Scene, fields: &[&str]) -> Res<()> {
    if !s.texturing.recessed.is_empty()
        && matches!(
            fields.first(),
            Some(&("paint" | "paintmap" | "unwrap" | "multibake" | "trim"))
        )
    {
        let current = |id: &str, source: &Original| {
            s.objects
                .get(id)
                .and_then(|o| s.materials.get(&o.mat))
                .is_some_and(|m| source.matches(m))
        };
        if s.texturing
            .recessed
            .iter()
            .any(|(id, source)| !current(id, source))
        {
            Arc::make_mut(&mut s.texturing)
                .recessed
                .retain(|id, source| current(id, source))
        }
    }
    mapping::refresh(s, fields)
}
fn require_plain_base(s: &Scene, name: &str) -> Res<()> {
    if let Some(source) = s.texturing.recessed.get(name)
        && source.matches(&s.materials[&s.get(name)?.mat])
    {
        return Err(format!(
            "{name}: use cavity {name} off, edit the base image, then reapply cavity to avoid double shading"
        ));
    }
    Ok(())
}
pub(super) const HELP:&str="texrepair id edited.png allowed.png [landmarks=auto|x,y,r|...] [shift=0] [seam=max_delta]
stroke id layer fill|path|clone|vertex|project args... [opacity=1] [stencil=mask.png] [island=id] [faces=f,...] [blend=normal] | hide|show|remove|opacity value
strokes id
bakepair name low high [cage=id] [group=name] | bakepair name off
projectioncheck pair|@group size distance_mm [back=mm] [range=mm] [padding=4] [samples=1|4|9] [rays=8] [skew=0] [backface=reject|flip] [channels=all]
multibake pair|@group size distance_mm [channels=normal,color,roughness,metallic] [projection options]
uvdensity S group multiplier
uvreserve id island on|off
uvbudget S size texels_mm [set=1] [padding=4] [mip=0] [pages=1] [keep=on] [overlap=reject|identical] [tiles=off]
uvpack S size texels_mm [set=1] [padding=4] [mip=0] [pages=1] [keep=on] [overlap=reject|identical] [tiles=off]
uvislands id [offset]
uvname id island name|-
uvseam id face,edge ... | clear
uvpin id vertex ... | clear
uvcut id [du dv]
uvstitch id stationaryFace,edge
uvedit id island align u|v face,edge | straighten v0 v1 v2 ... | relax iterations | move du dv | rotate degrees | mirror u|v
tangentcheck S [strict]
tangentfix S
normaly S flip
tilemap S repeat_mm[,v_mm]|freeze [frame=object|world|surface] [anchor=x,y,z] [angle=0] [offset=u,v] [set=0]
stripmap S repeat_mm[,v_mm]|freeze [axis=z] [seam=0] [anchor=seam|segment] [angle=0] [offset=u,v] [set=0]
uvset S save|use|drop channel_1_to_7
uvcheck S [size=W[xH]] [set=0] [scale=1] [limit=1.25] [min=1] [grain=equal|u,ratio|v,ratio] [band=z,min,max] [normal=y,.65] [island=id] [strict]
cavity S size radius_mm [recess=.55] [ridge=.18] [falloff=2] [padding=4] | cavity S off
texkit cavity|projection|pages|channels|repair|mips|review|flat S NEW_FOLDER [options]";

pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    Ok(Some(match fields {
        ["strokes", name] => paint::list(s, name)?,
        ["projectioncheck", selector, args @ ..] => projection::check(s, selector, args)?,
        ["uvbudget", selector, args @ ..] => pack::budget(s, selector, args)?,
        ["uvislands", name, opts @ ..] => islands::list(s, name, opts)?,
        ["tangentcheck", selector] => tangent::check(s, selector, false)?,
        ["tangentcheck", selector, "strict"] => tangent::check(s, selector, true)?,
        ["uvcheck", selector, opts @ ..] => metrics::check(s, selector, opts)?,
        _ => return Ok(None),
    }))
}
pub(super) fn edit(s: &mut Scene, fields: &[&str], dir: &Path) -> Res<bool> {
    match fields {
        ["texrepair", name, file, mask, opts @ ..] => {
            repair::apply(s, name, file, mask, opts, dir)?
        }
        ["stroke", name, label, args @ ..] => paint::apply(s, name, label, args, dir)?,
        ["bakepair", name, args @ ..] => projection::define(s, name, args)?,
        ["multibake", selector, args @ ..] => projection::apply(s, selector, args)?,
        ["uvdensity", selector, group, rate] => pack::group(s, selector, group, rate)?,
        ["uvreserve", name, island, flag] => pack::reserve(s, name, island, flag)?,
        ["uvpack", selector, args @ ..] => pack::apply(s, selector, args)?,
        ["uvname", name, index, label] => islands::rename(s, name, index, label)?,
        [op @ ("uvpin" | "uvseam"), name, args @ ..] => islands::mark(s, name, op, args)?,
        [op @ ("uvcut" | "uvstitch" | "uvedit"), name, args @ ..] => {
            islands::apply(s, name, op, args)?
        }
        ["normaly", selector, "flip"] => tangent::flip(s, selector)?,
        ["tangentfix", selector] => tangent::split(s, selector)?,
        [kind @ ("tilemap" | "stripmap"), selector, args @ ..] => {
            mapping::apply(s, kind, selector, args)?
        }
        ["uvset", selector, action, channel] => mapping::channel(s, selector, action, channel)?,
        ["cavity", selector, args @ ..] => recess::apply(s, selector, args)?,
        _ => return Ok(false),
    }
    Ok(true)
}
pub(super) fn write(s: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    let ["texkit", kind, selector, folder, args @ ..] = fields else {
        return Err("texkit kind S NEW_FOLDER ...".into());
    };
    if !delivery::safe(folder) {
        return Err("texkit needs a new sibling folder (ASCII letters, digits, . _ -)".into());
    }
    delivery::bundle(&dir.join(folder), |out| match *kind {
        "review" => review::write(s, selector, args, out),
        "flat" => review::flat(s, selector, args, out),
        "mips" => mips::write(s, selector, args, dir, out),
        "repair" => repair::write(s, selector, args, dir, out),
        "projection" => projection::write(s, selector, args, out),
        "pages" => pack::write(s, selector, args, out),
        "channels" => mapping::write(s, selector, args, out),
        "cavity" => recess::write(s, selector, args, out),
        _ => Err("unknown texkit mode".into()),
    })
}

struct Options<'a>(BTreeMap<&'a str, &'a str>);
impl<'a> Options<'a> {
    fn parse(fields: &[&'a str], keys: &[&str]) -> Res<Self> {
        let mut opts = BTreeMap::new();
        for token in fields {
            let Some((key, value)) = token.split_once('=') else {
                return Err(format!("expected key=value, got {token:.48}"));
            };
            if !keys.contains(&key) || value.is_empty() || opts.insert(key, value).is_some() {
                return Err(format!("unknown, empty or repeated option {key:.48}"));
            }
        }
        Ok(Self(opts))
    }
    fn get(&self, key: &str) -> Option<&'a str> {
        self.0.get(key).copied()
    }
    fn number(&self, key: &str, default: f32, min: f32, max: f32) -> Res<f32> {
        match self.get(key) {
            None => Ok(default),
            Some(x) => bounded(x, key, min, max),
        }
    }
    fn uint(&self, key: &str, default: u32, min: u32, max: u32) -> Res<u32> {
        match self.get(key) {
            None => Ok(default),
            Some(x) => integer(x, key, min, max),
        }
    }
    fn enabled(&self, key: &str, default: bool) -> Res<bool> {
        match self.get(key) {
            None => Ok(default),
            Some("on") => Ok(true),
            Some("off") => Ok(false),
            _ => Err(format!("{key} expects on|off")),
        }
    }
}
fn integer(x: &str, key: &str, min: u32, max: u32) -> Res<u32> {
    x.parse()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("{key} expects an integer {min}..{max}"))
}
fn bounded(x: &str, key: &str, min: f32, max: f32) -> Res<f32> {
    x.parse()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("{key} expects {min}..{max}"))
}
fn image_size(x: &str) -> Res<u32> {
    integer(x, "size", 64, 4096)
}
fn linear(pixel: [u8; 3]) -> Vec3 {
    static TABLE: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| {
            let x = i as f32 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    Vec3::from(pixel.map(|v| TABLE[v as usize]))
}
fn put_json(out: &mut delivery::Output, name: &str, data: &serde_json::Value) -> Res<()> {
    out.put(
        name,
        &serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?,
    )
}
fn put_png(out: &mut delivery::Output, name: &str, size: u32, data: &[u8]) -> Res<()> {
    let kind = if data.len() == (size * size) as usize {
        png::ColorType::Grayscale
    } else {
        png::ColorType::Rgb
    };
    out.put(name, &atlas::png(size, data, kind)?)
}
fn single_material(s: &Scene, name: &str) -> Res<()> {
    if topology::has_slots(s, name) {
        return Err(format!(
            "{name}: select a single-material receiver without face slot overrides"
        ));
    }
    Ok(())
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
fn restore_material(s: &mut Scene, name: &str, material: Material) -> Res<()> {
    // Only generated entries can be pruned while their source pixels are retained.
    // Reclaim a free ID on restoration, never when installing a modified texture.
    if let Some(key) = material.name.as_deref()
        && !s.materials.contains_key(key)
    {
        s.atlas_mats.insert(key.to_owned());
        Arc::make_mut(&mut s.materials).insert(key.to_owned(), material.clone());
    }
    set_material(s, name, material)
}
fn set_material(s: &mut Scene, name: &str, material: Material) -> Res<()> {
    single_material(s, name)?;
    // Restoring an untouched source must restore its named material binding
    // too. A replaced source instead gets a private snapshot.
    let saved = material.name.as_deref().filter(|key| {
        s.materials
            .get(*key)
            .is_some_and(|m| same_material(m, &material))
    });
    let key = if let Some(key) = saved {
        key.to_owned()
    } else if let Some(key) = s.atlas_mats.iter().find(|key| {
        s.materials
            .get(*key)
            .is_some_and(|m| same_material(m, &material))
    }) {
        key.clone()
    } else {
        let key = (1..=MAX_MATERIALS + 1)
            .map(|i| format!("finish_{i}"))
            .find(|key| !s.materials.contains_key(key))
            .ok_or("512 material limit")?;
        std::sync::Arc::make_mut(&mut s.materials).insert(key.clone(), material);
        s.atlas_mats.insert(key.clone());
        key
    };
    Arc::make_mut(&mut s.objects)
        .get_mut(name)
        .ok_or("unknown texture target")?
        .mat = key;
    Ok(())
}
fn assign(s: &mut Scene, name: &str, material: Material) -> Res<()> {
    set_material(s, name, material)?;
    s.prune_generated()
}

fn tuple<const N: usize>(token: &str) -> Res<[&str; N]> {
    token
        .split(',')
        .take(N + 1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| format!("expected {N} comma-separated entries"))
}
fn island_name(s: &Scene, name: &str, i: usize) -> String {
    if let Some(label) = s
        .texturing
        .labels
        .get(name)
        .and_then(|labels| labels.get(&i))
    {
        format!("{name}#{label}")
    } else {
        format!("{name}#{i}")
    }
}
fn island_index(s: &Scene, name: &str, label: &str, count: usize) -> Res<usize> {
    label
        .parse()
        .ok()
        .or_else(|| {
            s.texturing
                .labels
                .get(name)?
                .iter()
                .find_map(|(&i, v)| (v == label).then_some(i))
        })
        .filter(|&i| i < count)
        .ok_or_else(|| format!("{name}: unknown island {label:.64}"))
}
