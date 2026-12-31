//! Charting, albedo transfer and texture-painting guides. The geometry stays
//! in object space. Only atlas density and normal references use world space.
mod cavity;
mod finish;
pub(crate) use finish::repack_finish;
pub(crate) mod tangent;
use crate::{Draw, Mesh, Texture};
pub use cavity::cavity;
pub(crate) use cavity::{Curvature, preflight};
use glam::{DVec2, Mat3, Vec2, Vec3};
use serde_json::json;
pub use tangent::tangents;
use uvunwrap::{Density, MeshInput, Options, Packing};

type Items = [(String, Draw)];
type Result<T> = std::result::Result<T, String>;
/// Corners, triangles, and the corner of the mesh each came from.
type Welded = (Vec<[f32; 3]>, Vec<u32>, Vec<u32>);

fn validate(items: &Items, size: u32, padding: u32) -> Result<()> {
    if items.is_empty() {
        return Err("no objects selected for atlas".into());
    }
    if !(64..=4096).contains(&size) || padding > 32 || padding * 2 >= size {
        return Err("atlas requires size 64..4096 and padding 0..32 below half of size".into());
    }
    for (name, d) in items {
        let m = &d.mesh;
        if d.mat.texture.as_ref().is_some_and(|t| {
            t.width == 0
                || t.height == 0
                || t.width > 4096
                || t.height > 4096
                || t.rgb.len() != t.width as usize * t.height as usize * 3
        }) {
            return Err(format!("{name}: invalid source texture"));
        }
        if m.indices.is_empty()
            || !m.indices.len().is_multiple_of(3)
            || m.indices.iter().any(|&i| i as usize >= m.positions.len())
            || m.positions.len() != m.normals.len()
            || m.positions.len() != m.uvs.len()
            || !d.matrix.is_finite()
            || d.matrix.determinant() == 0.
        {
            return Err(format!(
                "{name}: atlas requires valid indexed triangles and an invertible transform"
            ));
        }
    }
    Ok(())
}

/// Unwrap each instance independently while preserving the original triangle
/// and corner order. The returned atlas covers one square image in UV space.
pub fn unwrap(items: &Items, size: u32, padding: u32) -> Result<Vec<Mesh>> {
    validate(items, size, padding)?;
    // Strip legacy UV seams before charting. Keep exactly coincident corners
    // with different normals distinct, so authored hard edges can guide cuts.
    // Triangles in `alone` share no corner with others.
    let weld = |alone: &std::collections::HashSet<(usize, usize)>| -> Vec<Welded> {
        let each = |(item, (_, d)): (usize, &(String, Draw))| {
            let mut ids = std::collections::HashMap::new();
            let scale = Vec3::new(
                d.matrix.x_axis.length(),
                d.matrix.y_axis.length(),
                d.matrix.z_axis.length(),
            );
            let mut positions = Vec::new();
            let mut refs = Vec::new();
            let indices: Vec<u32> = d
                .mesh
                .indices
                .iter()
                .enumerate()
                .map(|(corner, &i)| {
                    let k = i as usize;
                    let p = d.mesh.positions[k];
                    let n = d.mesh.normals[k];
                    let own = alone.contains(&(item, corner / 3)).then_some(corner);
                    let key = (
                        p.map(crate::parse::f32_key),
                        n.map(crate::parse::f32_key),
                        own,
                    );
                    *ids.entry(key).or_insert_with(|| {
                        positions.push((Vec3::from(p) * scale).into());
                        refs.push(i);
                        (positions.len() - 1) as u32
                    })
                })
                .collect();
            (positions, indices, refs)
        };
        items.iter().enumerate().map(each).collect()
    };
    let mut canonical = weld(&Default::default());
    let corners: usize = canonical.iter().map(|m| m.1.len()).sum();
    let options = Options {
        density: Density::Auto { page_size: size },
        padding,
        // Bound placement work on entire assemblies and larger atlas requests.
        packing: if items.len() > 32 || corners > 120_000 || size > 1536 {
            Packing::Fast
        } else {
            Packing::Shape
        },
        ..Default::default()
    };
    let run = |meshes: &[Welded], options: &Options| {
        let inputs: Vec<_> = meshes.iter().map(|m| MeshInput::new(&m.0, &m.1)).collect();
        uvunwrap::generate(&inputs, options).map_err(|e| format!("unwrap failed: {e}"))
    };
    let fits = |a: &uvunwrap::Atlas| a.page_count == 1 && a.meshes.len() == items.len();
    // Seen flat, a triangle of a thin folded plate can end up as a line.
    // Flatter charts with more seams keep its area.
    let folded = |a: &uvunwrap::Atlas| -> std::collections::HashSet<(usize, usize)> {
        let line = |m: &uvunwrap::OutputMesh, t: &[u32; 3]| {
            let [p, q, r] = t.map(|i| Vec2::from(m.vertices[i as usize].uv).as_dvec2());
            (q - p).perp_dot(r - p) == 0.
                && p.distance(q).max(p.distance(r)) * f64::from(size) >= 1.
        };
        let each = (a.meshes.iter().enumerate()).flat_map(|(item, m)| {
            let faces = m.indices.as_chunks::<3>().0.iter().enumerate();
            faces
                .filter(move |(_, t)| line(m, t))
                .map(move |(face, _)| (item, face))
        });
        each.collect()
    };
    let mut atlas = run(&canonical, &options)?;
    for angle in [45., 25., 10.] {
        if !fits(&atlas) || folded(&atlas).is_empty() {
            break;
        }
        let next = run(
            &canonical,
            &Options {
                max_chart_angle: angle,
                ..options
            },
        )?;
        if fits(&next) {
            atlas = next;
        }
    }
    // What is a line even so gets a chart of its own.
    let mut alone = folded(&atlas);
    for _ in 0..3 {
        if !fits(&atlas) || folded(&atlas).is_empty() {
            break;
        }
        let split = weld(&alone);
        let next = run(&split, &options)?;
        if !fits(&next) {
            break;
        }
        (atlas, canonical) = (next, split);
        alone.extend(folded(&atlas));
    }
    if !fits(&atlas) {
        return Err(
            "charts do not fit one page, increase size or reduce padding or selection".into(),
        );
    }
    // Auto packing may crop unused rows. Undo normalization against the crop
    // so a square PNG has the intended texel density in both dimensions.
    let scale = Vec2::new(atlas.width as f32, atlas.height as f32) / size as f32;
    let offset = (Vec2::ONE - scale) * 0.5;
    items
        .iter()
        .zip(atlas.meshes)
        .zip(canonical)
        .map(|(((name, draw), packed), (_, indices, refs))| {
            let m = &draw.mesh;
            if packed.indices.len() != m.indices.len() {
                return Err(format!("{name}: unwrap changed triangle count"));
            }
            let mut out = Mesh {
                positions: Vec::with_capacity(packed.vertices.len()),
                normals: Vec::with_capacity(packed.vertices.len()),
                uvs: Vec::with_capacity(packed.vertices.len()),
                indices: packed.indices,
            };
            for v in &packed.vertices {
                let i = refs[v.xref as usize] as usize;
                if v.page != Some(0) || i >= m.positions.len() {
                    return Err(format!("{name}: degenerate geometry cannot be charted"));
                }
                out.positions.push(m.positions[i]);
                out.normals.push(m.normals[i]);
                out.uvs.push((Vec2::from(v.uv) * scale + offset).into());
            }
            if out
                .indices
                .iter()
                .zip(&indices)
                .any(|(&to, &from)| packed.vertices[to as usize].xref != from)
            {
                return Err(format!("{name}: unwrap changed triangle order"));
            }
            Ok(out)
        })
        .collect()
}

// Pixel centers use one half-open edge convention. A diagonal shared by two
// triangles must yield exactly one sample even with reversed triangle winding.
fn raster_centers(
    mesh: &Mesh,
    size: u32,
    name: &str,
    occupied: &mut [u8],
    mut emit: impl FnMut(usize, usize, Vec3, f32),
) -> Result<Vec<usize>> {
    let mut tiny = Vec::new();
    let point = |i: u32| DVec2::from(Vec2::from(mesh.uvs[i as usize])) * size as f64;
    for (face, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        if face.is_multiple_of(1024) {
            crate::operation::checkpoint()?;
        }
        let mut seen = false;
        let p = tri.map(point);
        let lo = p[0].min(p[1]).min(p[2]);
        let hi = p[0].max(p[1]).max(p[2]);
        if p.iter().any(|q| !q.is_finite())
            || lo.min_element() < 0.
            || hi.max_element() > size as f64
        {
            return Err(format!(
                "{name}: UVs outside 0..1, unwrap selection before painting"
            ));
        }
        let signed_area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
        if signed_area == 0. {
            if (hi - lo).max_element() < 1. {
                // Too small for a pixel of its own.
                continue;
            }
            return Err(format!(
                "{name}: UV triangle {face} is collapsed, unwrap first"
            ));
        }
        let ccw = signed_area > 0.;
        let area = signed_area.abs();
        let edges = [0, 1, 2].map(|i| {
            let a = p[(i + if ccw { 1 } else { 2 }) % 3];
            let b = p[(i + if ccw { 2 } else { 1 }) % 3];
            let edge = b - a;
            let inclusive = edge.y > 0. || (edge.y == 0. && edge.x < 0.);
            // Line in implicit form. Opposite directions evaluate to exact negatives.
            (
                -edge.y,
                edge.x,
                a.perp_dot(b),
                inclusive,
                1. / edge.length(),
            )
        });
        // Tiny triangles use thinner wire; avoid covering dense tessellation.
        let wire = (area.sqrt() / 10.).clamp(0.08, 1.);
        for y in lo.y.floor() as usize..hi.y.ceil() as usize {
            if y.is_multiple_of(64) && hi.y - lo.y > 64. {
                crate::operation::checkpoint()?;
            }
            let cy = y as f64 + 0.5;
            let row = edges.map(|(_, b, c, _, _)| cy * b + c);
            'col: for x in lo.x.floor() as usize..hi.x.ceil() as usize {
                let cx = x as f64 + 0.5;
                let mut bary = [0f32; 3];
                let mut nearest = f64::MAX;
                for i in 0..3 {
                    let (a, _, _, inc, inv_len) = edges[i];
                    let e = cx * a + row[i];
                    if e < 0. || (e == 0. && !inc) {
                        continue 'col;
                    }
                    bary[i] = (e / area) as f32;
                    nearest = nearest.min(e * inv_len);
                }
                let idx = y * size as usize + x;
                if occupied[idx] != 0 {
                    return Err(format!(
                        "{name}: overlapping UVs at ({x},{y}), unwrap the whole selection first"
                    ));
                }
                seen = true;
                occupied[idx] = 255;
                let line = ((0.9 - nearest).max(0.) * wire) as f32;
                emit(idx, face, Vec3::from(bary), line);
            }
        }
        if !seen {
            tiny.push(face);
        }
    }
    Ok(tiny)
}

// Very thin bevels or distant details can occupy less than a texel. Reserve
// uncovered texels along each such triangle's long axis after all center
// samples have claimed their texels. Never overwrite an interior sample.
pub(crate) fn raster(
    items: &Items,
    targets: Option<&[Mesh]>,
    size: u32,
    occupied: &mut [u8],
    mut emit: impl FnMut(usize, usize, usize, Vec3, f32),
) -> Result<()> {
    let mut tiny = Vec::with_capacity(items.len());
    let mut counts = vec![0usize; items.len()];
    let layout = |k: usize| targets.map_or(&*items[k].1.mesh, |ms| &ms[k]);
    for (k, (name, _)) in items.iter().enumerate() {
        tiny.push(raster_centers(
            layout(k),
            size,
            name,
            occupied,
            |i, f, b, line| {
                counts[k] += 1;
                emit(k, i, f, b, line);
            },
        )?);
    }
    for (k, missing) in tiny.into_iter().enumerate() {
        let m = layout(k);
        let side = size as usize;
        for (i, f) in missing.into_iter().enumerate() {
            if i.is_multiple_of(256) {
                crate::operation::checkpoint()?;
            }
            let p = [0, 1, 2].map(|j| {
                DVec2::from(Vec2::from(m.uvs[m.indices[f * 3 + j] as usize])) * size as f64
            });
            let mut axis = 0;
            let mut len = 0f64;
            for j in 0..3 {
                let dist = p[j].distance_squared(p[(j + 1) % 3]);
                if dist > len {
                    len = dist;
                    axis = j
                }
            }
            let steps = (2. * len.sqrt()).ceil().max(1.) as usize;
            let (a, b, c) = (axis, (axis + 1) % 3, (axis + 2) % 3);
            for j in 0..steps {
                let t = (j as f64 + 0.5) / steps as f64;
                let spread = (1. - (t * 2. - 1.).abs()) / 3.;
                let v = 1. - spread;
                let w = [(1. - t) * v, t * v, spread];
                let center = p[a] * w[0] + p[b] * w[1] + p[c] * w[2];
                let idx =
                    (center.y as usize).min(side - 1) * side + (center.x as usize).min(side - 1);
                if occupied[idx] != 0 {
                    continue;
                }
                let mut bary = Vec3::ZERO;
                bary[a] = w[0] as f32;
                bary[b] = w[1] as f32;
                bary[c] = w[2] as f32;
                occupied[idx] = 255;
                counts[k] += 1;
                emit(k, idx, f, bary, 0.);
            }
        }
        if counts[k] == 0 {
            return Err(format!(
                "{}: no texels, increase size or unwrap separately",
                items[k].0
            ));
        }
    }
    Ok(())
}

pub(crate) fn srgb(c: Vec3) -> [u8; 3] {
    c.to_array().map(crate::media::linear_to_srgb_u8)
}
pub(crate) fn albedo(d: &Draw, face: usize, bary: Vec3) -> Vec3 {
    let color = Vec3::from(d.mat.color);
    if let Some(t) = &d.mat.texture {
        let uv = d.tri_uvs(face);
        color * crate::view::texture(t, uv[0] * bary.x + uv[1] * bary.y + uv[2] * bary.z)
    } else {
        color
    }
}
pub(crate) fn texel_srgb(d: &Draw, size: u32, i: usize, f: usize, b: Vec3) -> [u8; 3] {
    match &d.mat.texture {
        Some(t) if t.width == size && t.height == size && d.mat.color == [1.; 3] => {
            t.rgb.as_chunks::<3>().0[i]
        }
        _ => srgb(albedo(d, f, b)),
    }
}
pub(crate) fn bake_base(items: &Items, size: u32, padding: u32) -> Result<Texture> {
    let mut tex = empty(size);
    let mut occupied = vec![0; (size * size) as usize];
    let px = pixels(&mut tex.rgb);
    raster(items, None, size, &mut occupied, |k, i, f, w, _| {
        px[i] = texel_srgb(&items[k].1, size, i, f, w);
    })?;
    bleed_in_place(&mut tex, &mut occupied, padding);
    Ok(tex)
}

pub(crate) fn empty(size: u32) -> Texture {
    Texture {
        width: size,
        height: size,
        rgb: vec![0; size as usize * size as usize * 3],
    }
}
fn pixels(s: &mut [u8]) -> &mut [[u8; 3]] {
    s.as_chunks_mut::<3>().0
}

fn seed_frontier(mask: &[u8], w: usize, h: usize) -> Vec<(u16, u16)> {
    let mut frontier = Vec::new();
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let i = row + x;
            if mask[i] == 0 {
                continue;
            }
            if (x > 0 && mask[i - 1] == 0)
                || (x + 1 < w && mask[i + 1] == 0)
                || (y > 0 && mask[i - w] == 0)
                || (y + 1 < h && mask[i + w] == 0)
            {
                frontier.push((x as u16, y as u16));
            }
        }
    }
    frontier
}

/// Simultaneous 8-connected expansion with orthogonal-first priority per ring so
/// axis-aligned UV edges never suffer 45-degree diagonal stealing.
pub(crate) fn bleed_in_place(t: &mut Texture, mask: &mut [u8], padding: u32) {
    if padding == 0 || t.width == 0 || t.height == 0 {
        return;
    }
    let (w, h) = (t.width as usize, t.height as usize);
    let px = pixels(&mut t.rgb);
    let mut frontier = seed_frontier(mask, w, h);
    let mut next = Vec::new();
    const ORTHO: [(isize, isize); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
    const DIAG: [(isize, isize); 4] = [(-1, -1), (1, -1), (-1, 1), (1, 1)];
    for _ in 0..padding {
        if frontier.is_empty() {
            break;
        }
        for offsets in [&ORTHO, &DIAG] {
            for &(x, y) in &frontier {
                let (xi, yi) = (x as usize, y as usize);
                let src = px[yi * w + xi];
                for &(dx, dy) in offsets {
                    let nx = xi as isize + dx;
                    let ny = yi as isize + dy;
                    if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                        let (ux, uy) = (nx as usize, ny as usize);
                        let j = uy * w + ux;
                        if mask[j] == 0 {
                            mask[j] = 255;
                            px[j] = src;
                            next.push((ux as u16, uy as u16));
                        }
                    }
                }
            }
        }
        frontier.clear();
        std::mem::swap(&mut frontier, &mut next);
    }
}

pub(crate) fn bleed(t: &mut Texture, mut mask: Vec<u8>, padding: u32) {
    bleed_in_place(t, &mut mask, padding);
}

pub(crate) fn bleed_mask(mask: &mut [u8], w: u32, h: u32, padding: u32) {
    if padding == 0 || w == 0 || h == 0 {
        return;
    }
    let (w, h) = (w as usize, h as usize);
    let mut frontier = seed_frontier(mask, w, h);
    let mut next = Vec::new();
    for _ in 0..padding {
        if frontier.is_empty() {
            break;
        }
        for &(x, y) in &frontier {
            let (xi, yi) = (x as usize, y as usize);
            for yy in yi.saturating_sub(1)..=(yi + 1).min(h - 1) {
                for xx in xi.saturating_sub(1)..=(xi + 1).min(w - 1) {
                    let j = yy * w + xx;
                    if mask[j] == 0 {
                        mask[j] = 255;
                        next.push((xx as u16, yy as u16));
                    }
                }
            }
        }
        frontier.clear();
        std::mem::swap(&mut frontier, &mut next);
    }
}

pub fn bake(old_items: &Items, new_meshes: &[Mesh], size: u32, padding: u32) -> Result<Texture> {
    validate(old_items, size, padding)?;
    if old_items.len() != new_meshes.len() {
        return Err("atlas needs one new mesh per source".into());
    }
    let mut t = empty(size);
    let px = pixels(&mut t.rgb);
    let mut mask = vec![0; px.len()];
    for ((name, d), m) in old_items.iter().zip(new_meshes) {
        if d.mesh.indices.len() != m.indices.len()
            || m.indices.iter().any(|&i| i as usize >= m.uvs.len())
        {
            return Err(format!("{name}: incompatible atlas target"));
        }
    }
    let flat: Vec<_> = old_items
        .iter()
        .map(|(_, d)| srgb(d.mat.color.into()))
        .collect();
    raster(
        old_items,
        Some(new_meshes),
        size,
        &mut mask,
        |k, i, f, b, _| {
            let d = &old_items[k].1;
            px[i] = if d.mat.texture.is_none() {
                flat[k]
            } else {
                srgb(albedo(d, f, b))
            };
        },
    )?;
    bleed(&mut t, mask, padding);
    Ok(t)
}

pub fn paint(items: &Items, texture: &Texture, padding: u32) -> Result<Texture> {
    let size = texture.width;
    validate(items, size, padding)?;
    if texture.height != size || texture.rgb.len() != size as usize * size as usize * 3 {
        return Err("painting requires an opaque square RGB image".into());
    }
    let mut out = empty(size);
    let px = pixels(&mut out.rgb);
    let src = texture.rgb.as_chunks::<3>().0;
    let mut mask = vec![0; px.len()];
    raster(items, None, size, &mut mask, |_, i, _, _, _| px[i] = src[i])?;
    bleed(&mut out, mask, padding);
    Ok(out)
}

pub(crate) fn png(size: u32, data: &[u8], kind: png::ColorType) -> Result<Vec<u8>> {
    crate::media::encode_png(size, size, kind, data, true)
}

// Keep the first 4,096 UV-kit labels stable. Each subsequent bank uses a
// different position within the 14-step channel spacing of that palette.
pub(crate) fn label(i: usize) -> [u8; 3] {
    let k = (i + 1) * 2659;
    let bank = ((i >> 12) & 7) as u8;
    [8, 4, 0].map(|shift| 40 - bank + 14 * ((k >> shift) & 15) as u8)
}
#[test]
fn uv_labels_cover_a_full_scene() {
    let labels: std::collections::HashSet<_> = (0..crate::scene::MAX_OBJECTS).map(label).collect();
    assert_eq!(labels.len(), crate::scene::MAX_OBJECTS);
    assert_eq!(label(0), [180, 124, 82]);
}

#[derive(Default)]
struct Legend {
    samples: usize,
    lo: [usize; 2],
    hi: [usize; 2],
    normals: Vec3,
}
impl Legend {
    fn add(&mut self, x: usize, y: usize, n: Vec3) {
        if self.samples == 0 {
            self.lo = [x, y]
        }
        self.samples += 1;
        self.lo = [x.min(self.lo[0]), y.min(self.lo[1])];
        self.hi = [x.max(self.hi[0]), y.max(self.hi[1])];
        self.normals += n;
    }
    fn info(&self) -> serde_json::Value {
        let mean = self.normals / self.samples.max(1) as f32;
        json!({
            "pixels":self.samples,
            "bounds_inclusive":[self.lo[0],self.lo[1],self.hi[0],self.hi[1]],
            "mean_normal": mean.to_array().map(|s|(f64::from(s)*1000.).round()/1000.),
        })
    }
}

// Group faces whose UV corners coincide. Chart boundaries may already be
// split into many duplicate vertices for hard normals and smoothing groups.
/// Returns one zero-based UV island index per triangle, plus island count.
/// Indices are local to this object, ordered by the first face encountered.
pub fn islands(m: &Mesh) -> (Vec<usize>, usize) {
    use std::collections::HashMap;
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut parents: Vec<_> = (0..m.indices.len() / 3).collect();
    let mut corners = HashMap::new();
    for (i, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        for &v in t {
            let coord = (
                m.uvs[v as usize].map(crate::parse::f32_key),
                m.positions[v as usize].map(crate::parse::f32_key),
            );
            let other = *corners.entry(coord).or_insert(i);
            let a = root(&mut parents, i);
            let b = root(&mut parents, other);
            parents[a] = b;
        }
    }
    let mut ids = HashMap::new();
    let labels = (0..parents.len())
        .map(|i| {
            let n = ids.len();
            *ids.entry(root(&mut parents, i)).or_insert(n)
        })
        .collect();
    (labels, ids.len())
}

pub fn kit(items: &Items, size: u32, padding: u32) -> Result<Vec<(String, Vec<u8>)>> {
    validate(items, size, padding)?;
    let side = size as usize;
    let mut mask = vec![0u8; side * side];
    let mut parts = empty(size);
    let mut guide = empty(size);
    let mut normals = empty(size);
    let mut base = empty(size);
    let p = pixels(&mut parts.rgb);
    let g = pixels(&mut guide.rgb);
    g.fill([245, 241, 229]);
    let n = pixels(&mut normals.rgb);
    let b = pixels(&mut base.rgb);
    let mut manifest = Vec::new();
    let mut summary = String::new();
    let mut missed = 0usize;
    let mut total_islands = 0usize;
    let mut count = 0usize;
    struct Part {
        normal: Mat3,
        flat: [u8; 3],
        cloth: Vec3,
        tint: [u8; 3],
        labels: Vec<usize>,
        charts: Vec<Legend>,
        object: Legend,
    }
    let mut legend: Vec<_> = items
        .iter()
        .enumerate()
        .map(|(id, (_, d))| {
            let normal = Mat3::from_mat4(d.matrix).inverse().transpose();
            let tint = label(id);
            let flat = srgb(d.mat.color.into());
            let (labels, num) = islands(&d.mesh);
            let charts = (0..num).map(|_| Legend::default()).collect();
            let cloth =
                Vec3::from_array(tint.map(f32::from)).lerp(Vec3::new(250., 245., 233.), 0.34);
            Part {
                normal,
                tint,
                flat,
                labels,
                charts,
                cloth,
                object: Legend::default(),
            }
        })
        .collect();
    raster(items, None, size, &mut mask, |k, i, f, bary, line| {
        let d = &items[k].1;
        let part = &mut legend[k];
        let [v0, v1, v2] =
            [0, 1, 2].map(|j| Vec3::from(d.mesh.normals[d.mesh.indices[f * 3 + j] as usize]));
        let dir = (part.normal * (v0 * bary.x + v1 * bary.y + v2 * bary.z)).normalize_or_zero();
        let (x, y) = (i % side, i / side);
        part.charts[part.labels[f]].add(x, y, dir);
        part.object.add(x, y, dir);
        n[i] = dir.to_array().map(|v| ((v + 1.) * 127.5).round() as u8);
        p[i] = part.tint;
        // With unchanged UVs the current image already lives on this grid.
        // Preserve original pixel values for a lossless kit round-trip,
        // including subpixel fallback samples near the island boundary.
        b[i] = if d.mat.texture.is_none() {
            part.flat
        } else {
            texel_srgb(d, size, i, f, bary)
        };
        g[i] = part
            .cloth
            .lerp(Vec3::new(36., 52., 63.), line)
            .to_array()
            .map(|v| v.round() as u8);
    })?;
    for (
        (name, _),
        Part {
            charts,
            object,
            tint,
            labels,
            ..
        },
    ) in items.iter().zip(legend)
    {
        let num = charts.len();
        let skipped = charts.iter().filter(|c| c.samples == 0).count();
        missed += skipped;
        total_islands += num;
        count += object.samples;
        let [r, green, blue] = tint;
        let color = format!("#{r:02x}{green:02x}{blue:02x}");
        if items.len() <= 24 {
            summary += &format!("\n{color}  {name}");
        }
        let mut info = object.info();
        info["part"] = json!(name);
        info["parts_rgb"] = json!(color);
        info["triangles"] = json!(labels.len());
        info["island_count"] = json!(num);
        info["unsampled_islands"] = json!(skipped);
        info["islands"] = json!(
            charts
                .iter()
                .enumerate()
                .map(|(index, c)| {
                    let mut info = c.info();
                    info["index"] = json!(index);
                    info
                })
                .collect::<Vec<_>>()
        );
        manifest.push(info);
    }

    // Emphasize seam boundaries separately from the triangle lines. Keep
    // reference marks out of base.png so a direct reimport stays clean.
    for i in 0..mask.len() {
        if mask[i] == 0 {
            continue;
        }
        let x = i % side;
        if i < side
            || i + side >= mask.len()
            || x == 0
            || x + 1 == side
            || [i - 1, i + 1, i - side, i + side]
                .iter()
                .any(|&j| mask[j] == 0 || p[j] != p[i])
        {
            g[i] = [35, 47, 53];
        }
    }

    let data = json!({
        "schema":"forge.uvkit.v1","size":size,"padding":padding,
        "origin":"top left, +U right, +V down. Bounds are [min_x,min_y,max_x,max_y] inclusive.",
        "normal_space":"world XYZ. RGB encodes normal * 0.5 + 0.5. Orientation reference only.",
        "coverage_pixels":count,
        "island_count":total_islands,"unsampled_islands":missed,
        "objects":manifest
    });
    let prompt=format!(
"Edit base.png into an unlit game-ready albedo texture. Keep its exact {size} by {size} pixel square layout.
Use mask.png as a selection. Paint only white areas. Fill each island up to its edge.
Keep all islands at their current position, orientation and scale. Preserve alignment at matching seams.
Use guide.png for mesh edges and parts.png for object labels. normals.png shows world-space directions.
Apply the requested design across connected surfaces. Leave wire lines, mask colors, lighting, highlights, shadows, labels and borders out of the result.
Return one opaque RGB 8-bit sRGB PNG at the same dimensions. No crop, rotation, perspective, rearrangement or tiled previews.
The label key is in manifest.json.{summary}\n");
    let mut files = Vec::new();
    files.push((
        "mask.png".into(),
        png(size, &mask, png::ColorType::Grayscale)?,
    ));
    bleed(&mut base, mask, padding);
    for (name, texture) in [
        ("base.png", base),
        ("guide.png", guide),
        ("parts.png", parts),
        ("normals.png", normals),
    ] {
        files.push((name.into(), png(size, &texture.rgb, png::ColorType::Rgb)?));
    }
    files.push((
        "manifest.json".into(),
        serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?,
    ));
    files.push(("prompt.txt".into(), prompt.into_bytes()));
    Ok(files)
}

pub(super) fn repack_tangent(
    from_mesh: &Mesh,
    to_mesh: &Mesh,
    face: usize,
    b: Vec3,
    d: &Draw,
) -> Mat3 {
    let ids = from_mesh.indices.as_chunks::<3>().0[face].map(|j| j as usize);
    let [n0, n1, n2] = ids.map(|j| Vec3::from(from_mesh.normals[j]));
    let transform = Mat3::from_mat4(d.matrix);
    let n = (d.normal_matrix() * (n0 * b.x + n1 * b.y + n2 * b.z)).normalize_or(Vec3::Z);
    let from = crate::view::tangent_frame(from_mesh, face, n, transform);
    let to = crate::view::tangent_frame(to_mesh, face, n, transform);
    to.transpose() * from
}

/// Transfer linear channels separately. A chart rotation changes the tangent frame,
/// so transform normal samples via world space before padding each island.
pub(crate) fn repack_maps(
    items: &mut Items,
    meshes: &[Mesh],
    size: u32,
    padding: u32,
) -> Result<()> {
    repack_page(items, meshes, size, padding, false)
}

/// Independent pages can merge objects from materials with different
/// constants. Encode those values even if no source uses a scalar texture.
pub(crate) fn repack_page(
    items: &mut Items,
    meshes: &[Mesh],
    size: u32,
    padding: u32,
    include_factors: bool,
) -> Result<()> {
    for slot in 1..=3 {
        let is_normal = slot == 3;
        if (is_normal || !include_factors)
            && !items.iter().any(|(_, d)| d.mat.channels()[slot].is_some())
        {
            continue;
        }
        let mut dst = empty(size);
        let px = pixels(&mut dst.rgb);
        let mut mask = vec![0; px.len()];
        raster(items, Some(meshes), size, &mut mask, |k, i, f, b, _| {
            let d = &items[k].1;
            let Some(tex) = d.mat.channels()[slot] else {
                px[i] = if is_normal {
                    [128, 128, 255]
                } else {
                    [((if slot == 1 {
                        d.mat.roughness
                    } else {
                        d.mat.metallic
                    }) * 255.)
                        .round() as u8; 3]
                };
                return;
            };
            let [a0, a1, a2] = d.tri_uvs(f);
            let mut v = crate::view::sample_map(tex, a0 * b.x + a1 * b.y + a2 * b.z, false);
            if is_normal {
                let xform = repack_tangent(&d.mesh, &meshes[k], f, b, d);
                v = (xform * (2. * v - 1.)).normalize_or(Vec3::Z) * 0.5 + 0.5;
            }
            px[i] = v.to_array().map(|s| (s * 255.).round() as u8);
        })?;
        bleed_in_place(&mut dst, &mut mask, padding);
        if !is_normal {
            dst.compact_red();
        }
        let shared = std::sync::Arc::new(dst);
        for (_, d) in items.iter_mut() {
            let channel = match slot {
                1 => &mut d.mat.maps.roughness,
                2 => &mut d.mat.maps.metallic,
                _ => &mut d.mat.maps.normal,
            };
            *channel = Some(shared.clone());
        }
    }
    Ok(())
}

/// Rasterize `items` serially while evaluating per-texel work in parallel
/// bounded batches with shared cancellation and work-budget enforcement.
/// Returns `Ok(false)` if the work budget is exhausted.
#[allow(clippy::too_many_arguments)]
pub(crate) fn parallel_raster<R: Send>(
    items: &Items,
    size: u32,
    mask: &mut [u8],
    min_size: u32,
    batch: usize,
    chunk: usize,
    limit: u64,
    eval: impl Fn(usize, usize, Vec3, &mut u64) -> Option<R> + Sync,
    mut scatter: impl FnMut(usize, usize, R),
) -> Result<bool> {
    use rayon::prelude::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    let token = crate::operation::token();
    let parallel = size >= min_size && rayon::current_num_threads() > 1;
    let spent = AtomicU64::new(0);
    let mut serial_budget = limit;
    let mut exhausted = false;
    struct Job<R> {
        k: u32,
        i: u32,
        f: u32,
        w: Vec3,
        out: Option<R>,
    }
    let mut queue: Vec<Job<R>> = Vec::with_capacity(if parallel { batch } else { 0 });
    let flush = |queue: &mut Vec<Job<R>>,
                 scatter: &mut dyn FnMut(usize, usize, R),
                 exhausted: &mut bool| {
        if queue.is_empty() {
            return;
        }
        queue
            .par_chunks_mut(chunk)
            .with_min_len(2)
            .for_each(|slice| {
                let used = spent.load(Ordering::Relaxed);
                if used >= limit || token.cancelled() {
                    return;
                }
                let start = limit - used;
                let mut local = start;
                let mut hit_limit = false;
                for job in slice {
                    if token.cancelled() {
                        return;
                    }
                    if let Some(res) = eval(job.k as usize, job.f as usize, job.w, &mut local) {
                        job.out = Some(res);
                    } else {
                        hit_limit = true;
                        break;
                    }
                }
                let delta = start - local;
                if hit_limit
                    || spent
                        .fetch_add(delta, Ordering::Relaxed)
                        .saturating_add(delta)
                        >= limit
                {
                    spent.store(limit, Ordering::Relaxed);
                }
            });
        for job in queue.drain(..) {
            if let Some(res) = job.out {
                scatter(job.i as usize, job.f as usize, res);
            } else {
                *exhausted = true;
            }
        }
    };
    raster(items, None, size, mask, |k, i, f, w, _| {
        if exhausted || token.cancelled() {
            return;
        }
        if parallel {
            if spent.load(Ordering::Relaxed) >= limit {
                exhausted = true;
                return;
            }
            queue.push(Job {
                k: k as u32,
                i: i as u32,
                f: f as u32,
                w,
                out: None,
            });
            if queue.len() == batch {
                flush(&mut queue, &mut scatter, &mut exhausted);
            }
        } else if let Some(res) = eval(k, f, w, &mut serial_budget) {
            scatter(i, f, res);
        } else {
            exhausted = true;
        }
    })?;
    flush(&mut queue, &mut scatter, &mut exhausted);
    token.check()?;
    Ok(!exhausted && spent.load(Ordering::Relaxed) < limit)
}

/// Project detailed geometry onto the receiver's existing UV charts. Any miss
/// aborts rather than silently baking missing coverage into a replacement asset.
pub(crate) fn normals(
    low: &Draw,
    high: &Draw,
    size: u32,
    padding: u32,
    cage: f32,
) -> Result<Texture> {
    let items = [("receiver".into(), low.clone())];
    validate(&items, size, padding)?;
    if !(0.000001..=1000.).contains(&cage) {
        return Err("cage must be 1e-6..1000 meters".into());
    }
    let source = std::slice::from_ref(high);
    let tree = crate::rays::Tree::new(source)?;
    let mut texture = empty(size);
    let px = pixels(&mut texture.rgb);
    let mut mask = vec![0; px.len()];
    let transform = Mat3::from_mat4(low.matrix);
    let normals = low.normal_matrix();
    let mut misses = 0;
    parallel_raster(
        &items,
        size,
        &mut mask,
        256,
        32768,
        1024,
        u64::MAX,
        |_, f, w, _| {
            let ids = low.mesh.indices.as_chunks::<3>().0[f];
            let interp = |v: &[[f32; 3]]| {
                let [a, b, c] = ids.map(|k| Vec3::from(v[k as usize]));
                a * w.x + b * w.y + c * w.z
            };
            let p = low.matrix.transform_point3(interp(&low.mesh.positions));
            let n = (normals * interp(&low.mesh.normals)).normalize_or(Vec3::Z);
            let hit = tree.cast(source, p + n * cage, -n, 2. * cage);
            Some(hit.and_then(|h| {
                let basis = crate::view::tangent_frame(&low.mesh, f, n, transform);
                let data = basis.transpose() * h.normal;
                (data.z >= 0.).then(|| {
                    data.to_array()
                        .map(|v| ((v * 0.5 + 0.5) * 255.).round() as u8)
                })
            }))
        },
        |i, _, hit| {
            if let Some(c) = hit {
                px[i] = c;
            } else {
                misses += 1;
            }
        },
    )?;
    if misses > 0 {
        return Err(format!(
            "normal bake missed {misses} texels, check overlap, orientation and cage"
        ));
    }
    bleed_in_place(&mut texture, &mut mask, padding);
    Ok(texture)
}
