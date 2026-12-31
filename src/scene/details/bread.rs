//! Dough is swept in cross sections. The three ropes of a plait follow
//! the same figure eight, a third of a cycle apart.
use super::*;
use props::{Colors, Seed};

pub(super) fn build(b: &mut Part, o: &mut Options, seed: u32) -> Res<Colors> {
    let style = choice(o, "style", "braid|loaf|baguette|croissant|bun|pretzel")?;
    let seeds = flag(o, "seeds", matches!(style, "braid" | "bun" | "pretzel"))?;
    match style {
        "braid" => braid(b),
        "pretzel" => pretzel(b),
        "croissant" => croissant(b),
        _ => loaf(b, style),
    }
    let mut bottom = f32::INFINITY;
    let mut top = f32::NEG_INFINITY;
    for p in &b.meshes[Main as usize].positions {
        bottom = bottom.min(p[2]);
        top = top.max(p[2]);
    }
    b.warp(|p| p - z(bottom));
    let h = top - bottom;
    ramp(&mut b.meshes[Main as usize], 0, [0.05, 0.95]);
    if seeds {
        sprinkle(b, &mut Seed(seed), style, h);
    }
    Ok(["D98433", "EFAE5B", "8F3B0D", "FFF0B2"])
}

fn braid(b: &mut Part) {
    let m = b.quality(34, 18);
    for k in 0..3 {
        let rings = (0..=m)
            .map(|i| {
                let t = i as f32 / m as f32;
                let a = TAU * (t * 1.64 + k as f32 / 3.);
                let f = 0.085 + 0.915 * (PI * t).sin().max(0.).powf(0.36);
                let p = v(t - 0.5, 0.137 * a.sin() * f, 0.049 * (2. * a).sin() * f);
                let r = 0.012 + 0.093 * f;
                circle(b.quality(11, 7), r)
                    .iter()
                    .map(|u| v(p.x, p.y + u.x * 1.03, (p.z + u.y).max(-0.102 + u.y * 0.06)))
                    .collect()
            })
            .collect::<Vec<_>>();
        machine::loft(b, Main, &rings);
    }
}

fn loaf(b: &mut Part, style: &str) {
    let (wide, high, cuts) = match style {
        "baguette" => (0.092, 0.082, 5),
        "bun" => (0.478, 0.292, 0),
        _ => (0.293, 0.207, 3),
    };
    let n = b.quality(18, 8);
    let m = if cuts == 0 {
        b.quality(18, 11)
    } else {
        cuts * b.quality(5, 4) + 4
    };
    let rings = (0..=m)
        .map(|i| {
            let t = i as f32 / m as f32;
            let x = t - 0.5;
            let f = (1. - (2. * x).abs().powf(if cuts == 0 { 2. } else { 3.6 }))
                .max(0.)
                .sqrt();
            let f = 0.044 + 0.956 * f;
            let a = (i as f32 - 4.) / b.quality(5., 4.);
            let cut = if cuts > 0 && i > 1 && i < m - 1 {
                (0.5 + 0.5 * (a * TAU).cos()).powi(5)
            } else {
                0.
            };
            circle(n, 1.)
                .into_iter()
                .map(|u| {
                    let slant = if cuts == 0 {
                        0.
                    } else {
                        0.39 * wide * u.x * f * f
                    };
                    let score = cut * u.y.max(0.).powi(2);
                    v(
                        x + slant,
                        wide * u.x * f,
                        high * (u.y * f - 0.31 * score).max(-0.66),
                    )
                })
                .collect()
        })
        .collect::<Vec<_>>();
    machine::loft(b, Main, &rings);
}

fn croissant(b: &mut Part) {
    let m = b.quality(36, 18);
    let rings = (0..=m)
        .map(|i| {
            let t = i as f32 / m as f32;
            let a = (t - 0.5) * 2.94;
            let d = v(a.sin(), a.cos(), 0.);
            let seam = if i % b.quality(4, 2) == 0 { 0.79 } else { 1. };
            let r = (0.015 + 0.173 * (PI * t).sin().max(0.).powf(1.35)) * seam;
            circle(b.quality(12, 8), r)
                .into_iter()
                .map(|u| d * (0.433 + u.x) + z(r * 0.73 + u.y * 0.82) - Vec3::Y * 0.24)
                .collect()
        })
        .collect::<Vec<_>>();
    machine::loft(b, Main, &rings);
}

fn pretzel(b: &mut Part) {
    let nodes = [
        v(0.242, -0.252, 0.016),
        v(0.16, -0.145, 0.069),
        v(-0.08, 0.09, 0.063),
        v(-0.235, 0.274, 0.),
        v(-0.39, 0.248, 0.),
        v(-0.438, 0.075, 0.),
        v(-0.376, -0.126, 0.),
        v(-0.221, -0.264, 0.),
        v(0., -0.31, 0.),
        v(0.221, -0.264, 0.),
        v(0.376, -0.126, 0.),
        v(0.438, 0.075, 0.),
        v(0.39, 0.248, 0.),
        v(0.235, 0.274, 0.),
        v(0.08, 0.09, 0.),
        v(-0.16, -0.145, 0.),
        v(-0.242, -0.252, 0.016),
    ];
    let steps = b.quality(3, 2);
    let m = (nodes.len() - 1) * steps;
    let path = (0..=m)
        .map(|i| {
            let j = (i / steps).min(nodes.len() - 2);
            let t = i as f32 / steps as f32 - j as f32;
            let [a, c, d, e] = [
                nodes[j.saturating_sub(1)],
                nodes[j],
                nodes[j + 1],
                nodes[(j + 2).min(nodes.len() - 1)],
            ];
            let p = c.lerp(d, t * t * (3. - 2. * t))
                + 0.5 * t * (1. - t) * ((d - a) * (1. - t) - (e - c) * t);
            let r = 0.047 + 0.036 * (PI * i as f32 / m as f32).sin().powi(2);
            (p, r, r)
        })
        .collect::<Vec<_>>();
    body::sweep(b, Main, b.quality(9, 5), &path, Vec3::Z);
}

// The crown toasts first. A narrow strip keeps that variation continuous
// across hundreds of triangles without adding seams between finishes.
pub(super) fn baked(s: &mut Scene) -> String {
    let key = "kit_toasted";
    Arc::make_mut(&mut s.materials)
        .entry(key.into())
        .or_insert_with(|| {
            let colors = [
                [152, 73, 24],
                [202, 106, 35],
                [239, 163, 76],
                [255, 197, 113],
                [250, 181, 83],
                [232, 134, 39],
                [194, 83, 16],
                [139, 52, 13],
            ];
            let rgb = colors.into_iter().flat_map(|c| c.repeat(4)).collect();
            Material {
                name: Some(Arc::from(key)),
                texture: Some(Arc::new(crate::Texture {
                    width: 4,
                    height: 8,
                    rgb,
                })),
                color: [1.; 3],
                roughness: 0.43,
                ..Default::default()
            }
        });
    key.into()
}

fn sprinkle(b: &mut Part, rng: &mut Seed, style: &str, h: f32) {
    let mut spots = vec![];
    for tri in b.meshes[Main as usize].positions.as_chunks::<3>().0 {
        let [a, c, d] = [0, 1, 2].map(|i| Vec3::from(tri[i]));
        let n = (c - a).cross(d - a).normalize();
        let p = (a + c + d) / 3.;
        if n.z > 0.45 && p.z > 0.51 * h {
            spots.push((p, n));
        }
    }
    let count = match style {
        "braid" => b.quality(32, 10),
        _ => b.quality(15, 5),
    };
    for _ in 0..count.min(spots.len()) {
        let i = ((rng.jitter(0.499) + 0.5) * spots.len() as f32) as usize;
        let (p, n) = spots.swap_remove(i);
        let r = if style == "bun" { 0.019 } else { 0.009 };
        let q = Quat::from_rotation_arc(Vec3::Z, n) * rz(rng.jitter(180.));
        b.at(p, q, |b| {
            b.oval(Accent, O, v(1.55 * r, 0.66 * r, 0.52 * r), 4)
        });
    }
}
