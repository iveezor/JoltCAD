//! Flexible details. Sample the support before putting the finishing pieces on.
use super::*;
use props::{Colors, Seed};

pub(super) fn moss(b: &mut Part, o: &mut Options, seed: u32) -> Res<Colors> {
    let h = b.height(o, 0.65, 0.1, 3.)?;
    let mut rng = Seed(seed);
    let phase = rng.jitter(PI);
    let rays = circle(b.quality(52, 24), 1.);
    let edge: Vec<_> = rays
        .iter()
        .map(|u| {
            let a = u.y.atan2(u.x);
            let r = 0.415
                + 0.05 * (3. * a + phase).sin()
                + 0.042 * (7. * a - phase).cos()
                + rng.jitter(0.056);
            *u * vec2(1., h) * r
        })
        .collect();
    let mut last = vec![];
    for (f, t) in [
        (0.994, -0.006_f32),
        (1., 0.003),
        (0.84, 0.019),
        (0.64, 0.037),
        (0.51, 0.041),
        (0.22, 0.047),
    ] {
        let ring: Vec<_> = edge
            .iter()
            .map(|p| (*p * f).extend(t + rng.jitter(t.abs() * 0.32)))
            .collect();
        if last.is_empty() {
            for i in 0..ring.len() {
                b.tri(Main, z(-0.009), ring[(i + 1) % ring.len()], ring[i])
            }
        } else {
            machine::band(b, Main, &last, &ring)
        }
        last = ring;
    }
    for i in 0..last.len() {
        b.tri(Main, z(0.044), last[i], last[(i + 1) % last.len()])
    }
    for i in 0..b.quality(23, 10) {
        let u = edge[(i * 17) % edge.len()];
        let f = (0.55 + rng.jitter(0.55)).sqrt();
        let r = 0.044 + rng.jitter(0.023);
        let c = rng.tone();
        let p = (u * f).extend(0.049 * (1. - f * f));
        for j in 0..b.quality(3, 2) {
            let a = r * (1. - j as f32 * 0.275);
            let q = p + v(r * j as f32 * 0.61, rng.jitter(r * 0.65), 0.);
            b.oval(c, q, v(a, a * 0.85, a * 0.72), 5);
        }
        if !b.low && i % 2 == 0 {
            b.oval(
                Metal,
                p + v(-r * 0.85, r * 0.33, r * 0.25),
                v(r * 0.39, r * 0.45, r * 0.34),
                5,
            );
        }
        if i % 3 == 0 {
            for sign in [-1., 1.] {
                let top = p + v(sign * r * 0.43, 0., r * 1.38);
                body::taper(
                    b,
                    Accent,
                    4,
                    &[(p + v(sign * 0.006, 0., 0.), 0.009), (top, 0.002)],
                );
            }
        }
    }
    Ok(["47592B", "667739", "33411F", "899845"])
}

struct Sample {
    p: Vec3,
    n: Vec3,
    x: Vec3,
    lift: f32,
    layer: f32,
}

pub(super) fn strap(
    b: &mut Part,
    o: &mut Options,
    places: &snap::Places,
    s: &Scene,
    seed: u32,
) -> Res<Colors> {
    let style = choice(o, "style", "strap|belt|cable")?;
    let cable = style == "cable";
    let buckle = flag(o, "buckle", !cable)?;
    let stitch = flag(o, "stitch", !cable)?;
    if !places.attached() {
        return Err("give on=S and points on a surface for strap".into());
    }
    let path = &places.mounts;
    let mut lengths = vec![0.];
    for pair in path.windows(2) {
        let d = pair[0].p.distance(pair[1].p) / b.w;
        if d < 0.01 || pair[0].frame.z_axis.dot(pair[1].frame.z_axis) < -0.97 {
            return Err("use distinct strap points with a waypoint around each corner".into());
        }
        lengths.push(lengths.last().unwrap() + d);
    }
    let length = *lengths.last().unwrap();
    if length < 1.5 {
        return Err("make the strap longer or reduce w=".into());
    }
    let steps = ((length * 3.).ceil() as usize).clamp(12, b.quality(124, 56));
    let step = length / steps as f32;
    let draws = s.items();
    let tree = crate::rays::Tree::new(&draws)?;
    let mut samples = vec![];
    // Cast across the full width, including other garments over the chosen host.
    for i in 0..=steps {
        let t = step * i as f32;
        let j = lengths
            .partition_point(|&x| x <= t)
            .clamp(1, path.len() - 1);
        let (a, c) = (&path[j - 1], &path[j]);
        let u = (t - lengths[j - 1]) / (lengths[j] - lengths[j - 1]);
        let n = a.frame.z_axis.lerp(c.frame.z_axis, u).normalize();
        let x = (c.p - a.p)
            .cross(n)
            .try_normalize()
            .ok_or("strap must follow a surface")?;
        let p = a.p.lerp(c.p, u);
        let reach = 3. * b.w + 0.5 * a.p.distance(c.p);
        let mut lift = f32::NEG_INFINITY;
        let mut layer = 0_f32;
        for dx in [-0.51, -0.25, 0., 0.25, 0.51] {
            let q = p + x * dx * b.w;
            let Some(d) = places.surface(q, n, reach) else {
                continue;
            };
            lift = lift.max(d / b.w);
            // Follow a belt touching the skin, ignoring detached objects farther out.
            let start = q + n * (d + 0.001 * b.w);
            if let Some(hit) = tree.cast(&draws, start, n, 2. * b.w) {
                if hit.normal.dot(n) > 0. {
                    layer = layer.max(hit.distance / b.w);
                } else if hit.distance < 0.12 * b.w {
                    let far = start + n * (hit.distance + 0.001 * b.w);
                    if let Some(end) = tree.cast(&draws, far, n, 2. * b.w)
                        && end.object == hit.object
                    {
                        layer = layer.max((hit.distance + end.distance) / b.w);
                    }
                }
            }
        }
        samples.push(Sample {
            p: (p - path[0].p) / b.w,
            n,
            x,
            lift: if lift.is_finite() { lift } else { 0. },
            layer,
        });
    }
    // Bridge abrupt steps so a chord never takes a shortcut through a belt.
    let mut rail = vec![];
    for (i, a) in samples.iter().enumerate() {
        let layer = samples
            .iter()
            .enumerate()
            .map(|(j, c)| c.layer - (i.abs_diff(j) as f32 - 1.).max(0.) * step * 0.86)
            .fold(0., f32::max);
        let x = (samples[i.saturating_sub(1)].x + a.x * 2. + samples[(i + 1).min(steps)].x)
            .normalize_or(a.x);
        rail.push((a.p + a.n * (0.014 + a.lift + layer), a.n, x));
    }
    if cable {
        let path: Vec<_> = rail.iter().map(|&(p, n, _)| (p + n * 0.5, 0.5)).collect();
        body::taper(b, Dark, b.quality(10, 6), &path);
        for i in [0, steps] {
            let (p, n, _) = rail[i];
            let (q, m, _) = rail[if i == 0 { 2 } else { steps - 2 }];
            b.rod(Metal, p + n * 0.5, q + m * 0.5, 0.563, 10);
        }
    } else {
        let outline: Vec<_> = (0..=steps)
            .map(|i| vec2(0.5, step * i as f32))
            .chain((0..=steps).rev().map(|i| vec2(-0.5, step * i as f32)))
            .collect();
        let mut rng = Seed(seed);
        let at = (length * (0.35 + rng.jitter(0.04))).clamp(0.82, length - 0.55);
        let holes: Vec<_> = (0..b.quality(6, 4))
            .map(|i| at + 0.81 + i as f32 * 0.48)
            .take_while(|&y| y < length - 0.2)
            .map(|y| {
                circle(b.quality(8, 5), 0.066)
                    .into_iter()
                    .map(|p| p + vec2(0., y))
                    .collect()
            })
            .collect();
        b.perforate(Main, &outline, &holes, 0., 0.103)?;
        if buckle {
            b.at(v(0., at, 0.106), Quat::IDENTITY, |b| {
                b.frame(Metal, 1.234, 1.021, 0.11, 0., 0.136);
                b.rod(Metal, v(-0.115, -0.48, 0.14), v(0., 0.51, 0.03), 0.047, 7);
                b.block(
                    if style == "belt" { Metal } else { Dark },
                    v(0., -0.714, 0.081),
                    v(1.08, 0.149, 0.229),
                    0.041,
                );
            });
            let sections: Vec<_> = (0..=6)
                .map(|i| {
                    let f = i as f32 / 6.;
                    let y = at * (1. - 0.94 * f);
                    rect(if i == 6 { 0.58 } else { 0.914 }, 0.082, 0.022)
                        .iter()
                        .map(|p| v(p.x + 0.09 * f * f, y, 0.148 + p.y + 0.048 * f.powi(4)))
                        .collect()
                })
                .collect();
            machine::loft(b, Main, &sections);
        }
        for y in [0.158, length - 0.158] {
            b.disc(Metal, v(0., y, 0.094), 0.075, 0.051, b.quality(10, 5));
        }
        if stitch {
            let count = ((length * 3.).round() as usize).clamp(4, b.quality(54, 16));
            for i in 0..count {
                for x in [-0.411, 0.411] {
                    b.block(
                        Accent,
                        v(x, (i as f32 + 0.5) * length / count as f32, 0.109),
                        v(0.027, 0.61 * length / count as f32, 0.022),
                        0.,
                    );
                }
            }
        }
        b.warp(|p| {
            let f = (p.y / step).clamp(0., steps as f32);
            let i = (f as usize).min(steps - 1);
            let end = p.y.min(length - p.y);
            let width = 1. - 0.24 * (1. - end / 0.32).max(0.).powi(2);
            let map = |(q, n, x): (Vec3, Vec3, Vec3)| q + x * (p.x * width) + n * p.z;
            map(rail[i]).lerp(map(rail[i + 1]), f - i as f32)
        });
    }
    Ok(["78432A", "CC9440", "2B211D", "E2B97B"])
}
