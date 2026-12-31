//! One command from a finished scene to files an engine takes in: one shared
//! set of pictures, joined meshes, coarser copies for the distance, shapes for
//! physics, and names every engine knows what to do with.
use super::*;
use crate::parse::Options;
use crate::{delivery, exchange, media};
use glam::Vec2;
use rayon::prelude::*;

mod collide;
mod land;
pub(super) mod level;
mod map;
mod solid;
mod thin;

pub(super) const HELP: &str = "ship NEW_FOLDER [S|*] [engine=any|unity|unreal|godot|roblox|web] [name=asset] [format=glb|fbx|both] [atlas=1024|keep] [lods=3|1,.5,.2] [collision=auto|hull|box|mesh|none] [hulls=12] [merge=on|off] [limit=triangles per mesh] [pivot=keep|base] [clip=NAME|@pack] [map=auto|on|off] [spawn=x,y] (one shared texture set, joined meshes, detail levels, collision, FBX or GLB, separate PNGs and import notes, standalone. A map for Roblox: every house, tree and rock once, plus NAME.rbxmx that places all copies with collision, spawn, edge walls, water, lamps and doors)";

#[derive(Clone, Copy, PartialEq)]
enum Engine {
    Any,
    Unity,
    Unreal,
    Godot,
    Roblox,
    Web,
}
#[derive(Clone, Copy, PartialEq)]
enum Collision {
    Auto,
    Hull,
    Box,
    Mesh,
    None,
}
struct Plan<'a> {
    engine: Engine,
    name: &'a str,
    glb: bool,
    fbx: bool,
    atlas: Option<Option<u32>>,
    shares: Vec<f32>,
    /// The shares were asked for, not chosen here.
    exact: bool,
    collision: Collision,
    hulls: usize,
    merge: bool,
    limit: usize,
    base: bool,
    clip: Option<&'a str>,
    /// A whole place, not one asset. Unset: found out from what is there.
    map: Option<bool>,
    spawn: Option<Vec2>,
}
impl<'a> Plan<'a> {
    fn read(folder: &'a str, rest: &[&'a str]) -> Res<Self> {
        let mut o = Options::parse(
            rest,
            &[
                "engine",
                "name",
                "format",
                "atlas",
                "lods",
                "collision",
                "hulls",
                "merge",
                "limit",
                "pivot",
                "clip",
                "map",
                "spawn",
            ],
        )?;
        let engine = match o.take("engine").unwrap_or("any") {
            "any" => Engine::Any,
            "unity" => Engine::Unity,
            "unreal" => Engine::Unreal,
            "godot" => Engine::Godot,
            "roblox" => Engine::Roblox,
            "web" => Engine::Web,
            _ => return Err("engine=any|unity|unreal|godot|roblox|web".into()),
        };
        let name = o.take("name").unwrap_or(folder);
        if !delivery::safe(name) || name.contains('.') || name.len() > 60 {
            return Err("name takes up to 60 ASCII letters, digits, _ and -".into());
        }
        let (glb, fbx) = match (o.take("format"), engine) {
            (Some("glb"), _) | (None, Engine::Godot | Engine::Roblox | Engine::Web) => {
                (true, false)
            }
            (Some("fbx"), _) | (None, Engine::Unity | Engine::Unreal) => (false, true),
            (Some("both"), _) | (None, Engine::Any) => (true, true),
            _ => return Err("format=glb|fbx|both".into()),
        };
        let atlas = match o.take("atlas") {
            None => Some(None),
            Some("keep" | "off") => None,
            Some(v) => Some(Some(
                v.parse()
                    .ok()
                    .filter(|n: &u32| n.is_power_of_two() && (128..=4096).contains(n))
                    .ok_or("atlas=128|256|512|1024|2048|4096|keep")?,
            )),
        };
        let lods = o.take("lods");
        let shares = match lods {
            // These two make or pick their own levels.
            None if matches!(engine, Engine::Roblox | Engine::Godot) => vec![1.],
            None => vec![1., 0.5, 0.2],
            Some(v) if v.contains([',', '.']) => v
                .split(',')
                .map(|v| crate::parse::number(v, "lods"))
                .collect::<Res<_>>()?,
            Some("1") => vec![1.],
            Some("2") => vec![1., 0.4],
            Some("3") => vec![1., 0.5, 0.2],
            Some("4") => vec![1., 0.5, 0.25, 0.1],
            Some(_) => return Err("lods=1..4, or shares such as lods=1,.5,.2".into()),
        };
        if shares[0] != 1.
            || shares.len() > 6
            || shares.windows(2).any(|w| w[1] >= w[0] || w[1] <= 0.)
        {
            return Err("lods shares start at 1 and fall, such as lods=1,.5,.2".into());
        }
        let collision = match o.take("collision") {
            None if engine == Engine::Roblox => Collision::None,
            None | Some("auto") => Collision::Auto,
            Some("hull") => Collision::Hull,
            Some("box") => Collision::Box,
            Some("mesh") => Collision::Mesh,
            Some("none" | "off") => Collision::None,
            _ => return Err("collision=auto|hull|box|mesh|none".into()),
        };
        Ok(Self {
            engine,
            name,
            glb,
            fbx,
            atlas,
            shares,
            exact: lods.is_some(),
            collision,
            hulls: o.count("hulls", 1, 64)?.unwrap_or(12),
            merge: o.toggle("merge")?.unwrap_or(true),
            limit: o
                .count("limit", 100, MAX_TRIS)?
                .unwrap_or(if engine == Engine::Roblox {
                    20_000
                } else {
                    MAX_TRIS
                }),
            base: match o.take("pivot") {
                None | Some("keep") => false,
                Some("base") => true,
                _ => return Err("pivot=keep|base".into()),
            },
            clip: o.take("clip"),
            map: match o.take("map") {
                None | Some("auto") => None,
                Some("on") if engine != Engine::Roblox => {
                    return Err("map=on needs engine=roblox".into());
                }
                Some("on") => Some(true),
                Some("off") => Some(false),
                _ => return Err("map=auto|on|off".into()),
            },
            spawn: o
                .take("spawn")
                .map(|v| crate::parse::split::<2>(v, "spawn").map(Vec2::from))
                .transpose()?,
        })
    }
}

type Weights = Vec<([u8; 4], [f32; 4])>;
/// A mesh of the finished asset.
#[derive(Clone)]
struct Piece {
    name: String,
    draw: Draw,
    skin: Skin,
}
#[derive(Clone)]
enum Skin {
    None,
    Weights(Arc<Weights>),
    /// Bound with corrective shapes, which only its own binding can bake.
    Own,
}
fn see_through(m: &Material) -> bool {
    m.finish.as_ref().is_some_and(|f| {
        f.alpha != crate::finish::Alpha::Opaque || f.opacity < 1. || f.transmission > 0.
    })
}
fn alike(a: &Material, b: &Material) -> bool {
    let maps = |m: &Material| m.channels().map(|t| t.map(Arc::as_ptr));
    a.color == b.color
        && a.metallic == b.metallic
        && a.roughness == b.roughness
        && maps(a) == maps(b)
        && a.finish.as_ref().map(Arc::as_ptr) == b.finish.as_ref().map(Arc::as_ptr)
}
/// The chosen parts as plain meshes: cages at their export level, cutters gone.
fn flatten(s: &Scene, selector: &str) -> Res<Scene> {
    let mut c = s.isolate(&[selector])?;
    if c.objects.is_empty() {
        return Err(format!("{selector} has no meshes"));
    }
    c.regions.clear();
    if c.has_topology() {
        let names: Vec<String> = c.objects.keys().cloned().collect();
        let mut items = c.topology_items(c.draws().into_iter().map(|d| d.1).collect());
        let extra = items.split_off(names.len());
        for (name, d) in names.iter().zip(items) {
            if d.mesh.indices.is_empty() {
                Arc::make_mut(&mut c.objects).remove(name);
                continue;
            }
            if s.topology_level(name).is_some() && s.rig.is_bound(name) {
                return Err(format!(
                    "cage_apply {name} first, it is bound to a skeleton"
                ));
            }
            let mat = c.alloc_generated("slot", d.mat)?;
            let o = Arc::make_mut(&mut c.objects).get_mut(name).unwrap();
            o.mesh = d.mesh;
            o.mat = mat;
        }
        c.topology = Arc::default();
        for (i, d) in extra.into_iter().enumerate() {
            let (scale, rotation, position) = d.matrix.to_scale_rotation_translation();
            let mat = c.alloc_generated("slot", d.mat)?;
            let o = Object {
                sockets: Default::default(),
                mesh: d.mesh,
                mat,
                position,
                rotation,
                scale,
            };
            c.insert(&format!("slot_{i}"), o)?;
        }
    }
    // A copy whose source stays behind leads the other copies.
    let mut lead = BTreeMap::<String, String>::new();
    let old = std::mem::take(&mut c.linked);
    let mut linked = BTreeMap::new();
    let here = |id: &String, source: &String| {
        // A copy in another finish is a part of its own.
        let Some(o) = c.objects.get(id) else {
            return false;
        };
        s.objects
            .get(source)
            .is_none_or(|from| from.mat == s.objects[id].mat || o.mat != s.objects[id].mat)
    };
    for (id, source) in old.iter().filter(|(id, source)| here(id, source)) {
        let to = if c.objects.contains_key(source) {
            source
        } else {
            lead.entry(source.clone()).or_insert_with(|| id.clone())
        };
        if to != id {
            linked.insert(id.clone(), to.clone());
        }
    }
    c.linked = Arc::new(linked);
    Ok(c)
}
/// Sharp enough for anything a player walks up to, in pixels per meter.
const SHARP: f32 = 600.;
/// Parts of one kind of finish, as far as pictures go.
struct Wish {
    mat: Material,
    parts: Vec<(String, Draw)>,
    /// Square meters.
    area: f32,
    /// Pixels the parts show now, repeats counted again.
    pixels: f32,
}
impl Wish {
    fn density(&self) -> f32 {
        (self.pixels / self.area.max(1e-9)).sqrt().min(SHARP)
    }
}
/// One picture set for everything that can share it without getting blurred.
/// Large ground next to small props, and patterns that repeat, stay apart.
fn share_pictures(c: &mut Scene, size: Option<u32>, small: bool) -> Res<Option<u32>> {
    let mut wishes: Vec<Wish> = vec![];
    for (id, d) in c.draws() {
        if see_through(&d.mat) || c.rig.has_pins(&id) || c.linked.contains_key(&id) {
            continue;
        }
        let faces = 0..d.mesh.indices.len() / 3;
        let area: f32 = faces
            .clone()
            .map(|f| d.tri_world(f))
            .map(|[a, b, c]| 0.5 * (b - a).cross(c - a).length())
            .sum();
        let wide = |t: &Arc<Texture>| t.width as f32 * t.height as f32;
        let most = d
            .mat
            .channels()
            .into_iter()
            .flatten()
            .map(wide)
            .fold(0., f32::max);
        let cover: f32 = faces
            .map(|f| d.tri_uvs(f))
            .map(|[a, b, c]| 0.5 * (b - a).perp_dot(c - a).abs())
            .sum();
        let k = wishes
            .iter()
            .position(|w| alike(&w.mat, &d.mat))
            .unwrap_or_else(|| {
                wishes.push(Wish {
                    mat: d.mat.clone(),
                    parts: vec![],
                    area: 0.,
                    pixels: 0.,
                });
                wishes.len() - 1
            });
        wishes[k].area += area;
        wishes[k].pixels += cover * most;
        wishes[k].parts.push((id, d));
    }
    if wishes.len() < 2 {
        return Ok(None);
    }
    let plain = |w: &Wish| w.pixels == 0. && w.mat.textures().next().is_none();
    if wishes.iter().all(plain) {
        return palette(c, wishes).map(Some);
    }
    let most = size.unwrap_or(if small { 1024 } else { 2048 });
    let room = 0.65 * (most * most) as f32;
    wishes.retain(|w| w.density().powi(2) * w.area <= 1.6 * room);
    loop {
        let all: f32 = wishes.iter().map(|w| w.area).sum();
        let shared = (room / all.max(1e-9)).sqrt();
        if wishes.iter().all(|w| w.density() <= 2. * shared) {
            break;
        }
        let k = (0..wishes.len()).max_by(|&a, &b| wishes[a].area.total_cmp(&wishes[b].area));
        wishes.swap_remove(k.unwrap());
    }
    if wishes.len() < 2 {
        return Ok(None);
    }
    let need: f32 = wishes.iter().map(|w| w.area).sum::<f32>()
        * wishes.iter().map(Wish::density).fold(0., f32::max).powi(2);
    let size = size.unwrap_or_else(|| {
        ((need / 0.65).sqrt() as u32)
            .next_power_of_two()
            .clamp(256, most)
    });
    let mut list: Vec<(String, Draw)> = wishes.into_iter().flat_map(|w| w.parts).collect();
    let picked: std::collections::BTreeSet<&String> = list.iter().map(|p| &p.0).collect();
    let copies: Vec<_> = c
        .draws()
        .into_iter()
        .filter(|(id, _)| {
            c.linked
                .get(id)
                .is_some_and(|source| picked.contains(source))
        })
        .collect();
    list.extend(copies);
    list.sort_by(|a, b| a.0.cmp(&b.0));
    coat::canvas::Canvas::of(c, list, Some(size))?.store(c, "ship")?;
    Ok(Some(size))
}
/// Plain colors need no unwrapping: each gets a swatch in one tiny picture.
fn palette(c: &mut Scene, wishes: Vec<Wish>) -> Res<u32> {
    const CELL: u32 = 8;
    let side = ((wishes.len() as f32).sqrt().ceil() as u32)
        .next_power_of_two()
        .max(4);
    let size = side * CELL;
    let strength = wishes
        .iter()
        .filter_map(|w| w.mat.finish.as_ref())
        .filter(|f| f.emission != [0.; 3])
        .map(|f| f.strength)
        .fold(0f32, f32::max);
    let paint = |pick: &dyn Fn(&Material) -> [u8; 3]| {
        let mut t = Texture {
            width: size,
            height: size,
            rgb: vec![0; (size * size * 3) as usize],
        };
        for (i, p) in t.rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let (x, y) = (i as u32 % size / CELL, i as u32 / size / CELL);
            // Cells nobody uses repeat the first.
            let k = (y * side + x) as usize;
            *p = pick(&wishes.get(k).unwrap_or(&wishes[0]).mat);
        }
        t
    };
    let gray = |pick: &dyn Fn(&Material) -> f32| {
        let first = pick(&wishes[0].mat);
        if wishes.iter().all(|w| (pick(&w.mat) - first).abs() < 0.004) {
            return (None, first);
        }
        let mut t = paint(&|m| [(pick(m) * 255.).round() as u8; 3]);
        t.compact_red();
        (Some(Arc::new(t)), 1.)
    };
    let (rough_map, roughness) = gray(&|m| m.roughness);
    let (metal_map, metallic) = gray(&|m| m.metallic);
    let finish = (strength > 0.).then(|| {
        let glow = |m: &Material| {
            m.finish.as_ref().map_or([0; 3], |f| {
                crate::atlas::srgb(Vec3::from(f.emission) * (f.strength / strength))
            })
        };
        Arc::new(crate::Finish {
            emission: [1.; 3],
            strength,
            emitter: Some(Arc::new(paint(&glow))),
            ..Default::default()
        })
    });
    let mat = Material {
        name: None,
        color: [1.; 3],
        texture: Some(Arc::new(paint(&|m| crate::atlas::srgb(m.color.into())))),
        roughness,
        metallic,
        maps: crate::SurfaceMaps {
            roughness: rough_map,
            metallic: metal_map,
            ..Default::default()
        },
        finish,
        ..Default::default()
    };
    let key = c.alloc_generated("ship", mat)?;
    let mut made = HashMap::<String, Arc<Mesh>>::new();
    for (k, w) in wishes.iter().enumerate() {
        let cell = Vec2::new((k as u32 % side) as f32, (k as u32 / side) as f32);
        for (id, d) in &w.parts {
            let mut m = Mesh::clone(&d.mesh);
            let (lo, hi) = d.mesh.bounds(None).unwrap_or_default();
            let size3 = (hi - lo).max(Vec3::splat(1e-6));
            // Askew inside the swatch, so that no face has an empty layout.
            for (uv, p) in m.uvs.iter_mut().zip(&m.positions) {
                let q = (Vec3::from(*p) - lo) / size3 - 0.5;
                let at = Vec2::new(
                    q.dot(Vec3::new(0.61, 0.23, 0.16)),
                    q.dot(Vec3::new(-0.19, 0.37, 0.44)),
                );
                *uv = ((cell + 0.5 + 0.5 * at) / side as f32).into();
            }
            made.insert(id.clone(), Arc::new(m));
        }
    }
    let linked = c.linked.clone();
    for (id, o) in Arc::make_mut(&mut c.objects) {
        if let Some(m) = made.get(linked.get(id).unwrap_or(id)) {
            o.mesh = m.clone();
            o.mat = key.clone();
        }
    }
    Ok(size)
}
/// Append a placed mesh in the space of the asset.
fn append(out: &mut Mesh, d: &Draw) {
    let first = out.positions.len() as u32;
    let turn = d.normal_matrix();
    let at = |p: &[f32; 3]| -> [f32; 3] { d.matrix.transform_point3((*p).into()).into() };
    out.positions.extend(d.mesh.positions.iter().map(at));
    let bend = |n: &[f32; 3]| -> [f32; 3] { (turn * Vec3::from(*n)).normalize_or(Vec3::Z).into() };
    out.normals.extend(d.mesh.normals.iter().map(bend));
    out.uvs.extend(&d.mesh.uvs);
    let flip = d.matrix.determinant() < 0.;
    for t in d.mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| i + first);
        out.indices.extend(if flip { [a, c, b] } else { [a, b, c] });
    }
}
/// Joined parts per finish, no mesh above the limit.
fn join(c: &Scene, plan: &Plan) -> Vec<Piece> {
    // Many copies of a heavy mesh cost less when they share it, light ones
    // when they are joined.
    let mut uses = BTreeMap::<&String, usize>::new();
    for source in c.linked.values() {
        *uses.entry(source).or_insert(1) += 1;
    }
    uses.retain(|id, n| {
        !plan.merge || c.objects[*id].tris() >= 300 && *n * c.objects[*id].tris() > 2000
    });
    let copied: std::collections::BTreeSet<&String> = c
        .linked
        .iter()
        .filter(|(_, source)| uses.contains_key(source))
        .flat_map(|(a, b)| [a, b])
        .collect();
    struct Group {
        draw: Draw,
        mesh: Mesh,
        weights: Option<Weights>,
        parts: usize,
        name: String,
    }
    let mut groups: Vec<Group> = vec![];
    let mut out: Vec<Piece> = vec![];
    for (id, d) in c.draws() {
        let bound = c.rig.is_bound(&id);
        let flags = c.rig.deformation_flags(&id);
        let own = bound && (flags.1 || flags.2);
        if own || copied.contains(&id) || !plan.merge && !bound {
            let skin = if own { Skin::Own } else { Skin::None };
            out.push(Piece {
                name: id,
                draw: d,
                skin,
            });
            continue;
        }
        let weights = c.rig.surface_weights(&id, &d);
        let n = d.mesh.indices.len();
        let k = groups.iter().position(|g| {
            plan.merge
                && g.weights.is_some() == weights.is_some()
                && alike(&g.draw.mat, &d.mat)
                && (g.mesh.indices.len() + n) / 3 <= plan.limit
        });
        let g = match k {
            Some(k) => &mut groups[k],
            None => {
                groups.push(Group {
                    draw: d.clone(),
                    mesh: Mesh::default(),
                    weights: weights.as_ref().map(|_| vec![]),
                    parts: 0,
                    name: id,
                });
                groups.last_mut().unwrap()
            }
        };
        let first = g.mesh.positions.len();
        append(&mut g.mesh, &d);
        if let (Some(all), Some(w)) = (&mut g.weights, weights) {
            // Two parts may touch in one point yet follow different bones.
            let taken: std::collections::HashSet<[u32; 3]> = g.mesh.positions[..first]
                .iter()
                .map(|p| crate::surface::key(*p))
                .collect();
            for _ in 0..4 {
                let new = &mut g.mesh.positions[first..];
                if !new.iter().any(|p| taken.contains(&crate::surface::key(*p))) {
                    break;
                }
                new.iter_mut().for_each(|p| p[0] += 1.7e-5);
            }
            all.extend(w);
        }
        g.parts += 1;
    }
    for g in groups {
        let draw = Draw {
            mesh: Arc::new(g.mesh),
            matrix: glam::Mat4::IDENTITY,
            mat: g.draw.mat,
        };
        out.push(Piece {
            name: if g.parts > 1 { String::new() } else { g.name },
            draw,
            skin: g.weights.map_or(Skin::None, |w| Skin::Weights(Arc::new(w))),
        });
    }
    // The main mesh carries the name of the asset.
    let weight = |p: &Piece| {
        let m = &p.draw.mesh;
        let area: f32 = (0..m.indices.len() / 3)
            .map(|f| p.draw.tri_world(f))
            .map(|[a, b, c]| (b - a).cross(c - a).length())
            .sum();
        if see_through(&p.draw.mat) {
            -1. / area.max(1e-9)
        } else {
            area
        }
    };
    out.sort_by_cached_key(|p| std::cmp::Reverse((weight(p) * 1e3) as i64));
    if plan.merge {
        let mut k = 0;
        for p in &mut out {
            if !copied.contains(&p.name) && !matches!(p.skin, Skin::Own) {
                k += 1;
                p.name = match k {
                    1 => plan.name.to_owned(),
                    _ => format!("{}_{k}", plan.name),
                };
            }
        }
    }
    out
}
/// Finishes named after the asset, so that pictures and files agree.
fn name_materials(pieces: &mut [Piece], name: &str) -> Vec<Material> {
    let mut known: Vec<(Material, Material)> = vec![];
    for p in pieces {
        let old = p.draw.mat.clone();
        let k = known
            .iter()
            .position(|(a, _)| alike(a, &old))
            .unwrap_or_else(|| {
                let label = match known.len() {
                    0 => name.to_owned(),
                    _ if see_through(&old) => {
                        // Holes with hard edges are leaves, nets and fences.
                        let holed = |m: &Material| m.finish.as_ref().is_some_and(|f| f.holed());
                        let kind = if holed(&old) { "cutout" } else { "glass" };
                        let same = |m: &&(Material, Material)| {
                            see_through(&m.0) && holed(&m.0) == holed(&old)
                        };
                        match known.iter().filter(same).count() {
                            0 => format!("{name}_{kind}"),
                            k => format!("{name}_{kind}{}", k + 1),
                        }
                    }
                    k => format!("{name}_{}", k + 1),
                };
                let mut new = old.clone();
                new.name = Some(Arc::from(label));
                known.push((old, new));
                known.len() - 1
            });
        p.draw.mat = known[k].1.clone();
    }
    known.into_iter().map(|k| k.1).collect()
}
/// Bone weights for a coarser copy, read off the surface it came from.
fn carry(from: &Draw, weights: &Weights, to: &Mesh) -> Weights {
    let known: HashMap<[u32; 3], usize> = from
        .mesh
        .positions
        .iter()
        .enumerate()
        .map(|(i, p)| (crate::surface::key(*p), i))
        .collect();
    let plain = Draw {
        matrix: glam::Mat4::IDENTITY,
        ..from.clone()
    };
    let tree = crate::rays::Tree::new(std::slice::from_ref(&plain)).ok();
    let one = |p: &[f32; 3]| {
        if let Some(&i) = known.get(&crate::surface::key(*p)) {
            return weights[i];
        }
        let near = tree
            .as_ref()
            .and_then(|t| t.nearest((*p).into(), None, f32::INFINITY));
        let Some(near) = near else {
            return weights[0];
        };
        let ids = from.mesh.indices.as_chunks::<3>().0[near.face];
        let mut sum: Vec<(u8, f32)> = vec![];
        for (i, share) in ids.iter().zip(near.weights.to_array()) {
            let (bones, values) = weights[*i as usize];
            for (b, v) in bones.into_iter().zip(values).filter(|w| w.1 * share > 0.) {
                match sum.iter_mut().find(|s| s.0 == b) {
                    Some(s) => s.1 += v * share,
                    None => sum.push((b, v * share)),
                }
            }
        }
        sum.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        sum.truncate(4);
        let all: f32 = sum.iter().map(|s| s.1).sum();
        let mut out = ([0; 4], [0.; 4]);
        for (k, (b, v)) in sum.into_iter().enumerate() {
            out.0[k] = b;
            out.1[k] = v / all;
        }
        out
    };
    to.positions.par_iter().map(one).collect()
}
fn levels(pieces: &[Piece], share: f32) -> Vec<Piece> {
    let mut order: Vec<&Arc<Mesh>> = vec![];
    for p in pieces.iter().filter(|p| !matches!(p.skin, Skin::Own)) {
        if !order.iter().any(|o| Arc::ptr_eq(o, &p.draw.mesh)) {
            order.push(&p.draw.mesh);
        }
    }
    let done: Vec<Arc<Mesh>> = order.par_iter().map(|m| level::coarser(m, share)).collect();
    let made: HashMap<*const Mesh, Arc<Mesh>> =
        order.iter().map(|o| Arc::as_ptr(o)).zip(done).collect();
    pieces
        .iter()
        .map(|p| {
            let mut p = p.clone();
            if let Some(m) = made.get(&Arc::as_ptr(&p.draw.mesh)) {
                if let Skin::Weights(w) = &p.skin {
                    p.skin = Skin::Weights(Arc::new(carry(&p.draw, w, m)));
                }
                p.draw.mesh = m.clone();
            }
            p
        })
        .collect()
}
fn triangles(pieces: &[Piece]) -> usize {
    pieces.iter().map(|p| p.draw.mesh.indices.len() / 3).sum()
}
fn glb(c: &Scene, pieces: &[Piece], clip: Option<&str>) -> Res<Vec<u8>> {
    let items: Vec<(String, Draw)> = pieces
        .iter()
        .map(|p| (p.name.clone(), p.draw.clone()))
        .collect();
    if pieces.iter().all(|p| matches!(p.skin, Skin::None)) {
        return exchange::glb(&items);
    }
    let mut rig = c.rig.clone();
    for id in c.objects.keys() {
        let own = |p: &Piece| p.name == *id && matches!(p.skin, Skin::Own);
        if !pieces.iter().any(own) {
            rig.forget(id);
        }
    }
    for p in pieces {
        if let Skin::Weights(w) = &p.skin {
            rig.set_surface_weights(&p.name, &p.draw, w)?;
        }
    }
    let names: Vec<String> = items.iter().map(|i| i.0.clone()).collect();
    rig.glb(&items, &names, clip)
}
/// Pictures at half the size, `times` over, for a model seen from far away.
fn shrink(m: &Material, times: usize) -> Material {
    let half = |t: &Arc<Texture>| {
        let mut t = Texture::clone(t);
        for _ in 0..times {
            let (w, h) = (t.width as usize, t.height as usize);
            if w < 128 || h < 128 || w % 2 + h % 2 > 0 {
                break;
            }
            let step = t.rgb.len() / (w * h);
            let old = std::mem::take(&mut t.rgb);
            t.rgb = (0..w * h / 4 * step)
                .into_par_iter()
                .map(|i| {
                    let (k, x, y) = (i % step, i / step % (w / 2), i / step / (w / 2));
                    let at = (y * 2 * w + x * 2) * step + k;
                    let four = [at, at + step, at + w * step, at + (w + 1) * step];
                    (four.iter().map(|&i| u32::from(old[i])).sum::<u32>() / 4) as u8
                })
                .collect();
            (t.width, t.height) = (t.width / 2, t.height / 2);
        }
        Arc::new(t)
    };
    let mut m = m.clone();
    m.texture = m.texture.as_ref().map(half);
    m.maps.normal = m.maps.normal.as_ref().map(half);
    m.maps.roughness = m.maps.roughness.as_ref().map(half);
    m.maps.metallic = m.maps.metallic.as_ref().map(half);
    m
}
/// Swap every finish for its changed copy.
fn redress(pieces: &[Piece], from: &[Material], to: &[Material]) -> Vec<Piece> {
    let mut out = pieces.to_vec();
    for p in &mut out {
        if let Some(k) = from.iter().position(|m| m.name == p.draw.mat.name) {
            p.draw.mat = to[k].clone();
        }
    }
    out
}
/// The engines that read normal maps the other way up.
fn turn_green(m: &Material) -> Material {
    let mut m = m.clone();
    if let Some(t) = &m.maps.normal {
        let mut t = Texture::clone(t);
        t.rgb
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .for_each(|p| p[1] = 255 - p[1]);
        m.maps.normal = Some(Arc::new(t));
    }
    m
}
fn pictures(m: &Material, engine: Engine) -> Res<Vec<(String, Vec<u8>)>> {
    let name = m.name.as_deref().unwrap_or("material");
    let mut out = vec![];
    let mut rgb = |tail: &str, t: &Texture| -> Res<()> {
        out.push((
            format!("{name}_{tail}.png"),
            media::encode_rgb_png(t.width, t.height, &t.rgb, false)?,
        ));
        Ok(())
    };
    if let Some(t) = &m.texture {
        rgb("color", t)?;
    }
    if let Some(t) = &m.maps.normal {
        rgb("normal", t)?;
    }
    if let Some(t) = m.finish.as_ref().and_then(|f| f.emitter.as_ref()) {
        rgb("glow", t)?;
    }
    let (rough, metal) = (&m.maps.roughness, &m.maps.metallic);
    let Some(shape) = rough.as_ref().or(metal.as_ref()) else {
        return Ok(out);
    };
    let (w, h) = (shape.width, shape.height);
    let read = |t: &Option<Arc<Texture>>, flat: f32| -> Vec<u8> {
        match t {
            Some(t) if (t.width, t.height) == (w, h) => {
                let step = if t.is_grayscale() { 1 } else { 3 };
                t.rgb.iter().step_by(step).copied().collect()
            }
            _ => vec![(flat * 255.).round() as u8; (w * h) as usize],
        }
    };
    let (rough, metal) = (read(rough, m.roughness), read(metal, m.metallic));
    match engine {
        Engine::Unity => {
            let data: Vec<u8> = metal
                .iter()
                .zip(&rough)
                .flat_map(|(m, r)| [*m, *m, *m, 255 - r])
                .collect();
            let png = media::encode_rgba_png(w, h, &data, false)?;
            out.push((format!("{name}_metallic_smoothness.png"), png));
        }
        Engine::Unreal => {
            let data: Vec<u8> = metal
                .iter()
                .zip(&rough)
                .flat_map(|(m, r)| [255, *r, *m])
                .collect();
            let png = media::encode_rgb_png(w, h, &data, false)?;
            out.push((format!("{name}_orm.png"), png));
        }
        _ => {
            for (tail, data) in [("roughness", &rough), ("metallic", &metal)] {
                let png = media::encode_gray_png(w, h, data, false)?;
                out.push((format!("{name}_{tail}.png"), png));
            }
        }
    }
    Ok(out)
}
/// What stays of leaves and nets for physics: the faces without a hole, such
/// as the trunk of a tree.
fn solid(d: &Draw) -> Option<Arc<Mesh>> {
    if !d.holed() {
        return (!see_through(&d.mat)).then(|| d.mesh.clone());
    }
    const AT: [[f32; 2]; 7] = [
        [0.34, 0.33],
        [0.9, 0.05],
        [0.05, 0.9],
        [0.05, 0.05],
        [0.48, 0.48],
        [0.48, 0.04],
        [0.04, 0.48],
    ];
    let whole = |f: usize| AT.iter().all(|&[a, b]| d.there(f, a, b, 1. - a - b));
    let faces = d.mesh.indices.as_chunks::<3>().0;
    let kept = faces.iter().enumerate().filter(|(f, _)| whole(*f));
    let indices: Vec<u32> = kept.flat_map(|(_, t)| *t).collect();
    // Blades of grass have a few such faces by chance.
    (indices.len() > 60).then(|| {
        Arc::new(Mesh {
            indices,
            ..Mesh::clone(&d.mesh)
        })
    })
}
/// Physics shapes as pieces, and whether they are convex.
fn physics(pieces: &[Piece], plan: &Plan) -> Vec<(Piece, bool)> {
    let blank = Material {
        name: Some(Arc::from("collision")),
        ..Default::default()
    };
    let main = &pieces[0].name;
    let jobs: Vec<(&Piece, Draw, usize)> = pieces
        .iter()
        .filter(|p| matches!(p.skin, Skin::None))
        .filter_map(|p| {
            let mesh = solid(&p.draw)?;
            let copies = pieces
                .iter()
                .filter(|q| Arc::ptr_eq(&q.draw.mesh, &p.draw.mesh));
            let draw = Draw {
                mesh,
                ..p.draw.clone()
            };
            Some((p, draw, copies.count()))
        })
        .collect();
    let made: Vec<(String, bool, Mesh)> = jobs
        .par_iter()
        .flat_map_iter(|(p, draw, copies)| {
            let ground = collide::is_ground(&draw.mesh, draw.matrix);
            let kind = match plan.collision {
                Collision::Auto if ground => Collision::Mesh,
                Collision::Auto => Collision::Hull,
                k => k,
            };
            let most = if *copies > 1 {
                plan.hulls.min(2)
            } else if draw.holed() {
                plan.hulls.min(4)
            } else {
                plan.hulls
            };
            let list: Vec<(bool, Mesh)> = match kind {
                Collision::Mesh => {
                    let n = draw.mesh.indices.len() / 3;
                    let mut m = Mesh::default();
                    let mesh = level::coarser(&draw.mesh, (3000. / n as f32).min(1.));
                    append(
                        &mut m,
                        &Draw {
                            mesh,
                            ..draw.clone()
                        },
                    );
                    vec![(false, m)]
                }
                Collision::Box => collide::boxed(&draw.mesh, draw.matrix, draw.holed())
                    .into_iter()
                    .map(|h| (true, h.mesh()))
                    .collect(),
                _ => collide::hulls(&draw.mesh, draw.matrix, most, draw.holed())
                    .iter()
                    .map(|h| (true, h.mesh()))
                    .collect(),
            };
            let owner = if *copies > 1 { &p.name } else { main };
            list.into_iter()
                .map(move |(convex, m)| (owner.clone(), convex, m))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut count = HashMap::<String, usize>::new();
    made.into_iter()
        .map(|(owner, convex, mesh)| {
            let k = count.entry(owner.clone()).or_default();
            *k += 1;
            let name = match (plan.engine, convex) {
                (Engine::Unreal, _) => format!("UCX_{owner}_{k:02}"),
                (Engine::Godot, true) => format!("{owner}_{k}-convcolonly"),
                (Engine::Godot, false) => format!("{owner}_{k}-colonly"),
                _ => format!("{owner}_collision_{k}"),
            };
            let draw = Draw {
                mesh: Arc::new(mesh),
                matrix: glam::Mat4::IDENTITY,
                mat: blank.clone(),
            };
            let skin = Skin::None;
            (Piece { name, draw, skin }, convex)
        })
        .collect()
}
struct Facts {
    levels: Vec<usize>,
    hulls: usize,
    sheets: usize,
    rigged: bool,
    materials: usize,
    clips: usize,
}
fn notes(plan: &Plan, f: &Facts, files: &[String]) -> String {
    let name = plan.name;
    let mut lines = vec![
        format!("{name}, made with JoltCAD"),
        String::new(),
        "Meters, up is up, the front faces the viewer. Files:".into(),
    ];
    lines.extend(files.iter().map(|f| format!("  {f}")));
    lines.push(String::new());
    lines.push(format!(
        "Triangles per detail level: {}. Materials: {}. Collision shapes: {}.{}",
        f.levels
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(" / "),
        f.materials,
        f.hulls + f.sheets,
        if f.rigged {
            format!(" Skeleton with {} clips.", f.clips)
        } else {
            String::new()
        }
    ));
    lines.push(String::new());
    let steps: &[&str] = match plan.engine {
        Engine::Unity => &[
            "Unity: drop the folder into Assets.",
            "1. The model holds its detail levels as _LOD0, _LOD1, .. and Unity makes the LOD Group itself.",
            "2. Material: color goes to Base Map, normal to Normal Map (texture type Normal map), metallic_smoothness to Metallic Map with smoothness from its alpha.",
            "3. Collision: put a Mesh Collider with Convex on for each mesh of the _collision file, and leave their renderers out. A ground sheet takes a Mesh Collider without Convex.",
        ],
        Engine::Unreal => &[
            "Unreal: import the main file. Shapes named UCX_ become its simple collision.",
            "1. Detail levels: open the Static Mesh, LOD Import, and choose the _LOD1 and _LOD2 files.",
            "2. Material: color to Base Color, orm: G to Roughness and B to Metallic (sRGB off), normal to Normal. The normal map is already turned the way Unreal reads it.",
            "3. A ground sheet has no convex shape: set Collision Complexity to Use Complex Collision As Simple.",
        ],
        Engine::Godot => &[
            "Godot: drop the .glb into the project. Nodes ending in -convcolonly and -colonly turn into collision shapes.",
            "Godot makes its own detail levels on import.",
        ],
        Engine::Roblox => &[
            "Roblox: File, Import 3D, choose the .glb. Use Meters as the unit. Every mesh stays under 20,000 triangles.",
            "Collision: set CollisionFidelity on the MeshPart. Detail levels: RenderFidelity Automatic.",
        ],
        _ => &[
            "The .glb suits web viewers, Godot and Roblox, the .fbx Unity, Unreal, Maya and 3ds Max. Both hold the same asset.",
            "_LOD1 and _LOD2 are the same asset with fewer triangles. _collision holds simple convex shapes for physics.",
        ],
    };
    lines.extend(steps.iter().map(|s| (*s).to_owned()));
    lines.join("\n") + "\n"
}

pub(super) fn query(_: &Scene, _: &[&str]) -> Res<Option<String>> {
    Ok(None)
}
pub(super) fn edit(_: &mut Scene, _: &[&str], _: &Path) -> Res<bool> {
    Ok(false)
}
/// A map in two files: the meshes, and the model that sets them up.
fn place(s: &Scene, c: Scene, plan: &Plan, to: &Path, before: &str) -> Res<String> {
    let name = plan.name;
    let want = map::Wanted {
        limit: plan.limit,
        spawn: plan.spawn,
    };
    let made = map::make(s, c, name, &want)?;
    let f = &made.facts;
    let kilo = |n: usize| match n {
        0..10_000 => n.to_string(),
        _ => format!("{}k", n / 1000),
    };
    let mut told = format!(
        "{} things from {} meshes with {} materials, {} triangles stored, {} shown. Collision: {} blocks",
        f.things,
        f.meshes,
        f.materials,
        kilo(f.triangles),
        kilo(f.drawn),
        f.blocks,
    );
    if f.floor > 0 {
        told += &format!(
            " and a floor of {} triangles, {:.0} cm below the ground, {:.0} cm at the worst places",
            f.floor,
            f.sink[0] * 100.,
            f.sink[1] * 100.
        );
    }
    if let Some(p) = f.spawn {
        told += &format!(". Spawn at {:.1},{:.1}", p.x, p.y);
    }
    for (n, what) in [(f.doors, "doors that open"), (f.lights, "lamps")] {
        if n > 0 {
            told += &format!(", {n} {what}");
        }
    }
    for n in &f.notes {
        told += &format!(". {n}");
    }
    let readme = format!(
        "{name}, a map made with JoltCAD\n\n{told}.\n\nIn Roblox Studio, in edit mode:\n\
        1. File, Import 3D, {name}.glb. Leave Merge Meshes off. It lands as a row of single meshes, that is right.\n\
        2. Right-click Workspace, Insert from File, {name}.rbxmx.\n\
        3. View, Command Bar:  require(workspace.{name}Map)()\n\n\
        That sets every copy in its place, with collision, an invisible spawn, invisible walls around the map,\n\
        water to swim in, lamps, and doors that open. One undo takes it back. Every house and tree is a Model of its\n\
        own that can be moved. The meshes are kept in ServerStorage as {name}_Kit.\n\
        After a new export: import again, insert the new .rbxmx, run the line again. The old map moves to ServerStorage.\n"
    );
    delivery::bundle(to, |out| {
        out.put(&format!("{name}.glb"), &made.glb)?;
        out.put(&format!("{name}.rbxmx"), &made.model)?;
        out.put("README.txt", readme.as_bytes())?;
        Ok(format!(
            "ready: {before} became a map. {told}. Files: {name}.glb ({:.1} MB) {name}.rbxmx, steps in README.txt",
            made.glb.len() as f64 / 1e6
        ))
    })
}
pub(super) fn write(s: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    let ["ship", folder, rest @ ..] = fields else {
        return Err(HELP.into());
    };
    let (selector, rest) = match rest {
        [first, more @ ..] if !first.contains('=') => (*first, more),
        _ => ("*", rest),
    };
    let plan = Plan::read(folder, rest)?;
    let mut c = flatten(s, selector)?;
    let before = {
        let draws = c.draws();
        let mut kinds: Vec<&Material> = vec![];
        for (_, d) in &draws {
            if !kinds.iter().any(|k| alike(k, &d.mat)) {
                kinds.push(&d.mat);
            }
        }
        format!("{} parts with {} materials", draws.len(), kinds.len())
    };
    let whole = plan.engine == Engine::Roblox
        && c.rig.is_empty()
        && plan.map.unwrap_or_else(|| map::fits(&c));
    if whole {
        return place(s, c, &plan, &dir.join(folder), &before);
    }
    if plan.spawn.is_some() {
        return Err("spawn= is for maps with engine=roblox".into());
    }
    crate::operation::stage("pictures");
    let sheet = match plan.atlas {
        Some(size) => {
            let small = matches!(plan.engine, Engine::Roblox | Engine::Web);
            share_pictures(&mut c, size, small)?
        }
        None => None,
    };
    crate::operation::stage("meshes");
    crate::operation::checkpoint()?;
    let mut pieces = join(&c, &plan);
    let rigged = pieces.iter().any(|p| !matches!(p.skin, Skin::None));
    let (lo, hi) = pieces
        .iter()
        .filter_map(|p| p.draw.world_bounds())
        .fold((Vec3::MAX, Vec3::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let foot = ((lo + hi) * 0.5).with_z(lo.z);
    if plan.base {
        if rigged {
            return Err("pivot=base is for parts without a skeleton".into());
        }
        for p in &mut pieces {
            if plan.merge && p.draw.matrix == glam::Mat4::IDENTITY {
                let mesh = Arc::make_mut(&mut p.draw.mesh);
                mesh.positions
                    .iter_mut()
                    .for_each(|q| *q = (Vec3::from(*q) - foot).into());
            } else {
                p.draw.matrix = glam::Mat4::from_translation(-foot) * p.draw.matrix;
            }
        }
    }
    // A single part can still be too heavy.
    let mut cut = 0;
    for p in &mut pieces {
        let n = p.draw.mesh.indices.len() / 3;
        if n > plan.limit && matches!(p.skin, Skin::None) {
            p.draw.mesh = level::coarser(&p.draw.mesh, plan.limit as f32 / n as f32);
            cut += 1;
        }
        let n = p.draw.mesh.indices.len() / 3;
        if n > plan.limit {
            return Err(format!(
                "{} has {n} triangles, over limit={}. Reduce it with character or decimate first",
                p.name, plan.limit
            ));
        }
    }
    let materials = name_materials(&mut pieces, plan.name);
    crate::operation::stage("levels");
    let mut steps = vec![pieces];
    for share in &plan.shares[1..] {
        crate::operation::checkpoint()?;
        let next = levels(&steps[0], *share);
        // Little is won below this, and a face or a hand is lost.
        let least = if rigged { 1000 } else { 60 };
        if !plan.exact && triangles(&next) < least {
            break;
        }
        // A level that saves nothing only costs memory.
        if triangles(&next) * 20 < triangles(steps.last().unwrap()) * 19 {
            steps.push(next);
        }
    }
    crate::operation::stage("collision");
    let shapes = if rigged || plan.collision == Collision::None {
        vec![]
    } else {
        physics(&steps[0], &plan)
    };
    let facts = Facts {
        levels: steps.iter().map(|s| triangles(s)).collect(),
        hulls: shapes.iter().filter(|s| s.1).count(),
        sheets: shapes.iter().filter(|s| !s.1).count(),
        rigged,
        materials: materials.len(),
        clips: c.rig.selection(plan.clip)?.len(),
    };
    crate::operation::stage("files");
    // Which pieces go into which file.
    let name = plan.name;
    let mut files: Vec<(String, Vec<Piece>)> = vec![];
    if plan.engine == Engine::Unity && steps.len() > 1 {
        let all = steps.iter().enumerate().flat_map(|(k, list)| {
            list.iter().cloned().map(move |mut p| {
                p.name = format!("{}_LOD{k}", p.name);
                p
            })
        });
        files.push((name.to_owned(), all.collect()));
    } else {
        for (k, list) in steps.into_iter().enumerate() {
            let file = match k {
                0 => name.to_owned(),
                k => format!("{name}_LOD{k}"),
            };
            files.push((file, list));
        }
    }
    let inside = matches!(plan.engine, Engine::Unreal | Engine::Godot);
    // Unreal takes only convex shapes from a file.
    let shapes: Vec<Piece> = shapes
        .into_iter()
        .filter(|s| s.1 || plan.engine != Engine::Unreal)
        .map(|s| s.0)
        .collect();
    if inside {
        files[0].1.extend(shapes);
    } else if !shapes.is_empty() {
        files.push((format!("{name}_collision"), shapes));
    }
    delivery::bundle(&dir.join(folder), |out| {
        let mut list = vec![];
        for (k, (file, pieces)) in files.iter().enumerate() {
            crate::operation::checkpoint()?;
            let clip = plan.clip;
            if plan.glb {
                let bytes = if k == 0 {
                    glb(&c, pieces, clip)?
                } else {
                    let far: Vec<Material> = materials.iter().map(|m| shrink(m, k)).collect();
                    glb(&c, &redress(pieces, &materials, &far), clip)?
                };
                out.put(&format!("{file}.glb"), &bytes)?;
                list.push(format!("{file}.glb"));
            }
            if plan.fbx {
                let bytes = glb(&c, pieces, clip)?;
                let pictures = match plan.engine {
                    Engine::Unity | Engine::Unreal => exchange::fbx::Pictures::Packed,
                    _ => exchange::fbx::Pictures::Beside,
                };
                let bytes = exchange::fbx::from_glb(&bytes, pictures)?;
                out.put(&format!("{file}.fbx"), &bytes)?;
                list.push(format!("{file}.fbx"));
            }
        }
        if plan.fbx {
            for m in &materials {
                let m = if plan.engine == Engine::Unreal {
                    turn_green(m)
                } else {
                    m.clone()
                };
                for (file, png) in pictures(&m, plan.engine)? {
                    out.put(&file, &png)?;
                    list.push(file);
                }
            }
        }
        out.put("README.txt", notes(&plan, &facts, &list).as_bytes())?;
        let mut told = format!(
            "ready: {before} became {} meshes with {} materials, levels {} triangles",
            files[0]
                .1
                .iter()
                .filter(|p| p.draw.mat.name.as_deref() != Some("collision"))
                .count()
                / if plan.engine == Engine::Unity {
                    facts.levels.len()
                } else {
                    1
                },
            facts.materials,
            facts
                .levels
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join("/"),
        );
        if let Some(size) = sheet {
            told += &format!(", one picture set of {size} pixels");
        }
        if facts.hulls + facts.sheets > 0 {
            told += &format!(", {} convex shapes", facts.hulls);
            if facts.sheets > 0 {
                told += &format!(" and {} ground sheet", facts.sheets);
            }
        }
        if rigged {
            told += &format!(
                ", skeleton with {} clips, use the engine's capsules for collision",
                facts.clips
            );
        }
        if cut > 0 {
            told += &format!(", {cut} meshes reduced to limit={}", plan.limit);
        }
        if !c.effects.items.is_empty() {
            told += ", effects left out (Roblox: use studio)";
        }
        if !plan.base && !rigged && (foot.truncate().length() > (hi - lo).truncate().length()) {
            told += &format!(
                ". The origin is {:.1} m away from the asset, pivot=base puts it under it",
                foot.truncate().length()
            );
        }
        Ok(format!("{told}. Files: {}", list.join(" ")))
    })
}
