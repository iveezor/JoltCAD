//! Transfer the full recipe's coloured, shaded relief to an independently
//! charted level. A missed receiver texel aborts the entire scene batch.
use super::*;
use glam::Mat3;
use rayon::prelude::*;
use std::sync::OnceLock;

fn channel(map: &Option<Arc<Texture>>, uv: Vec2, base: f32) -> f32 {
    map.as_ref()
        .map_or(base, |t| crate::view::sample_map(t, uv, false).x * base)
}
fn write(tex: &mut Texture, i: usize, rgb: [u8; 3]) {
    tex.rgb[i * 3..i * 3 + 3].copy_from_slice(&rgb);
}
fn byte(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}
fn finish_map(mut tex: Texture, mask: &[u8], scalar: bool) -> Arc<Texture> {
    atlas::bleed(&mut tex, mask.to_vec(), 2);
    if scalar {
        tex.compact_red();
    }
    Arc::new(tex)
}

fn build_closest_bvh(m: &Mesh) -> Bvh {
    let tris = m.indices.as_chunks::<3>().0;
    Bvh::build(tris.len(), |f| {
        let [a, b, c] = tris[f].map(|j| Vec3::from(m.positions[j as usize]));
        (a.min(b).min(c), a.max(b).max(c))
    })
}

fn closest(bvh: &Bvh, m: &Mesh, p: Vec3, n: Vec3, cage: f32) -> Option<crate::rays::Contact> {
    let tris = m.indices.as_chunks::<3>().0;
    let mut hit: Option<crate::rays::Contact> = None;
    bvh.visit_near(p, cage * cage, |faces, best| {
        for &i in faces {
            let face = tris[i];
            let [a, b, c] = face.map(|j| Vec3::from(m.positions[j as usize]));
            if p.distance_squared(p.clamp(a.min(b).min(c), a.max(b).max(c))) > *best {
                continue;
            }
            let (x, y) = (b - a, c - a);
            let z = x.cross(y);
            let det = z.length_squared();
            if det == 0. {
                continue;
            }
            let (v, w) = ((p - a).cross(y).dot(z) / det, x.cross(p - a).dot(z) / det);
            let mut weights = Vec3::new(1. - v - w, v, w);
            if weights.min_element() < 0. {
                let mut edge_dist = f32::INFINITY;
                for (u, t, first, last) in [
                    (a, b, Vec3::X, Vec3::Y),
                    (b, c, Vec3::Y, Vec3::Z),
                    (c, a, Vec3::Z, Vec3::X),
                ] {
                    let step = t - u;
                    let len2 = step.length_squared();
                    let f = if len2 > 0. {
                        ((p - u).dot(step) / len2).clamp(0., 1.)
                    } else {
                        0.
                    };
                    let d = p.distance_squared(u.lerp(t, f));
                    if d < edge_dist {
                        edge_dist = d;
                        weights = first.lerp(last, f);
                    }
                }
            }
            let dist = p.distance_squared(a * weights.x + b * weights.y + c * weights.z);
            if dist > *best || (dist == *best && hit.as_ref().is_none_or(|h| i >= h.face)) {
                continue;
            }
            let [nx, ny, nz] = face.map(|j| Vec3::from(m.normals[j as usize]));
            let normal = (nx * weights.x + ny * weights.y + nz * weights.z).normalize_or_zero();
            if normal.dot(n) <= 0.0001 {
                continue;
            }
            *best = dist;
            hit = Some(crate::rays::Contact {
                distance: dist.sqrt(),
                object: 0,
                face: i,
                weights,
                normal,
            });
        }
        true
    });
    hit
}

struct Sample {
    tag: u8,
    normal: [u8; 3],
    color: [u8; 3],
    rough: [u8; 3],
    metal: [u8; 3],
    emit: Option<[u8; 3]>,
    retried: bool,
    nearest: bool,
}

pub(super) fn transfer(
    s: &Scene,
    src: &str,
    high: Built,
    receiver: &mut Built,
    size: u32,
    cage: f32,
) -> Res<(Material, String)> {
    let base = &s.materials[&s.get(src)?.mat];
    let mut palette = vec![base; 256];
    for (tag, m) in high.finishes {
        palette[tag as usize] = s.materials.get(&m).ok_or("missing high level slot")?;
    }
    let mut used = [false; 256];
    for &tag in &high.tags {
        used[tag as usize] = true;
    }
    let mut glow = 0_f32;
    for (tag, &mat) in palette.iter().enumerate() {
        if !used[tag] {
            continue;
        }
        if let Some(f) = &mat.finish {
            if f.transparent()
                || f.holed()
                || f.coat != 0.
                || f.anisotropy != 0.
                || f.iridescence != 0.
                || f.sheen != [0.; 3]
                || f.triplanar != 0.
                || f.flakes != 0.
            {
                return Err(
                    "detail bake supports opaque base, normal, roughness, metal and emission only"
                        .into(),
                );
            }
            glow = glow.max(f.strength * Vec3::from(f.emission).max_element());
        }
        if mat.subsurface.weight != 0. {
            return Err("detail bake cannot flatten subsurface scattering".into());
        }
    }
    let draw = |mesh: Mesh| Draw {
        mesh: Arc::new(mesh),
        matrix: Mat4::IDENTITY,
        mat: Material::default(),
    };
    let hi = [draw(high.mesh)];
    let result = atlas::unwrap(
        &[(src.into(), draw(std::mem::take(&mut receiver.mesh)))],
        size,
        2,
    )?;
    let chart = result.into_iter().next().ok_or("no receiver atlas")?;
    if chart.indices.len() != receiver.tags.len() * 3 {
        return Err("chart lost receiver faces".into());
    }
    let low = [(src.into(), draw(chart))];
    let m = &low[0].1.mesh;
    let tree = crate::rays::Tree::new(&hi)?;
    let fallback = OnceLock::<Bvh>::new();
    let mut mask = vec![0; size as usize * size as usize];
    let mut normal = atlas::empty(size);
    // Initialize uncovered normal texels to flat tangent-space +Z (0, 0, 1)
    // so mipmaps and bilinear fetches past the bleed gutter never read (-1,-1,-1).
    for px in normal.rgb.as_chunks_mut::<3>().0 {
        *px = [128, 128, 255];
    }
    let mut color = atlas::empty(size);
    let mut rough = atlas::empty(size);
    let mut metal = atlas::empty(size);
    let mut emitter = (glow > 0.).then(|| atlas::empty(size));
    let mut hits = 0;
    let mut misses = 0;
    let mut retries = 0;
    let mut nearest = 0;
    let mut feature_pixels = BTreeMap::<u8, usize>::new();
    let budget = crate::operation::token();
    let project = |face: usize, b: Vec3| -> Option<Sample> {
        let tri = m.indices.as_chunks::<3>().0[face];
        let sample = |v: &[[f32; 3]]| {
            let [a, c, d] = tri.map(|idx| Vec3::from(v[idx as usize]));
            a * b.x + c * b.y + d * b.z
        };
        let p = sample(&m.positions);
        let n = sample(&m.normals).normalize_or(Vec3::Z);
        let basis = crate::view::tangent_frame(m, face, n, Mat3::IDENTITY);
        let geo = {
            let [u, v, w] = tri.map(|idx| Vec3::from(m.positions[idx as usize]));
            (v - u).cross(w - u).normalize_or(n)
        };
        let mut hit = None;
        let mut retried = false;
        // In hard corners the shading normal can point away from the source.
        // Try the geometric normal and narrow, deterministic cone samples too.
        for (j, ray) in [
            n,
            geo,
            n + basis.x_axis * 0.23,
            n - basis.x_axis * 0.23,
            n + basis.y_axis * 0.23,
            n - basis.y_axis * 0.23,
        ]
        .into_iter()
        .enumerate()
        {
            let direction = ray.normalize_or(n);
            if let Some(h) = tree.cast(&hi, p + direction * cage, -direction, cage * 2.)
                && h.normal.dot(n) > 0.0001
            {
                hit = Some(h);
                retried = j > 0;
                break;
            }
        }
        let mut used_nearest = false;
        let hit = hit.or_else(|| {
            let s = closest(
                fallback.get_or_init(|| build_closest_bvh(&hi[0].mesh)),
                &hi[0].mesh,
                p,
                n,
                cage,
            );
            used_nearest = s.is_some();
            s
        })?;
        let tag = high.tags[hit.face];
        let mat = palette[tag as usize];
        let [ua, uc, ud] = hi[0].tri_uvs(hit.face);
        let uv = ua * hit.weights.x + uc * hit.weights.y + ud * hit.weights.z;
        let texture = |t: &Option<Arc<Texture>>| {
            t.as_ref()
                .map_or(Vec3::ONE, |t| crate::view::texture(t, uv))
        };
        let albedo = Vec3::from(mat.color) * texture(&mat.texture);
        let mut surface_n = hit.normal;
        if let Some(t) = &mat.maps.normal {
            let map = crate::view::sample_map(t, uv, false) * 2. - Vec3::ONE;
            let tangent =
                crate::view::tangent_frame(&hi[0].mesh, hit.face, hit.normal, Mat3::IDENTITY);
            surface_n = (tangent * map).normalize_or(hit.normal);
        }
        let normal_texel =
            (basis.transpose() * surface_n).normalize_or(Vec3::Z) * 0.5 + Vec3::splat(0.5);
        let emit = if glow > 0.
            && let Some(f) = &mat.finish
        {
            Some(atlas::srgb(
                Vec3::from(f.emission) * texture(&f.emitter) * (f.strength / glow),
            ))
        } else {
            None
        };
        Some(Sample {
            tag,
            normal: normal_texel.to_array().map(byte),
            color: atlas::srgb(albedo),
            rough: [byte(channel(&mat.maps.roughness, uv, mat.roughness)); 3],
            metal: [byte(channel(&mat.maps.metallic, uv, mat.metallic)); 3],
            emit,
            retried,
            nearest: used_nearest,
        })
    };
    let parallel = size >= 256 && rayon::current_num_threads() > 1;
    let mut queue: Vec<(usize, usize, Vec3, Option<Sample>)> =
        Vec::with_capacity(if parallel { 32768 } else { 0 });
    let mut record = |i: usize, sample: Option<Sample>| {
        let Some(s) = sample else {
            misses += 1;
            return;
        };
        if s.retried {
            retries += 1;
        }
        if s.nearest {
            nearest += 1;
        }
        *feature_pixels.entry(s.tag).or_default() += 1;
        write(&mut normal, i, s.normal);
        write(&mut color, i, s.color);
        write(&mut rough, i, s.rough);
        write(&mut metal, i, s.metal);
        if let (Some(dst), Some(rgb)) = (emitter.as_mut(), s.emit) {
            write(dst, i, rgb);
        }
        hits += 1;
    };
    let flush = |queue: &mut Vec<(usize, usize, Vec3, Option<Sample>)>,
                 record: &mut dyn FnMut(usize, Option<Sample>)| {
        if queue.is_empty() {
            return;
        }
        queue
            .par_chunks_mut(1024)
            .with_min_len(2)
            .for_each(|slice| {
                if !budget.cancelled() {
                    for (_, face, b, out) in slice {
                        *out = project(*face, *b);
                    }
                }
            });
        if budget.cancelled() {
            queue.clear();
            return;
        }
        for (i, _, _, out) in queue.drain(..) {
            record(i, out);
        }
    };
    atlas::raster(&low, None, size, &mut mask, |_, i, face, b, _| {
        if budget.cancelled() {
            return;
        }
        if parallel {
            queue.push((i, face, b, None));
            if queue.len() == 32768 {
                flush(&mut queue, &mut record);
            }
        } else {
            record(i, project(face, b));
        }
    })?;
    flush(&mut queue, &mut record);
    budget.check()?;
    if misses > 0 || hits == 0 {
        return Err(format!(
            "detail bake missed {misses} texels, check cage distance and silhouette tolerance"
        ));
    }
    let mut details = vec![];
    for (tag, feature) in &high.features {
        let count = feature_pixels.get(tag).copied().unwrap_or(0);
        if matches!(feature.name, "thread" | "chase" | "core") && count == 0 {
            return Err(format!(
                "{} disappears from the bake, increase map size or cage",
                feature.name
            ));
        }
        details.push(format!("{}={count}", feature.name));
    }
    receiver.mesh = Arc::unwrap_or_clone(low.into_iter().next().unwrap().1.mesh);
    receiver.finishes.clear();
    receiver.validate()?;
    let mut mat = Material {
        color: [1.; 3],
        metallic: 1.,
        roughness: 1.,
        ..Material::default()
    };
    mat.texture = Some(finish_map(color, &mask, false));
    mat.maps.normal = Some(finish_map(normal, &mask, false));
    mat.maps.roughness = Some(finish_map(rough, &mask, true));
    mat.maps.metallic = Some(finish_map(metal, &mask, true));
    mat.maps.fixed_uv = true;
    if let Some(map) = emitter {
        mat.finish = Some(Arc::new(crate::Finish {
            emission: [1.; 3],
            strength: glow,
            emitter: Some(finish_map(map, &mask, false)),
            ..Default::default()
        }));
    }
    Ok((
        mat,
        format!(
            "bake={size} covered={hits} retries={retries} nearest={nearest} misses=0 texels[{}]",
            details.join(",")
        ),
    ))
}
