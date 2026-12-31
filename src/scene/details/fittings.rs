//! Pulls, hinges, clips and floor hardware.
use super::*;
pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options) -> Res<()> {
    match kind {
        "shoe" => shoe(b, o),
        "eyebolt" => {
            eyebolt(b);
            Ok(())
        }
        "handle" => handle(b, o),
        "t-handle" => tee(b, o),
        "latch" => latch(b, o),
        "hinge" => hinge(b, o),
        "buckle" => buckle(b, o),
        "foot" => foot(b, o),
        "caster" => caster(b, o),
        "clamp" => clamp(b, o),
        "plug" => plug(b, o),
        _ => unreachable!(),
    }
}
fn handle(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "round|flat|recessed")?;
    let d = o
        .number("d", 0.19 * b.w, 3. * b.w)?
        .map_or(if style == "recessed" { 0.20 } else { 0.38 }, |v| v / b.w);
    let flange = flag(o, "flange", false)?;
    let grip = flag(o, "grip", true)?;
    if style == "recessed" {
        b.frame(Main, 1.16, 0.56, 0.066, 0., 0.145);
        b.block(Dark, z(0.022), v(1.046, 0.45, 0.038), 0.046);
    }
    let n = b.quality(12, 7);
    for x in [-0.42, 0.42] {
        if flange {
            b.block(Main, v(x, 0., 0.018), v(0.235, 0.17, 0.036), 0.027);
            for i in [-1., 1.] {
                b.disc(Metal, v(x + 0.084 * i, 0.048 * i, 0.033), 0.023, 0.021, 6)
            }
        }
        b.disc(Metal, v(x, 0., 0.), 0.085, 0.059, n);
    }
    if style == "flat" {
        for x in [-0.42, 0.42] {
            b.block(Metal, v(x, 0., d * 0.5), v(0.095, 0.135, d), 0.018)
        }
        b.block(Metal, z(d - 0.048), v(0.89, 0.146, 0.085), 0.02);
        if grip {
            b.block(Dark, z(d - 0.048), v(0.61, 0.16, 0.098), 0.018)
        }
    } else {
        let h = d - 0.05;
        b.tube(
            Metal,
            0.048,
            b.quality(10, 6),
            &[
                v(-0.42, 0., 0.03),
                v(-0.42, 0., h - 0.065),
                v(-0.36, 0., h),
                v(0.36, 0., h),
                v(0.42, 0., h - 0.065),
                v(0.42, 0., 0.03),
            ],
        )?;
        if grip {
            b.rod(Dark, v(-0.28, 0., h), v(0.28, 0., h), 0.057, n)
        }
    }
    Ok(())
}
fn tee(b: &mut Part, o: &mut Options) -> Res<()> {
    let h = b.height(o, 0.8, 0.65, 2.)?;
    let open = flag(o, "open", false)?;
    let lock = flag(o, "lock", true)?;
    let dish = choice(o, "style", "dish|surface")? == "dish";
    if dish {
        b.block(Dark, z(0.022), v(1.03, h + 0.03, 0.044), 0.067);
        b.frame(Main, 1., h, 0.08, 0.016, 0.14);
        b.screws(0.44, h * 0.5 - 0.055, 0.14, 0.024);
    } else {
        b.disc(Main, v(0., 0.075, 0.), 0.166, 0.055, 12)
    }
    b.at(v(0., 0.075, 0.), Quat::IDENTITY, |b| {
        if lock {
            b.plate(
                Metal,
                &circle(b.quality(14, 8), 0.11),
                &[rect(0.025, 0.106, 0.)],
                0.036,
                0.177,
            );
            b.disc(Dark, z(0.04), 0.08, 0.07, 6);
        } else {
            b.disc(Metal, z(0.035), 0.11, 0.132, b.quality(14, 8))
        }
        b.at(
            v(0., -0.071, 0.125),
            rx(if open { -85. } else { 0. }),
            |b| {
                b.block(Metal, v(0., -0.092, 0.), v(0.107, 0.225, 0.067), 0.021);
                b.block(Metal, v(0., -0.196, 0.004), v(0.681, 0.108, 0.079), 0.034);
            },
        );
    });
    Ok(())
}
fn latch(b: &mut Part, o: &mut Options) -> Res<()> {
    let scale = b.height(o, 110. / 28., 2., 8.)? / (110. / 28.);
    let open = flag(o, "open", false)?;
    let style = choice(o, "style", "wire|blade|rubber")?;
    let lock = flag(o, "padlock", false)?;
    b.scale(v(1., scale, 1.), |b| {
        b.block(Metal, v(0., 1.35, 0.06), v(0.96, 0.72, 0.12), 0.05);
        b.block(Metal, v(0., -1.05, 0.06), v(1., 1.4, 0.12), 0.05);
        if !b.low {
            for i in [-1., 1.] {
                b.disc(Metal, v(i * 0.26, 1.48, 0.11), 0.09, 0.07, 6);
                b.disc(Metal, v(i * 0.28, -1.45, 0.11), 0.09, 0.07, 6);
            }
        }
        b.at(v(-0.21, 0., 0.), rz(90.) * rx(90.), |b| {
            b.plate(
                Metal,
                &[
                    vec2(1.02, 0.1),
                    vec2(1.36, 0.1),
                    vec2(1.36, 0.23),
                    vec2(1.14, 0.23),
                    vec2(1.1, 0.40),
                    vec2(1., 0.4),
                ],
                &[],
                0.,
                0.42,
            )
        });
        for x in [-0.44, 0.44] {
            b.block(Metal, v(x, -0.78, 0.22), v(0.10, 0.85, 0.32), 0.)
        }
        b.rod(
            Dark,
            v(-0.53, -0.58, 0.30),
            v(0.53, -0.58, 0.30),
            0.08,
            b.quality(8, 5),
        );
        b.at(v(0., -0.58, 0.30), rx(if open { -53. } else { 0. }), |b| {
            b.block(Main, v(0., -0.67, 0.16), v(0.86, 1.7, 0.14), 0.046);
            for x in [-0.335, 0.335] {
                b.block(Main, v(x, -0.10, 0.01), v(0.092, 0.60, 0.22), 0.)
            }
            b.at(v(0., -1.44, 0.24), rx(-25.), |b| {
                b.block(Accent, O, v(0.86, 0.30, 0.14), 0.04)
            });
            if lock {
                b.block(Dark, v(0., -0.94, 0.31), v(0.36, 0.31, 0.19), 0.036);
                b.rod(Metal, v(-0.19, -0.9, 0.31), v(0.19, -0.9, 0.31), 0.055, 6);
            }
        });
    });
    let (a, h, t) = if open {
        (-0.71, 0.455, 0.91)
    } else {
        (-0.78, 0.295, 0.295)
    };
    if style == "wire" {
        b.tube(
            Metal,
            0.065,
            b.quality(8, 5),
            &[
                v(-0.32, a * scale, h),
                v(-0.32, 1.10 * scale, t),
                v(-0.23, 1.18 * scale, t),
                v(0.23, 1.18 * scale, t),
                v(0.32, 1.10 * scale, t),
                v(0.32, a * scale, h),
            ],
        )?;
    } else {
        let tilt = (t - h).atan2((1.18 - a) * scale).to_degrees();
        b.at(
            v(0., (a + 1.18) * 0.5 * scale, (h + t) * 0.5),
            rx(tilt),
            |b| {
                b.frame(
                    if style == "rubber" { Dark } else { Metal },
                    0.64,
                    (1.18 - a) * scale + 0.1,
                    0.113,
                    -0.05,
                    0.05,
                );
            },
        );
    }
    Ok(())
}
fn hinge(b: &mut Part, o: &mut Options) -> Res<()> {
    let h = b.height(o, 1.25, 0.52, 6.)?;
    let n: usize = choice(o, "knuckles", "5|3|7")?.parse().unwrap();
    let angle = o.number("angle", 0., 180.)?.unwrap_or(0.);
    let style = choice(o, "style", "butt|strap|weld")?;
    for sign in [-1., 1.] {
        b.at(z(0.08), ry(if sign > 0. { -angle } else { 0. }), |b| {
            if style == "strap" {
                b.block(
                    Metal,
                    v(0.425 * sign, 0., -0.0575),
                    v(0.75, h * 0.45, 0.045),
                    0.105,
                );
            } else {
                b.block(
                    Metal,
                    v(0.275 * sign, 0., -0.0575),
                    v(0.45, h, 0.045),
                    0.015,
                );
            }
            if style != "weld" {
                for i in -1..=1 {
                    let x = if style == "strap" {
                        0.42 + i as f32 * 0.235
                    } else if i == 0 {
                        0.25
                    } else {
                        0.30
                    };
                    let y = if style == "strap" {
                        0.
                    } else {
                        i as f32 * h * 0.34
                    };
                    b.disc(Dark, v(x * sign, y, -0.041), 0.052, 0.026, b.quality(5, 4));
                }
            }
            for i in 0..n {
                if (i % 2 == 0) != (sign < 0.) {
                    continue;
                }
                let pitch = h / n as f32;
                let p = v(0., (i as f32 + 0.5) * pitch - h * 0.5, 0.);
                let offset = Vec3::Y * pitch * 0.46;
                b.rod(Metal, p - offset, p + offset, 0.08, b.quality(6, 5));
                if !b.low {
                    b.block(
                        Metal,
                        p + v(0.054 * sign, 0., -0.052),
                        v(0.063, 0.907 * pitch, 0.05),
                        0.,
                    );
                }
            }
        });
    }
    b.rod(
        Dark,
        v(0., -0.52 * h, 0.08),
        v(0., 0.52 * h, 0.08),
        0.045,
        b.quality(8, 5),
    );
    for sign in [-1., 1.] {
        b.rod(
            Metal,
            v(0., sign * 0.512 * h, 0.08),
            v(0., sign * 0.54 * h, 0.08),
            0.072,
            b.quality(6, 4),
        );
    }
    Ok(())
}
fn buckle(b: &mut Part, o: &mut Options) -> Res<()> {
    let s = if choice(o, "finish", "dark|metal")? == "metal" {
        Metal
    } else {
        Dark
    };
    let style = choice(o, "style", "siderelease|roller|cam")?;
    let open = flag(o, "open", false)?;
    let strap = flag(o, "strap", true)?;
    b.at(v(0., 0.576, 0.), Quat::IDENTITY, |b| {
        b.plate(
            s,
            &rect(1., 0.51, 0.048),
            &[rect(0.76, 0.165, 0.026)],
            0.,
            0.34,
        );
        if strap {
            b.block(Main, v(0., 0.22, 0.156), v(0.73, 0.46, 0.14), 0.04)
        }
    });
    b.block(s, v(0., 0.127, 0.17), v(0.612, 0.435, 0.32), 0.046);
    b.block(s, v(0., -0.037, 0.16), v(0.98, 0.128, 0.306), 0.025);
    b.at(
        v(0., if open { -0.67 } else { 0. }, 0.),
        Quat::IDENTITY,
        |b| {
            b.at(v(0., -0.54, 0.), Quat::IDENTITY, |b| {
                b.plate(
                    s,
                    &rect(0.96, 0.56, 0.05),
                    &[rect(0.76, 0.244, 0.029)],
                    0.,
                    0.30,
                );
                b.rod(
                    if style == "roller" { Metal } else { s },
                    v(-0.397, 0., 0.15),
                    v(0.397, 0., 0.15),
                    0.065,
                    b.quality(8, 5),
                );
                if strap {
                    b.block(Main, v(0., -0.246, 0.146), v(0.72, 0.48, 0.13), 0.036)
                }
            });
            if style == "siderelease" {
                for sign in [-1., 1.] {
                    b.block(
                        s,
                        v(sign * 0.393, 0.005, 0.165),
                        v(0.174, 0.586, 0.259),
                        0.04,
                    );
                    b.block(
                        Accent,
                        v(sign * 0.484, 0.146, 0.156),
                        v(0.05, 0.273, 0.197),
                        0.012,
                    );
                }
            } else {
                b.rod(
                    Metal,
                    v(-0.476, -0.18, 0.138),
                    v(0.476, -0.18, 0.138),
                    0.095,
                    8,
                );
                if style == "cam" {
                    b.block(Accent, v(0., -0.132, 0.27), v(0.74, 0.38, 0.11), 0.043)
                }
            }
            b.block(s, v(0., -0.137, 0.15), v(0.16, 0.4, 0.24), 0.028);
        },
    );
    Ok(())
}
fn foot(b: &mut Part, o: &mut Options) -> Res<()> {
    let h = b.height(o, 0.88, 0.5, 1.8)?;
    let style = choice(o, "style", "pad|bumper|boltdown")?;
    let pad = if choice(o, "pad", "dark|metal")? == "dark" {
        Dark
    } else {
        Metal
    };
    let tilt = o.number("tilt", -25., 25.)?.unwrap_or(0.);
    let n = b.quality(12, 7);
    if style == "bumper" {
        b.spin(
            pad,
            n,
            &[(0.48, 0.), (0.50, 0.14), (0.39, h - 0.05), (0.345, h)],
        );
        return Ok(());
    }
    b.disc(Metal, O, 0.22, 0.14, 6);
    b.disc(Metal, z(0.08), 0.11, h - 0.326, b.quality(8, 5));
    if h > 0.59 {
        b.disc(Metal, z(h - 0.45), 0.19, 0.12, 6)
    }
    b.spin(
        Metal,
        b.quality(8, 5),
        &[(0.08, h - 0.448), (0.164, h - 0.315), (0.098, h - 0.208)],
    );
    b.at(z(h - 0.30), rx(tilt), |b| {
        b.spin(
            Metal,
            n,
            &[(0.162, -0.04), (0.24, -0.02), (0.46, 0.14), (0.48, 0.196)],
        );
        b.spin(pad, n, &[(0.5, 0.18), (0.5, 0.28), (0.47, 0.30)]);
        if style == "boltdown" {
            for sign in [-1., 1.] {
                b.at(v(0.562 * sign, 0., 0.181), Quat::IDENTITY, |b| {
                    b.plate(
                        Metal,
                        &rect(0.395, 0.32, 0.068),
                        &[circle(8, 0.078)],
                        0.,
                        0.1,
                    );
                });
            }
        }
    });
    Ok(())
}
fn caster(b: &mut Part, o: &mut Options) -> Res<()> {
    let swivel = o.number("swivel", -3600., 3600.)?.unwrap_or(0.);
    let brake = flag(o, "brake", false)?;
    let style = choice(o, "style", "swivel|fixed|twin")?;
    let twin = style == "twin";
    if choice(o, "mount", "plate|stem")? == "plate" {
        b.block(Metal, z(0.03), v(1.1, 1.30, 0.06), 0.08);
        b.screws(0.40, 0.50, 0.06, 0.065);
    } else {
        b.disc(Metal, O, 0.176, 0.18, 6)
    }
    if style == "fixed" {
        b.block(Metal, z(0.14), v(0.66, 0.63, 0.19), 0.054)
    } else {
        b.spin(
            Metal,
            b.quality(16, 9),
            &[(0.40, 0.05), (0.40, 0.14), (0.34, 0.20), (0.37, 0.25)],
        )
    }
    b.at(O, rz(swivel), |b| {
        b.block(Metal, v(0., -0.04, 0.27), v(0.54, 0.56, 0.08), 0.053);
        let fork = if twin { 0.085 } else { 0.231 };
        for x in [-fork, fork] {
            b.at(v(x - 0.0325, 0., 0.), rz(90.) * rx(90.), |b| {
                b.plate(
                    Metal,
                    &[
                        vec2(-0.22, 0.25),
                        vec2(0.16, 0.25),
                        vec2(-0.26, 0.95),
                        vec2(-0.50, 0.95),
                    ],
                    &[],
                    0.,
                    0.065,
                );
            });
        }
        let wheel = v(0., -0.38, 0.85);
        let axle = Vec3::X * if twin { 0.49 } else { 0.31 };
        b.rod(Metal, wheel - axle, wheel + axle, 0.075, 6);
        let sides = if twin {
            b.quality(12, 7)
        } else {
            b.quality(20, 10)
        };
        for x in if twin { &[-0.29, 0.29][..] } else { &[0.][..] } {
            b.at(wheel + Vec3::X * *x, ry(90.), |b| {
                let width = if twin { 0.148 } else { 0.179 };
                b.disc(Accent, z(-width), 0.32, width * 2., sides);
                let w = width - 0.006;
                b.spin(
                    Dark,
                    sides,
                    &[
                        (0.30, -w),
                        (0.47, -w),
                        (0.5, -w + 0.04),
                        (0.5, w - 0.04),
                        (0.47, w),
                        (0.30, w),
                        (0.30, -w),
                    ],
                );
            });
        }
        if brake {
            b.block(Metal, v(0., -0.415, 0.276), v(0.462, 0.416, 0.051), 0.021);
            b.at(v(0., -0.711, 0.258), rx(14.), |b| {
                b.block(Accent, O, v(0.348, 0.312, 0.062), 0.024)
            });
        }
    });
    Ok(())
}
fn clamp(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "saddle|pclip|twin")?;
    let liner = flag(o, "liner", true)?;
    let screw = choice(o, "bolts", "hex|screw")? == "screw";
    let stand = o.number("standoff", 0., 0.5 * b.w)?.unwrap_or(0.) / b.w;
    let h = if style == "pclip" {
        0.66 + stand
    } else {
        0.54 + stand
    };
    let twin = style == "twin";
    let clip = style == "pclip";
    let n = b.quality(7, 4);
    let start = if clip { -0.5 * PI } else { 0. };
    let stop = if clip { PI * 1.33 } else { PI };
    let arch = |r: f32| {
        (0..=n)
            .map(|i| {
                let a = start + (stop - start) * i as f32 / n as f32;
                vec2(0., h) + Vec2::from_angle(a) * r
            })
            .collect::<Vec<_>>()
    };
    for &x in if twin {
        &[-0.613, 0.613][..]
    } else {
        &[0.][..]
    } {
        for (s, inner, outer, depth) in [(Dark, 0.50, 0.558, 0.96), (Metal, 0.55, 0.625, 0.84)] {
            if !liner && s == Dark {
                continue;
            }
            let mut outline = arch(outer);
            if !clip {
                outline.push(vec2(-outer, 0.));
                outline.push(vec2(-inner, 0.))
            }
            outline.extend(arch(inner).into_iter().rev());
            if !clip {
                outline.push(vec2(inner, 0.));
                outline.push(vec2(outer, 0.))
            }
            b.at(v(x, depth * 0.5, 0.), rx(90.), |b| {
                b.plate(s, &outline, &[], 0., depth)
            });
        }
        if !b.low && !twin {
            let pts: Vec<_> = arch(0.624).iter().map(|p| v(p.x, 0., p.y)).collect();
            b.tube(Metal, 0.032, 4, &pts)?;
        }
    }
    for i in [-1., 1.] {
        if clip && i < 0. {
            continue;
        }
        let x = if twin { 0.613 } else { 0. };
        let (length, center) = if clip { (1.19, 0.59) } else { (0.61, 0.874) };
        b.block(
            Metal,
            v(i * (x + center), 0., 0.04),
            v(length, 0.82, 0.08),
            0.,
        );
        if clip {
            b.block(
                Metal,
                v(0.05, 0., stand * 0.5 + 0.055),
                v(0.12, 0.8, stand + 0.082),
                0.,
            );
        }
        b.disc(
            Metal,
            v(i * (x + 0.92), 0., 0.063),
            0.185,
            0.17,
            if screw { 8 } else { 6 },
        );
    }
    Ok(())
}
fn plug(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "nema|eu|uk|iec")?;
    let plugged = flag(o, "plugged", true)?;
    let bent = choice(o, "angle", "straight|90")? == "90";
    let shell = if choice(o, "color", "dark|accent")? == "dark" {
        Dark
    } else {
        Accent
    };
    let n = b.quality(11, 6);
    if style == "eu" {
        b.disc(shell, O, 0.54, 0.14, n);
        b.disc(shell, z(0.12), 0.467, 0.66, n);
    } else {
        let h = match style {
            "uk" => 1.22,
            "iec" => 0.88,
            _ => 1.12,
        };
        b.block(
            shell,
            z(0.07),
            v(1., h, 0.14),
            if style == "uk" { 0.064 } else { 0.18 },
        );
        b.block(shell, z(0.45), v(0.84, h * 0.846, 0.66), 0.14);
    }
    let rib = if style == "eu" { 0.462 } else { 0.425 };
    for x in [-rib, rib] {
        for i in 0..b.quality(3, 2) {
            b.block(
                Main,
                v(x, 0., 0.30 + 0.14 * i as f32),
                v(0.036, 0.52, 0.05),
                0.,
            );
        }
    }
    let p = if bent { v(0., -0.315, 0.47) } else { z(0.75) };
    b.at(p, rx(if bent { 90. } else { 0. }), |b| {
        let mut steps = vec![(0.3, 0.), (0.30, 0.17), (0.24, 0.27), (0.27, 0.37)];
        if !b.low {
            steps.extend([(0.21, 0.47), (0.23, 0.57)])
        }
        steps.push((0.17, 0.70));
        b.spin(shell, n, &steps);
    });
    if !plugged {
        for x in [-0.20, 0.20] {
            match style {
                "eu" => b.disc(Metal, v(x, 0., -0.53), 0.064, 0.57, 8),
                "uk" => b.block(Metal, v(x, 0.14, -0.245), v(0.118, 0.074, 0.57), 0.),
                _ => b.block(Metal, v(x, 0.15, -0.245), v(0.047, 0.20, 0.57), 0.),
            }
        }
        match style {
            "uk" | "iec" => b.block(Metal, v(0., -0.22, -0.265), v(0.083, 0.141, 0.63), 0.),
            "nema" => b.disc(Metal, v(0., -0.22, -0.59), 0.075, 0.63, 8),
            _ => {}
        }
    }
    Ok(())
}

fn shoe(b: &mut Part, o: &mut Options) -> Res<()> {
    let square = choice(o, "profile", "square|round")? == "square";
    let n = b.quality(16, 8);
    let foot = rect(1., 1., b.quality(0.105, 0.062));
    b.plate(Dark, &foot, &[], 0., 0.042);
    b.profile(Metal, &foot, &[(1., 0.036), (1., 0.095), (0.966, 0.116)]);
    let sleeve = if square {
        rect(0.64, 0.64, b.quality(0.044, 0.))
    } else {
        circle(n, 0.32)
    };
    let profile: &[_] = if b.low {
        &[
            (1., 0.108),
            (1., 0.72),
            (0.82, 0.72),
            (0.82, 0.108),
            (1., 0.108),
        ]
    } else {
        &[
            (1.08, 0.108),
            (1., 0.18),
            (1., 0.625),
            (1.05, 0.645),
            (1.05, 0.704),
            (1., 0.72),
            (0.825, 0.72),
            (0.825, 0.108),
            (1.08, 0.108),
        ]
    };
    b.profile(Metal, &sleeve, profile);
    for x in [-0.39, 0.39] {
        for y in [-0.39, 0.39] {
            if !b.low {
                b.disc(Dark, v(x, y, 0.113), 0.079, 0.019, 10);
            }
            b.at(v(x, y, 0.115), rz(150. * x + 36. * y), |b| {
                b.disc(Metal, O, 0.06, 0.064, 6)
            });
        }
    }
    for i in 0..4 {
        b.at(O, rz(i as f32 * 90.), |b| {
            if !b.low {
                b.at(O, rx(90.), |b| {
                    b.plate(
                        Metal,
                        &[
                            vec2(0.305, 0.109),
                            vec2(0.462, 0.109),
                            vec2(0.462, 0.146),
                            vec2(0.305, 0.416),
                        ],
                        &[],
                        -0.034,
                        0.034,
                    )
                });
            }
            if i % 2 == 0 {
                b.at(v(0., -0.307, 0.458), rx(90.), |b| {
                    b.disc(Dark, O, 0.097, 0.035, b.quality(12, 6));
                    b.disc(Metal, z(0.031), 0.073, 0.048, 6);
                });
            }
        });
    }
    Ok(())
}

fn eyebolt(b: &mut Part) {
    let n = b.quality(18, 10);
    b.disc(Dark, O, 0.43, 0.046, b.quality(14, 8));
    b.spin(
        Metal,
        b.quality(14, 8),
        &[(0.408, 0.034), (0.408, 0.093), (0.357, 0.131)],
    );
    b.disc(Metal, z(0.125), 0.274, 0.154, 6);
    b.spin(
        Metal,
        b.quality(10, 6),
        &[(0.174, 0.274), (0.131, 0.381), (0.17, 0.496)],
    );
    b.at(z(0.88), rx(90.), |b| {
        let mut profile = circle(b.quality(8, 4), 0.116)
            .iter()
            .map(|p| (p.x + 0.384, p.y))
            .collect::<Vec<_>>();
        profile.push(profile[0]);
        b.spin(Metal, n, &profile);
    });
}

// Thread the line through a forged eye, with a ferrule retaining the end.
pub(super) fn anchor(b: &mut Part, m: &snap::Mount, p: Vec3, toward: Vec3) -> Vec3 {
    let n = m.frame.z_axis;
    let y = (toward - n * toward.dot(n)).normalize_or(m.frame.y_axis);
    let frame = Mat3::from_cols(y.cross(n), y, n);
    b.at(p, Quat::from_mat3(&frame), |b| {
        b.scale(Vec3::splat(3.), eyebolt)
    });
    let center = p + 2.64 * n;
    b.at(center, Quat::from_rotation_arc(Vec3::Z, y), |b| {
        b.disc(Metal, z(-0.52), 0.59, 1.18, b.quality(9, 5));
        b.disc(Dark, z(-0.64), 0.78, 0.32, 6);
    });
    center
}
