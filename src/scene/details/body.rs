//! Organic attachments. Z grows out of the mounting surface. Feet and
//! hooves stand on XY, with their toes toward -Y.
use super::*;
use machine::loft;
use props::{Colors, Seed};

const SKIN: Colors = ["D99069", "F1B089", "602E29", "FFD1AD"];
const HORN: Colors = ["D5B477", "92623D", "463229", "F6E4AF"];
const FUR: Colors = ["BA7043", "F6CC91", "452C32", "E38E80"];

pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, seed: u32) -> Res<Colors> {
    let rng = &mut Seed(seed);
    Ok(match kind {
        "eye" => eye(b, o)?,
        "horn" => horn(
            b,
            choice(o, "style", "curved|ram|antler|unicorn|bull")?,
            rng,
        ),
        "hoof" => hoof(b),
        "paw" => paw(b),
        "claw" | "claws" => {
            let count = if kind == "claw" {
                1
            } else {
                o.count("count", 3, 5)?.unwrap_or(3)
            };
            for i in 0..count {
                let t = i as f32 - (count - 1) as f32 * 0.5;
                let scale = if count == 1 { 1. } else { 0.83 / count as f32 };
                b.at(v(t * scale * 1.07, 0., 0.), ry(t * 10.), |b| {
                    b.scale(v(scale, scale, scale * (1. - t.abs() * 0.09)), |b| {
                        claw(b, count == 1)
                    })
                });
            }
            ["F6DFAB", "BB895C", "5F3630", "C5715B"]
        }
        "teeth" | "tooth" | "fangs" => teeth(b, kind, o, rng)?,
        "beak" => beak(
            b,
            choice(o, "style", "hook|duck|songbird")?,
            o.number("open", 0., 75.)?.unwrap_or(0.),
        ),
        "nose" => nose(b, choice(o, "style", "dog|cat|human")?),
        "ear" => ear(b, choice(o, "style", "pointed|round|human|long")?),
        "hand" | "gauntlet" => hand(b, kind, o)?,
        "foot" => foot(b, choice(o, "style", "bare|bird")? == "bird"),
        "wing" => wing(
            b,
            choice(o, "style", "feather|bat")? == "bat",
            o.number("folded", 0., 1.)?.unwrap_or(0.),
            rng,
        ),
        "fin" => fin(b, choice(o, "style", "dorsal|fluke")? == "fluke"),
        _ => unreachable!(),
    })
}

// Rings perpendicular to a centerline. Transport the first radius along
// the curve so a bending finger or tine keeps the same cross section.
pub(super) fn sweep(b: &mut Part, s: Slot, n: usize, path: &[(Vec3, f32, f32)], mut axis: Vec3) {
    let rings = path
        .iter()
        .enumerate()
        .map(|(i, &(p, r, t))| {
            let d = (path[(i + 1).min(path.len() - 1)].0 - path[i.saturating_sub(1)].0).normalize();
            let y = d.cross(axis).normalize();
            axis = y.cross(d);
            circle(n, 1.)
                .iter()
                .map(|a| p + axis * (a.x * r) + y * (a.y * t))
                .collect()
        })
        .collect::<Vec<_>>();
    loft(b, s, &rings);
}
pub(super) fn taper(b: &mut Part, s: Slot, n: usize, path: &[(Vec3, f32)]) {
    let axis = (path[1].0 - path[0].0).normalize().any_orthonormal_vector();
    sweep(
        b,
        s,
        n,
        &path.iter().map(|&(p, r)| (p, r, r)).collect::<Vec<_>>(),
        axis,
    )
}
pub(super) fn sections(b: &mut Part, s: Slot, n: usize, path: &[(Vec3, f32, f32)]) {
    loft(
        b,
        s,
        &path
            .iter()
            .map(|&(p, x, y)| {
                circle(n, 1.)
                    .iter()
                    .map(|a| p + v(a.x * x, a.y * y, 0.))
                    .collect()
            })
            .collect::<Vec<_>>(),
    );
}

// The surface of the host passes through the back of the socket. Build
// only the visible corneal segment so the lids can actually occlude it.
fn animal(b: &mut Part, look: Vec2, lids: f32, pupil: &str) -> Colors {
    let n = b.quality(22, 12);
    let points = circle(n, 1.);
    let open = 1. - lids;
    let rim = |p: Vec2| {
        let h = if p.y > 0. { 0.205 } else { 0.157 };
        vec2(
            0.45 * p.x,
            0.048 * p.x - 0.025 + open * h * p.y * (1. - 0.32 * p.x.abs()),
        )
    };
    let bulge = |p: Vec2| 0.083 - 0.29 * p.length_squared();
    let folds = [
        (0.39, -0.014),
        (0.315, 0.004),
        (0.24, 0.034),
        (0.17, 0.026),
        (0.115, 0.091),
        (0.054, 0.123),
        (0.012, 0.115),
        (-0.008, 0.076),
        (0.025, -0.058),
    ];
    let rings: Vec<Vec<_>> = folds
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !b.low || !matches!(i, 1 | 2 | 3 | 6))
        .map(|(i, (r, depth))| {
            points
                .iter()
                .map(|&p| {
                    let weight = if p.y > 0. { 1.1 } else { 0.77 };
                    let mut q = rim(p) + vec2(p.x * 0.71, p.y * weight) * r;
                    if i == 7 && open < 0.1 {
                        q.y += 0.01 * p.y
                    }
                    let fade = 0.44 + 0.56 * p.y.abs();
                    let h = if depth > 0. {
                        depth * fade * weight + 0.018
                    } else {
                        depth
                    };
                    q.extend(h)
                })
                .collect()
        })
        .collect();
    for i in 0..rings.len() {
        machine::band(b, Main, &rings[i], &rings[(i + 1) % rings.len()]);
    }
    if open > 0. {
        let edge: Vec<_> = circle(96, 1.).into_iter().map(rim).collect();
        let center = vec2(0.14 * look.x, -0.023 + 0.065 * open * look.y);
        // Even steps around the pupil, each as far as the lids allow.
        let outline: Vec<_> = circle(b.quality(28, 12), 1.)
            .into_iter()
            .map(|d| {
                let side = |p: Vec2| d.perp_dot(p - center);
                let far = (0..edge.len()).filter_map(|i| {
                    let (p, q) = (edge[i], edge[(i + 1) % edge.len()]);
                    let (a, b) = (side(p), side(q));
                    let hit = p.lerp(q, a / (a - b)) - center;
                    (a * b <= 0. && a != b && hit.dot(d) > 0.).then(|| hit.dot(d))
                });
                center + d * far.fold(0.001, f32::max)
            })
            .collect();
        let segment = |b: &mut Part, s, radius: Vec2, limit: f32, lift: f32| {
            let ring = |f: f32, behind: bool| {
                outline
                    .iter()
                    .map(|&p| {
                        let d = p - center;
                        let q = center + d * f * limit.min(1. / (d / radius).length());
                        q.extend(if behind {
                            -0.021 + lift
                        } else {
                            bulge(q) + lift
                        })
                    })
                    .collect()
            };
            let mut caps = vec![ring(1., true), ring(1., false)];
            if !b.low {
                caps.push(ring(0.75, false));
            }
            caps.push(ring(0.22, false));
            machine::loft(b, s, &caps);
        };
        segment(b, Dark, Vec2::ONE, 1.037, 0.);
        let from = b.meshes[Accent as usize].positions.len();
        segment(b, Accent, Vec2::splat(0.306), 0.96, 0.008);
        // The light of a window, white from the corner of the iris picture.
        let shine = center + vec2(-0.078, 0.082 * open.max(0.4));
        let spark = b.meshes[Accent as usize].positions.len();
        b.oval(
            Accent,
            shine.extend(bulge(shine) + 0.02),
            v(0.034, 0.027 * open.max(0.3), 0.012),
            b.quality(12, 6),
        );
        let iris = &mut b.meshes[Accent as usize];
        let ends = iris.positions.iter().zip(&mut iris.uvs).enumerate();
        for (i, (p, uv)) in ends.skip(from) {
            let p = Vec3::from(*p);
            *uv = if i < spark {
                // The rim behind the front goes on outward.
                let q = p.truncate() - center;
                let deep = (bulge(p.truncate()) + 0.008 - p.z).max(0.);
                (q * (1. + 2. * deep) / 0.612 + 0.5).into()
            } else {
                let q = p - shine.extend(bulge(shine) + 0.02);
                (q.truncate() * 0.4 + vec2(0.15, 0.24) * q.z + 0.03).into()
            };
        }
        let size = match pupil {
            "slit" => vec2(0.041, 0.186),
            "bar" => vec2(0.231, 0.063),
            _ => Vec2::splat(0.142),
        };
        segment(b, Dark, size, 0.91, 0.015);
        let wet = vec2(-0.392, -0.066);
        b.oval(
            Metal,
            wet.extend(0.046),
            v(0.057, 0.024 * open, 0.016),
            b.quality(6, 4),
        );
        segment(b, Glass, Vec2::ONE, 0.99, 0.036);
    }
    ["766860", "6F3530", "160F10", "A8642A"]
}

fn eye(b: &mut Part, o: &mut Options) -> Res<Colors> {
    let style = choice(o, "style", "round|cat|goat|toon|robot|animal")?;
    let [x, y] = parse::split::<2>(o.take("look").unwrap_or("0,0"), "look")?;
    if x.abs().max(y.abs()) > 1. {
        return Err("use look=x,y with each from -1 to 1".into());
    }
    let lids = o.number("lids", 0., 1.)?.unwrap_or(0.);
    // A pupil of its own asks for the detailed eye.
    let pupil = o.take("pupil").map(str::to_owned);
    if style == "animal" || pupil.is_some() && !matches!(style, "toon" | "robot") {
        let pupil = pupil.as_deref().unwrap_or("round");
        if !matches!(pupil, "round" | "slit" | "bar") {
            return Err("pupil=round|slit|bar".into());
        }
        return Ok(animal(b, vec2(x, y), lids, pupil));
    }
    let toon = style == "toon";
    let robot = style == "robot";
    let n = b.quality(
        if robot && lids > 0. {
            13
        } else if lids > 0. {
            15
        } else if robot {
            18
        } else {
            22
        },
        10,
    );
    let r = match style {
        "toon" => 0.355,
        "cat" | "goat" => 0.339,
        _ => 0.285,
    };
    b.scale(
        v(
            1.,
            if toon { 1.31 } else { 1. },
            if toon { 0.79 } else { 1. },
        ),
        |b| {
            b.at(O, ry(27. * x) * rx(-27. * y), |b| {
                let h = (0.25_f32 - r * r).sqrt();
                // Truncate the globe at the limbus. The iris sits just below
                // the cornea and a narrow dark edge frames its outer radius.
                let m = b.quality(10, 5);
                let start = (2. * r).asin();
                let globe = (0..m)
                    .map(|i| {
                        let a = start + (PI - 0.18 - start) * (1. - i as f32 / (m - 1) as f32);
                        (0.5 * a.sin(), 0.5 * a.cos())
                    })
                    .collect::<Vec<_>>();
                b.spin(if robot { Main } else { Metal }, n, &globe);
                b.spin(
                    Dark,
                    n,
                    &[
                        (r * 0.99, h - 0.026),
                        (r * 1.015, h + 0.004),
                        (r * 0.93, h + 0.024),
                    ],
                );
                b.spin(
                    Accent,
                    n,
                    &[
                        (r * 0.91, h + 0.012),
                        (r * 0.87, h + 0.033),
                        (r * 0.53, h + 0.05),
                    ],
                );
                let (u, vv) = match style {
                    "cat" => (0.16, 0.86),
                    "goat" => (0.81, 0.285),
                    "toon" => (0.71, 0.74),
                    "robot" => (0.46, 0.46),
                    _ => (0.53, 0.53),
                };
                b.scale(v(u, vv, 1.), |b| {
                    b.spin(
                        Dark,
                        n,
                        &[(r, h + 0.023), (r * 0.98, h + 0.055), (r * 0.72, h + 0.063)],
                    );
                });
                if !b.low && !toon && !robot {
                    for i in 0..10 {
                        let a = i as f32 * 36.;
                        b.at(O, rz(a), |b| {
                            let len = if i % 2 == 0 { 0.21 } else { 0.153 };
                            b.plate(
                                Dark,
                                &[
                                    vec2(0.81 * r, -0.004),
                                    vec2(0.83 * r, 0.003),
                                    vec2((0.81 - len) * r, 0.007),
                                ],
                                &[],
                                h + 0.026,
                                h + 0.045,
                            );
                        })
                    }
                }
                if robot {
                    b.ring(Metal, r * 0.72, 0.014, h + 0.044, n);
                    b.disc(Accent, z(h + 0.057), r * 0.22, 0.015, n);
                }
                b.spin(
                    Glass,
                    n,
                    &[
                        (r * 0.96, h + 0.002),
                        (r * 0.92, h + 0.045),
                        (r * 0.62, h + 0.082),
                        (r * 0.28, h + 0.101),
                    ],
                );
                for (i, (dx, dy, size)) in [(-0.34, 0.36, 0.205), (0.34, -0.32, 0.093)]
                    .into_iter()
                    .enumerate()
                {
                    if (i == 0 || toon) && lids < 0.94 {
                        b.at(v(dx * r, dy * r, h + 0.089), ry(-13.) * rx(-13.), |b| {
                            b.spin(
                                Metal,
                                b.quality(12, 6),
                                &[
                                    (r * size, -0.017),
                                    (r * size, 0.006),
                                    (r * size * 0.86, 0.011),
                                ],
                            )
                        });
                    }
                }
            });
            if lids > 0. {
                for sign in [-1., 1.] {
                    let m = b.quality(14, 6);
                    let mut rings = vec![];
                    for i in 0..=m {
                        let a = (i as f32 / m as f32 - 0.5) * 3.02;
                        let x = 0.573 * a.sin();
                        let r = 0.573 * a.cos();
                        let edge = (1. - lids) * if sign > 0. { 1.13 } else { 1.25 } - 0.018
                            + sign * (0.07 * x - 0.1);
                        let mut ring = vec![];
                        for (f, t) in [
                            (1., 0.),
                            (1., 0.32),
                            (1., 0.65),
                            (1., 1.),
                            (0.78, 1.),
                            (0.76, 0.),
                        ] {
                            let theta = edge + (1.81 - edge) * t;
                            ring.push(v(x, sign * r * f * theta.sin(), r * f * theta.cos()));
                        }
                        if sign > 0. {
                            ring.reverse()
                        }
                        rings.push(ring);
                    }
                    loft(b, Main, &rings);
                }
            }
        },
    );
    Ok(match style {
        "cat" => ["B5733F", "FFF9DF", "19141B", "98BF43"],
        "goat" => ["A87652", "FFF9EC", "251C20", "E4A435"],
        "robot" => ["414149", "F7FFFF", "0F1C24", "38DEF9"],
        _ => ["CF8760", "FFFCF4", "101124", "299DA9"],
    })
}

fn horn(b: &mut Part, style: &str, rng: &mut Seed) -> Colors {
    let n = b.quality(if style == "antler" { 10 } else { 14 }, 8);
    let curve = |t: f32| match style {
        "ram" => {
            let a = 5.23 * t;
            let r = 1.43 - 0.84 * t;
            v(0.96 * t, r * a.cos() - 1.43, r * a.sin() + 1.34 * t)
        }
        "bull" => v(
            1.97 * t * t,
            -0.45 * t * t,
            2.9 * t - 1.63 * t * t + 0.36 * t * t * t,
        ),
        "antler" => v(1.7 * t * t, 0.72 * (t * 4.).sin(), 4.8 * t),
        "unicorn" => z(4.3 * t),
        _ => v(0.41 * t * t, 2.3 * t * t, 3.6 * t - 1.37 * t * t),
    };
    let count = b.quality(20, 10);
    let rings = (0..=count)
        .map(|i| {
            let t = i as f32 / count as f32;
            let p = curve(t);
            let dir = (curve(t + 0.001) - curve(t - 0.001)).normalize();
            let x = if style == "bull" { Vec3::Y } else { Vec3::X };
            let y = dir.cross(x).normalize();
            let q = Mat3::from_cols(y.cross(dir), y, dir);
            let r =
                (0.47 * (1. - t).powf(0.78) + 0.009) * if style == "antler" { 0.75 } else { 1. };
            circle(n, 1.)
                .iter()
                .enumerate()
                .map(|(j, c)| {
                    let a = j as f32 / n as f32 * TAU;
                    let ridge = if style == "unicorn" {
                        0.13 * (a * 3. - t * 26.).cos()
                    } else if i % 2 == 0 {
                        0.07 * (1. - t)
                    } else {
                        -0.045
                    };
                    p + q * (*c * (r * (1. + ridge))).extend(0.)
                })
                .collect()
        })
        .collect::<Vec<_>>();
    loft(b, Main, &rings);
    b.spin(
        Metal,
        n,
        &[(0.43, -0.13), (0.538, 0.012), (0.493, 0.12), (0.42, 0.17)],
    );
    if !b.low {
        b.ring(Dark, 0.48, 0.034, 0.064, n);
        if style != "unicorn" {
            for t in [0.063, 0.148, 0.245] {
                let q = Quat::from_rotation_arc(
                    Vec3::Z,
                    (curve(t + 0.01) - curve(t - 0.01)).normalize(),
                );
                b.at(curve(t), q, |b| {
                    b.ring(
                        Metal,
                        if style == "antler" { 0.32 } else { 0.45 } * (1. - t * 0.76),
                        0.036,
                        0.,
                        12,
                    )
                })
            }
        }
    }
    if style == "antler" {
        for (t, dx, dy) in [
            (0.14, -0.48, 1.14),
            (0.35, -0.99, 0.5),
            (0.55, -0.94, -0.25),
            (0.7, 1.4, 0.23),
        ] {
            let p = curve(t);
            let h = 1.65 + rng.jitter(0.25);
            taper(
                b,
                Main,
                b.quality(8, 5),
                &[
                    (p, 0.206),
                    (p + v(dx * 0.61, dy * 0.48, 0.41), 0.149),
                    (p + v(dx * 0.97, dy * 0.87, h * 0.68), 0.096),
                    (p + v(dx, dy, h), 0.016),
                ],
            );
        }
    }
    if style == "unicorn" {
        ["F9DFAD", "E5B65E", "974D28", "FFEEB3"]
    } else {
        HORN
    }
}

fn claw(b: &mut Part, single: bool) {
    let n = b.quality(if single { 16 } else { 8 }, 6);
    sweep(
        b,
        Main,
        n,
        &[
            (z(-0.15), 0.41, 0.37),
            (O, 0.49, 0.54),
            (v(0., 0.04, 0.45), 0.434, 0.51),
            (v(0., -0.05, 0.93), 0.347, 0.39),
            (v(0., -0.32, 1.36), 0.22, 0.29),
            (v(0., -0.74, 1.66), 0.118, 0.15),
            (v(0., -1.18, 1.81), 0.013, 0.02),
        ],
        Vec3::X,
    );
    b.spin(Accent, n, &[(0.53, -0.12), (0.55, 0.05), (0.505, 0.23)]);
    if !b.low {
        b.at(v(0., 0.486, 0.25), rx(7.), |b| {
            b.oval(Accent, O, v(0.182, 0.095, 0.37), 8)
        });
    }
}
fn hoof(b: &mut Part) -> Colors {
    for k in [-1., 1.] {
        b.at(v(k * 0.223, -0.16, 0.), rz(k * 6.), |b| {
            sections(
                b,
                Dark,
                b.quality(14, 7),
                &[
                    (O, 0.229, 0.56),
                    (z(0.057), 0.256, 0.6),
                    (v(0., 0.055, 0.19), 0.25, 0.58),
                    (v(0., 0.18, 0.53), 0.225, 0.431),
                    (v(0., 0.21, 0.61), 0.203, 0.38),
                ],
            );
            if !b.low {
                b.scale(v(1., 2.1, 1.), |b| b.ring(Metal, 0.237, 0.018, 0.133, 14));
            }
        })
    }
    sections(
        b,
        Main,
        b.quality(14, 8),
        &[
            (z(0.42), 0.36, 0.39),
            (z(0.534), 0.461, 0.491),
            (z(0.656), 0.445, 0.48),
            (v(0., 0.105, 0.91), 0.342, 0.359),
        ],
    );
    if !b.low {
        for i in -3..=3 {
            let t = i as f32 * 0.105;
            b.oval(
                Main,
                v(t, -0.445 + t * t, 0.53),
                v(0.106, 0.086, 0.135 + 0.021 * (i % 2) as f32),
                8,
            )
        }
    }
    ["B48658", "826B5E", "3A3130", "E2D5B0"]
}
fn paw(b: &mut Part) -> Colors {
    let n = b.quality(12, 6);
    sections(
        b,
        Main,
        n,
        &[
            (z(0.048), 0.33, 0.32),
            (z(0.12), 0.44, 0.434),
            (z(0.32), 0.422, 0.403),
            (v(0., 0.093, 0.52), 0.32, 0.3),
            (v(0., 0.128, 0.71), 0.265, 0.245),
        ],
    );
    b.oval(Dark, v(0., 0.014, 0.081), v(0.298, 0.295, 0.081), n);
    for i in [-1.5_f32, -0.5, 0.5, 1.5] {
        let y = -0.467 + 0.067 * i * i;
        b.at(v(i * 0.23, y, 0.), rz(i * 11.), |b| {
            b.oval(Main, z(0.208), v(0.149, 0.24, 0.196), n);
            b.oval(Dark, z(0.063), v(0.116, 0.157, 0.063), b.quality(7, 5));
            b.at(v(0., -0.174, 0.194), rx(90.), |b| {
                taper(
                    b,
                    Metal,
                    b.quality(8, 5),
                    &[(O, 0.069), (z(0.105), 0.046), (v(0., -0.085, 0.194), 0.007)],
                )
            });
        })
    }
    FUR
}
fn teeth(b: &mut Part, kind: &str, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let row = kind == "teeth";
    let upper = kind != "tooth" && flag(o, "upper", true)?;
    let count = match kind {
        "teeth" => o.count("count", 6, 12)?.unwrap_or(8),
        "fangs" => 2,
        _ => 1,
    };
    for i in 0..count {
        let t = (2. * i as f32 + 1.) / count as f32 - 1.;
        let r = if row {
            0.495 / count as f32
        } else if count == 2 {
            0.115
        } else {
            0.5
        };
        let canine = !row || i == 1 || i == count - 2;
        let p = if row {
            v(0.49 * t, 0., -0.25 * t * t)
        } else {
            v(0.768 * t, 0., 0.)
        };
        let h = if canine { 4.62 } else { 2.49 } + rng.jitter(0.14);
        let q = if count == 1 {
            Quat::IDENTITY
        } else {
            ry(t * 41.) * rx(if upper { 89. } else { -89. })
        };
        b.at(p, q, |b| {
            b.scale(Vec3::splat(r), |b| {
                let dir = if upper { -1. } else { 1. };
                let n = b.quality(
                    if count == 1 {
                        16
                    } else if count > 9 {
                        6
                    } else {
                        8
                    },
                    5,
                );
                sections(
                    b,
                    Main,
                    n,
                    &[
                        (z(-0.46), 0.79, 0.67),
                        (z(0.038), 1., 0.81),
                        (z(h * 0.37), 0.94, 0.72),
                        (
                            v(0., dir * 0.21, h * 0.77),
                            if canine { 0.42 } else { 0.84 },
                            0.377,
                        ),
                        (
                            v(0., dir * 0.53, h),
                            if canine { 0.047 } else { 0.66 },
                            0.094,
                        ),
                    ],
                );
                if !b.low {
                    b.scale(v(1., 0.82, 1.), |b| {
                        b.spin(Accent, n, &[(0.91, -0.44), (1.08, -0.18), (1.04, 0.146)])
                    })
                }
            })
        })
    }
    Ok(["FFF0CD", "DAB58A", "73352D", "AC5255"])
}
fn beak(b: &mut Part, style: &str, open: f32) -> Colors {
    let duck = style == "duck";
    let hook = style == "hook";
    let length = if hook { 1.27 } else { 1.68 };
    let n = b.quality(16, 7);
    for lower in [false, true] {
        let sign = if lower { -1. } else { 1. };
        b.at(
            v(0., sign * 0.024, 0.),
            rx(if lower { open } else { 0. }),
            |b| {
                let rings = (0..=6)
                    .map(|i| {
                        let t = i as f32 / 6.;
                        let r = if duck {
                            [0.48, 0.46, 0.411, 0.43, 0.485, 0.463, 0.305][i]
                        } else {
                            0.497 * (1. - t.powf(1.25)) + 0.015
                        };
                        let h = if duck {
                            0.236 - 0.14 * t
                        } else if hook {
                            0.664 * (1. - t * t) + 0.023
                        } else {
                            0.48 * (1. - t) + 0.012
                        };
                        let drop = if hook {
                            if lower { -0.04 * t } else { -0.472 * t.powi(6) }
                        } else {
                            -0.035 * t
                        };
                        let len = if lower && hook {
                            0.76
                        } else if lower {
                            0.954
                        } else {
                            1.
                        };
                        circle(n, 1.)
                            .iter()
                            .map(|a| {
                                let y = a.y * sign;
                                let tall = if lower { 0.56 } else { 1. };
                                v(
                                    a.x * r * if lower { 0.955 } else { 1. },
                                    drop + sign * h * tall * y.max(0.048 * y),
                                    length * t * len - 0.093,
                                )
                            })
                            .collect()
                    })
                    .collect::<Vec<_>>();
                loft(b, if lower { Metal } else { Main }, &rings);
                b.oval(
                    Dark,
                    v(0., sign * 0.012, length * 0.302),
                    v(0.303, 0.019, length * 0.31),
                    n,
                );
            },
        )
    }
    for k in [-1., 1.] {
        let p = if duck {
            v(0.21 * k, 0.174, 0.302)
        } else if hook {
            v(0.311 * k, 0.421, 0.297)
        } else {
            v(0.271 * k, 0.263, 0.281)
        };
        b.at(p, rz(-k * if duck { 19. } else { 48. }) * rx(16.), |b| {
            b.oval(Metal, O, v(0.098, 0.051, 0.166), b.quality(10, 6));
            b.oval(
                Dark,
                v(0., 0.037, 0.006),
                v(0.057, 0.036, 0.116),
                b.quality(9, 5),
            );
        })
    }
    ["F1AD34", "C87426", "45282B", "ED8841"]
}
fn nose(b: &mut Part, style: &str) -> Colors {
    let human = style == "human";
    let cat = style == "cat";
    let n = b.quality(18, 9);
    b.at(O, rx(-90.), |b| {
        let profile = if human {
            &[
                (v(0., -0.17, -0.29), 0.103, 0.12),
                (v(0., -0.284, -0.183), 0.212, 0.302),
                (v(0., -0.356, -0.052), 0.247, 0.352),
                (v(0., -0.347, 0.106), 0.23, 0.327),
                (v(0., -0.124, 0.41), 0.177, 0.279),
                (v(0., 0.022, 0.94), 0.131, 0.166),
            ][..]
        } else {
            &[
                (v(0., -0.062, -0.386), 0.079, 0.092),
                (v(0., -0.115, -0.29), 0.218, 0.229),
                (v(0., -0.124, -0.008), 0.476, 0.285),
                (v(0., -0.103, 0.169), 0.501, 0.26),
                (v(0., -0.036, 0.302), 0.419, 0.191),
                (z(0.336), 0.261, 0.063),
            ]
        };
        sections(b, Main, n, profile);
    });
    for k in [-1., 1.] {
        let p = if human {
            v(k * 0.298, -0.12, 0.187)
        } else {
            v(k * 0.282, 0.026, 0.32)
        };
        b.at(p, rz(22. * k) * ry(26. * k), |b| {
            b.oval(
                Main,
                O,
                if human {
                    v(0.206, 0.164, 0.219)
                } else {
                    v(0.18, 0.149, 0.065)
                },
                b.quality(12, 7),
            );
            b.at(
                if human {
                    v(-k * 0.043, -0.122, 0.091)
                } else {
                    z(0.053)
                },
                rx(if human { 57. } else { 15. }),
                |b| {
                    b.oval(Dark, O, v(0.126, 0.078, 0.022), b.quality(10, 6));
                },
            )
        });
    }
    if !human {
        taper(
            b,
            Dark,
            b.quality(7, 4),
            &[
                (v(0., -0.362, 0.179), 0.017),
                (v(0., -0.226, 0.373), 0.021),
                (v(0., 0.051, 0.399), 0.01),
            ],
        );
    }
    if human {
        SKIN
    } else if cat {
        ["D68483", "F7B9AC", "6F373D", "E99782"]
    } else {
        ["372E33", "4E4143", "120F19", "A07A73"]
    }
}

fn ear(b: &mut Part, style: &str) -> Colors {
    let (h, lean, round) = match style {
        "human" => (1.39, 0.17, true),
        "round" => (0.985, 0.125, true),
        "long" => (2.93, 0.455, true),
        _ => (1.81, 0.78, false),
    };
    let outline = |n| {
        circle(n, 1.)
            .iter()
            .map(|a| {
                let t = 0.5 + 0.5 * a.y;
                let w = if round {
                    0.496 * (0.93 + 0.22 * a.y)
                } else {
                    0.438 * (1. - 0.82 * a.y)
                };
                vec2(w * a.x + lean * t * t, h * t - 0.116)
            })
            .collect::<Vec<_>>()
    };
    let base = outline(b.quality(22, 11));
    let center = vec2(lean * 0.31, h * 0.418 - 0.11);
    let contour = |r: f32, depth: f32| {
        base.iter()
            .map(|p| {
                let q = center + (*p - center) * r;
                q.extend(depth + 0.073 * (q.y / h * PI).sin())
            })
            .collect::<Vec<_>>()
    };
    let mut rings = vec![
        contour(0.74, -0.16),
        contour(1., -0.024),
        contour(0.961, 0.103),
        contour(0.814, 0.177),
        contour(0.713, 0.139),
        contour(0.618, -0.013),
    ];
    if b.low {
        rings.remove(2);
    }
    loft(b, Main, &rings);
    loft(
        b,
        Accent,
        &[
            contour(0.61, -0.042),
            contour(0.706, 0.067),
            contour(0.43, 0.026),
        ],
    );
    if !b.low {
        taper(
            b,
            Main,
            8,
            &[
                (v(0.117, 0.104, 0.051), 0.098),
                (v(0.072, 0.208, 0.123), 0.078),
                (v(0.034, h * 0.324, 0.112), 0.053),
                (v(lean * 0.24 - 0.117, h * 0.517, 0.104), 0.016),
            ],
        );
    }
    if style == "human" {
        b.oval(
            Main,
            v(-0.106, 0.066, 0.097),
            v(0.186, 0.221, 0.159),
            b.quality(12, 7),
        );
        b.oval(
            Dark,
            v(-0.116, 0.31, 0.111),
            v(0.098, 0.126, 0.03),
            b.quality(9, 5),
        );
        ["DA9169", "F3AD87", "844138", "B86251"]
    } else {
        FUR
    }
}

fn foot(b: &mut Part, bird: bool) -> Colors {
    let n = b.quality(14, 8);
    if bird {
        sections(
            b,
            Main,
            n,
            &[
                (z(0.056), 0.15, 0.27),
                (z(0.152), 0.216, 0.222),
                (z(0.28), 0.134, 0.132),
                (v(0., 0.108, 0.77), 0.122, 0.124),
            ],
        );
        for a in [-31., 0., 31., 166.] {
            let l = if a == 0. {
                1.
            } else if a == 166. {
                0.476
            } else {
                0.773
            };
            b.at(O, rz(a), |b| {
                let path = [
                    (z(0.14), 0.114),
                    (v(0., -0.36 * l, 0.116), 0.084),
                    (v(0., -0.56 * l, 0.099), 0.104),
                    (v(0., -0.809 * l, 0.07), 0.069),
                    (v(0., -l, 0.079), 0.072),
                ];
                taper(b, Main, b.quality(9, 5), &path);
                taper(
                    b,
                    Dark,
                    b.quality(8, 5),
                    &[
                        (v(0., -l + 0.04, 0.085), 0.056),
                        (v(0., -l - 0.063, 0.092), 0.05),
                        (v(0., -l - 0.18, 0.004), 0.009),
                    ],
                );
            })
        }
        ["E99D3D", "BF6728", "4F3936", "D47F2F"]
    } else {
        b.at(O, rx(90.), |b| {
            sections(
                b,
                Main,
                n,
                &[
                    (v(0., 0.209, -0.43), 0.193, 0.188),
                    (v(0., 0.253, -0.245), 0.324, 0.248),
                    (v(0., 0.314, 0.052), 0.349, 0.314),
                    (v(0., 0.309, 0.49), 0.316, 0.286),
                    (v(0.014, 0.218, 1.04), 0.435, 0.21),
                    (v(0.037, 0.16, 1.376), 0.481, 0.156),
                    (v(0.029, 0.139, 1.59), 0.405, 0.114),
                ],
            )
        });
        sections(
            b,
            Main,
            n,
            &[
                (z(0.214), 0.32, 0.32),
                (z(0.477), 0.296, 0.397),
                (z(0.69), 0.266, 0.284),
                (z(0.82), 0.281, 0.289),
            ],
        );
        for i in 0..5 {
            let t = i as f32;
            let x = -0.334 + t * 0.216 - 0.008 * t * t;
            let r = if i == 0 { 0.147 } else { 0.117 - t * 0.01 };
            let l = 0.383 - 0.01 * t * t;
            let p = v(x, -1.62 + 0.013 * t * t, r);
            b.oval(Main, p, v(r, l, r), b.quality(10, 6));
            if !b.low {
                b.oval(
                    Accent,
                    p + v(0., -l * 0.55, r * 0.727),
                    v(0.63 * r, 0.228 * l, 0.19 * r),
                    7,
                )
            }
        }
        SKIN
    }
}
fn hand(b: &mut Part, kind: &str, o: &mut Options) -> Res<Colors> {
    let style = if kind == "gauntlet" {
        "armor"
    } else {
        choice(o, "style", "human|cartoon|robot|claw")?
    };
    let pose = choice(o, "pose", "open|fist|grip|point")?;
    let left = choice(o, "side", "left|right")? == "left";
    let hard = matches!(style, "armor" | "robot");
    let grip = pose == "grip";
    let n = b.quality(12, 7);
    // Work upright here. A grip shares its axis and pivot with a weapon.
    b.at(O, rx(-90.), |b| {
        if grip {
            sections(
                b,
                Main,
                n,
                &[
                    (v(0.018, 0.293, -0.469), 0.165, 0.091),
                    (v(0.039, 0.329, -0.38), 0.297, 0.128),
                    (v(0., 0.362, 0.026), 0.341, 0.184),
                    (v(0.021, 0.334, 0.374), 0.315, 0.157),
                    (v(0.023, 0.31, 0.472), 0.218, 0.116),
                ],
            );
            b.at(v(0., 0.34, 0.), rx(-90.), |b| {
                sections(
                    b,
                    Main,
                    n,
                    &[
                        (O, 0.244, 0.409),
                        (z(0.22), 0.284, 0.353),
                        (z(0.48), 0.224, 0.292),
                    ],
                )
            });
        } else {
            sections(
                b,
                Main,
                n,
                &[
                    (z(-0.124), 0.285, 0.197),
                    (z(0.103), 0.339, 0.215),
                    (v(-0.018, 0., 0.469), 0.478, 0.239),
                    (z(0.826), 0.47, 0.188),
                    (z(0.994), 0.388, 0.119),
                ],
            );
            b.at(v(-0.208, 0.064, 0.423), ry(-23.), |b| {
                b.oval(Main, O, v(0.237, 0.218, 0.426), n)
            });
        }
        for i in 0..4 {
            let t = i as f32 - 1.5;
            let r = [0.124, 0.129, 0.117, 0.096][i] * if style == "cartoon" { 1.115 } else { 1. };
            let len = [1.02, 1.134, 1.055, 0.842][i];
            let bent = pose == "fist" || pose == "point" && i > 0;
            let root = v(t * 0.224, 0., 0.839 - 0.03 * t * t);
            let path = if grip {
                let m = b.quality(10, 7);
                (0..=m)
                    .map(|j| {
                        let u = j as f32 / m as f32;
                        let a = 0.78 - u * (2.94 + len * 0.89);
                        let radius = 0.169 + r + 0.092 * (1. - u * 3.).max(0.);
                        v(radius * a.cos(), radius * a.sin(), -t * 0.218 - 0.053 * u)
                    })
                    .collect()
            } else if bent {
                [
                    (-0.043, -0.04),
                    (-0.064, 0.192),
                    (0.083, 0.359),
                    (0.339, 0.394),
                    (0.471, 0.303),
                    (0.486, 0.137),
                    (0.406, -0.022),
                    (0.288, -0.084),
                ]
                .map(|(y, z)| root + v(0.018 * t, y, z) * len)
                .to_vec()
            } else {
                [
                    0., 0.138, 0.342, 0.409, 0.468, 0.612, 0.679, 0.728, 0.891, 0.961, 1.,
                ]
                .map(|u| root + v(t * 0.136 * u, 0.102 * u * u - 0.048 * u, len * u))
                .to_vec()
            };
            let side = if grip { Vec3::Z } else { Vec3::X };
            let end = path.len() - 1;
            let mut rings = vec![];
            for (j, &p) in path.iter().enumerate() {
                if b.low && j % 2 == 1 && j + 1 < end {
                    continue;
                }
                let q = if j == end {
                    0.35
                } else if j + 1 == end {
                    0.79
                } else if j == 3 || j == 6 {
                    1.036
                } else {
                    1. - 0.106 * j as f32 / end as f32
                };
                rings.push((p, r * q, r * q * 1.064));
            }
            sweep(b, Main, b.quality(10, 6), &rings, side);
            let tip = path[end];
            let dir = (tip - path[end - 2]).normalize();
            let back = if grip {
                tip.truncate().normalize().extend(0.)
            } else {
                side.cross(dir)
            };
            if style == "claw" {
                taper(
                    b,
                    Dark,
                    8,
                    &[
                        (tip - dir * 0.121, 0.081),
                        (tip + dir * 0.065, 0.061),
                        (tip + dir * 0.227 - back * 0.097, 0.007),
                    ],
                );
            } else if !b.low || hard {
                let q = Quat::from_mat3(&Mat3::from_cols(side, dir.cross(side).normalize(), dir));
                b.at(tip - dir * 0.108 + back * r * 0.779, q, |b| {
                    b.oval(
                        Accent,
                        O,
                        v(r * 0.661, r * 0.229, r * 0.91),
                        b.quality(8, 5),
                    )
                });
            }
            if hard {
                for j in [1, end / 2] {
                    b.oval(
                        if j == 1 { Metal } else { Dark },
                        path[j],
                        Vec3::splat(r * 1.09),
                        b.quality(8, 5),
                    );
                }
            }
        }
        let thumb = if grip {
            [
                v(-0.161, 0.441, 0.179),
                v(-0.283, 0.271, 0.287),
                v(-0.355, 0.071, 0.34),
                v(-0.416, -0.146, 0.319),
                v(-0.341, -0.337, 0.224),
                v(-0.185, -0.429, 0.162),
                v(-0.104, -0.456, 0.14),
            ]
        } else if pose == "open" || pose == "point" {
            [
                v(-0.156, 0.089, 0.258),
                v(-0.324, 0.101, 0.392),
                v(-0.518, 0.14, 0.505),
                v(-0.63, 0.143, 0.655),
                v(-0.722, 0.11, 0.743),
                v(-0.826, 0.083, 0.883),
                v(-0.838, 0.085, 0.963),
            ]
        } else {
            [
                v(-0.224, 0.062, 0.187),
                v(-0.38, 0.233, 0.38),
                v(-0.443, 0.425, 0.537),
                v(-0.366, 0.534, 0.691),
                v(-0.227, 0.598, 0.78),
                v(-0.056, 0.607, 0.83),
                v(0.018, 0.591, 0.867),
            ]
        };
        let path = thumb
            .iter()
            .zip([0.199, 0.19, 0.165, 0.146, 0.14, 0.119, 0.06])
            .map(|(&p, r)| (p, r))
            .collect::<Vec<_>>();
        taper(b, Main, n, &path);
        let q = Quat::from_rotation_arc(Vec3::Z, (thumb[6] - thumb[4]).normalize());
        let offset = if grip {
            v(0., -0.092, 0.057)
        } else if pose == "fist" {
            v(0., 0.095, 0.057)
        } else {
            v(-0.055, -0.075, 0.02)
        };
        b.at(thumb[5] + offset, q, |b| {
            b.oval(Accent, O, v(0.077, 0.048, 0.119), b.quality(8, 5))
        });
        if hard {
            b.at(
                if grip { v(0., 0.656, 0.) } else { O },
                if grip { rx(-90.) } else { Quat::IDENTITY },
                |b| {
                    b.scale(v(1., 0.83, 1.), |b| {
                        b.spin(
                            Metal,
                            n,
                            &[
                                (0.424, -0.192),
                                (0.371, -0.147),
                                (0.312, 0.058),
                                (0.313, 0.119),
                            ],
                        );
                        b.ring(Accent, 0.369, 0.029, -0.127, n)
                    })
                },
            )
        }
    });
    if !left {
        b.warp(|p| v(-p.x, p.y, p.z));
        for m in &mut b.meshes {
            for t in m.indices.as_chunks_mut::<3>().0 {
                t.swap(1, 2)
            }
        }
    }
    Ok(match style {
        "robot" => ["CBD8DE", "E5B65E", "22303F", "36C4C9"],
        "armor" => ["9BAFC0", "414149", "312430", "E5B65E"],
        "cartoon" => ["FDF7E4", "D6D2CA", "3D3441", "FFFFFF"],
        "claw" => ["67775A", "BAC584", "382B30", "E8D395"],
        _ => SKIN,
    })
}

fn fin(b: &mut Part, fluke: bool) -> Colors {
    for &k in if fluke { &[-1., 1.][..] } else { &[1.] } {
        let path = if fluke {
            [
                (v(0.034 * k, 0., -0.061), 0.219, 0.154),
                (v(0.188 * k, 0.019, 0.22), 0.266, 0.121),
                (v(0.351 * k, 0.031, 0.427), 0.221, 0.078),
                (v(0.479 * k, -0.037, 0.712), 0.109, 0.044),
                (v(0.513 * k, -0.152, 0.943), 0.012, 0.009),
            ]
        } else {
            [
                (z(-0.062), 0.52, 0.137),
                (v(0.026, 0., 0.128), 0.454, 0.102),
                (v(0.016, 0., 0.411), 0.317, 0.083),
                (v(-0.161, 0., 0.782), 0.156, 0.049),
                (v(-0.411, 0., 1.087), 0.013, 0.009),
            ]
        };
        sections(b, Main, b.quality(14, 7), &path);
        let edge = path
            .iter()
            .map(|&(p, r, t)| (p + v(k * r * 0.919, 0., 0.), t * 0.46))
            .collect::<Vec<_>>();
        taper(b, Accent, b.quality(8, 4), &edge);
    }
    ["35737C", "285169", "192E45", "88D9CC"]
}

fn wing(b: &mut Part, bat: bool, fold: f32, rng: &mut Seed) -> Colors {
    let elbow = v(0.249, 0.241, 0.027);
    let wrist = v(0.52, 0.378, 0.024);
    let n = b.quality(10, 5);
    let end = |u: f32| {
        v(
            1. - u * 0.947,
            0.323 - 0.709 * u - 0.198 * (u * PI).sin(),
            -0.121 * u + 0.013 * (u * TAU).sin(),
        )
    };
    taper(
        b,
        Main,
        n,
        &[
            (v(-0.023, 0., -0.031), 0.091),
            (elbow, 0.077),
            (wrist, 0.055),
            (end(0.), 0.007),
        ],
    );
    if bat {
        let edge = end(1.);
        let web = [v(0., 0., -0.027), elbow, wrist].map(|p| {
            let q = p.lerp(edge, 1. - p.x * 0.018);
            vec![p, q, q - z(0.011), p - z(0.011)]
        });
        loft(b, Accent, &web);
        for i in 0..5 {
            let u = i as f32 / 5.;
            let a = end(u);
            let c = end(u + 0.2);
            let root = wrist;
            let shell = (0..=4)
                .map(|j| {
                    let t = j as f32 / 4.;
                    let u = t * 0.98 + 0.01;
                    let tip = a.lerp(c, u).lerp(root, 0.124 * (t * PI).sin());
                    let start = root.lerp(tip, 0.056);
                    let lift = z(0.027 * (PI * t).sin());
                    vec![start, start - z(0.012), tip + lift - z(0.012), tip + lift]
                })
                .collect::<Vec<_>>();
            loft(b, Accent, &shell);
            taper(
                b,
                Main,
                n,
                &[
                    (root, 0.03),
                    (root.lerp(c, 0.55) + z(0.019), 0.018),
                    (c, 0.006),
                ],
            );
        }
        taper(
            b,
            Metal,
            n,
            &[
                (wrist, 0.042),
                (wrist + v(0.062, 0.089, 0.), 0.019),
                (wrist + v(0.115, 0.088, 0.), 0.004),
            ],
        );
    } else {
        for layer in 0..3 {
            let count = [12, 10, 8][layer];
            if b.low && layer == 2 {
                continue;
            }
            for i in 0..count {
                let t = i as f32 / (count - 1) as f32;
                let root = wrist
                    .lerp(elbow, t.min(0.5) * 2.)
                    .lerp(O, (2. * t - 1.).max(0.))
                    + z(0.036 * layer as f32);
                let tip = root.lerp(end(t), [1., 0.683, 0.432][layer] + rng.jitter(0.024));
                let d = tip - root;
                let r = 0.079 - 0.019 * t;
                let path = [
                    (root, 0.028, 0.025),
                    (root + d * 0.32 + z(0.027), r, 0.036),
                    (root + d * 0.72 + z(0.021), r * 0.86, 0.023),
                    (tip - d * 0.072, r * 0.45, 0.013),
                    (tip, 0.006, 0.004),
                ];
                let axis = Vec3::Z.cross(d).normalize();
                sweep(
                    b,
                    [Main, Metal, Accent][layer],
                    b.quality(7, 4),
                    &path,
                    axis,
                );
                if !b.low && layer == 0 {
                    taper(
                        b,
                        Metal,
                        4,
                        &[
                            (path[1].0 + z(0.032), 0.005),
                            (path[2].0 + z(0.023), 0.003),
                            (tip - d * 0.098 + z(0.012), 0.001),
                        ],
                    )
                }
            }
        }
    }
    b.warp(|p| {
        v(
            p.x * (1. - 0.59 * fold),
            p.y * (1. - 0.35 * fold) - fold * 0.78 * p.x,
            p.z + 0.12 * fold * (p.x * PI).sin(),
        )
    });
    if bat {
        ["472D45", "E8C49A", "2A2437", "923E5B"]
    } else {
        ["ECE1C7", "BF9E71", "584338", "F8F2DD"]
    }
}
