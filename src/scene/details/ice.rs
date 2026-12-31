//! The anchor marks the lip. Local -Y is downstream and the pool lies at -h.
use super::*;
use props::{Colors, Seed};

pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, seed: u32) -> Res<Colors> {
    let rng = &mut Seed(seed);
    if kind == "icicles" {
        let h = b.height(o, 0.48, 0.06, 4.)?;
        let count = o.count("count", 2, 36)?.unwrap_or(b.quality(15, 10));
        let step = 1. / count as f32;
        for i in 0..count {
            let t = (i as f32 + 0.5 + rng.jitter(0.23)) * step;
            let p = v(t - 0.5, rng.jitter(step * 0.36), 0.);
            let big = matches!((i + (seed as usize % 7)) % 7, 1 | 2 | 5);
            let r = (if big { 0.84 } else { 0.49 } + rng.jitter(0.16)) * step;
            let l = h * (if big { 0.78 } else { 0.37 } + rng.jitter(0.22));
            spike(b, p, r, l, rng);
            if !b.low && big {
                spike(b, p + v(0.54 * r, -0.69 * r, 0.), 0.56 * r, l * 0.56, rng);
            }
        }
    } else {
        let frozen = choice(o, "style", "water|frozen")? == "frozen";
        let h = b.height(o, 1.7, 0.35, 12.)?;
        let d = o.number("d", 0., 4. * b.w)?.map_or(0.42, |x| x / b.w);
        cascade(b, rng, h, d, frozen);
        if !frozen {
            return Ok(["389AB6", "81CCD6", "26718E", "F3FEFA"]);
        }
    }
    Ok(["93CBDB", "C4EAF0", "609AB7", "F1FBFB"])
}

fn spike(b: &mut Part, p: Vec3, r: f32, h: f32, rng: &mut Seed) {
    let tip = p + v(rng.jitter(0.66 * r), rng.jitter(0.38 * r), -h);
    let mut path = vec![
        (tip, r * 0.045, r * 0.066),
        (p.lerp(tip, 0.31), r * 0.62, r * 0.59),
        (p, r, r * 0.92),
    ];
    if !b.low {
        path.insert(
            1,
            (
                p.lerp(tip, 0.67) + Vec3::X * rng.jitter(0.18 * r),
                r * 0.26,
                r * 0.33,
            ),
        );
        path.insert(3, (p.lerp(tip, 0.09), r * 0.97, r));
    }
    let slot = rng.tone();
    body::sections(b, slot, b.quality(6, 4), &path);
}

fn shelf(b: &mut Part, rng: &mut Seed, p: Vec3, size: Vec3, bank: bool, frozen: bool) {
    let [w, depth, h] = size.to_array();
    b.oval(
        if frozen { Metal } else { Accent },
        p,
        v(w * 1.04, depth * 1.26, 0.051),
        6,
    );
    for j in 0..b.quality(3, 1) {
        let pos = p + v(w * rng.jitter(0.81), rng.jitter(0.034), rng.jitter(0.028));
        let r = 0.061 + rng.jitter(0.025);
        b.oval(
            if j == 0 { Accent } else { Metal },
            pos,
            v(r, r * 0.86, r * 0.94),
            5,
        );
        if frozen && (j != 1 || bank) {
            let len = h * (0.173 + rng.jitter(0.093));
            spike(b, pos - Vec3::Y * r * 0.78, r * 0.66, len, rng);
        }
    }
}

fn curtain(
    b: &mut Part,
    slot: Slot,
    center: impl Fn(f32) -> Vec3,
    drop: f32,
    w: f32,
    depth: f32,
    crest: f32,
) {
    let mut path = vec![
        (1., 1.45),
        (0.955, 1.18),
        (drop + 0.105, 0.91),
        (drop + 0.023, if slot == Dark { 1.33 } else { 1.17 }),
        (drop - 0.04, if slot == Dark { 0.81 } else { 0.94 }),
        (0.16, 0.93),
    ];
    if b.low {
        path.remove(2);
    }
    let section = |p: Vec3, width: f32, radius: f32, angle: f32, n| {
        circle(n, 1.)
            .into_iter()
            .map(|u| p + rx(-angle) * v(u.x * width, u.y * radius, 0.))
            .collect::<Vec<_>>()
    };
    let sides = b.quality(8, 5);
    let mut rings = path
        .iter()
        .map(|&(t, f)| section(center(t), w * f, depth * f, 0., sides))
        .collect::<Vec<_>>();
    for (t, turn) in [(0.071, 19.), (0.018, 55.), (0., 90.)] {
        let p = center(t) + Vec3::Y * crest * (1. - (t / 0.071).sqrt());
        rings.push(section(p, w, depth * 0.76, turn, sides));
    }
    machine::loft(b, slot, &rings);
}

// Profiles turn through a quarter circle over the lip. Below it, the two
// banks hit different shelves, leaving an uninterrupted central chute.
fn cascade(b: &mut Part, rng: &mut Seed, h: f32, d: f32, frozen: bool) {
    let crest = h.min(1.) * 0.17;
    let channels = b.quality(5, 3);
    let mut left = -0.5;
    for i in 0..channels {
        let right = if i + 1 == channels {
            0.5
        } else {
            (i as f32 + 1. + rng.jitter(0.34)) / channels as f32 - 0.5
        };
        let x = (left + right) * 0.5;
        let bank = i == 0 || i + 1 == channels;
        let w = (right - left) * if bank { 0.636 } else { 0.754 };
        left = right;
        let ledge = if x < -0.14 {
            0.37
        } else if x > 0.13 {
            0.68
        } else {
            0.51
        };
        let drop = ledge + rng.jitter(0.044);
        let kick = if i == channels / 2 {
            0.
        } else {
            0.164 + rng.jitter(0.035)
        };
        let sway = rng.jitter(0.061);
        let fan = if bank {
            0.073 + rng.jitter(0.029)
        } else {
            0.024
        };
        let offset = rng.jitter(0.035) + if bank { 0.032 } else { 0. };
        let depth = (0.09 + rng.jitter(0.024)) * h.min(1.);
        let center = |t: f32| {
            let step = ((t - drop) * 16. + 0.5).clamp(0., 1.);
            let travel = 0.64 * t + 0.36 * t.sqrt();
            v(
                x * (1. - 0.36 * t + 0.56 * t.powi(6))
                    + sway * (6. * t).sin()
                    + x.signum() * step * fan,
                offset - d * travel - kick * (step - t) - 0.108 * (t * PI).sin(),
                -h * t,
            )
        };
        let slot = if bank {
            Dark
        } else if i == 1 {
            Metal
        } else {
            Main
        };
        curtain(b, slot, center, drop, w, depth, crest);
        // Rills emerge from the body, fan out and disappear into it again.
        for j in 0..b.quality(2, 1) {
            let start = if j == 0 {
                0.065 + rng.jitter(0.045)
            } else {
                drop
            };
            let end = if j == 0 && kick > 0. {
                drop + 0.064
            } else {
                0.994
            };
            let r = w * (0.37 + rng.jitter(0.19));
            let dx = w * rng.jitter(0.61);
            let dy = rng.jitter(0.046) - if frozen { 0.009 } else { 0.035 };
            let mut flow = vec![];
            for (t, f) in [
                (1., 0.16),
                (0.88, 1.),
                (0.48, 0.56),
                (0.17, 0.92),
                (0., 0.26),
            ] {
                let p = center(start + (end - start) * t)
                    + v(
                        dx + x * 0.142 * (4. * t).sin(),
                        -depth * (0.28 + 0.82 * f) + dy * f,
                        0.,
                    );
                flow.push((p, r * f, depth * 0.52 * f));
            }
            body::sections(
                b,
                if (i + j) % 3 == 1 { Accent } else { Metal },
                b.quality(6, 4),
                &flow,
            );
        }
        if kick > 0. {
            let p = center(drop + 0.025) - Vec3::Y * depth;
            shelf(b, rng, p, v(w, depth, h), bank, frozen);
        }
        if bank && !b.low {
            let p = center(0.068) + v(x.signum() * w * 0.75, -depth * 0.39, 0.);
            if frozen {
                let len = h * (0.277 + rng.jitter(0.144));
                spike(b, p, w * 0.55, len, rng);
            } else {
                // A narrow stream clears the ledge and strikes the pool separately.
                let a = p + v(x * 0.238, -0.21 - d * 0.41, -0.36 * h);
                let foot = center(0.99) + v(x * 0.15, -0.163, 0.);
                body::sections(
                    b,
                    Metal,
                    5,
                    &[
                        (foot, w * 0.51, 0.042),
                        (a.lerp(foot, 0.54), w * 0.225, 0.022),
                        (a, w * 0.27, 0.026),
                        (p.lerp(a, 0.32) - Vec3::Y * 0.052, w * 0.37, 0.034),
                        (p, w * 0.39, 0.04),
                    ],
                );
            }
        }
        if frozen && i % 2 == 0 {
            let len = h * (0.26 + rng.jitter(0.14));
            spike(b, center(0.077) - Vec3::Y * depth * 0.7, w * 0.39, len, rng);
        }
    }
    pool(b, rng, h, d, frozen);
}

fn pool(b: &mut Part, rng: &mut Seed, h: f32, d: f32, frozen: bool) {
    let count = if frozen {
        b.quality(13, 8)
    } else {
        b.quality(17, 9)
    };
    for i in 0..count {
        let x = (i as f32 + 0.5) / count as f32 - 0.5;
        let r = 0.105 + rng.jitter(0.056);
        let p = v(x * 1.38, -d - 0.104 + rng.jitter(0.129), -h + r * 0.31);
        b.oval(
            if i % 4 == 2 { Metal } else { Accent },
            p,
            v(r, r * 1.36, r * (0.61 + rng.jitter(0.19))),
            b.quality(5, 4),
        );
        if !frozen {
            let s = r * 0.187;
            let q = p + v(rng.jitter(0.149), -r * 1.54, 0.184 + rng.jitter(0.147));
            if i % 2 == 0 {
                body::sections(
                    b,
                    Metal,
                    5,
                    &[
                        (p, r * 0.77, r * 0.92),
                        (p.lerp(q, 0.49), r * 0.44, r * 0.42),
                        (p.lerp(q, 0.78), s * 0.8, s),
                    ],
                );
            }
            b.oval(Accent, q, v(s, s, s * 1.42), 4);
        }
    }
}
