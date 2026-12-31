//! Things made of air: ground mist, smoke, steam and the glow around a light.
//! A few soft see-through cards that fade out long before their edge.
use super::*;
use crate::scene::coat::noise::fbm;

/// Two by two clouds on one picture, from dense to thin.
const CELLS: usize = 2;

pub(super) fn run(s: &mut Scene, name: &str, rest: &[&str]) -> Res<()> {
    // `mist fog ground size=..` reads as well as `kind=ground`.
    let (first, rest) = match rest {
        [k, rest @ ..] if !k.contains('=') => (Some(*k), rest),
        _ => (None, rest),
    };
    let mut o = Options::parse(
        rest,
        &[
            "kind", "size", "thick", "tint", "wind", "count", "at", "seed",
        ],
    )?;
    let kind = o.take("kind").or(first).unwrap_or("ground");
    // Usual size, how much it hides, color and number of puffs.
    let (usual, thick, tint, puffs) = match kind {
        "ground" => (vec3(10., 7., 0.35), 0.5, 0xdfe6ea, 16),
        "smoke" => (vec3(0.62, 0.62, 2.4), 0.8, 0x5e5c5a, 12),
        "steam" => (vec3(0.16, 0.16, 0.45), 0.5, 0xeef3f6, 9),
        "glow" => (Vec3::splat(0.6), 0.5, 0xffb45a, 3),
        _ => return Err("kind=ground|smoke|steam|glow".into()),
    };
    let size = match o.take("size") {
        None => usual,
        Some(v) => {
            let all: Vec<f32> = (v.split(','))
                .map(|p| crate::parse::bounded(p, 1e-3, 1e4, "size"))
                .collect::<Res<_>>()?;
            match all[..] {
                // One number is the height of a plume and the width of others.
                [a] => usual * a / if usual.z > usual.x { usual.z } else { usual.x },
                [x, y] => vec3(x, y, 0.035 * x.max(y)),
                [x, y, z] => vec3(x, y, z),
                _ => return Err("size=m, size=x,y or size=x,y,z".into()),
            }
        }
    };
    let thick = o.number("thick", 0.02, 1.)?.unwrap_or(thick);
    let hex =
        |c: u32| Vec3::from([c >> 16, c >> 8, c].map(|c| crate::media::srgb_to_linear_u8(c as u8)));
    let color = super::tint(&mut o)?.unwrap_or(hex(tint));
    let wind = match o.take("wind") {
        Some(v) => Vec2::from(crate::parse::split::<2>(v, "wind")?),
        None => vec2(0.34, 0.1) * size.z,
    };
    let count = o.count("count", 1, 200)?.unwrap_or(puffs);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let place_at = at(&mut o)?;
    let mut dice = Dice::new(seed, 5417);
    let mut b = Build::default();
    // A bent sheet around `p`, spanned by two half sides.
    let sheet = |b: &mut Build, p: Vec3, x: Vec3, y: Vec3, sag: f32, cell: usize, n: Vec3| {
        let k = 4;
        let first = b.0.positions.len() as u32;
        let normal = x.cross(y).normalize_or(Vec3::Z);
        for j in 0..=k {
            for i in 0..=k {
                let (u, v) = (i as f32 / k as f32, j as f32 / k as f32);
                let q = vec2(u, v) * 2. - 1.;
                let bow = sag * (1. - q.length_squared() * 0.5);
                let uv = vec2((cell % CELLS) as f32 + u, (cell / CELLS) as f32 + v) / CELLS as f32;
                b.point(p + x * q.x + y * q.y + normal * bow, n, uv);
            }
        }
        let w = k + 1;
        for j in 0..k {
            for i in 0..k {
                let a = first + j * w + i;
                b.face(a, a + 1, a + w + 1);
                b.face(a, a + w + 1, a + w);
            }
        }
    };
    let around = |a: f32| vec3(a.cos(), a.sin(), 0.);
    match kind {
        "ground" => {
            // Long banks at several heights that lie over each other.
            let half = size * 0.5;
            for i in 0..count {
                let a = i as f32 * 2.399_963 + dice.span(-0.3, 0.3);
                let r = ((i as f32 + 0.5) / count as f32).sqrt() * 0.72;
                let c = around(a) * r;
                let long = dice.span(0.42, 0.66) * (1. - 0.3 * r);
                let turn = dice.span(-0.45, 0.45);
                let x = vec3(turn.cos() * half.x, turn.sin() * half.x * 0.5, 0.) * long;
                let y = vec3(-turn.sin() * half.y * 0.5, turn.cos() * half.y, 0.)
                    * long
                    * dice.span(0.55, 0.85);
                let z = size.z * ((i % 4) as f32 + dice.span(0.2, 0.9)) / 4.;
                let p = vec3(c.x * half.x, c.y * half.y, z);
                let sag = dice.span(0.1, 0.35) * size.z;
                sheet(&mut b, p, x, y, sag, i % 4, Vec3::Z);
            }
        }
        "glow" => {
            for i in 0..3 {
                let a = i as f32 * PI / 3. + 0.4;
                let (x, y) = (around(a) * size.x * 0.5, Vec3::Z * size.z * 0.5);
                sheet(&mut b, Vec3::ZERO, x, y, 0., 0, x.cross(y));
            }
            let (x, y) = (Vec3::X * size.x * 0.5, Vec3::Y * size.y * 0.5);
            sheet(&mut b, Vec3::ZERO, x, y, 0., 0, Vec3::Z);
        }
        _ => {
            for i in 0..count {
                let t = (i as f32 + 0.5) / count as f32;
                // Puffs rise fast at first, then spread and drift away.
                let grow = 0.3 + 0.9 * t.powf(0.8);
                let r = size.x * grow * dice.span(0.85, 1.15);
                let sway = around(i as f32 * 2.4) * 0.16 * size.x * (0.3 + t);
                let p = (wind * t.powf(1.5)).extend(size.z * t) + sway;
                let p = p + Vec3::Z * 0.3 * size.x;
                let cell = ((t * 4.) as usize).min(3);
                let a = dice.span(0., PI);
                let tilt = dice.ball() * 0.35;
                for k in 0..2 {
                    let x = (around(a + k as f32 * PI * 0.5) + tilt * 0.4).normalize_or(Vec3::X);
                    let y = (Vec3::Z + tilt).normalize_or(Vec3::Z);
                    let y = (y - x * x.dot(y)).normalize_or(Vec3::Z);
                    let sag = 0.25 * r;
                    let up = (x.cross(y) + Vec3::Z).normalize_or(Vec3::Z);
                    sheet(&mut b, p, x * r, y * r, sag, cell, up);
                }
            }
        }
    }
    let side = 512usize;
    let cell = side / CELLS;
    let glow = kind == "glow";
    let shape: Vec<f32> = (0..side * side)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % side, i / side);
            let q = vec2((x % cell) as f32 + 0.5, (y % cell) as f32 + 0.5) / cell as f32;
            let q = q * 2. - 1.;
            let r = q.length();
            let rim = smooth(0.98, 0.7, q.abs().max_element()) * smooth(1., 0.82, r);
            if glow {
                return rim * (-(r * 2.6).powi(2) * 0.8).exp();
            }
            let n = (x / cell + y / cell * CELLS) as u32;
            let p = q.extend(n as f32 * 7.3);
            let warp = vec3(fbm(p * 1.3, 3, seed ^ 5), fbm(p * 1.3, 3, seed ^ 6), 0.);
            let body = smooth(1.05, 0.05, r + 0.45 * fbm(p * 1.5, 3, seed ^ 7));
            let wisp = 0.62 + 0.75 * fbm((p + 0.55 * warp) * 2.4, 5, seed ^ 8);
            let old = if kind == "ground" {
                1.
            } else {
                1. - 0.2 * n as f32
            };
            (rim * body.powf(1.3) * wisp.clamp(0., 1.2) * old).clamp(0., 1.)
        })
        .collect();
    let most = if glow { 255. } else { 255. * 0.9 };
    let cutout = crate::Texture {
        width: side as u32,
        height: side as u32,
        rgb: shape.iter().map(|v| (v * most) as u8).collect(),
    };
    let mut map = crate::atlas::empty(side as u32);
    for (c, v) in map.rgb.as_chunks_mut::<3>().0.iter_mut().zip(&shape) {
        // Lit through where it is thin.
        let k = if glow { 1. } else { 1.06 - 0.14 * v };
        *c = crate::atlas::srgb((color * k).min(Vec3::ONE));
    }
    let mat = Material {
        color: [1.; 3],
        roughness: 1.,
        texture: Some(Arc::new(map)),
        finish: Some(Arc::new(crate::Finish {
            alpha: crate::Alpha::Blend,
            opacity: thick,
            cutout: Some(Arc::new(cutout)),
            emission: if glow { color.into() } else { [0.; 3] },
            strength: if glow { 2. } else { 0. },
            ..Default::default()
        })),
        ..Default::default()
    };
    let mat = s.alloc_generated(name, mat)?;
    let faces = b.faces();
    place(s, name, b.finish()?, mat, place_at)?;
    say(format!(
        "mist {name}: {kind} {:.2} x {:.2} x {:.2} m, {faces} triangles, see-through",
        size.x, size.y, size.z
    ));
    Ok(())
}
