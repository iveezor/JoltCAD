//! Pictures for shapes that lost detail: what the full model shows at each
//! place, its relief, and the shade in its gaps.
use super::*;
use crate::rays::Tree;
use crate::{atlas, view};

/// Color, roughness and metalness at a place of a part.
pub(super) fn look(d: &Draw, face: usize, w: Vec3) -> (Vec3, f32, f32) {
    let uv = d.tri_uvs(face);
    let uv = uv[0] * w.x + uv[1] * w.y + uv[2] * w.z;
    let data = |t: &Option<Arc<Texture>>, k: f32| {
        t.as_ref().map_or(k, |t| view::sample_map(t, uv, false).x)
    };
    // A painted window is as dark as the room behind it.
    let clear = (d.mat.finish.as_deref()).is_some_and(see_through);
    (
        atlas::albedo(d, face, w) * if clear { 0.16 } else { 1. },
        data(&d.mat.maps.roughness, d.mat.roughness),
        data(&d.mat.maps.metallic, d.mat.metallic),
    )
}
/// Direction of a face, also on mirrored parts.
pub(super) fn outward(d: &Draw, face: usize) -> Vec3 {
    d.face_normal(face) * d.matrix.determinant().signum()
}
/// Shading normal with the relief of its picture.
fn relief(d: &Draw, face: usize, w: Vec3, flat: Vec3) -> Vec3 {
    let t = d.mesh.indices.as_chunks::<3>().0[face];
    let raw: Vec3 = (0..3)
        .map(|k| Vec3::from(d.mesh.normals[t[k] as usize]) * w[k])
        .sum();
    let mut n = (d.normal_matrix() * raw).normalize_or(flat);
    if n.dot(flat) < 0. {
        n = flat;
    }
    if let Some(t) = &d.mat.maps.normal {
        let uv = d.tri_uvs(face);
        let uv = uv[0] * w.x + uv[1] * w.y + uv[2] * w.z;
        let s = view::sample_map(t, uv, false) * 2. - 1.;
        let frame = view::tangent_frame(&d.mesh, face, n, Mat3::from_mat4(d.matrix));
        n = (frame * s).normalize_or(n);
    }
    n
}
/// How much of the space in front of a place is free.
pub(super) fn open(tree: &Tree, all: &[Draw], p: Vec3, n: Vec3, far: f32, rays: usize) -> f32 {
    let side = n.any_orthonormal_vector();
    let up = n.cross(side);
    let free = (0..rays).filter(|&k| {
        let h = 1. - (k as f32 + 0.5) / rays as f32;
        let (s, c) = (k as f32 * 2.399_963).sin_cos();
        let r = (1. - h * h).max(0.).sqrt();
        tree.cast(all, p, side * c * r + up * s * r + n * h, far)
            .is_none()
    });
    free.count() as f32 / rays as f32
}
/// What one part shows: itself, and smaller parts that now only live in its
/// picture, up to `reach` above it.
pub(super) struct Source {
    pub draws: Vec<Draw>,
    pub reach: f32,
    /// Darken the gaps of parts that were fused.
    pub gaps: bool,
}
/// Color, roughness, metalness, normal in the frame of the surface, and how
/// much of the texel is there.
pub(super) type Texel = (Vec3, f32, f32, Vec3, f32);
/// All parts on one sheet, in their new shapes.
pub(super) fn bake(
    low: &[(String, Draw)],
    from: &[Source],
    size: u32,
) -> Res<(Vec<Mesh>, Material)> {
    crate::operation::stage("bake");
    let meshes = atlas::unwrap(low, size, 3)?;
    let items: Vec<(String, Draw)> = (low.iter().zip(&meshes))
        .map(|((n, d), m)| {
            let mesh = Arc::new(m.clone());
            (n.clone(), Draw { mesh, ..d.clone() })
        })
        .collect();
    let trees: Vec<Tree> = from
        .iter()
        .map(|s| Tree::swift(&s.draws))
        .collect::<Result<_, _>>()?;
    let wide: Vec<f32> = (items.iter())
        .map(|(_, d)| d.world_bounds().map_or(0., |b| (b.1 - b.0).max_element()))
        .collect();
    let mut texels: Vec<Texel> = vec![(Vec3::ZERO, 0., 0., Vec3::Z, 0.); (size * size) as usize];
    let mut mask = vec![0; texels.len()];
    let spread = 0.5 / size as f32;
    atlas::parallel_raster(
        &items,
        size,
        &mut mask,
        64,
        32768,
        256,
        u64::MAX,
        |i, f, w, _| {
            let (skin, source, tree) = (&items[i].1, &from[i], &trees[i]);
            let ids = skin.mesh.indices.as_chunks::<3>().0[f];
            let turn = Mat3::from_mat4(skin.matrix);
            let mix = |v: &[[f32; 3]], w: Vec3| {
                let [a, b, c] = ids.map(|k| Vec3::from(v[k as usize]));
                a * w.x + b * w.y + c * w.z
            };
            let flat = outward(skin, f);
            let n = (skin.normal_matrix() * mix(&skin.mesh.normals, w)).normalize_or(flat);
            let frame = view::tangent_frame(&skin.mesh, f, n, turn).transpose();
            let uv = ids.map(|k| Vec2::from(skin.mesh.uvs[k as usize]));
            let (e1, e2) = (uv[1] - uv[0], uv[2] - uv[0]);
            let det = e1.perp_dot(e2);
            let p = skin.matrix.transform_point3(mix(&skin.mesh.positions, w));
            let mut sum: Texel = (Vec3::ZERO, 0., 0., Vec3::ZERO, 0.);
            let mut dark = None;
            for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
                let d = vec2(x, y) * spread;
                let (b, e) = if det.abs() > 1e-14 {
                    (d.perp_dot(e2) / det, e1.perp_dot(d) / det)
                } else {
                    (0., 0.)
                };
                let step = Vec3::new(-b - e, b, e);
                let q = p + turn * mix(&skin.mesh.positions, step);
                let close = tree
                    .nearest(q, Some(n), f32::INFINITY)
                    .or_else(|| tree.nearest(q, None, f32::INFINITY));
                // A flat side runs below the round shape it stands for. What
                // lies outermost there is what one sees.
                let reach = match close {
                    Some(h) if source.gaps => source.reach.max(1.5 * h.distance + 0.004 * wide[i]),
                    _ => source.reach,
                };
                let hit = (reach > 0.)
                    .then(|| {
                        let o = q + n * reach;
                        tree.cast(&source.draws, o, -n, 2.5 * reach)
                            .filter(|h| outward(&source.draws[h.object], h.face).dot(n) > 0.1)
                            .map(|h| (h.object, h.face, h.weights, o - n * h.distance))
                    })
                    .flatten()
                    .or_else(|| close.map(|h| (h.object, h.face, h.weights, h.point)));
                let Some((o, face, w, at)) = hit else {
                    continue;
                };
                let d = &source.draws[o];
                let l = look(d, face, w);
                let r = relief(d, face, w, outward(d, face));
                let k = *dark.get_or_insert_with(|| {
                    if source.gaps {
                        let far = source.reach.max(0.02 * wide[i]);
                        let from = at + r * far * 0.02;
                        0.4 + 0.6 * open(tree, &source.draws, from, r, far * 8., 8)
                    } else {
                        1.
                    }
                });
                let mut local = frame * r;
                local.z = local.z.max(0.12);
                sum.0 += l.0 * k;
                sum.1 += l.1;
                sum.2 += l.2;
                sum.3 += local.normalize_or(Vec3::Z);
                sum.4 += 1.;
            }
            let k = 1. / sum.4.max(1.);
            Some((sum.0 * k, sum.1 * k, sum.2 * k, sum.3 * k, 1.))
        },
        |i, _, t| texels[i] = t,
    )?;
    let mat = material(&texels, size, size, false)?;
    Ok((meshes, mat))
}
/// Empty texels take the color of their neighbors, for smaller copies of the
/// picture.
fn bleed(t: &mut [Texel], w: usize, h: usize, rounds: usize) {
    let mut edge: Vec<usize> = (0..t.len()).filter(|&i| t[i].4 > 0.).collect();
    let mut known: Vec<bool> = t.iter().map(|t| t.4 > 0.).collect();
    for _ in 0..rounds {
        let mut next = vec![];
        for &i in &edge {
            let (x, y) = (i % w, i / w);
            let near = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ];
            for j in near.into_iter().flatten() {
                if !std::mem::replace(&mut known[j], true) {
                    t[j] = (t[i].0, t[i].1, t[i].2, Vec3::Z, 0.);
                    next.push(j);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        edge = next;
    }
}
/// A picture with gaps, ready for its place on a sheet.
pub(super) struct Cutout {
    pub texels: Vec<Texel>,
    pub size: (usize, usize),
}
impl Cutout {
    pub(super) fn new(mut texels: Vec<Texel>, size: (usize, usize)) -> Self {
        // A wire thinner than a texel still leaves an unbroken line.
        let mut some: Vec<f32> = texels.iter().map(|t| t.4).filter(|&c| c > 0.).collect();
        some.sort_by(f32::total_cmp);
        let usual = some.get(some.len() / 2).copied().unwrap_or(1.);
        let gain = (0.62 / usual).clamp(1.1, 8.);
        bleed(&mut texels, size.0, size.1, size.0.max(size.1));
        texels.iter_mut().for_each(|t| t.4 = (t.4 * gain).min(1.));
        Self { texels, size }
    }
}
/// All pictures side by side on one sheet: where each one starts, and the
/// size of the sheet.
pub(super) fn pack(sizes: &[(usize, usize)]) -> (Vec<(usize, usize)>, (usize, usize)) {
    let area: usize = sizes.iter().map(|s| s.0 * s.1).sum();
    let widest = sizes.iter().map(|s| s.0).max().unwrap_or(1);
    let w = ((area as f32).sqrt().ceil() as usize)
        .next_power_of_two()
        .max(widest);
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&i| {
        (
            std::cmp::Reverse(sizes[i].1),
            std::cmp::Reverse(sizes[i].0),
            i,
        )
    });
    let mut at = vec![(0, 0); sizes.len()];
    let (mut x, mut y, mut row) = (0, 0, 0);
    for i in order {
        if x + sizes[i].0 > w {
            (x, y, row) = (0, y + row, 0);
        }
        at[i] = (x, y);
        x += sizes[i].0;
        row = row.max(sizes[i].1);
    }
    (at, (w, (y + row).next_power_of_two()))
}
/// One sheet from many pictures.
pub(super) fn sheet(
    all: &[Cutout],
    at: &[(usize, usize)],
    (w, h): (usize, usize),
) -> Res<Material> {
    let mut texels: Vec<Texel> = vec![(Vec3::ZERO, 0.5, 0., Vec3::Z, 0.); w * h];
    for (one, &(x, y)) in all.iter().zip(at) {
        for (k, line) in one.texels.chunks(one.size.0).enumerate() {
            texels[(y + k) * w + x..][..line.len()].copy_from_slice(line);
        }
    }
    material(&texels, w as u32, h as u32, true)
}
/// Pictures from what every texel shows. With gaps, the share that is there
/// goes into a cutout.
fn material(t: &[Texel], width: u32, height: u32, gaps: bool) -> Res<Material> {
    let mut t = t.to_vec();
    if !gaps {
        bleed(&mut t, width as usize, height as usize, 6);
    }
    let picture = |f: &(dyn Fn(&Texel) -> [u8; 3] + Sync)| {
        let rgb = t.par_iter().flat_map_iter(f).collect();
        Some(Arc::new(Texture { width, height, rgb }))
    };
    let byte = |v: f32| (v * 255.).round().clamp(0., 255.) as u8;
    let gray = |f: &(dyn Fn(&Texel) -> f32 + Sync)| -> (Option<Arc<Texture>>, f32) {
        let seen: Vec<f32> = t.iter().filter(|t| t.4 > 0.).map(f).collect();
        let lo = seen.iter().copied().fold(f32::MAX, f32::min);
        let hi = seen.iter().copied().fold(f32::MIN, f32::max);
        if hi - lo < 0.03 {
            return (None, if seen.is_empty() { 0.5 } else { (lo + hi) / 2. });
        }
        let rgb = t.par_iter().map(|t| byte(f(t))).collect();
        (Some(Arc::new(Texture { width, height, rgb })), 1.)
    };
    let (roughness, rough) = gray(&|t| t.1);
    let (metallic, metal) = gray(&|t| t.2);
    let bumps = t
        .iter()
        .filter(|t| t.4 > 0. && t.3.normalize_or(Vec3::Z).z < 0.985)
        .count();
    let normal = (bumps * 50 > t.iter().filter(|t| t.4 > 0.).count())
        .then(|| {
            picture(&|t| {
                t.3.normalize_or(Vec3::Z)
                    .to_array()
                    .map(|v| byte(v * 0.5 + 0.5))
            })
        })
        .flatten();
    let finish = gaps.then(|| {
        let rgb = t.iter().map(|t| byte(t.4)).collect();
        Arc::new(crate::Finish {
            alpha: crate::Alpha::Mask,
            cutout: Some(Arc::new(Texture { width, height, rgb })),
            ..Default::default()
        })
    });
    Ok(Material {
        color: [1.; 3],
        texture: picture(&|t| atlas::srgb(t.0)),
        roughness: rough,
        metallic: metal,
        maps: crate::SurfaceMaps {
            fixed_uv: false,
            roughness,
            metallic,
            normal,
        },
        finish,
        ..Material::default()
    })
}
