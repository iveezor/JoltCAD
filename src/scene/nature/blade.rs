//! `dress S feather|foliage`: a quill with barbs or a leaf with veins, laid on
//! each part along its longest side. All parts of a color share one picture.
use super::*;

/// The axes of a blade: across, along and the flat way.
fn axes(m: &Mesh) -> [usize; 3] {
    let mut face = Vec3::ZERO;
    for t in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]));
        face += (b - a).cross(c - a).abs();
    }
    let flat = face.max_position();
    let (lo, hi) = m.bounds(None).unwrap_or_default();
    let (i, j) = ((flat + 1) % 3, (flat + 2) % 3);
    if hi[i] - lo[i] > hi[j] - lo[j] {
        [j, i, flat]
    } else {
        [i, j, flat]
    }
}
fn feather(seed: u32, u: f32, v: f32) -> (f32, f32) {
    let v = v.clamp(0.02, 0.98);
    // The silhouette belongs to the part, so the vane reaches every edge.
    let mut x = u;
    for _ in 0..24 {
        if let Some((tone, height, ..)) = fur::vane(seed, x, v) {
            return (tone, height);
        }
        x *= 0.92;
    }
    (0.8, 0.)
}
fn leaf(seed: u32, u: f32, v: f32) -> (f32, f32) {
    use crate::scene::coat::noise::fbm;
    let a = u.abs();
    let mid = 1. - smooth(0.02, 0.075 - 0.045 * v, a);
    // Side veins leave the middle at a slant and bend toward the tip.
    let run = v * 8.5 - (0.85 - 0.35 * a) * a * 1.7 + if u > 0. { 0.45 } else { 0. };
    let off = (run - run.round()).abs();
    let vein = (1. - smooth(0.02, 0.1 - 0.05 * a, off)) * (1. - smooth(0.75, 1., a));
    let bulge = (off * 2.).min(1.).sqrt() * smooth(0.03, 0.25, a);
    let mottle = fbm(vec3(u * 3., v * 6., 2.), 3, seed);
    let tone = 0.86 + 0.16 * mottle + 0.1 * bulge - 0.12 * a * a;
    (tone + 0.55 * mid + 0.22 * vein, 0.012 * bulge + 0.014 * mid)
}

pub(in crate::scene) fn run(s: &mut Scene, target: &str, kind: &str, opts: &[&str]) -> Res<()> {
    let mut o = Options::parse(opts, &["tint", "tip", "seed", "name", "wear"])?;
    let color = |v: Option<&str>| {
        v.map(|v| crate::parse::hex_linear(v).map(Vec3::from))
            .transpose()
    };
    let quill = kind == "feather";
    let usual = if quill {
        [0.33, 0.21, 0.12]
    } else {
        [0.07, 0.2, 0.035]
    };
    let tint = color(o.take("tint"))?.unwrap_or(usual.into());
    let tip = color(o.take("tip"))?.unwrap_or(tint * if quill { 0.55 } else { 1.25 });
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    o.number("wear", 0., 1.)?;
    let name = o.take("name").map(str::to_owned);
    o.finish()?;
    if let Some(name) = &name {
        id(name)?;
    }
    let ids = s.masters(target)?;
    let plain = s.style.is_some_and(|k| {
        !matches!(
            k.surface(),
            crate::scene::dress::Finish::Full | crate::scene::dress::Finish::Painted(_)
        )
    });
    let mat = if plain {
        Material {
            color: tint.to_array(),
            roughness: 0.9,
            ..Default::default()
        }
    } else {
        const SIDE: usize = 512;
        picture(SIDE, 1., |x, y| {
            let at = vec2(x as f32 + 0.5, y as f32 + 0.5) / SIDE as f32;
            let (u, v) = (2. * at.x - 1., 1. - at.y);
            let (tone, height) = if quill {
                feather(seed, u, v)
            } else {
                leaf(seed, u, v)
            };
            let c = tint.lerp(tip, smooth(0.35, 1., v + 0.12 * u * u));
            let rough = if quill { 0.78 } else { 0.55 };
            (c * tone, 0.6 * height, rough)
        })
    };
    let key = match name {
        Some(name) => {
            Arc::make_mut(&mut s.materials).insert(name.clone(), mat);
            name
        }
        None => s.alloc_generated(kind, mat)?,
    };
    for part in ids {
        crate::operation::checkpoint()?;
        let old = s.get(&part)?.clone();
        if !plain {
            let mut m = Mesh::clone(&old.mesh);
            let (lo, hi) = m.bounds(None).unwrap_or_default();
            let [across, along, _] = axes(&m);
            let size = (hi - lo).max(Vec3::splat(1e-6));
            // The quill end is the one near the origin of the part.
            let turned = lo[along].abs() > hi[along].abs();
            m.uvs = m
                .positions
                .iter()
                .map(|p| {
                    let q = (Vec3::from(*p) - lo) / size;
                    let v = if turned { 1. - q[along] } else { q[along] };
                    [0.02 + 0.96 * q[across], 0.99 - 0.98 * v]
                })
                .collect();
            open_rim(&mut m);
            s.replace(&part, Arc::new(m))?;
        }
        let copies: Vec<String> = s.instances(&part).map(str::to_owned).collect();
        for id in copies.into_iter().chain([part]) {
            Arc::make_mut(&mut s.objects).get_mut(&id).unwrap().mat = key.clone();
        }
    }
    s.texture_budget()?;
    s.prune_generated()
}

/// Faces on the rim stand upright on the picture and lie on one line of it.
/// One corner of each moves a tenth of a texel inward.
fn open_rim(m: &mut Mesh) {
    for f in 0..m.indices.len() / 3 {
        let at = [0, 1, 2].map(|k| m.indices[3 * f + k] as usize);
        let [a, b, c] = at.map(|i| Vec2::from(m.uvs[i]));
        if (b - a).perp_dot(c - a).abs() > 1e-9 {
            continue;
        }
        // The corner across from the longest side has the most room.
        let far = [(b - c), (c - a), (a - b)].map(|v| v.length_squared());
        let k = (0..3).max_by(|x, y| far[*x].total_cmp(&far[*y])).unwrap();
        let along = [c - b, a - c, b - a][k].normalize_or(Vec2::Y);
        let side = along.perp() * 2e-4;
        let uv = [a, b, c][k];
        let inward = if side.dot(Vec2::splat(0.5) - uv) < 0. {
            -side
        } else {
            side
        };
        m.indices[3 * f + k] = m.positions.len() as u32;
        m.positions.push(m.positions[at[k]]);
        m.normals.push(m.normals[at[k]]);
        m.uvs.push((uv + inward).to_array());
    }
}
