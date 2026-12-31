use crate::{Draw, Material, Mesh, Texture};
use glam::{Vec2, Vec3};
use std::{collections::HashMap, path::Path, sync::Arc};

type Res<T> = Result<T, String>;

#[allow(dead_code)]
pub(crate) fn linear(c: u8) -> f32 {
    crate::media::srgb_to_linear_u8(c)
}

#[allow(dead_code)]
pub(crate) fn cdt_triangulate(
    uv: &[Vec2],
    border: &[[usize; 2]],
    creases: &[[usize; 2]],
    max_faces: usize,
) -> Res<Vec<[usize; 3]>> {
    use spade::{ConstrainedDelaunayTriangulation as Cdt, Point2, Triangulation};
    use std::collections::BTreeSet;
    let ordered = |[a, b]: [usize; 2]| [a.min(b), a.max(b)];
    if uv.len() > max_faces || uv.iter().any(|p| !p.is_finite()) {
        return Err("invalid cap coordinates or excessive detail".into());
    }
    let points = uv
        .iter()
        .map(|p| Point2::new(p.x as f64, p.y as f64))
        .collect();
    let boundaries = border.iter().copied().map(ordered).collect::<BTreeSet<_>>();
    let edges = border.iter().chain(creases).copied().collect::<Vec<_>>();
    let mut conflict = false;
    let cdt = Cdt::<Point2<f64>>::try_bulk_load_cdt(points, edges, |_| conflict = true)
        .map_err(|_| "cap coordinates out of range")?;
    if conflict
        || cdt.num_vertices() != uv.len()
        || cdt.num_constraints() != border.len() + creases.len()
    {
        return Err("crossing, touching or duplicate boundaries".into());
    }
    let mut adj = vec![vec![]; cdt.num_all_faces()];
    for e in cdt.undirected_edges() {
        let d = e.as_directed();
        let (a, b) = (d.face().index(), d.rev().face().index());
        let cross = e.is_constraint_edge()
            && boundaries.contains(&ordered([d.from().index(), d.to().index()]));
        adj[a].push((b, cross));
        adj[b].push((a, cross));
    }
    let mut seen = vec![None; adj.len()];
    let mut stack = vec![(cdt.outer_face().index(), false)];
    while let Some((i, inside)) = stack.pop() {
        if let Some(v) = seen[i] {
            if v != inside {
                return Err("ambiguous cap boundary".into());
            }
            continue;
        }
        seen[i] = Some(inside);
        stack.extend(adj[i].iter().map(|&(j, x)| (j, inside ^ x)));
    }
    let out = cdt
        .inner_faces()
        .filter(|f| seen[f.index()] == Some(true))
        .map(|f| f.vertices().map(|v| v.index()))
        .collect::<Vec<_>>();
    if out.is_empty() || out.len() > max_faces {
        return Err("invalid cap triangulation".into());
    }
    Ok(out)
}

pub fn material(args: &[&str], dir: &Path) -> Res<Material> {
    const USAGE: &str = "mat name RRGGBB [metal=0 [rough=.48 [texture]]]";
    let [hex, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    let color = crate::parse::hex_linear(hex).map_err(|_| USAGE)?;
    let slots = crate::parse::slots(rest, &["metal", "rough", "texture"])
        .map_err(|e| format!("{e}. {USAGE}"))?;
    let scalar = |i: usize, default: f32| -> Res<f32> {
        let Some(v) = slots[i] else {
            return Ok(default);
        };
        v.parse()
            .ok()
            .filter(|v| (0.0..=1.0).contains(v))
            .ok_or("expected 0..1".into())
    };
    let metallic = scalar(0, 0.)?;
    let roughness = scalar(1, 0.48)?;
    let mut finish = None;
    let texture = match slots[2] {
        None => None,
        Some(name) if name.starts_with("moss") && !name.ends_with(".png") => Some(mossbell(name)?),
        Some(name) => Some(match name {
            "oak" | "linen" | "checker" | "brushed" => pattern(name),
            _ => {
                let mut file = picture_file(dir, name)?;
                let (color, alpha) = decode_layers(std::io::BufReader::new(&mut file))?;
                file.finish(name)?;
                finish = alpha.map(|rgb| {
                    let (width, height) = (color.width, color.height);
                    Arc::new(crate::Finish {
                        alpha: crate::Alpha::Mask,
                        cutout: Some(Arc::new(Texture { width, height, rgb })),
                        ..Default::default()
                    })
                });
                Arc::new(color)
            }
        }),
    };
    Ok(Material {
        name: None,
        finish,
        color,
        metallic,
        roughness,
        texture,
        maps: Default::default(),
        subsurface: Default::default(),
    })
}

pub(crate) fn read_texture(dir: &Path, name: &str) -> Res<Texture> {
    if matches!(name, "oak" | "linen" | "checker" | "brushed") {
        return Ok(pattern(name).as_ref().clone());
    }
    let mut file = picture_file(dir, name)?;
    let texture = decode_texture(std::io::BufReader::new(&mut file))?;
    file.finish(name)?;
    Ok(texture)
}
/// Where a surface is there: the alpha of a PNG, or its lightness without one.
pub(crate) fn read_cutout(dir: &Path, name: &str) -> Res<Texture> {
    use std::io::Read;
    let mut file = picture_file(dir, name)?;
    let mut bytes = vec![];
    file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    let picture = crate::scene::intake::image::decode(&bytes)?;
    file.finish(name)?;
    let (width, height) = (picture.width as u32, picture.height as u32);
    if width.max(height) > 4096 {
        return Err("cutout must be up to 4096 pixels wide".into());
    }
    let rgb = if picture.alpha.is_empty() {
        picture
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| c[1])
            .collect()
    } else {
        picture.alpha
    };
    Ok(Texture { width, height, rgb })
}
fn picture_file(dir: &Path, name: &str) -> Res<crate::session::assets::ImageFile> {
    if !name.ends_with(".png")
        || name.starts_with('.')
        || name.len() > 128
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(
            "texture must be oak, linen, checker, brushed or a sibling filename.png".into(),
        );
    }
    let path = dir.join(name);
    let meta = path
        .symlink_metadata()
        .map_err(|e| format!("{name}: {e}"))?;
    if !meta.is_file() || meta.len() > 64 << 20 {
        return Err("expected regular PNG <=64 MiB".into());
    }
    Ok(crate::session::assets::ImageFile::new(
        std::fs::File::open(path).map_err(|e| e.to_string())?,
    ))
}

// Share the same decoded artwork across linked rooms, costume variants and
// documents. Only decode the maps a project actually uses.
fn mossbell(name: &str) -> Res<Arc<Texture>> {
    macro_rules! map {
        ($id:literal) => {{
            static SHARED: std::sync::OnceLock<Res<Arc<Texture>>> = std::sync::OnceLock::new();
            SHARED
                .get_or_init(|| {
                    #[cfg(feature="embedded-art")]
                    let png = include_bytes!(concat!("../assets/mossbell/", $id, ".png"));
                    #[cfg(not(feature="embedded-art"))]
                    let png={
                        let base=crate::resources::package()?.join("assets/mossbell");
                        let path=base.join(concat!($id,".png"));
                        let meta=path.symlink_metadata().map_err(|e|format!("missing Mossbell asset {} ({e}), keep assets/mossbell with the installation or enable embedded-art",$id))?;
                        if !meta.is_file() || meta.len()>64<<20 {return Err("expected a regular Mossbell texture up to 64 MiB".into());}
                        std::fs::read(path).map_err(|e|e.to_string())?
                    };
                    decode_texture(std::io::Cursor::new(png)).map(Arc::new)
                })
                .clone()
        }};
    }
    match name {
        "mossBrass" => map!("Brass"),
        "mossCarpet" => map!("Carpet"),
        "mossIvory" => map!("Ivory"),
        "mossKnit" => map!("Knit"),
        "mossPile" => map!("Pile"),
        "mossPoster" => map!("Poster"),
        "mossShoe" => map!("Shoe"),
        "mossSign" => map!("Sign"),
        "mossValley" => map!("Valley"),
        "mossTeal" => map!("Teal"),
        "mossTicket" => map!("Ticket"),
        "mossWood" => map!("Wood"),
        _ => Err("unknown Mossbell texture. See help mossbell".into()),
    }
}

pub(crate) fn is_rgb_gray(tex: &Texture) -> bool {
    tex.is_grayscale()
        || tex
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .all(|&[r, g, b]| r == g && r == b)
}

pub(crate) fn read_grayscale(
    dir: &Path,
    name: &str,
    strict: bool,
    binary: bool,
    msg: &str,
) -> Res<Texture> {
    let mut tex = read_texture(dir, name)?;
    if (strict && !is_rgb_gray(&tex))
        || (binary
            && tex
                .rgb
                .as_chunks::<3>()
                .0
                .iter()
                .any(|&[r, g, b]| r != g || r != b || (r != 0 && r != 255)))
    {
        return Err(msg.into());
    }
    tex.compact_red();
    Ok(tex)
}

fn decode_texture(reader: impl std::io::BufRead + std::io::Seek) -> Res<Texture> {
    match decode_layers(reader)? {
        (t, None) => Ok(t),
        _ => Err("expected an opaque PNG, only mat and finish cutout= read transparency".into()),
    }
}
/// Color, and the alpha of a picture that has holes.
fn decode_layers(reader: impl std::io::BufRead + std::io::Seek) -> Res<(Texture, Option<Vec<u8>>)> {
    let mut d = png::Decoder::new(reader);
    d.set_ignore_text_chunk(true);
    d.set_ignore_iccp_chunk(true);
    d.set_transformations(png::Transformations::EXPAND);
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    let (_, depth) = r.output_color_type();
    if r.info().width == 0
        || r.info().height == 0
        || r.info().width > 4096
        || r.info().height > 4096
        || depth != png::BitDepth::Eight
        || r.info().animation_control.is_some()
    {
        return Err("expected static 8-bit PNG up to 4096 per side".into());
    }
    let pixels = r.info().width as usize * r.info().height as usize;
    let target = pixels * 3;
    let needed = target.max(r.output_buffer_size());
    if needed > crate::resources::texture_limit() {
        return Err(format!(
            "{} MiB texture limit before PNG decode",
            crate::resources::texture_limit() >> 20
        ));
    }
    let mut rgb = Vec::new();
    rgb.try_reserve_exact(needed)
        .map_err(|_| "not enough memory for PNG, reduce dimensions")?;
    rgb.resize(needed, 0);
    let f = r.next_frame(&mut rgb).map_err(|e| e.to_string())?;
    let mut alpha = None;
    match f.color_type {
        png::ColorType::Rgb => {}
        png::ColorType::Rgba => {
            if (0..pixels).any(|i| rgb[4 * i + 3] != 255) {
                alpha = Some((0..pixels).map(|i| rgb[4 * i + 3]).collect::<Vec<u8>>());
            }
            // Read before writing. Destination precedes the next source
            // pixel, so dropping opaque alpha needs no second full buffer.
            for i in 0..pixels {
                rgb.copy_within(4 * i..4 * i + 3, 3 * i);
            }
            rgb.truncate(target);
            rgb.shrink_to_fit();
        }
        png::ColorType::Grayscale => {
            for i in (0..pixels).rev() {
                let v = rgb[i];
                rgb[3 * i..3 * i + 3].fill(v);
            }
        }
        _ => return Err("expected RGB, RGBA or gray PNG".into()),
    }
    let mut color = Texture {
        width: f.width,
        height: f.height,
        rgb,
    };
    if let Some(a) = &alpha {
        // Whatever color hides in the holes would show at their edges.
        let mask = a.iter().map(|&a| u8::from(a > 127) * 255).collect();
        crate::atlas::bleed(&mut color, mask, 16);
    }
    Ok((color, alpha))
}

// Tileable albedo multipliers. Separate UV density from color and reflectivity.
fn pattern(kind: &str) -> Arc<Texture> {
    macro_rules! cached {
        ($k:literal) => {{
            static TEX: std::sync::OnceLock<Arc<Texture>> = std::sync::OnceLock::new();
            TEX.get_or_init(|| Arc::new(build_pattern($k))).clone()
        }};
    }
    match kind {
        "checker" => cached!("checker"),
        "linen" => cached!("linen"),
        "brushed" => cached!("brushed"),
        _ => cached!("oak"),
    }
}

fn build_pattern(kind: &str) -> Texture {
    use std::f32::consts::TAU;
    let mut rgb = Vec::with_capacity(512 * 512 * 3);
    let mut seed = 123_u32;
    for y in 0..512 {
        let v = y as f32 / 512. * TAU;
        for x in 0..512 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (seed >> 24) as f32 / 255. - 0.5;
            let u = x as f32 / 512. * TAU;
            let value = match kind {
                "checker" => {
                    if (x / 64 + y / 64) % 2 == 0 {
                        255.
                    } else {
                        96.
                    }
                }
                "linen" => {
                    215. + 14. * (u * 64.).cos()
                        + 14. * (v * 64.).cos()
                        + 12. * (u * 32.).sin() * (v * 32.).sin()
                        + 20. * noise
                }
                "brushed" => 231. + 7. * (v * 173.).cos() + 9. * (v * 89.).sin() + 16. * noise,
                _ => {
                    let ring = v * 11.
                        + (2. * u + v * 3.).sin() * 0.6
                        + 1.8 * (u + v * 2.).sin()
                        + 0.3 * (3. * u - v * 7.).cos();
                    223. + 10. * ring.sin() - 35. * (0.5 + 0.5 * ring.cos()).powi(5)
                        + 7. * (ring * 7.).sin()
                        + 19. * noise
                }
            };
            rgb.extend([value.clamp(0., 255.) as u8; 3])
        }
    }
    Texture {
        width: 512,
        height: 512,
        rgb,
    }
}

/// Remove faces that lost their area when corners were rounded to 32 bits,
/// without opening the surface.
fn flatten(points: &[Vec3], faces: &mut Vec<[usize; 3]>) {
    let thin = |f: &[usize; 3]| {
        let p = f.map(|i| points[i]);
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).try_normalize();
        normal.is_none_or(|n| {
            let [u, v, w] = p.map(|p| along(n, p));
            (v - u).perp_dot(w - u) == 0.
        })
    };
    if !faces.iter().any(thin) {
        return;
    }
    // Corners at one point become one corner. Faces along a vanished edge
    // disappear on both sides of it.
    let mut same = HashMap::new();
    for f in faces.iter_mut() {
        *f = f.map(|i| *same.entry(key(points[i].to_array())).or_insert(i));
    }
    faces.retain(|f| f[0] != f[1] && f[1] != f[2] && f[2] != f[0]);
    // What remains has a corner on its opposite side. Turn that side.
    for _ in 0..8 {
        let mut owner = HashMap::new();
        for (i, f) in faces.iter().enumerate() {
            for k in 0..3 {
                owner.insert((f[k], f[(k + 1) % 3]), i);
            }
        }
        let mut turned = std::collections::HashSet::new();
        for i in 0..faces.len() {
            if !thin(&faces[i]) || turned.contains(&i) {
                continue;
            }
            let f = faces[i];
            let k = (0..3)
                .max_by(|&x, &y| {
                    let side = |k: usize| points[f[k]].distance_squared(points[f[(k + 1) % 3]]);
                    side(x).total_cmp(&side(y))
                })
                .unwrap();
            let (a, b, c) = (f[k], f[(k + 1) % 3], f[(k + 2) % 3]);
            let Some(&j) = owner.get(&(b, a)).filter(|j| !turned.contains(*j)) else {
                continue;
            };
            let Some(d) = faces[j].into_iter().find(|&d| d != a && d != b) else {
                continue;
            };
            (faces[i], faces[j]) = ([c, a, d], [c, d, b]);
            turned.extend([i, j]);
        }
        if turned.is_empty() {
            return;
        }
    }
}

pub fn csg(a: &Draw, b: &Draw, op: &str) -> Res<Mesh> {
    use boolmesh::prelude::*;
    let kind = match op {
        "union" => OpType::Add,
        "difference" => OpType::Subtract,
        "intersect" => OpType::Intersect,
        _ => return Err("expected union, difference or intersect".into()),
    };
    let solid = |d: &Draw| -> Res<Manifold> {
        if d.mesh.indices.len() > 60_000 {
            return Err("boolean operand exceeds 20k triangles".into());
        }
        let positions: Vec<_> = d
            .mesh
            .positions
            .iter()
            .flat_map(|&p| {
                d.matrix
                    .transform_point3(p.into())
                    .to_array()
                    .map(|x| if x == 0. { 0. } else { x as f64 })
            })
            .collect();
        let mut indices: Vec<_> = d.mesh.indices.iter().map(|&i| i as usize).collect();
        if d.matrix.determinant() < 0. {
            indices.reverse()
        }
        Manifold::new(&positions, &indices)
    };
    std::panic::catch_unwind(|| {
        let result = compute_boolean(&solid(a)?, &solid(b)?, kind)?;
        if result.nf == 0 {
            return Err("boolean is empty".into());
        }
        let local = a.matrix.inverse();
        let points: Vec<Vec3> = result
            .ps
            .iter()
            .map(|p| local.transform_point3(Vec3::from_array(p.to_array().map(|x| x as f32))))
            .collect();
        let mut faces: Vec<[usize; 3]> = result
            .hs
            .as_chunks::<3>()
            .0
            .iter()
            .map(|f| {
                let mut f = [f[0].tail, f[1].tail, f[2].tail];
                if a.matrix.determinant() < 0. {
                    f.swap(1, 2)
                }
                f
            })
            .collect();
        flatten(&points, &mut faces);
        let mut out = Mesh::default();
        for face in faces {
            let p = face.map(|i| points[i]);
            let normal = (p[1] - p[0])
                .cross(p[2] - p[0])
                .try_normalize()
                .ok_or("degenerate boolean output")?;
            // A sliver far from the origin can round to a line there.
            let mut uvs = p.map(|p| along(normal, p));
            if (uvs[1] - uvs[0]).perp_dot(uvs[2] - uvs[0]) == 0. {
                uvs = p.map(|q| along(normal, q - p[0]));
            }
            for (point, uv) in p.into_iter().zip(uvs) {
                out.indices.push(out.positions.len() as u32);
                out.positions.push(point.into());
                out.normals.push(normal.into());
                out.uvs.push(uv.into());
            }
        }
        Ok(out)
    })
    .unwrap_or_else(|_| Err("boolean failed, try a non-tangent cut".into()))
}

/// Texture position on the axis plane a face looks at, in metres.
pub(crate) fn along(normal: Vec3, p: Vec3) -> Vec2 {
    let abs = normal.abs();
    if abs.z >= abs.x.max(abs.y) {
        Vec2::new(p.x, -p.y)
    } else if abs.x > abs.y {
        Vec2::new(p.y, -p.z)
    } else {
        Vec2::new(p.x, -p.z)
    }
}
/// Texture positions for a mesh that came without usable ones.
pub(crate) fn project(m: &Mesh) -> Mesh {
    let mut out = Mesh::default();
    for f in m.indices.as_chunks::<3>().0 {
        let p = f.map(|i| Vec3::from(m.positions[i as usize]));
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
        for p in p {
            out.indices.push(out.positions.len() as u32);
            out.positions.push(p.into());
            out.uvs.push(along(normal, p).into());
        }
    }
    out
}

pub(crate) fn key(p: [f32; 3]) -> [u32; 3] {
    p.map(crate::parse::f32_key)
}

pub fn shade(src: &Mesh, angle: f32) -> Res<Mesh> {
    let n_idx = src.indices.len();
    let mut out = Mesh {
        positions: Vec::with_capacity(n_idx),
        normals: Vec::with_capacity(n_idx),
        uvs: Vec::with_capacity(n_idx),
        indices: Vec::with_capacity(n_idx),
    };
    let smooth = angle > 0.;
    let mut neighbors = HashMap::new();
    for tri in src.indices.as_chunks::<3>().0 {
        let p = [0, 1, 2].map(|i| Vec3::from(src.positions[tri[i] as usize]));
        let n = (p[1] - p[0])
            .cross(p[2] - p[0])
            .try_normalize()
            .ok_or("zero-area triangle")?;
        for i in 0..3 {
            if smooth {
                let a = p[(i + 1) % 3] - p[i];
                let b = p[(i + 2) % 3] - p[i];
                let w = a.cross(b).length().atan2(a.dot(b));
                let list = neighbors.entry(key(p[i].into())).or_insert_with(Vec::new);
                if list.len() >= 1024 {
                    return Err("excessive vertex valence".into());
                }
                list.push((n, w));
            }
            out.indices.push(out.positions.len() as u32);
            out.positions.push(p[i].into());
            out.normals.push(n.into());
            out.uvs.push(src.uvs[tri[i] as usize]);
        }
    }
    if smooth {
        let threshold = angle.to_radians().cos();
        for (p, n) in out.positions.iter().zip(out.normals.iter_mut()) {
            let normal = Vec3::from(*n);
            let sum: Vec3 = neighbors[&key(*p)]
                .iter()
                .filter(|(v, _)| v.dot(normal) >= threshold)
                .map(|(v, w)| *v * *w)
                .sum();
            *n = sum.try_normalize().unwrap_or(normal).into()
        }
    }
    Ok(out)
}

pub fn audit(m: &Mesh) -> [usize; 3] {
    // Watertight triangle meshes reference each edge twice. Count only
    // zero, one or multiple incidents per direction. A non-manifold edge
    // must never wrap back to one after lots of overlapping triangles.
    let mut point_ids = HashMap::with_capacity(m.positions.len());
    let welded: Vec<u32> = m
        .positions
        .iter()
        .map(|&p| {
            let next = point_ids.len() as u32;
            *point_ids.entry(key(p)).or_insert(next)
        })
        .collect();
    let mut edges = HashMap::with_capacity(m.indices.len() / 2);
    let mut degenerate = 0;
    let mut bad_uv = 0;
    for face in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(m.positions[face[i] as usize]));
        if (b - a).cross(c - a).length_squared() == 0. {
            degenerate += 1;
        }
        let [u, v, w] = [0, 1, 2].map(|i| Vec2::from(m.uvs[face[i] as usize]));
        if (v - u).perp_dot(w - u) == 0. {
            bad_uv += 1
        }
        let [i0, i1, i2] = face.map(|i| welded[i as usize]);
        for (a, b) in [(i0, i1), (i1, i2), (i2, i0)] {
            let counts = edges.entry((a.min(b), a.max(b))).or_insert([0u8, 0]);
            let n = &mut counts[usize::from(a < b)];
            *n = n.saturating_add(1);
        }
    }
    [
        edges.values().filter(|&&v| v != [1, 1]).count(),
        degenerate,
        bad_uv,
    ]
}

/// The original maps command takes normal first and samples red for scalar maps.
pub(crate) fn maps(mat: &mut Material, dir: &Path, [normal, rough, metal]: [&str; 3]) -> Res<()> {
    mat.maps = crate::scene::load_maps(dir, rough, metal, normal, false)?;
    if rough != "-" {
        mat.roughness = 1.;
    }
    if metal != "-" {
        mat.metallic = 1.;
    }
    Ok(())
}

pub(crate) fn wear(mat: &mut Material, seed: u32, size: u32, amount: f32) -> Res<()> {
    if !(64..=2048).contains(&size) || !size.is_power_of_two() || !(0.0..=1.).contains(&amount) {
        return Err("wear needs size 64..2048 power of two and amount 0..1".into());
    }
    if mat.channels().iter().any(Option::is_some) {
        return Err("wear needs a plain material and this one already has maps. dress has wear=0..1, layer adds dirt over maps".into());
    }
    let noise = |x: u32, y: u32| {
        crate::parse::mix32(seed ^ x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x85ebca6b)) as f32
            / u32::MAX as f32
    };
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    let tex = |channels| Texture {
        width: size,
        height: size,
        rgb: Vec::with_capacity((size * size * channels) as usize),
    };
    let (mut base, mut rough, mut metal, mut normal) = (tex(3), tex(1), tex(1), tex(3));
    for y in 0..size {
        for x in 0..size {
            let grain = noise(x, y) - 0.5;
            let u = x as f32 / size as f32;
            let v = y as f32 / size as f32;
            let row = (v * 512. + u * 7. + (u * 13.).sin()).floor() as u32;
            let scratch = if noise(row, 11) > 0.93 && (u - noise(row, 13)).abs() < 0.19 {
                amount
            } else {
                0.
            };
            let dirt =
                amount * (v.powi(4) * 0.6 + noise(x / 9, y / 9) * 0.16 + grain * 0.12).max(0.);
            base.rgb.extend([byte(1. - dirt * 0.6 + scratch * 0.15); 3]);
            rough.rgb.push(byte(
                mat.roughness + dirt * 0.65 - scratch * 0.35 + grain * amount * 0.1,
            ));
            metal.rgb.push(byte(mat.metallic * (1. - dirt)));
            let n = Vec3::new(
                grain * amount * 0.12,
                (noise(x / 10, y) - 0.5) * (amount * 0.14 + scratch),
                1.,
            )
            .normalize();
            normal.rgb.extend(n.to_array().map(|c| byte(c * 0.5 + 0.5)));
        }
    }
    mat.texture = Some(Arc::new(base));
    mat.maps.normal = Some(Arc::new(normal));
    mat.maps.roughness = Some(Arc::new(rough));
    mat.maps.metallic = Some(Arc::new(metal));
    Ok(())
}
