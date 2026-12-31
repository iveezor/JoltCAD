//! Air paths, recessed sockets and optics.
use super::*;
pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options) -> Res<()> {
    match kind {
        "vent" => vent(b, o),
        "grille" => grille(b, o),
        "fan" => fan(b, o),
        "lamp" => lamp(b, o),
        _ => port(b, o),
    }
}
fn vent(b: &mut Part, o: &mut Options) -> Res<()> {
    let h = b.height(o, 1., 0.35, 3.)?;
    let n = o.count("slats", 3, 12)?.unwrap_or(6);
    let a = o.number("angle", 25., 55.)?.unwrap_or(42.)
        * if choice(o, "dir", "down|up")? == "down" {
            -1.
        } else {
            1.
        };
    let flush = choice(o, "frame", "flange|flush")? == "flush";
    let edge = if flush { 0.04 } else { 0.08 };
    let (iw, ih) = (1. - edge * 2., h - edge * 2.);
    let pitch = ih / n as f32;
    let thick = (pitch * 0.16).min(0.018);
    let depth = 0.012 + 0.46 * pitch * a.to_radians().sin().abs();
    b.frame(Main, 1., h, edge, 0., 0.035);
    b.block(Dark, z(0.009), v(iw + 0.016, ih + 0.016, 0.014), 0.);
    for x in [-1., 1.] {
        b.block(
            Main,
            v(x * (iw * 0.5 + 0.012), 0., depth + 0.002),
            v(0.031, ih + 0.036, 2. * depth),
            0.006,
        );
    }
    for i in 0..n {
        let y = ih * 0.5 - (i as f32 + 0.5) * pitch;
        b.at(v(0., y, depth), rx(a), |b| {
            b.block(Main, O, v(iw + 0.012, 0.92 * pitch, thick), 0.)
        });
    }
    if !flush {
        b.screws(0.46, h * 0.5 - 0.04, 0.035, 0.02)
    }
    Ok(())
}
fn grille(b: &mut Part, o: &mut Options) -> Res<()> {
    let round = choice(o, "shape", "rect|round")? == "round";
    let h = b.height(o, if round { 1. } else { 0.5 }, 0.26, 2.)?;
    let style = choice(o, "style", "slots|holes|mesh")?;
    let n = o.count("count", 3, 20)?.unwrap_or(7);
    let flush = choice(o, "frame", "bezel|flush")? == "flush";
    let rim = if flush { 0.032 } else { 0.06 };
    let (x, y) = (0.5 - rim, h * 0.5 - rim);
    let shape = |offset: f32| {
        if round {
            circle(b.quality(24, 12), 1.)
                .iter()
                .map(|p| *p * vec2(x + offset, y + offset))
                .collect()
        } else {
            rect(2. * (x + offset), 2. * (y + offset), b.quality(0.018, 0.))
        }
    };
    let (outer, inside, back) = (shape(rim), shape(0.), shape(0.012));
    b.plate(Main, &outer, &[inside], 0., 0.042);
    b.plate(Dark, &back, &[], 0.001, 0.014);
    if !round && !flush {
        b.screws(0.47, h * 0.5 - 0.03, 0.042, 0.016)
    }
    let span = |t: f32| if round { (1. - t * t).sqrt() } else { 1. };
    if style == "holes" {
        let pitch = 2. * x / n as f32;
        let rows = ((1.6 * y / pitch).round() as usize).clamp(1, 14);
        let r = (0.35 * pitch).min(0.74 * y / rows as f32);
        let mut holes = vec![];
        for j in 0..rows {
            let cy = ((j as f32 + 0.5) / rows as f32 * 2. - 1.) * y;
            for i in 0..n - j % 2 {
                let cx = (i as f32 + 0.5 + 0.5 * (j % 2) as f32) * pitch - x;
                if round && ((vec2(cx, cy).abs() + r) / vec2(x, y)).length() > 0.99 {
                    continue;
                }
                holes.push(
                    circle(b.quality(6, 4), r)
                        .iter()
                        .map(|p| *p + vec2(cx, cy))
                        .collect(),
                );
            }
        }
        let outline = if round {
            back
        } else {
            rect(2. * x + 0.02, 2. * y + 0.02, 0.)
        };
        b.perforate(Main, &outline, &holes, 0.013, 0.035)?;
    } else {
        let pitch = 2. * y / (n + 1) as f32;
        for i in 1..=n {
            let cy = i as f32 * pitch - y;
            b.block(
                Main,
                v(0., cy, 0.026),
                v(2. * x * span(cy / y) + 0.016, 0.48 * pitch, 0.024),
                0.,
            );
        }
        let num = if style == "mesh" { n * 2 } else { 2 };
        for i in 1..=num {
            let cx = x * (i as f32 * 2. / (num + 1) as f32 - 1.);
            b.block(
                if style == "mesh" { Main } else { Dark },
                v(cx, 0., 0.021),
                v(0.024, 2. * y * span(cx / x) + 0.016, 0.018),
                0.,
            );
        }
    }
    Ok(())
}
fn fan(b: &mut Part, o: &mut Options) -> Res<()> {
    let blades: usize = choice(o, "blades", "7|5|9")?.parse().unwrap();
    let guard = choice(o, "guard", "wire|stamped|none")?;
    let round = choice(o, "shape", "square|round")? == "round";
    let spin = o.number("spin", -3600., 3600.)?.unwrap_or(0.);
    let n = b.quality(20, 12);
    let outer = if round {
        circle(n, 0.5)
    } else {
        rect(1., 1., 0.063)
    };
    b.plate(Main, &outer, &[circle(n, 0.455)], 0., 0.16);
    b.spin(
        Dark,
        b.quality(16, 10),
        &[
            (0.467, 0.002),
            (0.467, 0.02),
            (0.175, 0.02),
            (0.175, 0.124),
            (0.14, 0.145),
        ],
    );
    for i in 0..blades {
        b.at(O, rz(spin + i as f32 * 360. / blades as f32), |b| {
            b.at(v(0.291, 0., 0.082), rx(32.), |b| {
                b.plate(
                    Dark,
                    &[
                        vec2(-0.145, -0.054),
                        vec2(0.115, -0.102),
                        vec2(0.14, 0.065),
                        vec2(-0.135, 0.061),
                    ],
                    &[],
                    -0.008,
                    0.008,
                )
            });
        });
    }
    if guard != "none" {
        let stamped = guard == "stamped";
        let depth = |r: f32| 0.205 - 0.04 * (r / 0.46).powi(2);
        let rings: &[f32] = if b.low {
            &[0.16, 0.305, 0.46]
        } else {
            &[0.10, 0.19, 0.28, 0.37, 0.46]
        };
        for &r in rings {
            let h = depth(r);
            let t = if stamped { 0.019 } else { 0.009 };
            let sides = b.quality((r * 19.) as usize + 7, 10);
            b.spin(
                Metal,
                sides,
                &[
                    (r - t, h - 0.007),
                    (r + t, h - 0.007),
                    (r, h + 0.01),
                    (r - t, h - 0.007),
                ],
            );
        }
        let edge = if round { 0.482 } else { 0.619 };
        for i in 0..4 {
            b.at(O, rz(45. + 90. * i as f32), |b| {
                b.rod(
                    Metal,
                    v(0.075, 0., 0.207),
                    v(edge, 0., 0.149),
                    if stamped { 0.027 } else { 0.014 },
                    4,
                );
            });
        }
    }
    if !round {
        b.screws(0.4375, 0.4375, 0.16, 0.032)
    }
    Ok(())
}
fn lamp(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "round|rect|beacon")?;
    b.light = flag(o, "lit", false)?;
    let n = b.quality(15, 10);
    let shape = if style == "rect" {
        rect(2., 1.48, 0.22)
    } else {
        circle(n, 1.)
    };
    let beacon = style == "beacon";
    b.profile(
        Main,
        &shape,
        &[
            (0.36, 0.),
            (0.493, 0.31),
            (0.454, 0.31),
            (0.281, 0.079),
            (0.11, 0.032),
        ],
    );
    // Polished bowl folds over the housing to form the rolled lip.
    b.profile(
        Metal,
        &shape,
        &[
            (0.12, 0.03),
            (0.312, 0.115),
            (0.50, 0.30),
            (0.50, 0.38),
            (0.47, 0.42),
            (0.42, 0.42),
            (0.42, 0.342),
            (0.375, 0.216),
            (0.264, 0.108),
            (0.12, 0.055),
            (0.12, 0.03),
        ],
    );
    b.disc(Dark, z(0.027), 0.126, 0.088, b.quality(8, 6));
    let h = if beacon { 0.37 } else { 0.182 };
    if beacon {
        b.disc(Metal, z(0.10), 0.087, 0.22, n)
    }
    b.spin(
        if b.light { Accent } else { Metal },
        b.quality(8, 6),
        &[
            (0.05, h - 0.085),
            (0.096, h - 0.014),
            (0.087, h + 0.047),
            (0.037, h + 0.09),
        ],
    );
    let peak = if beacon { 0.73 } else { 0.43 };
    b.profile(
        Glass,
        &shape,
        &[
            (0.18, peak - 0.019),
            (0.424, 0.344),
            (0.424, 0.363),
            (0.18, peak),
        ],
    );
    if !b.low && !beacon {
        for i in -3..=3 {
            let x = i as f32 * 0.096;
            let half = if style == "rect" {
                0.316
            } else {
                (0.18 - x * x).sqrt()
            };
            b.rod(Glass, v(x, -half, 0.359), v(x, half, 0.359), 0.009, 4);
        }
    }
    if flag(o, "hood", false)? {
        b.block(
            Main,
            v(0., if style == "rect" { 0.327 } else { 0.445 }, 0.402),
            v(0.89, 0.059, 0.46),
            0.026,
        );
    }
    if flag(o, "guard", false)? {
        for x in [-0.24, 0., 0.24] {
            let y = if style == "rect" {
                0.342
            } else {
                (0.21_f32 - x * x).sqrt()
            };
            b.tube(
                Metal,
                0.018,
                6,
                &[
                    v(x, -y, 0.385),
                    v(x, -y + 0.035, peak + 0.062),
                    v(x, y - 0.035, peak + 0.062),
                    v(x, y, 0.385),
                ],
            )?;
        }
    }
    Ok(())
}
fn port(b: &mut Part, o: &mut Options) -> Res<()> {
    let pins: usize = choice(o, "pins", "4|3|7")?.parse().unwrap();
    let round = choice(o, "flange", "square|round")? == "round";
    let cap = flag(o, "cap", false)?;
    let style = choice(o, "style", "gx16|bnc|usb")?;
    if round {
        b.disc(Metal, O, 0.5, 0.13, b.quality(16, 10))
    } else {
        b.block(Metal, z(0.065), v(1., 1., 0.13), 0.075);
        b.screws(0.375, 0.375, 0.13, 0.063)
    }
    if style == "usb" {
        b.frame(Metal, 0.76, 0.37, 0.047, 0.122, 0.265);
        b.block(Dark, z(0.15), v(0.685, 0.285, 0.05), 0.);
        b.block(Accent, v(0., 0.045, 0.21), v(0.652, 0.078, 0.13), 0.02);
        if cap {
            b.block(Dark, z(0.28), v(0.78, 0.39, 0.07), 0.021)
        }
        return Ok(());
    }
    let n = b.quality(9, 7);
    if b.low || style == "bnc" {
        b.spin(
            Metal,
            n,
            &[
                (0.39, 0.115),
                (0.39, 0.51),
                (0.32, 0.51),
                (0.32, 0.115),
                (0.39, 0.115),
            ],
        );
    } else {
        b.spin(
            Metal,
            n,
            &[
                (0.40, 0.115),
                (0.40, 0.22),
                (0.37, 0.25),
                (0.40, 0.28),
                (0.37, 0.33),
                (0.40, 0.37),
                (0.38, 0.52),
                (0.32, 0.52),
                (0.32, 0.115),
                (0.40, 0.115),
            ],
        );
    }
    if style == "bnc" {
        for sign in [-1., 1.] {
            b.rod(
                Metal,
                v(sign * 0.365, 0., 0.37),
                v(sign * 0.445, 0., 0.37),
                0.055,
                6,
            )
        }
    }
    b.disc(Dark, z(0.12), 0.326, 0.207, n);
    if cap {
        b.spin(Dark, n, &[(0.423, 0.46), (0.423, 0.565), (0.38, 0.60)]);
    } else {
        let count = if style == "bnc" { 1 } else { pins };
        for i in 0..count {
            let p = Vec2::from_angle(PI * 0.25 + i as f32 * TAU / count as f32);
            b.disc(
                Metal,
                (p * if count == 1 { 0. } else { 0.16 }).extend(0.31),
                if count == 1 { 0.064 } else { 0.038 },
                0.166,
                b.quality(5, 4),
            );
        }
        b.block(Dark, v(0., 0.31, 0.418), v(0.074, 0.04, 0.202), 0.);
    }
    Ok(())
}
