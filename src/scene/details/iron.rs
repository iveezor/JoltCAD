//! Wrought iron in the plane of the rail, with the stock centered on Z.
use super::*;
use props::Colors;

pub(super) fn build(
    b: &mut Part,
    kind: &str,
    o: &mut Options,
    places: &snap::Places,
) -> Res<Colors> {
    let iron = ["414149", "CC9440", "22242A", "A67436"];
    match kind {
        "cresting" => {
            let style = choice(o, "style", "fleur|spear|scroll|ring")?;
            let (rot, length) = places.edge(b.w)?;
            let count = (length.round() as usize).clamp(1, 64);
            let pitch = length / count as f32;
            b.at(O, rot, |b| {
                b.block(
                    Main,
                    v(0.5 * length, 0.034, 0.),
                    v(length, 0.068, 0.105),
                    0.012,
                );
                if !b.low {
                    b.block(
                        Dark,
                        v(0.5 * length, 0.067, 0.),
                        v(length, 0.02, 0.125),
                        0.006,
                    );
                }
                for i in 0..count {
                    b.at(v((i as f32 + 0.5) * pitch, 0., 0.), Quat::IDENTITY, |b| {
                        b.scale(Vec3::splat(pitch), |b| bay(b, style));
                    });
                }
            });
        }
        "fleur" => {
            b.at(z(0.075), Quat::IDENTITY, |b| fleur(b, false, true));
            return Ok(["CC9440", "E5B65E", "473E3A", "A67436"]);
        }
        _ => bracket(b, choice(o, "style", "scroll|plain|gothic")?),
    }
    Ok(iron)
}

fn bay(b: &mut Part, style: &str) {
    if style == "ring" {
        hoop(b, v(0., 0.312, 0.), 0.229, 0.026);
        b.block(Main, v(0., 0.574, 0.), v(1.003, 0.05, 0.082), 0.009);
        for x in [-0.377, 0.377] {
            b.rod(Main, v(x, 0.04, 0.), v(x, 0.56, 0.), 0.023, b.quality(8, 5));
            b.at(v(x, 0.31, 0.), rx(-90.), |b| {
                b.disc(Metal, z(-0.039), 0.038, 0.078, 8)
            });
        }
        return;
    }
    let scroll = style == "scroll";
    let top = if scroll { 0.566 } else { 0.682 };
    b.block(Main, v(0., top * 0.5, 0.), v(0.048, top, 0.055), 0.008);
    for sign in [-1., 1.] {
        b.at(
            v(0., 0.313, 0.),
            ry(if sign < 0. { 180. } else { 0. }),
            |b| {
                curl(b, false);
            },
        );
    }
    if scroll {
        b.at(v(0., top, 0.), Quat::IDENTITY, |b| {
            b.oval(Metal, O, Vec3::splat(0.052), b.quality(8, 5))
        });
    } else {
        b.at(v(0., 0.524, 0.), Quat::IDENTITY, |b| {
            b.scale(Vec3::splat(0.386), |b| fleur(b, style == "spear", false));
        });
    }
}

fn hoop(b: &mut Part, p: Vec3, r: f32, t: f32) {
    let mut steps: Vec<_> = circle(b.quality(8, 5), t)
        .iter()
        .map(|u| (r + u.x, u.y))
        .collect();
    steps.push(steps[0]);
    b.at(p, Quat::IDENTITY, |b| {
        b.spin(Main, b.quality(36, 16), &steps)
    });
}

// Both ends of the C coil back towards the belly of the scroll.
fn curl(b: &mut Part, bracket: bool) {
    let n: i32 = if bracket {
        b.quality(29, 12)
    } else {
        b.quality(17, 7)
    };
    let mut path = vec![];
    for i in -n..=n {
        let t = (i as f32).abs() / n as f32;
        let (x, y) = if t <= 0.35 {
            let a = t * PI / 0.7;
            (0.154 + 0.327 * a.cos(), 0.247 * a.sin())
        } else {
            let a = (t - 0.35) / 0.65;
            let r = 0.132 - 0.105 * a.powi(2);
            let (sin, cos) = (a * PI * 1.63).sin_cos();
            (0.154 - r * sin, 0.115 + r * cos)
        };
        let thickness = 0.021 - 0.007 * t + 0.011 * t.powi(12);
        path.push((v(x, y * i.signum() as f32, 0.), thickness, thickness));
    }
    body::sweep(
        b,
        Main,
        b.quality(if bracket { 8 } else { 5 }, 4),
        &path,
        Vec3::Z,
    );
}

fn fleur(b: &mut Part, spear: bool, single: bool) {
    let blade = [
        (0., 0.006),
        (0.168, 0.117),
        (0.345, 0.054),
        (0.511, 0.084),
        (0.773, 0.159),
        (1.162, 0.006),
    ];
    let path = blade.map(|(y, r)| (v(0., y, 0.), r * 0.64, r));
    body::sweep(b, Main, 4, &path, Vec3::Z);
    if !spear {
        for k in [-1., 1.] {
            let path = [
                (0.257, 0.124, 0.006),
                (0.169, 0.176, 0.052),
                (0.112, 0.297, 0.05),
                (0.14, 0.445, 0.056),
                (0.222, 0.578, 0.085),
                (0.334, 0.633, 0.101),
                (0.434, 0.595, 0.078),
                (0.475, 0.497, 0.037),
                (0.45, 0.407, 0.005),
            ];
            let path: Vec<_> = path
                .iter()
                .enumerate()
                .filter(|(i, _)| !b.low || i % 2 == 0)
                .map(|(_, &(x, y, r))| (v(k * x, y, 0.), r * 0.7, r))
                .collect();
            if single && !b.low {
                let mut smooth = vec![path[0]];
                for segment in path.windows(2) {
                    let [(a, h, r), (c, j, t)] = [segment[0], segment[1]];
                    for f in [0.25, 0.75] {
                        smooth.push((a.lerp(c, f), h + (j - h) * f, r + (t - r) * f));
                    }
                }
                smooth.push(*path.last().unwrap());
                body::sweep(b, Main, 6, &smooth, Vec3::Z);
            } else {
                body::sweep(b, Main, 4, &path, Vec3::Z);
            }
        }
    }
    b.at(v(0., 0.286, 0.), rx(-90.), |b| {
        b.scale(v(1., 0.5, 1.), |b| {
            let r = if spear { 0.122 } else { 0.224 };
            if b.low {
                b.disc(Metal, O, r, 0.092, 6)
            } else {
                b.spin(
                    Metal,
                    10,
                    &[(r * 0.87, 0.), (r, 0.017), (r, 0.074), (r * 0.87, 0.096)],
                );
            }
        });
    });
}

fn bracket(b: &mut Part, style: &str) {
    b.block(Main, v(0.5, -0.036, 0.055), v(1., 0.072, 0.11), 0.014);
    b.block(Main, v(0.042, -0.483, 0.055), v(0.084, 0.948, 0.108), 0.014);
    for p in [
        v(0.044, -0.128, 0.106),
        v(0.044, -0.883, 0.106),
        v(0.904, -0.036, 0.108),
    ] {
        b.disc(Metal, p, 0.024, 0.015, b.quality(10, 5));
    }
    if style == "plain" {
        b.rod(
            Main,
            v(0.045, -0.762, 0.055),
            v(0.796, -0.034, 0.055),
            0.035,
            b.quality(10, 5),
        );
        return;
    }
    if style == "gothic" {
        let n = b.quality(24, 10);
        let path: Vec<_> = (0..=n)
            .map(|i| {
                let a = PI * 0.5 * i as f32 / n as f32;
                (
                    v(0.918 - 0.85 * a.cos(), -0.906 + 0.85 * a.sin(), 0.055),
                    0.032,
                )
            })
            .collect();
        body::taper(b, Main, b.quality(8, 5), &path);
        hoop(b, v(0.213, -0.199, 0.055), 0.118, 0.018);
    } else {
        b.at(v(0.211, -0.2, 0.055), rz(-45.), |b| {
            b.scale(Vec3::splat(1.53), |b| curl(b, true));
        });
    }
}
