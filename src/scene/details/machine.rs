//! Pressed sheet, rotating machinery and bolt-on assemblies. The XY
//! plane is the mounting face. Axles and nozzles point along local +Z.
use super::*;

pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, seed: u32) -> Res<()> {
    let phase = mix32(seed) as f32 / u32::MAX as f32;
    match kind {
        "panel" => panel(b, o, seed),
        "hatch" => hatch(b, o, phase),
        "wheel" => wheel(b, o, phase),
        "gear" => gear(b, o),
        "exhaust" => exhaust(b, o),
        "propeller" => propeller(b, o, phase),
        "engine" => engine(b, o),
        "thruster" => thruster(b, o),
        "antenna" => antenna(b, o),
        "cannon" => cannon(b, o),
        "grab" => grab(b, o),
        _ => unreachable!(),
    }
}

fn panel(b: &mut Part, o: &mut Options, seed: u32) -> Res<()> {
    let h = b.height(o, 0.72, 0.42, 3.)?;
    let style = choice(o, "style", "raised|inset|armor")?;
    let insert = choice(o, "insert", "none|louver|label")?;
    let armor = style == "armor";
    let inset = style == "inset";
    let depth = if armor {
        0.074
    } else if inset {
        0.027
    } else {
        0.043
    };
    let corner = if armor { 0.133 } else { 0.055 };
    let outline = rect(1., h, corner);
    b.plate(Dark, &outline, &[], 0., 0.018);
    if inset {
        b.rim(
            Main,
            &outline,
            &rect(0.978, h - 0.022, corner),
            &rect(0.888, h - 0.112, 0.041),
            [0.011, 0.04, 0.055],
        );
    }
    let gap = if inset { 0.137 } else { 0.028 };
    let base = rect(1. - gap, h - gap, corner * 0.91);
    let bevel = if armor { 0.065 } else { 0.022 };
    let top = rect(1. - gap - bevel, h - gap - bevel, corner * 0.83);
    let y = if insert == "louver" {
        -0.08 * h
    } else {
        0.174 * h
    };
    let cut_h = if insert == "louver" {
        0.35 * h
    } else {
        0.078_f32.min(0.165 * h)
    };
    let cut_w = if insert == "louver" { 0.534 } else { 0.302 };
    let cut = rect(cut_w, cut_h, 0.014)
        .into_iter()
        .map(|p| p + vec2(0., y))
        .collect::<Vec<_>>();
    if insert == "none" {
        b.profile(
            Main,
            &base,
            &[(1., 0.012), (1., 0.69 * depth), (0.96, depth)],
        );
    } else {
        b.rim(Main, &base, &top, &cut, [0.012, 0.69 * depth, depth]);
        b.block(
            Dark,
            v(0., y, depth - 0.014),
            v(cut_w + 0.006, cut_h + 0.006, 0.019),
            0.012,
        );
        if insert == "louver" {
            let pitch = cut_h / 5.;
            for i in -2..=2 {
                b.at(
                    v(0., y + i as f32 * pitch, depth + 0.15 * pitch),
                    rx(-29.),
                    |b| {
                        b.block(Main, O, v(cut_w + 0.014, 0.84 * pitch, 0.145 * pitch), 0.);
                    },
                );
            }
        } else {
            b.block(
                Metal,
                v(0., y, depth - 0.004),
                v(cut_w - 0.021, cut_h - 0.015, 0.006),
                0.006,
            );
            if !b.low {
                for i in 0..3 {
                    b.block(
                        Accent,
                        v(-0.119 + 0.018 * i as f32, y, depth - 0.001),
                        v(0.011, 0.53 * cut_h, 0.005),
                        0.,
                    );
                }
            }
        }
    }
    let margin = if armor {
        0.126
    } else if inset {
        0.132
    } else {
        0.084
    };
    for (i, x) in [-1., 1.].into_iter().enumerate() {
        for (j, side) in [-1., 1.].into_iter().enumerate() {
            let a = mix32(seed + 2 * i as u32 + j as u32) as f32 / u32::MAX as f32 * 180.;
            b.at(
                v(x * (0.5 - margin), side * (h * 0.5 - margin), depth),
                rz(a),
                |b| {
                    if b.low {
                        b.disc(Metal, z(-0.004), 0.022, 0.012, 5);
                    } else {
                        b.disc(Dark, z(-0.006), 0.032, 0.009, 10);
                        b.spin(Metal, 8, &[(0.024, 0.002), (0.024, 0.01), (0.019, 0.013)]);
                        b.block(Dark, z(0.013), v(0.029, 0.006, 0.003), 0.);
                    }
                },
            );
        }
        if armor {
            b.block(
                Metal,
                v(x * 0.448, 0., 0.062),
                v(0.043, h - 0.31, 0.054),
                0.013,
            );
            for j in [-1., 1.] {
                b.block(
                    Accent,
                    v(x * 0.448, j * (h - 0.34) * 0.44, 0.087),
                    v(0.046, 0.023, 0.012),
                    0.,
                );
            }
        }
    }
    Ok(())
}
pub(super) fn handwheel(b: &mut Part, h: f32, r: f32, angle: f32) {
    b.at(z(h), rz(angle), |b| {
        b.scale(Vec3::splat(r), |b| {
            let n = b.quality(16, 8);
            b.spin(
                Accent,
                n,
                &[
                    (0.91, -0.115),
                    (1., -0.048),
                    (1., 0.064),
                    (0.84, 0.102),
                    (0.81, -0.054),
                    (0.91, -0.115),
                ],
            );
            for i in 0..3 {
                b.at(O, rz(120. * i as f32), |b| {
                    b.rod(
                        Accent,
                        v(0.115, 0., -0.071),
                        v(0.91, 0., 0.),
                        0.078,
                        b.quality(6, 4),
                    );
                });
            }
            b.disc(Metal, z(-0.22), 0.235, 0.35, b.quality(9, 6));
            if !b.low {
                b.disc(Dark, z(0.115), 0.144, 0.091, 6);
            }
        })
    });
}
fn hatch(b: &mut Part, o: &mut Options, phase: f32) -> Res<()> {
    let round = choice(o, "shape", "rect|round")? == "round";
    let recessed = choice(o, "handle", "wheel|recessed")? == "recessed";
    let h = if round {
        1.
    } else {
        b.height(o, 1.21, 0.63, 2.5)?
    };
    let n = b.quality(18, 10);
    let shape = |r: f32| {
        if round {
            circle(n, r)
        } else {
            rect(2. * r, h - 1. + 2. * r, 0.09 * r + 0.035)
        }
    };
    b.plate(Metal, &shape(0.5), &[shape(0.434)], 0., 0.055);
    b.plate(Dark, &shape(0.454), &[], 0.007, 0.048);
    b.profile(
        Main,
        &shape(0.421),
        &[(1., 0.031), (1., 0.075), (0.93, 0.098)],
    );
    for side in [-1., 1.] {
        let x = if round { -0.384 } else { -0.441 };
        let y = h * 0.235 * side;
        b.block(Metal, v(x + 0.046, y, 0.081), v(0.218, 0.093, 0.063), 0.018);
        b.rod(
            Dark,
            v(x, y - 0.087, 0.092),
            v(x, y + 0.087, 0.092),
            0.037,
            b.quality(8, 5),
        );
        if !b.low {
            b.rod(
                Metal,
                v(x, y - 0.048, 0.092),
                v(x, y + 0.048, 0.092),
                0.044,
                8,
            );
        }
        for (p, a) in [
            (v(0.46, 0., 0.082), 0.),
            (v(0., h * 0.5 - 0.037, 0.082), side * 90.),
        ] {
            if a == 0. && side < 0. {
                continue;
            }
            b.at(if a < 0. { v(0., -p.y, p.z) } else { p }, rz(a), |b| {
                b.block(Metal, v(-0.058, 0., 0.018), v(0.17, 0.063, 0.042), 0.);
                b.disc(Dark, z(-0.033), 0.029, 0.099, 6);
            });
        }
    }
    b.light = flag(o, "lit", false)?;
    let port = flag(o, "window", b.light)?;
    if port {
        let width = if round { 0.218 } else { 0.245 * h.min(1.21) };
        b.at(v(0., h * 0.266, 0.096), Quat::IDENTITY, |b| {
            b.scale(Vec3::splat(width), |b| optics::port(b, phase, true))
        });
    }
    if recessed {
        b.frame(Metal, 0.408, 0.188, 0.026, 0.092, 0.135);
        b.block(Dark, z(0.102), v(0.365, 0.146, 0.014), 0.012);
        b.block(Main, z(0.132), v(0.38, 0.043, 0.034), 0.008);
    } else {
        b.at(
            v(0., if port { -0.09 * h } else { 0. }, 0.),
            Quat::IDENTITY,
            |b| {
                b.disc(Metal, z(0.094), 0.075, 0.086, b.quality(10, 6));
                handwheel(b, 0.194, if port { 0.178 } else { 0.211 }, phase * 120.);
            },
        );
    }
    Ok(())
}

// Join equal, counterclockwise sections. The same construction works
// for pitched airfoils, a mitered outlet and tread on a cylindrical crown.
pub(super) fn band(b: &mut Part, s: Slot, a: &[Vec3], c: &[Vec3]) {
    for i in 0..a.len() {
        let j = (i + 1) % a.len();
        b.tri(s, a[i], a[j], c[j]);
        b.tri(s, a[i], c[j], c[i]);
    }
}
pub(super) fn loft(b: &mut Part, s: Slot, sections: &[Vec<Vec3>]) {
    for p in sections.windows(2) {
        band(b, s, &p[0], &p[1]);
    }
    let (a, c) = (&sections[0], sections.last().unwrap());
    for i in 1..a.len() - 1 {
        b.tri(s, a[0], a[i + 1], a[i]);
        b.tri(s, c[0], c[i], c[i + 1]);
    }
}

fn wheel(b: &mut Part, o: &mut Options, phase: f32) -> Res<()> {
    let style = choice(o, "style", "car|truck|tractor|cart|scooter|wagon|roller")?;
    let (width, rim, spokes, lugs) = match style {
        "truck" => (0.34, 0.262, 0, 8),
        "tractor" => (0.39, 0.226, 0, 6),
        "cart" => (0.235, 0.316, 6, 4),
        "scooter" => (0.226, 0.287, 3, 3),
        "wagon" => (0.091, 0.422, 12, 0),
        "roller" => (0.46, 0.353, 0, 5),
        _ => (0.32, 0.304, 5, 5),
    };
    let half = b.height(o, width, 0.045, 1.2)? * 0.5;
    let n = b.quality(if style == "truck" { 24 } else { 28 }, 16);
    let wagon = style == "wagon";
    let tractor = style == "tractor";
    let roller = style == "roller";
    // Normalize the axial dimensions to half the requested tread width.
    b.scale(v(1., 1., half), |b| {
        if wagon {
            b.spin(
                Dark,
                n,
                &[
                    (0.469, -1.),
                    (0.5, -1.),
                    (0.5, 1.),
                    (0.469, 1.),
                    (0.469, -1.),
                ],
            );
            b.spin(
                Main,
                n,
                &[
                    (rim, -0.89),
                    (0.477, -0.89),
                    (0.477, 0.89),
                    (rim, 0.89),
                    (rim, -0.89),
                ],
            );
        } else {
            let crown = if tractor && !b.low {
                0.445
            } else if roller || b.low {
                0.5
            } else {
                0.484
            };
            let scooter = style == "scooter";
            let side = crown - if scooter { 0.074 } else { 0.047 };
            let shoulder = if scooter { 0.41 } else { 0.72 };
            let mut tread = vec![
                (rim - 0.014, -0.82),
                (side, -1.),
                (crown, -0.74),
                (crown, 0.74),
                (side, 1.),
                (rim - 0.014, 0.82),
                (rim - 0.014, -0.82),
            ];
            if !b.low {
                tread = vec![
                    (rim - 0.013, -0.84),
                    (rim + 0.026, -0.933),
                    (side, -1.),
                    (crown - 0.014, -0.913),
                    (crown, -shoulder),
                    (crown, shoulder),
                    (crown - 0.014, 0.913),
                    (side, 1.),
                    (rim + 0.037, 0.954),
                    (rim + 0.034, 0.98),
                    (rim + 0.013, 0.946),
                    (rim - 0.013, 0.84),
                    (rim - 0.013, -0.84),
                ];
            }
            // Molded bead around the raised sidewall.
            if !b.low && !matches!(style, "truck" | "roller") {
                tread.splice(
                    8..8,
                    [
                        (side - 0.013, 0.996),
                        (side - 0.019, 1.),
                        (side - 0.022, 0.989),
                    ],
                );
            }
            b.spin(Dark, n, &tread);
            if !roller && !b.low {
                let count = if tractor {
                    14
                } else if style == "truck" {
                    22
                } else {
                    26
                };
                let pitch = TAU / count as f32;
                for i in 0..count {
                    for sign in [-1., 1.] {
                        let offset = if sign > 0. { 0.49 } else { 0. };
                        let start = (i as f32 + offset) * pitch;
                        let lug = |r: f32| {
                            let sweep = match style {
                                "tractor" => 0.64,
                                "cart" => 0.03,
                                "scooter" => 0.51,
                                "truck" => 0.16,
                                _ => 0.31,
                            };
                            let width = if tractor { 0.34 } else { 0.64 };
                            let mut rows = vec![];
                            for (t, h) in [
                                (0., 0.018),
                                (width, 0.018),
                                (width + sweep, 0.87),
                                (sweep, 0.87),
                            ] {
                                let a = start + t * pitch;
                                let radius = if scooter && h > 0.5 { r - 0.015 } else { r };
                                rows.push(v(radius * a.cos(), radius * a.sin(), h * sign));
                            }
                            if sign < 0. {
                                rows.reverse();
                            }
                            rows
                        };
                        loft(b, Dark, &[lug(crown - 0.029), lug(0.5)]);
                    }
                }
            }
            let lip = rim + 0.012;
            let r = rim - 0.035;
            if b.low {
                b.spin(
                    Metal,
                    n,
                    &[(r, -0.83), (lip, -0.83), (lip, 0.88), (r, 0.88), (r, -0.83)],
                );
            } else {
                b.spin(
                    Metal,
                    n,
                    &[
                        (r, -0.875),
                        (lip, -0.875),
                        (lip, 0.924),
                        (rim, 0.958),
                        (r, 0.871),
                        (r, 0.717),
                        (r - 0.026, 0.53),
                        (r - 0.026, 0.31),
                        (r, -0.68),
                        (r, -0.875),
                    ],
                );
            }
        }
        let hub = if wagon { 0.082 } else { rim * 0.444 };
        if spokes > 0 {
            for i in 0..spokes {
                b.at(O, rz(360. * i as f32 / spokes as f32), |b| {
                    let width = if wagon {
                        0.021
                    } else if spokes == 3 {
                        0.053
                    } else {
                        0.031
                    };
                    let lean = match style {
                        "wagon" | "cart" => 0.,
                        "scooter" => 0.078,
                        _ => 0.028,
                    };
                    let end = if wagon { rim + 0.011 } else { rim - 0.021 };
                    let arm = [
                        vec2(0.04, -width),
                        vec2(end, lean - width * 0.71),
                        vec2(end, lean + width * 0.71),
                        vec2(0.04, width),
                    ];
                    if wagon {
                        b.plate(Main, &arm, &[], -0.49, 0.49);
                    } else {
                        b.plate(Main, &arm, &[], -0.041, 0.511);
                        if !b.low {
                            b.plate(
                                Metal,
                                &[
                                    vec2(0.083, -0.009),
                                    vec2(end - 0.009, lean - 0.011),
                                    vec2(end - 0.009, lean + 0.011),
                                    vec2(0.083, 0.009),
                                ],
                                &[],
                                0.488,
                                0.58,
                            );
                        }
                    }
                });
            }
        } else {
            let holes: Vec<_> = circle(lugs, if tractor { 0.139 } else { rim * 0.651 })
                .into_iter()
                .map(|c| {
                    circle(b.quality(9, 5), rim * 0.096)
                        .into_iter()
                        .map(|p| p + c)
                        .collect()
                })
                .collect();
            b.plate(Main, &circle(n, rim - 0.026), &holes, -0.136, 0.29);
        }
        let front = if wagon { 1.45 } else { 0.704 };
        b.spin(
            Main,
            b.quality(16, 10),
            &[
                (
                    hub * 0.78,
                    if wagon {
                        -front - b.quality(0.436, 0.264)
                    } else {
                        -0.81
                    },
                ),
                (hub, -0.51),
                (hub, front - 0.091),
                (hub * 0.85, front),
            ],
        );
        b.spin(
            Metal,
            b.quality(14, 8),
            &[
                (hub * 0.52, front - 0.015),
                (hub * 0.52, front + 0.19),
                (hub * 0.36, front + 0.264),
            ],
        );
        if !b.low {
            for p in circle(lugs, hub * 0.721) {
                b.at(p.extend(front - 0.031), rz(phase * 60.), |b| {
                    b.disc(Dark, O, hub * 0.138, 0.099, 6);
                    b.disc(Metal, z(0.08), hub * 0.105, 0.097, 6);
                });
            }
            if wagon {
                b.disc(Dark, z(front + 0.211), 0.026, 0.225, 6);
                for p in circle(12, 0.45) {
                    b.disc(Metal, p.extend(0.855), 0.011, 0.143, 6);
                }
            }
        }
    });
    Ok(())
}
fn gear(b: &mut Part, o: &mut Options) -> Res<()> {
    let teeth = o.count("teeth", 8, 40)?.unwrap_or(18);
    let n = b.quality(18, 10);
    let mut outline = vec![];
    for i in 0..teeth {
        let tooth: &[(f32, f32)] = if b.low {
            &[(-0.5, 0.416), (-0.174, 0.5), (0.174, 0.5)]
        } else {
            &[(-0.37, 0.416), (-0.174, 0.5), (0.174, 0.5), (0.37, 0.416)]
        };
        for &(t, r) in tooth {
            outline.push(Vec2::from_angle(TAU * (i as f32 + t) / teeth as f32) * r);
        }
    }
    b.plate(Metal, &outline, &[circle(n, 0.35)], 0.016, 0.142);
    let mut holes = vec![circle(n, 0.124)];
    if !b.low {
        for p in circle(6, 0.254) {
            holes.push(circle(8, 0.071).iter().map(|q| p + *q).collect());
        }
    }
    b.perforate(Main, &circle(n, 0.364), &holes, 0.036, 0.109)?;
    let mut key: Vec<_> = (0..=b.quality(16, 8))
        .map(|i| {
            let t = i as f32 / b.quality(16, 8) as f32;
            Vec2::from_angle(1.89 + t * (TAU - 0.6384)) * 0.078
        })
        .collect();
    key.extend([vec2(0.0245, 0.105), vec2(-0.0245, 0.105)]);
    b.plate(Metal, &circle(n, 0.148), &[key], 0., 0.171);
    Ok(())
}

fn exhaust(b: &mut Part, o: &mut Options) -> Res<()> {
    let h = b.height(o, 4.3, 2., 12.)?;
    let flap = choice(o, "style", "slant|flap")? == "flap";
    let n = b.quality(if flap { 10 } else { 12 }, 8);
    b.spin(Main, n, &[(0.5, 0.), (0.5, 0.19), (0.33, 0.29)]);
    b.disc(Dark, z(0.21), 0.326, h - 0.66, n);
    // Open miter cut. The bore continues down to the soot-black plug.
    let ring = |r: f32, top: bool| {
        circle(n, r)
            .into_iter()
            .map(|p| {
                let height = if top {
                    h - if flap { 0. } else { 0.174 + p.x * 0.49 }
                } else {
                    h - 0.58
                };
                p.extend(height)
            })
            .collect::<Vec<_>>()
    };
    let sections = [
        ring(0.344, false),
        ring(0.344, true),
        ring(0.281, true),
        ring(0.281, false),
    ];
    for i in 0..4 {
        band(b, Metal, &sections[i], &sections[(i + 1) % 4]);
    }
    let high = h - 0.76;
    for level in [0.31, high] {
        b.disc(Metal, z(level), 0.494, 0.122, n);
    }
    let sides = 6;
    let width = 2. * 0.433 * (PI / sides as f32).tan();
    for i in 0..sides {
        b.at(
            z((high + 0.43) * 0.5),
            rz(i as f32 * 360. / sides as f32) * rx(90.),
            |b| {
                let cuts = if b.low {
                    vec![]
                } else {
                    [-1., 1.]
                        .into_iter()
                        .map(|side| {
                            rect(0.5 * width, 0.35 * (high - 0.43), 0.048)
                                .iter()
                                .map(|p| *p + vec2(0., side * 0.217 * (high - 0.43)))
                                .collect()
                        })
                        .collect()
                };
                b.plate(
                    Main,
                    &rect(width * 0.986, high - 0.356, 0.),
                    &cuts,
                    0.401,
                    0.433,
                );
            },
        );
    }
    if flap {
        b.rod(Dark, v(-0.362, -0.192, h), v(-0.362, 0.192, h), 0.06, 7);
        b.at(v(-0.362, 0., h), ry(-24.), |b| {
            b.disc(Metal, v(0.362, 0., -0.023), 0.365, 0.052, n);
            b.block(Main, v(-0.11, 0., 0.009), v(0.303, 0.16, 0.108), 0.025);
        });
    }
    Ok(())
}
fn propeller(b: &mut Part, o: &mut Options, phase: f32) -> Res<()> {
    let count: usize = choice(o, "blades", "3|4|5")?.parse().unwrap();
    let ship = choice(o, "style", "ship|air")? == "ship";
    let n = b.quality(15, 8);
    b.spin(
        Metal,
        n,
        &[(0.094, 0.), (0.112, 0.055), (0.109, 0.167), (0.077, 0.21)],
    );
    b.spin(
        Main,
        n,
        &[
            (0.089, 0.184),
            (0.082, 0.224),
            (0.051, 0.266),
            (0.019, 0.285),
        ],
    );
    if !b.low {
        b.disc(Dark, z(0.206), 0.091, 0.016, n);
        b.disc(Metal, z(0.277), 0.022, 0.017, 6);
    }
    // Radius, half chord, sweep and pitch at each blade station.
    let sections = if ship {
        [
            (0.062, 0.049, 0., 54.),
            (0.18, 0.101, -0.006, 42.),
            (0.30, 0.135, 0.038, 31.),
            (0.405, 0.121, 0.091, 23.),
            (0.46, 0.074, 0.136, 19.),
            (0.469, 0.024, 0.159, 15.),
        ]
    } else {
        [
            (0.066, 0.027, 0., 51.),
            (0.16, 0.049, 0., 38.),
            (0.28, 0.055, 0.006, 26.),
            (0.405, 0.042, 0.019, 17.),
            (0.482, 0.031, 0.034, 12.),
            (0.498, 0.012, 0.04, 9.),
        ]
    };
    for i in 0..count {
        b.at(
            z(0.114),
            rz(360. * (i as f32 + phase) / count as f32),
            |b| {
                let mut blade = vec![];
                for (j, (r, w, sweep, pitch)) in sections.into_iter().enumerate() {
                    if b.low && (j == 1 || j == 4) {
                        continue;
                    }
                    let mut ring = vec![];
                    let shape: &[(f32, f32)] = if b.low {
                        &[(-1., 0.), (-0.24, -0.11), (1., 0.), (-0.22, 0.19)]
                    } else {
                        &[
                            (-1., 0.),
                            (-0.76, -0.105),
                            (0.22, -0.072),
                            (1., 0.),
                            (0.35, 0.127),
                            (-0.35, 0.198),
                            (-0.84, 0.141),
                        ]
                    };
                    for &(x, y) in shape {
                        ring.push(v(r, sweep, 0.) + rx(pitch) * v(0., x * w, y * w));
                    }
                    blade.push(ring);
                }
                if ship || b.low {
                    loft(b, Main, &blade);
                } else {
                    // Painted safety tip starts inside the blade, clear
                    // of its end cap. Preserve the pitch across the join.
                    let section = |t: f32| {
                        blade[3]
                            .iter()
                            .zip(&blade[4])
                            .map(|(a, c)| a.lerp(*c, t))
                            .collect::<Vec<_>>()
                    };
                    let start = section(0.65);
                    let mut end = section(0.64);
                    let center = end.iter().copied().sum::<Vec3>() / end.len() as f32;
                    for p in &mut end {
                        *p = center + (*p - center) * 1.035;
                    }
                    let mut tip = blade.split_off(4);
                    tip.insert(0, end);
                    blade.push(start);
                    loft(b, Main, &blade);
                    loft(b, Accent, &tip);
                }
            },
        );
    }
    Ok(())
}

fn thruster(b: &mut Part, o: &mut Options) -> Res<()> {
    b.light = flag(o, "lit", true)?;
    let n = b.quality(14, 8);
    b.spin(
        Main,
        n,
        &[(0.462, 0.), (0.5, 0.045), (0.5, 0.152), (0.402, 0.23)],
    );
    b.spin(
        Dark,
        n,
        &[
            (0.417, 0.18),
            (0.384, 0.45),
            (0.433, 0.754),
            (0.393, 0.754),
            (0.269, 0.38),
            (0.26, 0.24),
        ],
    );
    b.spin(
        Metal,
        n,
        &[
            (0.269, 0.263),
            (0.308, 0.423),
            (0.271, 0.438),
            (0.201, 0.312),
        ],
    );
    b.disc(
        if b.light { Accent } else { Dark },
        z(0.301),
        0.219,
        0.056,
        n,
    );
    b.spin(Metal, n, &[(0.106, 0.345), (0.094, 0.403), (0.028, 0.495)]);
    let petals = b.quality(12, 8);
    for i in 0..petals {
        b.at(O, rz(i as f32 * 360. / petals as f32), |b| {
            let tip = |r: f32, h: f32| {
                let t = PI * 0.922 / petals as f32;
                [(r - 0.042, -t), (r, -t), (r, t), (r - 0.042, t)]
                    .into_iter()
                    .map(|(radius, a)| (Vec2::from_angle(a) * radius).extend(h))
                    .collect()
            };
            loft(
                b,
                if i % 2 == 0 { Main } else { Metal },
                &[tip(0.471, 0.16), tip(0.421, 0.462), tip(0.492, 0.798)],
            );
            if !b.low && i % 2 == 0 {
                b.rod(Metal, v(0.472, 0., 0.122), v(0.412, 0., 0.474), 0.025, 5);
            }
        });
    }
    Ok(())
}
fn antenna(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "whip|dish|array")?;
    let n = b.quality(12, 7);
    if style == "dish" {
        b.spin(Main, n, &[(0.174, 0.), (0.174, 0.062), (0.102, 0.139)]);
        b.spin(
            Metal,
            b.quality(28, 14),
            &[
                (0.071, 0.103),
                (0.241, 0.141),
                (0.401, 0.221),
                (0.5, 0.303),
                (0.497, 0.329),
                (0.364, 0.225),
                (0.19, 0.158),
                (0.044, 0.139),
            ],
        );
        b.spin(Dark, n, &[(0.088, 0.46), (0.086, 0.56), (0.066, 0.593)]);
        b.disc(Accent, z(0.573), 0.041, 0.033, n);
        for a in [30., 150., 270.] {
            b.at(O, rz(a), |b| {
                b.rod(
                    Main,
                    v(0.46, 0., 0.28),
                    v(0.063, 0., 0.519),
                    0.012,
                    b.quality(6, 4),
                )
            });
        }
    } else if style == "array" {
        b.disc(Main, O, 0.148, 0.061, n);
        b.disc(Metal, z(0.049), 0.036, 0.841, n);
        b.block(Dark, z(0.804), v(0.081, 0.117, 1.14), 0.013);
        for i in 0..7 {
            let h = 0.325 + i as f32 * 0.159;
            let r = 0.5 - i as f32 * 0.042;
            b.rod(Metal, v(-r, 0., h), v(r, 0., h), 0.019, b.quality(7, 4));
            if !b.low {
                b.block(Main, z(h), v(0.159, 0.124, 0.072), 0.014);
            }
        }
        b.disc(Accent, z(1.352), 0.076, 0.077, n);
    } else {
        b.spin(
            Main,
            n,
            &[(0.5, 0.), (0.5, 0.32), (0.365, 0.47), (0.27, 0.81)],
        );
        b.disc(Metal, z(0.78), 0.232, 0.723, 6);
        let mut boot = vec![(0.25, 1.36)];
        for i in 0..b.quality(5, 2) {
            let h = 1.41 + i as f32 * 0.166;
            boot.extend([(0.31, h), (0.237, h + 0.087)]);
        }
        b.spin(Dark, n, &boot);
        let top = boot.last().unwrap().1;
        b.spin(
            Metal,
            b.quality(8, 5),
            &[(0.153, top - 0.04), (0.078, top + 0.51), (0.036, 9.27)],
        );
        b.spin(Dark, n, &[(0.088, 9.13), (0.094, 9.39), (0.046, 9.45)]);
        if !b.low {
            b.disc(Accent, z(1.109), 0.262, 0.118, n);
        }
    }
    Ok(())
}
fn cannon(b: &mut Part, o: &mut Options) -> Res<()> {
    let l = b.height(o, 5.6, 3.5, 14.)?;
    let n = b.quality(10, 6);
    b.profile(
        Main,
        &rect(1., 0.88, 0.166),
        &[(1., 0.), (1., 0.57), (0.73, 0.807)],
    );
    for sign in [-1., 1.] {
        b.rod(
            Metal,
            v(sign * 0.413, 0., 0.368),
            v(sign * 0.603, 0., 0.368),
            0.236,
            n,
        );
        b.rod(
            Dark,
            v(sign * 0.58, 0., 0.368),
            v(sign * 0.679, 0., 0.368),
            0.121,
            6,
        );
        b.rod(
            Metal,
            v(sign * 0.262, -0.282, 0.63),
            v(sign * 0.262, -0.282, 1.53),
            0.107,
            b.quality(8, 5),
        );
    }
    b.spin(Dark, n, &[(0.41, 0.72), (0.41, 1.45), (0.33, 1.65)]);
    b.spin(
        Main,
        n,
        &[
            (0.38, 1.55),
            (0.335, 1.88),
            (0.236, l - 1.02),
            (0.231, l - 0.9),
        ],
    );
    if !b.low {
        for h in [0.836, 1.23] {
            b.disc(Metal, z(h), 0.432, 0.103, n);
        }
        b.disc(Accent, z(l - 1.25), 0.29, 0.105, n);
    }
    // Ports between the brake baffles open into a common bore.
    let gaps = b.quality(3, 2);
    let step = 0.827 / gaps as f32;
    for i in 0..=gaps {
        let h = l - 1. + i as f32 * step;
        b.plate(Metal, &circle(n, 0.325), &[circle(n, 0.173)], h, h + 0.173);
    }
    for side in [-1., 1.] {
        b.block(
            Metal,
            v(0., side * 0.228, l - 0.5),
            v(0.268, 0.124, 0.944),
            0.015,
        );
    }
    Ok(())
}
fn grab(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "ring|eye|hook")?;
    let n = b.quality(14, 8);
    if style == "ring" {
        b.block(Main, v(0., 0.361, 0.042), v(0.588, 0.261, 0.084), 0.042);
        if !b.low {
            for x in [-0.214, 0.214] {
                b.disc(Metal, v(x, 0.361, 0.076), 0.041, 0.038, 6);
            }
        }
        b.block(Metal, v(0., 0.384, 0.152), v(0.256, 0.17, 0.21), 0.031);
        let mut path: Vec<_> = circle(b.quality(22, 12), 0.423)
            .into_iter()
            .map(|p| p.extend(0.14 - 0.101 * p.y))
            .collect();
        path.push(path[0]);
        b.tube(Metal, 0.071, b.quality(8, 5), &path)?;
    } else {
        b.disc(Main, O, 0.25, 0.087, n);
        b.disc(Metal, z(0.082), 0.189, 0.15, 6);
        b.disc(Dark, z(0.226), 0.117, 0.128, n);
        if style == "eye" {
            let mut path: Vec<_> = circle(b.quality(22, 12), 0.405)
                .into_iter()
                .map(|p| v(p.x, 0., 0.707 + p.y))
                .collect();
            path.push(path[0]);
            b.tube(Metal, 0.096, b.quality(8, 5), &path)?;
        } else {
            let section = [
                (0., 0.293),
                (-0.026, 0.432),
                (-0.234, 0.586),
                (-0.34, 0.759),
                (-0.352, 0.943),
                (-0.264, 1.123),
                (-0.09, 1.231),
                (0.096, 1.241),
                (0.268, 1.144),
                (0.363, 0.97),
                (0.376, 0.789),
            ];
            let mut rings = vec![];
            for (i, &(x, h)) in section.iter().enumerate() {
                if b.low && i % 2 == 1 {
                    continue;
                }
                let (x0, h0) = section[i.saturating_sub(1)];
                let (x1, h1) = section[(i + 1).min(section.len() - 1)];
                let side = v(h1 - h0, 0., x0 - x1).normalize();
                let r = match i {
                    10 => 0.026,
                    9 => 0.073,
                    0 | 1 => 0.127,
                    _ => 0.112,
                };
                rings.push(
                    circle(b.quality(9, 5), r)
                        .iter()
                        .map(|p| v(x, 0., h) + side * p.x + Vec3::Y * p.y * 0.81)
                        .collect(),
                );
            }
            loft(b, Metal, &rings);
            b.rod(
                Main,
                v(0.032, 0., 0.421),
                v(0.358, 0., 0.864),
                0.035,
                b.quality(8, 5),
            );
        }
    }
    Ok(())
}

// A longitudinal crankcase with one or two banks. Local -Y is the
// accessory drive end. Exhaust runners collect on the outsides of the V.
fn engine(b: &mut Part, o: &mut Options) -> Res<()> {
    let inline = choice(o, "style", "v|inline")? == "inline";
    let banks: &[f32] = if inline { &[0.] } else { &[-34., 34.] };
    let n = b.quality(14, 7);
    b.profile(
        Dark,
        &rect(0.494, 0.904, 0.077),
        &[(0.72, 0.), (1., 0.126), (1., 0.204)],
    );
    b.block(Metal, z(0.199), v(0.556, 0.965, 0.062), 0.045);
    b.block(Main, z(0.33), v(0.533, 0.93, 0.233), 0.044);
    for sign in [-1., 1.] {
        b.block(
            Dark,
            v(sign * 0.273, 0., 0.276),
            v(0.076, 0.862, 0.079),
            0.026,
        );
        for y in [-0.31, 0.31] {
            b.block(
                Main,
                v(sign * 0.333, y, 0.246),
                v(0.179, 0.147, 0.083),
                0.021,
            );
            if !b.low {
                b.disc(Metal, v(sign * 0.391, y, 0.28), 0.026, 0.033, 6);
            }
        }
    }
    for &a in banks {
        let side = if a < 0. { -1. } else { 1. };
        b.at(z(0.295), ry(a), |b| -> Res<()> {
            b.block(Main, z(0.238), v(0.319, 0.894, 0.394), 0.054);
            if !b.low {
                for i in 0..4 {
                    b.block(
                        Metal,
                        z(0.18 + 0.059 * i as f32),
                        v(0.347, 0.914, 0.022),
                        0.05,
                    );
                }
            }
            b.block(Dark, z(0.431), v(0.365, 0.937, 0.056), 0.041);
            b.profile(
                Main,
                &rect(0.36, 0.934, 0.052),
                &[(1., 0.454), (1., 0.549), (0.86, 0.596)],
            );
            for x in [-0.076, 0., 0.076] {
                b.block(Metal, v(x, 0.05, 0.598), v(0.027, 0.649, 0.018), 0.011);
            }
            b.disc(
                Dark,
                v(0.074 * side, -0.34, 0.591),
                0.054,
                0.047,
                b.quality(10, 6),
            );
            for j in 0..4 {
                let y = (j as f32 - 1.5) * 0.208;
                let base = v(0., y, 0.);
                let runner = |x: f32, dy: f32, h: f32| base + v(side * x, dy, h);
                let exhaust = [
                    runner(0.129, 0., 0.357),
                    runner(0.221, 0., 0.357),
                    runner(0.267, 0.041, 0.315),
                    runner(0.294, 0.095, 0.21),
                    runner(0.28, 0.133, 0.134),
                ];
                b.tube(Metal, 0.041, b.quality(7, 4), &exhaust)?;
                if !b.low {
                    b.disc(Metal, runner(0.138, 0., 0.54), 0.022, 0.026, 6);
                    b.rod(
                        Dark,
                        runner(0.153, 0., 0.486),
                        runner(0.219, 0., 0.517),
                        0.026,
                        6,
                    );
                    b.tube(
                        Accent,
                        0.012,
                        5,
                        &[
                            runner(0.205, 0., 0.51),
                            runner(0.236, 0.006, 0.554),
                            runner(0.238, 0.014, 0.599),
                            runner(0.202, 0.029, 0.645),
                            runner(0.129, 0.046, 0.672),
                            runner(0., 0.061, 0.687),
                            runner(-0.127, 0.072, 0.663),
                            runner(-0.182, 0.08, 0.618),
                            runner(-0.21, 0.081, 0.50),
                        ],
                    )?;
                }
            }
            b.rod(
                Dark,
                v(side * 0.28, -0.214, 0.147),
                v(side * 0.28, 0.554, 0.147),
                0.069,
                n,
            );
            b.rod(
                Metal,
                v(side * 0.28, 0.503, 0.147),
                v(side * 0.28, 0.567, 0.147),
                0.078,
                n,
            );
            Ok(())
        })?;
    }
    if !inline {
        b.block(Metal, z(0.785), v(0.288, 0.713, 0.139), 0.026);
        if b.low {
            b.disc(Dark, z(0.848), 0.231, 0.102, n);
        } else {
            let mut pleats = circle(64, 0.235);
            for p in pleats.iter_mut().step_by(2) {
                *p *= 0.907;
            }
            b.plate(Dark, &pleats, &[], 0.848, 0.949);
            b.disc(Metal, z(0.839), 0.248, 0.023, n);
        }
        b.spin(Metal, n, &[(0.249, 0.936), (0.249, 0.977), (0.191, 1.002)]);
        b.disc(Main, z(0.99), 0.083, 0.025, 8);
        if !b.low {
            b.disc(Metal, z(1.01), 0.031, 0.027, 6);
        }
    } else {
        b.rod(
            Dark,
            v(-0.22, -0.436, 0.788),
            v(-0.22, 0.465, 0.788),
            0.059,
            n,
        );
        for y in [-0.29, -0.098, 0.098, 0.29] {
            b.rod(
                Metal,
                v(-0.21, y, 0.788),
                v(-0.094, y, 0.692),
                0.044,
                b.quality(8, 4),
            );
        }
    }
    // The belt follows the external tangents of three equal sheaves.
    b.at(v(0., -0.444, 0.325), rx(90.), |b| {
        let centers = [vec2(0., -0.047), vec2(0.226, 0.208), vec2(-0.226, 0.208)];
        let mut belt = vec![];
        for (i, &p) in centers.iter().enumerate() {
            b.disc(Metal, p.extend(-0.082), 0.106, 0.206, n);
            b.disc(Dark, p.extend(0.115), 0.079, 0.019, n);
            b.disc(Metal, p.extend(0.122), 0.038, 0.032, 6);
            let from = (p - centers[(i + 2) % 3]).normalize();
            let to = (centers[(i + 1) % 3] - p).normalize();
            let arc = from.angle_to(to);
            let steps = b.quality(6, 3);
            for j in 0..=steps {
                belt.push((
                    p,
                    Vec2::from_angle(arc * j as f32 / steps as f32).rotate(-from.perp()),
                ));
            }
        }
        let ring = |r: f32| belt.iter().map(|(p, v)| *p + r * *v).collect::<Vec<_>>();
        b.plate(Dark, &ring(0.123), &[ring(0.103)], 0.032, 0.109);
    });
    Ok(())
}
