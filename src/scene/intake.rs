//! Models from other tools. `import` reads a sibling GLB, FBX or OBJ into
//! ordinary parts. `remesh` turns any parts into one closed, clean, low-poly
//! skin and carries color, relief and surface maps over from the originals.
use super::*;
use glam::{Mat3, Vec2};
use std::sync::Mutex;

mod bake;
pub(super) mod carve;
mod fbx;
mod gltf;
pub(crate) mod image;
mod lens;
mod net;
mod obj;
mod remesh;
pub(crate) mod shell;
pub(crate) mod volume;

pub(super) const HELP: &str = "import id FILE.glb|FILE.fbx|FILE.obj [height=m|size=m] [turn=deg] [at=x,y,z] [texture=1024] [join=off] [place=ground|keep]
remesh id|prefix* triangles [name=id] [texture=1024|off] [blend=m] [symmetry=auto|x|off] [solid=auto|on|off] [detail=224] [even=0] [focus=PART*|x,y,z,r:3]
carve id|prefix* bark|roots|rock|strata|stone|hide|folds|height=FORMULA [depth=m] [size=m] [tris=10000] [texture=2048] [seed=1] [name=id] (real relief in the shape: fuses the parts, carves them, bakes)
shells id|prefix*";

const MAX_BYTES: u64 = 64 << 20;

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    /// Imported surfaces keep the holes of their file until they are
    /// remeshed. Weak links end the exception once a mesh changes.
    raw: BTreeMap<String, std::sync::Weak<Mesh>>,
    /// Leaves, grass and ground are open sheets, and blades share one color
    /// spot of their picture.
    grown: BTreeMap<String, std::sync::Weak<Mesh>>,
    /// Roads that a piece of ground was made with, in its own coordinates.
    ways: BTreeMap<String, String>,
    /// Hardware from the parts kit, finished as it is.
    fitted: BTreeMap<String, Fitted>,
    /// The way every limb ran before they grew together in one skin.
    grains: BTreeMap<String, Arc<super::coat::grain::Grains>>,
    /// Bodies as they were before their hidden skin went, for the rig, next
    /// to the mesh that is left.
    figures: BTreeMap<String, (Arc<Mesh>, std::sync::Weak<Mesh>)>,
}
pub(super) use remesh::{fused, shaded};
impl Scene {
    pub(super) fn grains(&self, id: &str) -> Option<&super::coat::grain::Grains> {
        let id = self.linked.get(id).map_or(id, String::as_str);
        self.intake.grains.get(id).map(|g| &**g)
    }
    /// The whole body below the clothes, if this is what is left of one.
    pub(super) fn figure(&self, id: &str, now: &Arc<Mesh>) -> Option<&Arc<Mesh>> {
        let (whole, left) = self.intake.figures.get(id)?;
        std::ptr::eq(left.as_ptr(), Arc::as_ptr(now)).then_some(whole)
    }
    pub(super) fn keep_figure(&mut self, id: &str, whole: Arc<Mesh>, left: &Arc<Mesh>) {
        // A second cut still comes from the first body.
        let whole = self.figure(id, &whole).cloned().unwrap_or(whole);
        Arc::make_mut(&mut self.intake)
            .figures
            .insert(id.to_owned(), (whole, Arc::downgrade(left)));
    }
}
#[derive(Clone, Debug)]
struct Fitted {
    mesh: std::sync::Weak<Mesh>,
    stuff: Option<Stuff>,
}
/// What a finished part is made of: a dress recipe, and the turn that puts
/// its grain upright.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stuff {
    pub recipe: &'static str,
    pub upright: Quat,
}

#[derive(Default)]
struct Model {
    parts: Vec<Part>,
    surfaces: Vec<Surface>,
    pictures: Vec<Vec<u8>>,
    missing: Vec<String>,
    skin: Skin,
    clips: usize,
}
#[derive(Default, PartialEq)]
enum Skin {
    #[default]
    None,
    Posed,
    Bind,
}
#[derive(Default)]
struct Part {
    name: String,
    positions: Vec<Vec3>,
    normals: Option<Vec<Vec3>>,
    uvs: Option<Vec<[f32; 2]>>,
    indices: Vec<u32>,
    surface: Option<usize>,
}
struct Surface {
    name: String,
    /// Scene-linear.
    color: [f32; 3],
    opacity: f32,
    /// The picture that leaves places out and where its hard edge lies, zero
    /// for a soft one.
    cut: Option<(usize, f32)>,
    metal: f32,
    rough: f32,
    albedo: Option<usize>,
    /// Picture and channel.
    metal_map: Option<(usize, usize)>,
    rough_map: Option<(usize, usize)>,
    normal: Option<usize>,
    glow: [f32; 3],
    glow_map: Option<usize>,
}
impl Default for Surface {
    fn default() -> Self {
        Self {
            name: String::new(),
            color: [0.8; 3],
            opacity: 1.,
            cut: None,
            metal: 0.,
            rough: 0.7,
            albedo: None,
            metal_map: None,
            rough_map: None,
            normal: None,
            glow: [0.; 3],
            glow_map: None,
        }
    }
}

/// Parts of one import, ready to insert. Replaying a document or repeating a
/// trial reuses the decoded pictures.
struct Ready {
    parts: Vec<(String, Arc<Mesh>, usize)>,
    materials: Vec<Material>,
    note: String,
}
type Key = [u8; 32];
static READY: Mutex<Vec<(Key, Arc<Ready>)>> = Mutex::new(Vec::new());

/// Findings of the structural audit that are meant to be there: open edges,
/// then triangles without picture area.
pub(super) fn exempt(s: &Scene, id: &str) -> [bool; 2] {
    // A copy shares the mesh of its source, whatever its own name is.
    let mesh = Arc::as_ptr(&s.objects[id].mesh);
    let same = |list: &BTreeMap<String, std::sync::Weak<Mesh>>| {
        list.values().any(|m| std::ptr::eq(m.as_ptr(), mesh))
    };
    // Ground and leaves stay open sheets whatever is done to them.
    let grown = s.intake.grown.contains_key(id) || same(&s.intake.grown);
    [grown || same(&s.intake.raw), grown]
}
pub(super) fn fitted(s: &Scene, d: &Draw) -> bool {
    let mesh = Arc::as_ptr(&d.mesh);
    let mut all = s.intake.fitted.values();
    all.any(|m| std::ptr::eq(m.mesh.as_ptr(), mesh))
}
pub(super) fn fit(s: &mut Scene, id: &str, stuff: Option<Stuff>) {
    let mesh = Arc::downgrade(&s.objects[id].mesh);
    Arc::make_mut(&mut s.intake)
        .fitted
        .insert(id.to_owned(), Fitted { mesh, stuff });
}
pub(super) fn stuff(s: &Scene, id: &str) -> Option<Stuff> {
    let mesh = Arc::as_ptr(&s.objects.get(id)?.mesh);
    let mut all = s.intake.fitted.values();
    all.find(|m| std::ptr::eq(m.mesh.as_ptr(), mesh))?.stuff
}
pub(super) fn forget(s: &mut Scene, id: &str) {
    let i = &s.intake;
    if i.grown.contains_key(id)
        || i.ways.contains_key(id)
        || i.grains.contains_key(id)
        || i.figures.contains_key(id)
    {
        let state = Arc::make_mut(&mut s.intake);
        state.grown.remove(id);
        state.ways.remove(id);
        state.grains.remove(id);
        state.figures.remove(id);
    }
}
/// New texture coordinates for a part, which keeps its allowances.
pub(super) fn relaid(s: &mut Scene, id: &str, mesh: &Arc<Mesh>) -> Res<()> {
    let old = Arc::as_ptr(&s.objects[id].mesh);
    s.replace(id, mesh.clone())?;
    let state = Arc::make_mut(&mut s.intake);
    for list in [&mut state.raw, &mut state.grown] {
        if list.values().any(|m| std::ptr::eq(m.as_ptr(), old)) {
            list.insert(id.to_owned(), Arc::downgrade(mesh));
        }
    }
    if let Some(f) = state.figures.get_mut(id)
        && std::ptr::eq(f.1.as_ptr(), old)
    {
        f.1 = Arc::downgrade(mesh);
    }
    let mut kit = state.fitted.values();
    if let Some(m) = kit.find(|m| std::ptr::eq(m.mesh.as_ptr(), old)) {
        let (mesh, stuff) = (Arc::downgrade(mesh), m.stuff);
        state.fitted.insert(id.to_owned(), Fitted { mesh, stuff });
    }
    Ok(())
}
pub(super) fn grown(s: &mut Scene, id: &str, mesh: &Arc<Mesh>) {
    Arc::make_mut(&mut s.intake)
        .grown
        .insert(id.to_owned(), Arc::downgrade(mesh));
}

pub(super) fn way(s: &mut Scene, id: &str, path: &str) {
    Arc::make_mut(&mut s.intake)
        .ways
        .insert(id.to_owned(), path.to_owned());
}
/// The road over a piece of ground, and where that ground lies.
pub(super) fn way_of<'a>(s: &'a Scene, id: &str) -> Option<(&'a str, Vec3)> {
    let path = s.intake.ways.get(id)?;
    Some((path, s.objects.get(id)?.position))
}
/// Leaves and ground keep their allowance in a new shape, and so do the copies
/// that are made of it later.
pub(super) fn follow(s: &mut Scene, id: &str, mesh: &Arc<Mesh>) {
    let Some(old) = s.intake.grown.get(id) else {
        return;
    };
    if !std::ptr::eq(old.as_ptr(), Arc::as_ptr(mesh)) {
        grown(s, id, mesh);
    }
}

pub(super) fn load(dir: &Path, name: &str) -> Res<Vec<u8>> {
    use std::io::Read;
    if name.starts_with('.')
        || name.len() > 128
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err("model must be a sibling file name with letters, digits, ._-".into());
    }
    let path = dir.join(name);
    let meta = path
        .symlink_metadata()
        .map_err(|_| format!("{name} not found, copy it to {}", dir.display()))?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(format!("{name} must be a regular file up to 64 MiB"));
    }
    let mut file = crate::session::assets::ImageFile::new(
        std::fs::File::open(path).map_err(|e| e.to_string())?,
    );
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    file.finish(name)?;
    Ok(bytes)
}

pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    Ok(match fields {
        ["shells", name] => Some(shell::report(s, name)?),
        _ => None,
    })
}

pub(super) fn edit(s: &mut Scene, fields: &[&str], dir: &Path) -> Res<bool> {
    match fields {
        ["import", name, file, options @ ..] => import(s, name, file, options, dir)?,
        ["remesh", name, target, options @ ..] => remesh::run(s, name, target, options)?,
        ["carve", name, options @ ..] if !options.is_empty() => carve::run(s, name, options)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn clean_name(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    out.trim_matches('_').chars().take(24).collect()
}

fn import(s: &mut Scene, name: &str, file: &str, options: &[&str], dir: &Path) -> Res<()> {
    id(name)?;
    if name.len() > 32 {
        return Err("import id needs 1..32 letters".into());
    }
    let mut o = crate::parse::Options::parse(
        options,
        &["height", "size", "turn", "at", "texture", "join", "place"],
    )?;
    let height = o.number("height", 1e-3, 1e4)?;
    let size = o.number("size", 1e-3, 1e4)?;
    if height.is_some() && size.is_some() {
        return Err("give height or size, not both".into());
    }
    let angle = o.number("turn", -360., 360.)?.unwrap_or(0.);
    let at = o
        .take("at")
        .map(|v| vec3(&v.split(',').collect::<Vec<_>>()))
        .transpose()?
        .unwrap_or(Vec3::ZERO);
    let side = o.count("texture", 64, 4096)?.unwrap_or(1024);
    let join = o.toggle("join")?.unwrap_or(false);
    let ground = match o.take("place") {
        None | Some("ground") => true,
        Some("keep") => false,
        _ => return Err("place is ground or keep".into()),
    };
    let bytes = load(dir, file)?;
    let key = {
        let mut h = ring::digest::Context::new(&ring::digest::SHA256);
        h.update(&bytes);
        h.update(
            format!(
                "{height:?}{size:?}{angle}{side}{join}{ground}{}",
                dir.display()
            )
            .as_bytes(),
        );
        <Key>::try_from(h.finish().as_ref()).unwrap()
    };
    let embedded = file.ends_with(".glb");
    let hit = embedded
        .then(|| {
            let ready = READY.lock().unwrap_or_else(|e| e.into_inner());
            ready.iter().find(|r| r.0 == key).map(|r| r.1.clone())
        })
        .flatten();
    let ready = match hit {
        Some(r) => r,
        None => {
            let mut find = |n: &str| load(dir, n).ok();
            let model = if embedded {
                gltf::read(&bytes)?
            } else if file.ends_with(".fbx") {
                fbx::read(&bytes, &mut find)?
            } else if file.ends_with(".obj") {
                obj::read(&String::from_utf8_lossy(&bytes), &mut find)?
            } else {
                return Err("import reads .glb, .fbx and .obj".into());
            };
            let r = Arc::new(prepare(model, height, size, angle, side, join, ground)?);
            if embedded {
                let mut cache = READY.lock().unwrap_or_else(|e| e.into_inner());
                if cache.len() >= 4 {
                    cache.remove(0);
                }
                cache.push((key, r.clone()));
            }
            r
        }
    };
    let many = ready.parts.len() > 1;
    let label = |part: &str| {
        if many {
            format!("{name}.{part}")
        } else {
            name.to_owned()
        }
    };
    let mut names = vec![String::new(); ready.materials.len()];
    for (k, m) in ready.materials.iter().enumerate() {
        if !ready.parts.iter().any(|p| p.2 == k) {
            continue;
        }
        let base = match m.name.as_deref() {
            Some(n) if ready.materials.len() > 1 && !n.is_empty() => format!("{name}.{n}"),
            _ if ready.materials.len() > 1 => format!("{name}.m{}", k + 1),
            _ => name.to_owned(),
        };
        let id = (1..)
            .map(|i| {
                if i == 1 {
                    base.clone()
                } else {
                    format!("{base}.{i}")
                }
            })
            .find(|n| !s.materials.contains_key(n))
            .unwrap();
        let mut m = m.clone();
        m.name = Some(Arc::from(id.as_str()));
        Arc::make_mut(&mut s.materials).insert(id.clone(), m);
        names[k] = id;
    }
    for (part, mesh, mat) in &ready.parts {
        let id = label(part);
        s.insert(
            &id,
            Object {
                sockets: Arc::default(),
                mesh: mesh.clone(),
                mat: names[*mat].clone(),
                position: at,
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
        )?;
        Arc::make_mut(&mut s.intake)
            .raw
            .insert(id, Arc::downgrade(mesh));
    }
    s.texture_budget()?;
    say(format!("{name} {}", ready.note));
    Ok(())
}

fn prepare(
    model: Model,
    height: Option<f32>,
    size: Option<f32>,
    angle: f32,
    side: usize,
    join: bool,
    ground: bool,
) -> Res<Ready> {
    let Model {
        mut parts,
        mut surfaces,
        pictures,
        missing,
        skin,
        clips,
    } = model;
    parts.retain(|p| !p.indices.is_empty());
    if parts.is_empty() {
        return Err("model file has no triangles".into());
    }
    let total: usize = parts.iter().map(|p| p.indices.len() / 3).sum();
    if total > 1_000_000 {
        return Err(format!("{total} triangles, reduce the file below 1000000"));
    }
    if parts.iter().any(|p| p.surface.is_none()) {
        surfaces.push(Surface::default());
        let last = surfaces.len() - 1;
        for p in &mut parts {
            p.surface.get_or_insert(last);
        }
    }
    // +Y up, +Z front to Z up, -Y front.
    let turn =
        Mat3::from_rotation_z(angle.to_radians()) * Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::NEG_Y);
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in &mut parts {
        for v in &mut p.positions {
            *v = turn * *v;
            if !v.is_finite() {
                return Err("model has invalid positions".into());
            }
        }
        for &i in &p.indices {
            let v = *p
                .positions
                .get(i as usize)
                .ok_or("model index outside its vertices")?;
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    let span = hi - lo;
    let scale = match (height, size) {
        (Some(h), _) => h / span.z.max(1e-9),
        (_, Some(s)) => s / span.max_element().max(1e-9),
        _ => 1.,
    };
    if !(span.max_element() * scale).is_finite() || span.max_element() * scale > 1e5 {
        return Err("model size out of range, give size=METRES".into());
    }
    let shift = if ground {
        Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, lo.z)
    } else {
        Vec3::ZERO
    };
    if join || parts.len() > 256 {
        parts = merged(parts);
    }
    let mut used = std::collections::HashSet::new();
    let mut ready = Vec::with_capacity(parts.len());
    let mut dropped = 0;
    for (k, p) in parts.into_iter().enumerate() {
        let base = match clean_name(&p.name) {
            n if n.is_empty() => format!("p{}", k + 1),
            n => n,
        };
        let label = (1..)
            .map(|i| {
                if i == 1 {
                    base.clone()
                } else {
                    format!("{base}{i}")
                }
            })
            .find(|n| used.insert(n.clone()))
            .unwrap();
        let slot = p.surface.unwrap();
        if slot >= surfaces.len() {
            return Err("model material outside its list".into());
        }
        let before = p.indices.len() / 3;
        let mesh = assemble(p, turn, shift, scale)?;
        dropped += before - mesh.indices.len() / 3;
        if !mesh.indices.is_empty() {
            ready.push((label, Arc::new(mesh), slot));
        }
    }
    if ready.is_empty() {
        return Err("model has only collapsed triangles".into());
    }
    let materials = materials(&surfaces, &pictures, side)?;
    let (mut open, mut shells) = (0, 0);
    for (_, m, _) in &ready {
        let r = shell::inspect(m);
        open += r.open;
        shells += r.shells;
    }
    let s = span * scale;
    let mut note = format!(
        "{} parts {} triangles {shells} shells open_edges={open} size={:.3}x{:.3}x{:.3}",
        ready.len(),
        ready.iter().map(|p| p.1.indices.len() / 3).sum::<usize>(),
        s.x,
        s.y,
        s.z
    );
    if dropped > 0 {
        note += &format!(" collapsed_removed={dropped}");
    }
    if !missing.is_empty() {
        note += &format!(
            " missing pictures: {} (copy them beside the document)",
            missing.join(" ")
        );
    }
    if skin != Skin::None || clips > 0 {
        note += " skeleton and clips not taken over, use autorig";
    }
    if open > 0 || shells > 1 {
        note += ". remesh closes and joins it";
    }
    Ok(Ready {
        parts: ready,
        materials,
        note,
    })
}

fn merged(parts: Vec<Part>) -> Vec<Part> {
    let mut out: Vec<Part> = vec![];
    for p in parts {
        let k = match out.iter().position(|q| q.surface == p.surface) {
            Some(k) => k,
            None => {
                out.push(Part {
                    name: p.name.clone(),
                    normals: Some(vec![]),
                    uvs: Some(vec![]),
                    surface: p.surface,
                    ..Part::default()
                });
                out.len() - 1
            }
        };
        let q = &mut out[k];
        let (start, n) = (q.positions.len() as u32, p.positions.len());
        q.positions.extend(p.positions);
        q.normals
            .as_mut()
            .unwrap()
            .extend(p.normals.unwrap_or_else(|| vec![Vec3::ZERO; n]));
        q.uvs
            .as_mut()
            .unwrap()
            .extend(p.uvs.unwrap_or_else(|| vec![[0.; 2]; n]));
        q.indices.extend(p.indices.iter().map(|i| i + start));
    }
    out
}

/// One render mesh: exact duplicates joined, collapsed and doubled triangles
/// removed, missing normals and texture coordinates filled in.
fn assemble(p: Part, turn: Mat3, shift: Vec3, scale: f32) -> Res<Mesh> {
    let points: Vec<Vec3> = p.positions.iter().map(|v| (*v - shift) * scale).collect();
    let mut weld = HashMap::with_capacity(points.len());
    let at: Vec<u32> = points
        .iter()
        .map(|&v| {
            let next = weld.len() as u32;
            *weld.entry(surface::key(v.into())).or_insert(next)
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    let mut faces = Vec::with_capacity(p.indices.len() / 3);
    for &t in p.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| at[i as usize]);
        let q = t.map(|i| points[i as usize]);
        let area = (q[1] - q[0]).cross(q[2] - q[0]);
        let mut key = [a, b, c];
        let low = (0..3).min_by_key(|&i| key[i]).unwrap();
        key.rotate_left(low);
        if a != b && b != c && a != c && area.length_squared() > 0. && seen.insert(key) {
            faces.push((t, area));
        }
    }
    // Area-weighted normals at welded points stand in for missing ones.
    let mut soft = vec![Vec3::ZERO; weld.len()];
    for (t, area) in &faces {
        for &i in t {
            soft[at[i as usize] as usize] += *area;
        }
    }
    let mut out = Mesh::default();
    let mut slots = HashMap::with_capacity(points.len());
    for (t, area) in faces {
        let n = area.normalize_or(Vec3::Z);
        let mut uv = t.map(|i| {
            p.uvs
                .as_ref()
                .map_or(Vec2::NAN, |v| Vec2::from(v[i as usize]))
        });
        if uv
            .iter()
            .any(|v| !v.is_finite() || v.abs().max_element() > 1e6)
        {
            uv = t.map(|i| surface::along(n, points[i as usize]));
        }
        if (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]) == 0. {
            // Same texel for all corners, but a direction for relief.
            let c = uv[0];
            uv = [c, c + Vec2::new(1e-4, 0.), c + Vec2::new(0., 1e-4)];
            if (uv[1] - uv[0]).perp_dot(uv[2] - uv[0]) == 0. {
                uv = t.map(|i| surface::along(n, points[i as usize]));
            }
        }
        for (k, &i) in t.iter().enumerate() {
            let i = i as usize;
            let given = p
                .normals
                .as_ref()
                .and_then(|v| v.get(i))
                .and_then(|&v| (turn * v).try_normalize());
            let v = given.unwrap_or_else(|| soft[at[i] as usize].normalize_or(n));
            let key = (
                at[i],
                v.to_array().map(crate::parse::f32_key),
                uv[k].to_array().map(crate::parse::f32_key),
            );
            let slot = *slots.entry(key).or_insert_with(|| {
                out.positions.push(points[i].into());
                out.normals.push(v.into());
                out.uvs.push(uv[k].into());
                out.positions.len() as u32 - 1
            });
            out.indices.push(slot);
        }
    }
    Ok(out)
}

fn materials(surfaces: &[Surface], pictures: &[Vec<u8>], side: usize) -> Res<Vec<Material>> {
    use rayon::prelude::*;
    let open: Vec<image::Picture> = pictures
        .par_iter()
        .map(|b| image::decode(b))
        .collect::<Res<_>>()?;
    let mut shared = HashMap::<(usize, bool), Arc<Texture>>::new();
    let mut whole = |k: usize, color: bool| {
        shared
            .entry((k, color))
            .or_insert_with(|| Arc::new(image::fit(&open[k], side, color)))
            .clone()
    };
    surfaces
        .iter()
        .map(|m| {
            let mut data = |map: Option<(usize, usize)>, factor: f32| {
                map.map(|(k, c)| Arc::new(image::channel(&whole(k, false), c, factor)))
            };
            let mut maps = crate::SurfaceMaps {
                fixed_uv: false,
                roughness: data(m.rough_map, m.rough),
                metallic: data(m.metal_map, m.metal),
                normal: None,
            };
            // Both data maps need one size.
            if let (Some(r), Some(g)) = (&maps.roughness, &maps.metallic)
                && (r.width, r.height) != (g.width, g.height)
            {
                maps.metallic = None;
            }
            maps.normal = m.normal.map(|k| whole(k, false));
            let mut out = Material {
                name: Some(Arc::from(clean_name(&m.name).as_str())),
                color: m.color.map(|c| c.clamp(0., 1.)),
                metallic: if maps.metallic.is_some() {
                    1.
                } else {
                    m.metal.clamp(0., 1.)
                },
                roughness: if maps.roughness.is_some() {
                    1.
                } else {
                    m.rough.clamp(0.02, 1.)
                },
                texture: m.albedo.map(|k| whole(k, true)),
                maps,
                ..Material::default()
            };
            let glow = m.glow.iter().copied().fold(0f32, f32::max);
            let holes = m.cut.and_then(|(k, edge)| {
                Some((edge, image::cutout(&open[k], side, m.albedo != Some(k))?))
            });
            if glow > 1e-3 || m.opacity < 0.999 || holes.is_some() {
                let mut f = crate::Finish::default();
                if glow > 1e-3 {
                    f.emission = m.glow.map(|v| v / glow);
                    f.strength = glow;
                    f.emitter = m.glow_map.map(|k| whole(k, true));
                }
                if m.opacity < 0.999 {
                    f.alpha = crate::Alpha::Blend;
                    f.opacity = m.opacity.clamp(0.02, 1.);
                }
                if let Some((edge, t)) = holes {
                    f.cutout = Some(Arc::new(t));
                    f.alpha = crate::Alpha::Blend;
                    if edge > 0. {
                        f.alpha = crate::Alpha::Mask;
                        f.cutoff = edge;
                    }
                }
                out.finish = Some(Arc::new(f));
            }
            Ok(out)
        })
        .collect()
}
