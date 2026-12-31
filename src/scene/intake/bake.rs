//! Carry the look of the originals over to a new skin: color, relief,
//! roughness, metalness and glow, read from the closest original surface.
use super::*;
use crate::{atlas, rays::Tree, view};

struct Texel {
    color: Vec3,
    rough: f32,
    metal: f32,
    normal: [u8; 3],
    glow: Vec3,
}

/// A finer surface, its tree and how light the color is at each of its points.
type Form<'a> = (&'a Draw, &'a Tree, Option<&'a [f32]>);

/// `form` is the surface before it was reduced, relative to `low`. Where parts
/// were blended into each other, it holds the shape and the originals only
/// have their color and fine relief left to give.
pub(super) fn transfer(
    low: &Draw,
    high: &[Draw],
    form: Option<Form>,
    size: u32,
    extent: f32,
) -> Res<(Mesh, Material, String)> {
    let items = [("skin".to_owned(), low.clone())];
    let mesh = atlas::unwrap(&items, size, 4)?.remove(0);
    let items = [(
        "skin".to_owned(),
        Draw {
            mesh: Arc::new(mesh),
            ..low.clone()
        },
    )];
    let skin = &items[0].1;
    let tree = Tree::swift(high)?;
    let turn = Mat3::from_mat4(skin.matrix);
    let bend = skin.normal_matrix();
    let n = (size * size) as usize;
    let mut color = atlas::empty(size);
    let mut normal = atlas::empty(size);
    let mut glow = atlas::empty(size);
    let (mut rough, mut metal) = (vec![0u8; n], vec![0u8; n]);
    let mut mask = vec![0; n];
    let (mut bright, mut lift) = (0f32, 0usize);
    let strongest = high
        .iter()
        .filter_map(|d| d.mat.finish.as_ref())
        .map(|f| f.strength)
        .fold(0f32, f32::max);
    // Four samples for each texel, because source pictures are finer.
    let spread = 0.5 / size as f32;
    atlas::parallel_raster(
        &items,
        size,
        &mut mask,
        128,
        32768,
        1024,
        u64::MAX,
        |_, f, w, _| {
            let ids = skin.mesh.indices.as_chunks::<3>().0[f];
            let mix = |v: &[[f32; 3]], w: Vec3| {
                let [a, b, c] = ids.map(|k| Vec3::from(v[k as usize]));
                a * w.x + b * w.y + c * w.z
            };
            let p = skin.matrix.transform_point3(mix(&skin.mesh.positions, w));
            let v = (bend * mix(&skin.mesh.normals, w)).normalize_or(Vec3::Z);
            let hit = tree
                .nearest(p, Some(v), extent * 0.05)
                .or_else(|| tree.nearest(p, None, f32::INFINITY))?;
            let basis = view::tangent_frame(&skin.mesh, f, v, turn);
            let look = |h: &crate::rays::Near| {
                let d = &high[h.object];
                let uv = d.tri_uvs(h.face);
                let uv = uv[0] * h.weights.x + uv[1] * h.weights.y + uv[2] * h.weights.z;
                let data = |t: &Option<Arc<Texture>>, k: f32| {
                    t.as_ref().map_or(k, |t| view::sample_map(t, uv, false).x)
                };
                let shine = d.mat.finish.as_ref().map_or(Vec3::ZERO, |f| {
                    let c = f
                        .emitter
                        .as_ref()
                        .map_or(Vec3::ONE, |t| view::texture(t, uv));
                    Vec3::from(f.emission) * c * (f.strength / strongest.max(1e-9))
                });
                (
                    atlas::albedo(d, h.face, h.weights),
                    data(&d.mat.maps.roughness, d.mat.roughness),
                    data(&d.mat.maps.metallic, d.mat.metallic),
                    shine,
                )
            };
            // Move the samples by a quarter texel along the surface.
            let (mut c, mut r, mut m, mut g) = (Vec3::ZERO, 0., 0., Vec3::ZERO);
            let uv = [0, 1, 2].map(|k| Vec2::from(skin.mesh.uvs[ids[k] as usize]));
            let (e1, e2) = (uv[1] - uv[0], uv[2] - uv[0]);
            let det = e1.perp_dot(e2);
            for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
                let d = Vec2::new(x, y) * spread;
                let (b, e) = if det.abs() > 1e-14 {
                    (d.perp_dot(e2) / det, e1.perp_dot(d) / det)
                } else {
                    (0., 0.)
                };
                let step = Vec3::new(-b - e, b, e);
                let q = p + turn * mix(&skin.mesh.positions, step);
                // The closest place is hardly farther than the last one.
                let most = 1.001 * (hit.distance + q.distance(p)) + 1e-7 * extent;
                let h = tree.nearest(q, Some(v), most).unwrap_or(hit);
                let s = look(&h);
                c += s.0;
                r += s.1;
                m += s.2;
                g += s.3;
            }
            // Shading normal of the source with its own relief.
            let d = &high[hit.object];
            let t = d.mesh.indices.as_chunks::<3>().0[hit.face];
            let raw = (0..3)
                .map(|k| Vec3::from(d.mesh.normals[t[k] as usize]) * hit.weights[k])
                .sum::<Vec3>();
            let mut dir = (d.normal_matrix() * raw).normalize_or(hit.flat);
            if dir.dot(hit.flat) < 0. {
                dir = hit.flat;
            }
            let own = dir;
            if let Some(t) = &d.mat.maps.normal {
                let uv = d.tri_uvs(hit.face);
                let uv = uv[0] * hit.weights.x + uv[1] * hit.weights.y + uv[2] * hit.weights.z;
                let s = view::sample_map(t, uv, false) * 2. - 1.;
                let frame = view::tangent_frame(&d.mesh, hit.face, dir, Mat3::from_mat4(d.matrix));
                dir = (frame * s).normalize_or(dir);
            }
            if let Some((whole, tree, tones)) = form {
                let q = skin.matrix.inverse().transform_point3(p);
                let near = tree.nearest(q, Some(v), extent * 0.05);
                if let (Some(h), Some(tones)) = (&near, tones) {
                    let t = whole.mesh.indices.as_chunks::<3>().0[h.face];
                    let k = (0..3)
                        .map(|k| tones[t[k] as usize] * h.weights[k])
                        .sum::<f32>();
                    c *= k;
                    let deep: f32 = 0.9 - k;
                    r += (3.8 - r) * deep.clamp(0., 0.6);
                }
                let base = near.map_or(v, |h| {
                    let t = whole.mesh.indices.as_chunks::<3>().0[h.face];
                    (0..3)
                        .map(|k| Vec3::from(whole.mesh.normals[t[k] as usize]) * h.weights[k])
                        .sum::<Vec3>()
                        .normalize_or(v)
                });
                dir = if d.mat.maps.normal.is_some() {
                    Quat::from_rotation_arc(own, base) * dir
                } else {
                    base
                };
            }
            let mut local = basis.transpose() * dir;
            // A normal map cannot turn the light to the far side.
            local.z = local.z.max(0.12);
            let local = local.normalize_or(Vec3::Z);
            Some(Texel {
                color: c * 0.25,
                rough: r * 0.25,
                metal: m * 0.25,
                normal: local
                    .to_array()
                    .map(|v| ((v * 0.5 + 0.5) * 255.).round() as u8),
                glow: g * 0.25,
            })
        },
        |i, _, t| {
            color.rgb[i * 3..i * 3 + 3].copy_from_slice(&atlas::srgb(t.color));
            normal.rgb[i * 3..i * 3 + 3].copy_from_slice(&t.normal);
            glow.rgb[i * 3..i * 3 + 3].copy_from_slice(&atlas::srgb(t.glow));
            rough[i] = (t.rough * 255.).round().clamp(0., 255.) as u8;
            metal[i] = (t.metal * 255.).round().clamp(0., 255.) as u8;
            bright = bright.max(t.glow.max_element());
            lift += usize::from(t.normal[2] < 251);
        },
    )?;
    let filled = mask.iter().filter(|&&v| v != 0).count().max(1);
    let gray = |data: Vec<u8>, mask: &[u8]| -> (Option<Arc<Texture>>, f32) {
        let (mut lo, mut hi, mut sum) = (255u8, 0u8, 0f64);
        for (&v, _) in data.iter().zip(mask).filter(|(_, m)| **m != 0) {
            lo = lo.min(v);
            hi = hi.max(v);
            sum += v as f64;
        }
        if hi.saturating_sub(lo) < 6 {
            return (None, (sum / filled as f64 / 255.) as f32);
        }
        let mut t = Texture {
            width: size,
            height: size,
            rgb: data.iter().flat_map(|&v| [v; 3]).collect(),
        };
        atlas::bleed(&mut t, mask.to_vec(), 4);
        t.compact_red();
        (Some(Arc::new(t)), 1.)
    };
    let (rough_map, rough_value) = gray(rough, &mask);
    let (metal_map, metal_value) = gray(metal, &mask);
    // Relief is worth a map only where the skin itself misses it.
    let relief = lift * 50 > filled;
    let mut told = format!(", color {size}");
    let mut finish = high
        .iter()
        .find_map(|d| d.mat.finish.clone())
        .filter(|_| high.len() == 1)
        .map(|f| (*f).clone());
    if bright > 0. {
        atlas::bleed(&mut glow, mask.clone(), 4);
        let f = finish.get_or_insert_with(crate::Finish::default);
        f.emission = [1.; 3];
        f.strength = strongest;
        f.emitter = Some(Arc::new(glow));
        told += " glow";
    }
    let normal = relief.then(|| {
        atlas::bleed(&mut normal, mask.clone(), 4);
        told += " relief";
        Arc::new(normal)
    });
    told += if rough_map.is_some() {
        " roughness"
    } else {
        ""
    };
    told += if metal_map.is_some() {
        " metalness"
    } else {
        ""
    };
    atlas::bleed(&mut color, mask, 4);
    let mat = Material {
        name: None,
        color: [1.; 3],
        texture: Some(Arc::new(color)),
        roughness: rough_value,
        metallic: metal_value,
        maps: crate::SurfaceMaps {
            fixed_uv: false,
            roughness: rough_map,
            metallic: metal_map,
            normal,
        },
        finish: finish.map(Arc::new),
        subsurface: high[0].mat.subsurface,
    };
    let mesh = (*items[0].1.mesh).clone();
    Ok((mesh, mat, told))
}
