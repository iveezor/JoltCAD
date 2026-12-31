//! A whole place for Roblox: each house, tree and rock once as a mesh, and a
//! model file that sets every copy, what players bump into, where they start
//! and where the map ends.
use super::solid::{self, Block, Tri};
use super::*;
use crate::parse::M_PER_STUD;
use glam::{Mat4, Quat, vec3};
use serde_json::{Value, json};

const BUILD: &str = include_str!("../../../scripts/MapBuild.luau");
const DOORS: &str = include_str!("../../../scripts/MapDoors.luau");
/// Ground pieces of this many meters, roughly.
const PIECE: f32 = 56.;
/// Pictures of props. Ground may be twice as sharp.
const PICTURE: u32 = 1024;

/// Parts that always stand together, in a frame of their own.
struct Kit {
    name: String,
    members: Vec<(String, Draw)>,
    /// Scene from kit.
    home: Mat4,
    spots: Vec<(String, Mat4)>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Plain,
    /// The leaf of a door, on its hinge.
    Door,
    /// One lump that players bump into as it is.
    Lump(bool),
}
struct Part {
    name: String,
    draw: Draw,
    role: Role,
}
pub(super) struct Facts {
    pub meshes: usize,
    pub things: usize,
    pub triangles: usize,
    pub drawn: usize,
    pub materials: usize,
    pub blocks: usize,
    pub floor: usize,
    pub sink: [f32; 2],
    pub spawn: Option<Vec3>,
    pub doors: usize,
    pub lights: usize,
    pub notes: Vec<String>,
}
pub(super) struct Made {
    pub glb: Vec<u8>,
    pub model: Vec<u8>,
    pub facts: Facts,
}

fn glows(m: &Material) -> bool {
    m.finish
        .as_ref()
        .is_some_and(|f| f.strength > 0. && f.emission != [0.; 3])
}
fn number(v: f32) -> Value {
    let v = (f64::from(v) * 1000.).round() / 1000.;
    if v == v.trunc() {
        json!(v as i64)
    } else {
        json!(v)
    }
}
fn numbers(v: &[f32]) -> Value {
    v.iter().map(|v| number(*v)).collect()
}
fn hex(c: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}
/// Studs with Y up.
fn spot(p: Vec3) -> [f32; 3] {
    (crate::parse::y_up(p) / M_PER_STUD).to_array()
}
fn size(v: Vec3) -> [f32; 3] {
    [v.x / M_PER_STUD, v.z / M_PER_STUD, v.y / M_PER_STUD]
}
fn turn(q: Quat) -> [f32; 4] {
    let q = if q.w < 0. { -q } else { q };
    [q.x, q.z, -q.y, q.w]
}
/// A frame as numbers: place, turn, and scale where there is one.
fn frame(m: Mat4) -> Vec<f32> {
    let (s, q, p) = m.to_scale_rotation_translation();
    let mut out = spot(p).to_vec();
    out.extend(turn(q));
    if (s - Vec3::splat(s.x)).abs().max_element() > 1e-3 {
        out.extend([s.x, s.z, s.y]);
    } else if (s.x - 1.).abs() > 1e-3 {
        out.push(s.x);
    }
    out
}
/// Turned, moved and scaled, but not bent or mirrored.
fn straight(m: Mat4) -> bool {
    let (s, q, p) = m.to_scale_rotation_translation();
    let again = Mat4::from_scale_rotation_translation(s, q, p);
    let far = |a: Mat4, b: Mat4| {
        a.to_cols_array()
            .iter()
            .zip(b.to_cols_array())
            .all(|(a, b)| (a - b).abs() < 2e-3)
    };
    s.min_element() > 1e-4 && far(m, again)
}
fn same(a: Mat4, b: Mat4) -> bool {
    let (a, b) = (a.to_cols_array(), b.to_cols_array());
    (0..16).all(|k| (a[k] - b[k]).abs() < if k < 12 { 2e-3 } else { 1e-2 })
}
/// `homes.3.wall` and `hut.wall` belong to `homes.3` and `hut`.
fn stems<'a>(copy: &'a str, source: &'a str) -> (&'a str, &'a str) {
    let (mut a, mut b) = (copy, source);
    while let (Some((x, p)), Some((y, q))) = (a.rsplit_once('.'), b.rsplit_once('.')) {
        if p != q {
            break;
        }
        (a, b) = (x, y);
    }
    (a, b)
}
/// What belongs together and where it stands again.
fn sort(c: &Scene) -> (Vec<Kit>, Vec<(String, Draw)>) {
    let all: BTreeMap<String, Draw> = c.draws().into_iter().collect();
    let under = |stem: &str| -> Vec<String> {
        let dot = format!("{stem}.");
        let own = all.contains_key(stem).then(|| stem.to_owned());
        own.into_iter()
            .chain(
                all.range(dot.clone()..)
                    .map(|p| p.0)
                    .take_while(|k| k.starts_with(&dot))
                    .cloned(),
            )
            .collect()
    };
    let mut pairs = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    for (id, source) in c.linked.iter() {
        let (a, b) = stems(id, source);
        *pairs.entry(a).or_default().entry(b).or_default() += 1;
    }
    let mut taken = std::collections::HashSet::<String>::new();
    let mut kits = BTreeMap::<(String, Vec<String>), Vec<(String, Mat4)>>::new();
    for (a, sources) in pairs {
        let b = sources.iter().max_by_key(|s| s.1).unwrap().0;
        let mut found: Vec<(String, String, Mat4)> = vec![];
        for id in under(a) {
            let tail = id[a.len()..].to_owned();
            let from = format!("{b}{tail}");
            let (Some(x), Some(y)) = (all.get(&id), all.get(&from)) else {
                continue;
            };
            if taken.contains(&id) || !Arc::ptr_eq(&x.mesh, &y.mesh) || !alike(&x.mat, &y.mat) {
                continue;
            }
            let t = x.matrix * y.matrix.inverse();
            if t.is_finite() && straight(t) {
                found.push((id, tail, t));
            }
        }
        let count = |t: &Mat4| found.iter().filter(|f| same(f.2, *t)).count();
        let Some(t) = found.iter().map(|f| f.2).max_by_key(count) else {
            continue;
        };
        found.retain(|f| same(f.2, t));
        taken.extend(found.iter().map(|f| f.0.clone()));
        let tails = found.into_iter().map(|f| f.1).collect();
        kits.entry((b.to_string(), tails))
            .or_default()
            .push((a.to_owned(), t));
    }
    let mut out = vec![];
    // The parts that were copied stand at the first place, once.
    for ((stem, tails), mut spots) in kits {
        let ids: Vec<String> = tails.iter().map(|t| format!("{stem}{t}")).collect();
        let members: Vec<_> = ids.iter().map(|id| (id.clone(), all[id].clone())).collect();
        if ids.iter().all(|id| !taken.contains(id)) {
            taken.extend(ids);
            spots.insert(0, (stem.clone(), Mat4::IDENTITY));
        }
        out.push((stem, members, spots));
    }
    let mut ground = vec![];
    let mut rest = BTreeMap::<String, Vec<(String, Draw)>>::new();
    for (id, d) in &all {
        if taken.contains(id) {
            continue;
        }
        let wide = d
            .world_bounds()
            .is_some_and(|(a, b)| (b - a).truncate().min_element() > 8.);
        if id.ends_with(".water") || wide && collide::is_ground(&d.mesh, d.matrix) {
            ground.push((id.clone(), d.clone()));
        } else {
            let stem = id.split('.').next().unwrap().to_owned();
            rest.entry(stem).or_default().push((id.clone(), d.clone()));
        }
    }
    for (stem, members) in rest {
        out.push((stem.clone(), members, vec![(stem, Mat4::IDENTITY)]));
    }
    let kits = out.into_iter().map(|(name, members, spots)| {
        let home = home(&members, &spots);
        let spots = spots.into_iter().map(|(n, t)| (n, t * home)).collect();
        Kit {
            name,
            members,
            home,
            spots,
        }
    });
    (kits.collect(), ground)
}
/// The middle of the base, turned the way the largest part is.
fn home(members: &[(String, Draw)], spots: &[(String, Mat4)]) -> Mat4 {
    let lead = members.iter().max_by(|a, b| {
        let big = |d: &Draw| {
            d.world_bounds()
                .map_or(0., |(a, b)| (b - a).element_product())
        };
        big(&a.1).total_cmp(&big(&b.1))
    });
    let x = lead
        .unwrap()
        .1
        .matrix
        .x_axis
        .truncate()
        .normalize_or(Vec3::X);
    let even = spots.iter().all(|(_, t)| {
        let s = t.to_scale_rotation_translation().0;
        (s - Vec3::splat(s.x)).abs().max_element() < 1e-3
    });
    let quarter = std::f32::consts::FRAC_PI_2;
    let mut yaw = if even && x.z.abs() < 0.02 {
        x.y.atan2(x.x)
    } else {
        0.
    };
    yaw -= (yaw / quarter).round() * quarter;
    if yaw.abs() < 1e-4 {
        yaw = 0.;
    }
    let turn = Quat::from_rotation_z(yaw);
    let back = Mat4::from_quat(turn.inverse());
    let (lo, hi) = members
        .iter()
        .filter_map(|(_, d)| d.mesh.bounds(Some(back * d.matrix)))
        .fold((Vec3::MAX, Vec3::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let foot = (0.5 * (lo + hi)).with_z(lo.z);
    Mat4::from_rotation_translation(turn, turn * foot)
}
fn soup(d: &Draw, back: Mat4) -> Vec<Tri> {
    let m = back * d.matrix;
    let flip = m.determinant() < 0.;
    let p: Vec<Vec3> = d
        .mesh
        .positions
        .iter()
        .map(|p| m.transform_point3((*p).into()))
        .collect();
    let faces = d.mesh.indices.as_chunks::<3>().0;
    faces
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| p[i as usize]);
            if flip { [a, c, b] } else { [a, b, c] }
        })
        .collect()
}
fn segment(id: &str, word: &str) -> bool {
    id.split('.').any(|s| s == word)
}
/// What stops a player, in the frame of the kit.
fn firm(s: &Scene, kit: &Kit) -> (Vec<Block>, Option<Role>) {
    let back = kit.home.inverse();
    let (lo, hi) = kit
        .members
        .iter()
        .filter_map(|(_, d)| d.mesh.bounds(Some(back * d.matrix)))
        .fold((Vec3::MAX, Vec3::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let grows = |(id, d): &(String, Draw)| {
        d.holed() || s.objects.contains_key(id) && intake::exempt(s, id)[1]
    };
    if kit.members.iter().any(grows) {
        // Grass and bushes let everyone through, trees have a trunk.
        if hi.z - lo.z < 1.6 {
            return (vec![], None);
        }
        let stems = kit.members.iter().filter_map(|(_, d)| {
            let mesh = solid(d)?;
            let d = Draw { mesh, ..d.clone() };
            Some(solid::stem(&soup(&d, back)))
        });
        let low = |b: &Block| b.center.z - 0.5 * b.size.max_element() < lo.z + 0.3 * (hi.z - lo.z);
        return (stems.flatten().filter(low).collect(), None);
    }
    if let [(id, d)] = &kit.members[..]
        && !see_through(&d.mat)
        && !hardware(s, id)
    {
        let t = soup(d, back);
        if (hi - lo).max_element() < 0.3 {
            return (vec![], None);
        }
        let list = solid::blocks(&t);
        if list.len() == 1 && list[0].inside {
            return (list, None);
        }
        if solid::clusters(&t, 0.02).len() == 1 {
            return (vec![], Some(Role::Lump(solid::plump(&t))));
        }
    }
    let mut fitted = BTreeMap::<String, Vec<Tri>>::new();
    let mut out: Vec<Block> = vec![];
    let mut plain = vec![];
    for (id, d) in &kit.members {
        if segment(id, "leaf") || d.holed() || id.ends_with(".water") {
            continue;
        }
        if hardware(s, id) || see_through(&d.mat) {
            let stem = id.rsplit_once('.').map_or(id.as_str(), |p| p.0);
            fitted
                .entry(stem.to_owned())
                .or_default()
                .extend(soup(d, back));
        } else {
            plain.push(soup(d, back));
        }
    }
    let made: Vec<Vec<Block>> = plain
        .par_iter()
        .map(|t| {
            let (lo, hi) = solid::bounds(t);
            if (hi - lo).max_element() < 0.35 {
                vec![]
            } else {
                solid::blocks(t)
            }
        })
        .collect();
    out.extend(made.into_iter().flatten());
    let made: Vec<Vec<Block>> = fitted
        .into_values()
        .collect::<Vec<_>>()
        .par_iter()
        .map(|t| {
            let parts = solid::clusters(t, 0.05);
            let wrap = |t: &Vec<Tri>| {
                let b = solid::wrap(&collide::Hull::around(t, 0.004)?);
                let mut side = b.size.to_array();
                side.sort_by(f32::total_cmp);
                (side[2] > 0.55 && side[1] > 0.25).then_some(b)
            };
            parts.iter().filter_map(wrap).collect()
        })
        .collect();
    out.extend(made.into_iter().flatten());
    out.sort_by(|a, b| {
        b.size
            .element_product()
            .total_cmp(&a.size.element_product())
    });
    out.truncate(120);
    (out, None)
}
/// Color and roughness as a picture, which is all that Roblox reads.
struct Paints {
    known: Vec<(Material, Material)>,
}
impl Paints {
    fn of(&mut self, m: &Material, most: u32) -> Material {
        if let Some(k) = self.known.iter().find(|k| alike(&k.0, m)) {
            return k.1.clone();
        }
        let mut new = m.clone();
        new.name = Some(Arc::from(format!("paint_{}", self.known.len() + 1)));
        if let Some(t) = &m.texture {
            let wide = t.width.max(t.height);
            if wide > most {
                new = shrink(&new, (wide / most).ilog2() as usize);
            }
            if m.color != [1.; 3] {
                let table: [Vec<u8>; 3] = std::array::from_fn(|k| {
                    (0..256)
                        .map(|v| {
                            let c = linear([v as u8; 3])[k] * m.color[k];
                            crate::atlas::srgb(Vec3::splat(c))[k]
                        })
                        .collect()
                });
                let t = new.texture.as_ref().unwrap();
                let step = if t.is_grayscale() { 1 } else { 3 };
                let rgb = t
                    .rgb
                    .chunks_exact(step)
                    .flat_map(|p| [0, 1, 2].map(|k| table[k][p[k.min(step - 1)] as usize]))
                    .collect();
                new.texture = Some(Arc::new(Texture {
                    width: t.width,
                    height: t.height,
                    rgb,
                }));
                new.color = [1.; 3];
            }
            let flat = |v: f32| {
                let v = (v.clamp(0., 1.) * 255.).round() as u8;
                let mut t = Texture {
                    width: 16,
                    height: 16,
                    rgb: vec![v; 16 * 16 * 3],
                };
                t.compact_red();
                Some(Arc::new(t))
            };
            if new.maps.roughness.is_none() {
                new.maps.roughness = flat(new.roughness);
                new.roughness = 1.;
            }
            if new.maps.metallic.is_none() && new.metallic > 0.03 {
                new.maps.metallic = flat(new.metallic);
                new.metallic = 1.;
            }
        }
        self.known.push((m.clone(), new.clone()));
        new
    }
}
fn clean(name: &str) -> String {
    let ok = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    name.chars().map(ok).collect()
}
/// The parts of a kit, joined as far as they look and act the same.
fn join(s: &Scene, kit: &Kit, lump: Option<Role>, limit: usize, prefix: &str) -> Vec<Part> {
    let back = kit.home.inverse();
    let mut groups: Vec<(Role, Material, Mesh)> = vec![];
    // Near things share a mesh, so that large sets fall into compact pieces.
    let mut list: Vec<&(String, Draw)> = kit.members.iter().collect();
    list.sort_by_cached_key(|(_, d)| {
        let (a, b) = d.world_bounds().unwrap_or_default();
        let q = (0.5 * (a + b) / 40.).floor();
        (q.y as i32, q.x as i32)
    });
    for (id, d) in list {
        let mut d = d.clone();
        d.matrix = back * d.matrix;
        let n = d.mesh.indices.len() / 3;
        if n > limit {
            d.mesh = level::coarser(&d.mesh, 0.98 * limit as f32 / n as f32);
        }
        let role = match lump {
            Some(l) => l,
            None if segment(id, "leaf") && hardware(s, id) => Role::Door,
            None => Role::Plain,
        };
        let n = d.mesh.indices.len();
        let k = groups.iter().position(|g| {
            g.0 == role && alike(&g.1, &d.mat) && (g.2.indices.len() + n) / 3 <= limit
        });
        let k = k.unwrap_or_else(|| {
            groups.push((role, d.mat.clone(), Mesh::default()));
            groups.len() - 1
        });
        append(&mut groups[k].2, &d);
    }
    groups
        .into_iter()
        .enumerate()
        .map(|(k, (role, mat, mesh))| Part {
            name: format!("{prefix}_{}_{}", clean(&kit.name), k + 1),
            draw: Draw {
                mesh: Arc::new(mesh),
                matrix: Mat4::IDENTITY,
                mat,
            },
            role,
        })
        .collect()
}
/// Is this a part from the parts kit, such as a door or a window?
fn hardware(s: &Scene, id: &str) -> bool {
    s.objects
        .get(id)
        .is_some_and(|o| intake::fitted(s, &o.draw(s)))
}
fn linear(c: [u8; 3]) -> [f32; 3] {
    c.map(media::srgb_to_linear_u8)
}
/// Everything about a finished part that the builder must know.
fn describe(p: &Part) -> Value {
    let (lo, hi) = p.draw.mesh.bounds(None).unwrap_or_default();
    let mut v = json!({
        "n": p.name,
        "c": numbers(&spot(0.5 * (lo + hi))),
        "s": numbers(&size((hi - lo).max(Vec3::splat(0.002)))),
    });
    match p.role {
        Role::Lump(true) => v["k"] = json!("Hull"),
        Role::Lump(false) => v["k"] = json!("PreciseConvexDecomposition"),
        _ => {}
    }
    let m = &p.draw.mat;
    if p.draw.holed() {
        v["cut"] = json!(1);
    } else if glows(m) && m.texture.is_none() {
        let f = m.finish.as_ref().unwrap();
        let c = Vec3::from(f.emission);
        v["glow"] = json!(hex(crate::atlas::srgb(c / c.max_element().max(1e-6))));
    } else if see_through(m) {
        let f = m.finish.as_ref().unwrap();
        let clear = (1. - f.opacity).max(0.7 * f.transmission).clamp(0.05, 0.9);
        v["glass"] = json!([hex(crate::atlas::srgb(m.color.into())), number(clear)]);
    }
    if m.texture.is_none() {
        v["color"] = json!(hex(crate::atlas::srgb(m.color.into())));
    }
    if (hi - lo).max_element() < 0.7 {
        v["small"] = json!(1);
    }
    v
}
pub(super) struct Wanted {
    pub limit: usize,
    /// Where players start, instead of a place found here.
    pub spawn: Option<Vec2>,
}
/// Is this a place rather than a prop?
pub(super) fn fits(c: &Scene) -> bool {
    let ground = |d: &Draw| {
        d.world_bounds()
            .is_some_and(|(a, b)| (b - a).truncate().min_element() > 24.)
            && collide::is_ground(&d.mesh, d.matrix)
    };
    c.linked.len() >= 24 || c.draws().iter().any(|(_, d)| ground(d))
}
pub(super) fn make(s: &Scene, mut c: Scene, name: &str, want: &Wanted) -> Res<Made> {
    crate::operation::stage("pictures");
    // Everything without a picture shares one with a swatch for each color.
    let mut plain: Vec<Wish> = vec![];
    for (id, d) in c.draws() {
        let m = &d.mat;
        if m.textures().next().is_some() || see_through(m) || glows(m) || c.linked.contains_key(&id)
        {
            continue;
        }
        match plain.iter_mut().find(|w| alike(&w.mat, m)) {
            Some(w) => w.parts.push((id, d)),
            None => plain.push(Wish {
                mat: m.clone(),
                parts: vec![(id, d)],
                area: 0.,
                pixels: 0.,
            }),
        }
    }
    if plain.len() > 1 {
        palette(&mut c, plain)?;
    }
    crate::operation::checkpoint()?;
    crate::operation::stage("meshes");
    let (kits, land) = sort(&c);
    let mut notes = vec![];
    let mut paints = Paints { known: vec![] };
    let mut items: Vec<(String, Draw)> = vec![];
    let mut data = json!({"name": name, "version": 1});
    let mut facts = Facts {
        meshes: 0,
        things: 0,
        triangles: 0,
        drawn: 0,
        materials: 0,
        blocks: 0,
        floor: 0,
        sink: [0.; 2],
        spawn: None,
        doors: 0,
        lights: 0,
        notes: vec![],
    };
    let taken: Vec<(Vec<Block>, Option<Role>)> = kits.iter().map(|k| firm(s, k)).collect();
    crate::operation::checkpoint()?;
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    let main = land
        .iter()
        .filter(|(id, _)| !id.ends_with(".water"))
        .max_by(|a, b| {
            let wide = |d: &Draw| {
                d.world_bounds()
                    .map_or(0., |(a, b)| (b - a).truncate().element_product())
            };
            wide(&a.1).total_cmp(&wide(&b.1))
        });
    // Houses keep the level ground that was made for them.
    let mut pads: Vec<(Mat4, Vec2)> = vec![];
    for (kit, (blocks, _)) in kits.iter().zip(&taken) {
        if blocks.len() < 4 {
            continue;
        }
        let (a, b) = kit
            .members
            .iter()
            .filter_map(|(_, d)| d.mesh.bounds(Some(kit.home.inverse() * d.matrix)))
            .fold((Vec3::MAX, Vec3::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
        pads.extend(kit.spots.iter().map(|(_, m)| {
            // Ground heights do not matter here, so houses are seen from above.
            let mut flat = *m;
            flat.w_axis.z = 0.;
            (flat.inverse(), 0.5 * (b - a).truncate() + 0.3)
        }));
    }
    // Ground in its place.
    let (mut floors, mut pools, mut ground) = (vec![], vec![], vec![]);
    for (id, d) in &land {
        if id.ends_with(".water") {
            // Four studs, the grid that water has in Roblox.
            if let Some((z, list)) = land::water(d, 4. * M_PER_STUD) {
                let rects: Vec<Value> = list
                    .iter()
                    .map(|r| {
                        let (a, b) = (spot(vec3(r[0], r[1], z)), spot(vec3(r[2], r[3], z)));
                        numbers(&[a[0], b[2], b[0], a[2]])
                    })
                    .collect();
                pools.push(json!({
                    "y": number(z / M_PER_STUD),
                    "color": hex(water_tone(d)),
                    "at": rects,
                }));
            }
            continue;
        }
        if let Some((a, b)) = d.world_bounds() {
            (lo, hi) = (lo.min(a), hi.max(b));
        }
        let strict = |p: Vec2| {
            pads.iter().any(|(m, half)| {
                (m.transform_point3(p.extend(0.)).truncate().abs() - *half).max_element() < 0.
            })
        };
        let made = land::floor(d, &strict)?;
        let laid = made.as_ref().map_or(d, |f| &f.ground);
        for d in land::pieces(laid, PIECE) {
            let mut d = d;
            d.mat = paints.of(&d.mat, 2 * PICTURE);
            let p = Part {
                name: format!("{name}_ground_{}", ground.len() + 1),
                draw: d,
                role: Role::Plain,
            };
            facts.triangles += p.draw.mesh.indices.len() / 3;
            facts.drawn += p.draw.mesh.indices.len() / 3;
            ground.push(describe(&p));
            items.push((p.name, p.draw));
        }
        if let Some(f) = made {
            facts.floor += f.faces.len();
            facts.sink = [0, 1].map(|k| facts.sink[k].max(f.sink[k]));
            let points: Vec<f32> = f.points.iter().flat_map(|p| spot(*p)).collect();
            let mut tones: Vec<[u8; 3]> = vec![];
            let faces: Vec<u32> = f
                .faces
                .iter()
                .flat_map(|(t, c)| {
                    let c = c.map(|v| v / 24 * 24 + 12);
                    let k = tones.iter().position(|t| *t == c).unwrap_or_else(|| {
                        tones.push(c);
                        tones.len() - 1
                    });
                    [t[0], t[1], t[2], k as u32]
                })
                .collect();
            floors.push(json!({
                "points": points.iter().map(|v| number((v * 20.).round() / 20.)).collect::<Value>(),
                "faces": faces,
                "colors": tones.iter().map(|c| json!([hex(*c), stuff(*c)])).collect::<Value>(),
            }));
        }
        crate::operation::checkpoint()?;
    }
    // One of each kind, lined up in front of the map in the mesh file.
    let mut shelf = if lo.x > hi.x {
        Vec3::ZERO
    } else {
        vec3(lo.x, lo.y - 6., 0.)
    };
    let start = shelf.x;
    let mut row = 0f32;
    let mut list = vec![];
    let mut names = std::collections::HashSet::new();
    for (kit, (blocks, lump)) in kits.iter().zip(&taken) {
        let mut parts = join(s, kit, *lump, want.limit, name);
        // Two kits may share a stem.
        while parts.iter().any(|p| names.contains(&p.name)) {
            parts
                .iter_mut()
                .for_each(|p| p.name = p.name.replacen(name, &format!("{name}_x"), 1));
        }
        names.extend(parts.iter().map(|p| p.name.clone()));
        let (a, b) = parts
            .iter()
            .filter_map(|p| p.draw.world_bounds())
            .fold((Vec3::MAX, Vec3::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
        if shelf.x + b.x - a.x > start + 120. && shelf.x > start {
            shelf = vec3(start, shelf.y - row - 2., 0.);
            row = 0.;
        }
        let at = Mat4::from_translation(shelf - vec3(a.x, b.y, 0.));
        shelf.x += b.x - a.x + 2.;
        row = row.max(b.y - a.y);
        let n = kit.spots.len();
        let mut told = json!({"n": kit.name});
        let mut lights = vec![];
        let mut hinge: Option<(Vec3, Vec3)> = None;
        let one = parts.len() == 1;
        for p in &mut parts {
            let tris = p.draw.mesh.indices.len() / 3;
            facts.triangles += tris;
            facts.drawn += tris * n;
            if glows(&p.draw.mat) {
                let f = p.draw.mat.finish.clone().unwrap();
                let c = Vec3::from(f.emission);
                let color = hex(crate::atlas::srgb(c / c.max_element().max(1e-6)));
                for t in solid::clusters(&soup(&p.draw, Mat4::IDENTITY), 0.12)
                    .iter()
                    .take(6)
                {
                    let (a, b) = solid::bounds(t);
                    lights.push(json!([numbers(&spot(0.5 * (a + b))), color]));
                }
            }
            if p.role == Role::Door
                && let Some((a, b)) = p.draw.world_bounds()
            {
                hinge = Some(hinge.map_or((a, b), |h| (h.0.min(a), h.1.max(b))));
            }
            // A cliff is seen from as close as a crate.
            let big = p
                .draw
                .world_bounds()
                .is_some_and(|(a, b)| (b - a).max_element() > 6. && one);
            p.draw.mat = paints.of(&p.draw.mat, if big { 2 * PICTURE } else { PICTURE });
        }
        told["p"] = parts
            .iter()
            .map(|p| {
                let mut v = describe(p);
                if p.role == Role::Door {
                    v["door"] = json!(1);
                }
                v
            })
            .collect();
        if let Some((a, b)) = hinge {
            // The free edge swings toward the middle of the house.
            let (m, wide) = (0.5 * (a + b), b - a);
            let along = wide.x > wide.y;
            let pin = if along {
                vec3(a.x, m.y, a.z)
            } else {
                vec3(m.x, a.y, a.z)
            };
            let inward = if along { -m.y } else { m.x };
            told["hinge"] = json!([numbers(&spot(pin)), if inward > 0. { 95 } else { -95 }]);
            facts.doors += n;
        }
        if !lights.is_empty() {
            facts.lights += lights.len() * n;
            told["l"] = json!(lights);
        }
        if !blocks.is_empty() {
            facts.blocks += blocks.len() * n;
            told["b"] = blocks
                .iter()
                .map(|b| {
                    let mut v = spot(b.center).to_vec();
                    v.extend(size(b.size));
                    if b.turn != Quat::IDENTITY {
                        v.extend(turn(b.turn));
                    }
                    json!([i32::from(b.inside), numbers(&v)])
                })
                .collect();
            told["tone"] = json!(hex(tone(kit)));
        }
        told["at"] = kit
            .spots
            .iter()
            .map(|(id, m)| json!([id, numbers(&frame(*m))]))
            .collect();
        facts.things += n;
        for p in parts {
            let draw = Draw {
                matrix: at,
                ..p.draw
            };
            items.push((p.name, draw));
        }
        list.push(told);
    }
    data["kits"] = json!(list);
    data["ground"] = json!(ground);
    data["floors"] = json!(floors);
    data["water"] = json!(pools);
    if let Some((id, d)) = main
        && let Some((a, b)) = d.world_bounds()
    {
        let (p, q) = (spot(a), spot(b));
        // Room to jump on every roof and still not over the wall.
        let top = c
            .draws()
            .iter()
            .filter_map(|(_, d)| d.world_bounds())
            .fold(b.z, |t, b| t.max(b.1.z));
        data["edge"] = numbers(&[p[0], p[1], q[2], q[0], top / M_PER_STUD, p[2]]);
        match nature::start(s, id, want.spawn) {
            Some((p, way)) => {
                facts.spawn = Some(p);
                data["spawn"] = json!([
                    numbers(&spot(p)),
                    numbers(&spot(way.extend(0.) * M_PER_STUD))
                ]);
            }
            None if want.spawn.is_some() => return Err("spawn= is not on the ground".into()),
            None => notes.push("no free place for a spawn, give spawn=x,y".to_owned()),
        }
    }
    facts.meshes = items.len();
    facts.materials = paints.known.len();
    facts.notes = notes;
    crate::operation::stage("files");
    let glb = exchange::light(exchange::heavy(&items), || exchange::glb(&items))?;
    let model = model(
        name,
        &serde_json::to_string(&data).map_err(|e| e.to_string())?,
    );
    Ok(Made { glb, model, facts })
}
/// Average color of the largest part, for blocks that lie inside of it.
fn tone(kit: &Kit) -> [u8; 3] {
    let big = kit.members.iter().max_by(|a, b| {
        let size = |d: &Draw| {
            d.world_bounds()
                .map_or(0., |(a, b)| (b - a).element_product())
        };
        size(&a.1).total_cmp(&size(&b.1))
    });
    average(&big.unwrap().1.mat)
}
fn average(m: &Material) -> [u8; 3] {
    let Some(t) = &m.texture else {
        return crate::atlas::srgb(m.color.into());
    };
    let step = if t.is_grayscale() { 1 } else { 3 };
    let n = t.rgb.len() / step;
    let mut sum = [0u64; 3];
    let mut count = 0;
    for p in t.rgb.chunks_exact(step).step_by((n / 4096).max(1)) {
        (0..3).for_each(|k| sum[k] += u64::from(p[k.min(step - 1)]));
        count += 1;
    }
    let c = linear(sum.map(|s| (s / count.max(1)) as u8));
    crate::atlas::srgb(Vec3::from(c) * Vec3::from(m.color))
}
fn water_tone(d: &Draw) -> [u8; 3] {
    average(&d.mat)
}
/// The Roblox material whose footsteps suit a color.
fn stuff(c: [u8; 3]) -> &'static str {
    let [r, g, b] = c.map(f32::from);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    if lo > 190. {
        "Snow"
    } else if g >= r && g > b * 1.2 {
        "Grass"
    } else if hi - lo < 0.16 * hi {
        "Rock"
    } else if hi > 165. {
        "Sand"
    } else {
        "Ground"
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
/// A Roblox model file: the builder, its data, and the script for the doors.
fn model(name: &str, data: &str) -> Vec<u8> {
    let mut out = String::from("<roblox version=\"4\">\n");
    let item = |class: &str, id: usize, name: &str, more: &str, inner: &str| {
        format!(
            "<Item class=\"{class}\" referent=\"JOLT{id}\"><Properties><string name=\"Name\">{}</string>{more}</Properties>{inner}</Item>\n",
            escape(name)
        )
    };
    // One text value holds 200,000 characters at most.
    let bytes = data.as_bytes();
    let chunks: String = bytes
        .chunks(100_000)
        .enumerate()
        .map(|(k, b)| {
            let text = escape(std::str::from_utf8(b).expect("the data is ASCII"));
            let more = format!("<string name=\"Value\">{text}</string>");
            item("StringValue", k + 10, &(k + 1).to_string(), &more, "")
        })
        .collect();
    let folder = item("Folder", 2, "Data", "", &chunks);
    let source = |s: &str| {
        format!(
            "<ProtectedString name=\"Source\">{}</ProtectedString>",
            escape(s)
        )
    };
    let doors = item(
        "Script",
        3,
        "Doors",
        &format!(
            "<bool name=\"Disabled\">true</bool><token name=\"RunContext\">2</token>{}",
            source(DOORS)
        ),
        "",
    );
    let build = item(
        "ModuleScript",
        1,
        &format!("{name}Map"),
        &source(BUILD),
        &(folder + &doors),
    );
    out += &build;
    out += "</roblox>\n";
    out.into_bytes()
}
