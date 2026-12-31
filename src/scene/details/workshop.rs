//! Small hand tools lie on the mounting face, cutting edge toward +Y.
use super::*;
use props::{Colors, Seed};

pub(super) fn tool(b: &mut Part, o: &mut Options) -> Res<Colors> {
    let style = choice(
        o,
        "style",
        "tongs|hammer|chisel|file|pliers|wrench|shears|saw|brush|scissors",
    )?;
    b.at(z(0.05), Quat::IDENTITY, |b| {
        match style {
            "saw" => saw(b)?,
            "hammer" | "chisel" | "file" | "brush" => handled(b, style),
            "wrench" => wrench(b),
            _ => joint(b, style),
        }
        Ok::<_, String>(())
    })?;
    Ok(["9D4B29", "9BAFC0", "414149", "E5B65E"])
}

fn handled(b: &mut Part, style: &str) {
    let hammer = style == "hammer";
    let end = if hammer { 0.39 } else { -0.068 };
    let n = b.quality(10, 5);
    b.at(O, rx(-90.), |b| {
        b.spin(
            Main,
            n,
            &[
                (0.037, -0.5),
                (0.055, -0.479),
                (0.057, -0.374),
                (0.042, end - 0.128),
                (0.046, end),
            ],
        );
        b.disc(
            if hammer { Dark } else { Accent },
            z(end - 0.069),
            0.049,
            0.066,
            n,
        );
        if !b.low {
            b.disc(Dark, z(-0.472), 0.057, 0.017, 10);
            b.disc(Accent, z(end - 0.077), 0.052, 0.013, 10);
        }
        match style {
            "hammer" => b.at(z(0.409), ry(90.), |b| {
                b.profile(
                    Dark,
                    &rect(0.16, 0.131, 0.024),
                    &[(1., -0.086), (1., 0.091), (0.74, 0.143)],
                );
                b.spin(
                    Metal,
                    n,
                    &[
                        (0.05, -0.178),
                        (0.071, -0.144),
                        (0.072, -0.101),
                        (0.048, -0.071),
                    ],
                );
                b.profile(
                    Metal,
                    &rect(0.146, 0.112, 0.02),
                    &[(0.86, 0.127), (0.86, 0.19), (0.74, 0.207)],
                );
            }),
            "brush" => {
                b.profile(
                    Metal,
                    &rect(0.234, 0.065, 0.014),
                    &[(0.41, -0.081), (1., 0.025), (1., 0.163)],
                );
                b.block(Dark, z(0.122), v(0.24, 0.069, 0.024), 0.009);
                let count = b.quality(9, 4);
                for i in 0..count {
                    let f = (i as f32 + 0.5) / count as f32 - 0.5;
                    let h = 0.337 - 0.046 * f.abs() + 0.008 * (i as f32 * 33.).sin();
                    b.at(v(0.22 * f, 0., 0.15), ry(9. * f), |b| {
                        b.profile(
                            if i % 4 == 1 { Main } else { Accent },
                            &rect(0.226 / count as f32, 0.054, 0.),
                            &[(1., 0.), (1.18, h - 0.053), (0.89, h)],
                        );
                    });
                }
            }
            _ => {
                let file = style == "file";
                b.disc(Dark, z(-0.092), 0.026, 0.153, n);
                b.profile(
                    Metal,
                    &rect(0.113, 0.036, 0.008),
                    &[
                        (0.88, 0.018),
                        (1., 0.113),
                        (1., 0.435),
                        (if file { 0.81 } else { 1. }, 0.5),
                    ],
                );
                if file {
                    for i in 0..b.quality(17, 5) {
                        let h = 0.104 + 0.327 * i as f32 / b.quality(17., 5.);
                        b.at(v(0., -0.018, h), ry(17.), |b| {
                            b.block(Dark, O, v(0.114, 0.004, 0.007), 0.)
                        });
                    }
                } else {
                    b.at(v(0., -0.018, 0.459), rx(-11.), |b| {
                        b.block(Dark, O, v(0.111, 0.015, 0.079), 0.004)
                    });
                }
            }
        }
    });
}

fn joint(b: &mut Part, style: &str) {
    let scissors = matches!(style, "scissors" | "shears");
    let pivot = if scissors {
        -0.052
    } else if style == "pliers" {
        0.246
    } else {
        0.181
    };
    for k in [-1., 1.] {
        let y = pivot;
        let depth = k * 0.014;
        let s = if scissors { Metal } else { Dark };
        let length = if scissors { -0.238 } else { -0.485 };
        let arm = [
            (v(k * 0.107, length, depth), 0.019),
            (v(k * 0.082, y - 0.131, depth), 0.017),
            (v(0., y, depth), 0.032),
            (v(-k * 0.046, y + 0.075, depth), 0.021),
        ];
        body::taper(b, s, b.quality(6, 4), &arm);
        if scissors {
            b.at(v(0.11 * k, -0.346, depth), rz(-k * 12.), |b| {
                b.scale(
                    v(
                        1.,
                        if style == "shears" && k < 0. {
                            1.56
                        } else {
                            1.24
                        },
                        1.,
                    ),
                    |b| {
                        let n = b.quality(16, 8);
                        b.plate(Main, &circle(n, 0.101), &[circle(n, 0.069)], -0.018, 0.018);
                    },
                );
            });
            let mut blade = [
                vec2(0., y - 0.027),
                vec2(0.071 * k, y + 0.094),
                vec2(0.141 * k, 0.493),
                vec2(0.088 * k, 0.403),
                vec2(-0.014 * k, y + 0.046),
            ];
            if k < 0. {
                blade.reverse()
            }
            b.plate(Metal, &blade, &[], depth - 0.012, depth + 0.012);
        } else {
            let pliers = style == "pliers";
            if pliers {
                body::taper(
                    b,
                    Main,
                    b.quality(8, 4),
                    &[
                        (v(k * 0.107, -0.496, depth), 0.032),
                        (v(k * 0.105, -0.457, depth), 0.041),
                        (v(k * 0.084, -0.127, depth), 0.035),
                        (v(k * 0.081, 0.052, depth), 0.047),
                        (v(k * 0.077, 0.081, depth), 0.033),
                    ],
                );
            }
            let jaw = if pliers {
                [
                    (0.014, 0.015),
                    (0.085, 0.067),
                    (0.079, 0.144),
                    (0.026, 0.248),
                    (0.009, 0.249),
                    (0.018, 0.141),
                    (0.041, 0.094),
                ]
            } else {
                [
                    (0.014, 0.012),
                    (0.054, 0.064),
                    (0.113, 0.218),
                    (0.066, 0.316),
                    (0.038, 0.31),
                    (0.075, 0.214),
                    (0.017, 0.096),
                ]
            };
            let mut outline = jaw.map(|(x, h)| vec2(-k * x, y + h));
            if k > 0. {
                outline.reverse()
            }
            b.plate(Metal, &outline, &[], depth - 0.023, depth + 0.023);
            if !pliers && !b.low {
                b.oval(Main, v(k * 0.105, -0.416, depth), v(0.032, 0.093, 0.031), 6);
            }
        }
    }
    let n = b.quality(10, 5);
    b.disc(Dark, v(0., pivot, -0.044), 0.056, 0.089, n);
    b.disc(Accent, v(0., pivot, 0.041), 0.034, 0.014, n);
    if !b.low {
        b.block(Dark, v(0., pivot, 0.056), v(0.048, 0.008, 0.004), 0.);
    }
}

fn saw(b: &mut Part) -> Res<()> {
    let mut edge = vec![
        vec2(-0.13, -0.248),
        vec2(0.104, -0.247),
        vec2(0.074, 0.481),
        vec2(-0.048, 0.5),
    ];
    let count = b.quality(22, 10);
    for i in 0..count {
        let t = i as f32 / count as f32;
        let p = vec2(-0.048 - 0.082 * t, 0.487 - 0.71 * t);
        edge.extend([
            p + vec2(-0.029, -0.38 / count as f32),
            p + vec2(-0.004, -0.67 / count as f32),
        ]);
    }
    b.perforate(Metal, &edge, &[], -0.009, 0.009)?;
    b.at(v(0.014, -0.338, 0.), rz(-8.), |b| {
        b.frame(Main, 0.38, 0.27, 0.062, -0.033, 0.033);
        b.block(Dark, v(0., 0.108, 0.), v(0.342, 0.065, 0.073), 0.013);
        for x in [-0.114, 0.095] {
            b.disc(Accent, v(x, 0.106, 0.033), 0.018, 0.011, 8);
        }
    });
    Ok(())
}

fn wrench(b: &mut Part) {
    b.relief(Metal, &rect(0.094, 0.662, 0.018), -0.023, 0.023, 0.882);
    b.block(Dark, z(0.023), v(0.052, 0.49, 0.006), 0.021);
    b.at(v(0., -0.392, 0.), Quat::IDENTITY, |b| {
        b.plate(
            Metal,
            &circle(b.quality(18, 9), 0.108),
            &[circle(6, 0.064)],
            -0.031,
            0.031,
        );
    });
    b.at(v(0., 0.369, 0.), rz(-16.), |b| {
        let jaw = [
            (-0.029, -0.117),
            (0.07, -0.101),
            (0.123, -0.045),
            (0.125, 0.062),
            (0.069, 0.121),
            (0.069, -0.006),
            (0., -0.045),
            (-0.069, -0.006),
            (-0.069, 0.121),
            (-0.125, 0.062),
            (-0.127, -0.04),
        ];
        b.plate(Metal, &jaw.map(|(x, y)| vec2(x, y)), &[], -0.035, 0.035);
    });
}

pub(super) fn rolls(
    b: &mut Part,
    cloth: bool,
    places: &snap::Places,
    turn: f32,
    seed: u32,
) -> Colors {
    let mut rng = Seed(seed);
    for (i, m) in places.mounts.iter().enumerate() {
        let shade = [Main, Accent, Dark][i % 3];
        let q = Quat::from_mat3(&m.frame) * rz(turn);
        let p = (m.p - places.mounts[0].p) / b.w;
        b.at(p, q, |b| {
            if cloth {
                bolt(b, shade, &mut rng);
            } else {
                spool(b, shade, &mut rng);
            }
        });
    }
    ["42797C", "C79963", "355366", "66958A"]
}

fn spool(b: &mut Part, s: Slot, rng: &mut Seed) {
    let n = b.quality(16, 9);
    b.spin(
        Metal,
        n,
        &[
            (0.472, 0.),
            (0.5, 0.031),
            (0.5, 0.106),
            (0.28, 0.122),
            (0.28, 1.19),
            (0.5, 1.216),
            (0.5, 1.303),
            (0.466, 1.33),
            (0.109, 1.33),
            (0.109, 0.),
            (0.472, 0.),
        ],
    );
    let mut yarn = vec![(0.33, 0.113)];
    let count = b.quality(13, 4);
    for i in 0..count {
        let h = 0.13 + 1.055 * i as f32 / count as f32;
        yarn.push((0.42 + rng.jitter(0.009), h));
        yarn.push((0.448 + rng.jitter(0.009), h + 0.477 / count as f32));
    }
    yarn.extend([
        (0.418, 1.195),
        (0.254, 1.195),
        (0.254, 0.118),
        (0.33, 0.113),
    ]);
    b.spin(s, n, &yarn);
    if !b.low {
        let path: Vec<_> = (0..=21)
            .map(|i| {
                let t = i as f32 / 21.;
                (
                    (Vec2::from_angle(TAU * t) * 0.447).extend(0.2 + 0.81 * t),
                    0.012,
                )
            })
            .collect();
        body::taper(b, s, 5, &path);
    }
}

fn bolt(b: &mut Part, s: Slot, rng: &mut Seed) {
    let n = b.quality(24, 12);
    let h = 4.94 + rng.jitter(0.118);
    b.spin(
        Metal,
        n,
        &[
            (0.132, 0.),
            (0.132, h + 0.058),
            (0.083, h + 0.058),
            (0.083, 0.),
            (0.132, 0.),
        ],
    );
    b.spin(
        s,
        n,
        &[
            (0.49, 0.),
            (0.5, 0.026),
            (0.5, h - 0.023),
            (0.486, h),
            (0.121, h),
            (0.121, 0.),
            (0.49, 0.),
        ],
    );
    let mut spiral = vec![];
    let steps = b.quality(74, 26);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let u = Vec2::from_angle(2. - TAU * 3. * t);
        spiral.push(((u * (0.477 - 0.337 * t)).extend(h), 0.009));
    }
    body::taper(b, s, 4, &spiral);
    b.at(v(-0.101, -0.486, h * 0.5), rz(-17.), |b| {
        b.block(s, O, v(0.416, 0.033, h - 0.025), 0.01)
    });
    if !b.low {
        b.spin(
            Metal,
            n,
            &[
                (0.503, h * 0.28),
                (0.511, h * 0.29),
                (0.511, h * 0.323),
                (0.502, h * 0.33),
                (0.487, h * 0.33),
                (0.487, h * 0.28),
                (0.503, h * 0.28),
            ],
        );
    }
}

pub(super) fn sewing(b: &mut Part) -> Colors {
    b.profile(
        Dark,
        &rect(1., 0.45, 0.046),
        &[(0.976, 0.), (1., 0.017), (1., 0.067), (0.977, 0.084)],
    );
    b.profile(
        Main,
        &rect(0.934, 0.402, 0.04),
        &[(1., 0.081), (0.987, 0.102)],
    );
    b.frame(Accent, 0.883, 0.352, 0.006, 0.101, 0.104);
    let n = b.quality(16, 8);
    let arm = [
        (0.229, 0.095, 0.131, 0.147),
        (0.229, 0.119, 0.134, 0.144),
        (0.227, 0.159, 0.095, 0.115),
        (0.221, 0.351, 0.076, 0.1),
        (0.206, 0.41, 0.073, 0.094),
        (0.159, 0.446, 0.067, 0.09),
        (0.083, 0.462, 0.06, 0.077),
        (-0.14, 0.475, 0.054, 0.067),
        (-0.241, 0.477, 0.077, 0.084),
        (-0.302, 0.478, 0.076, 0.072),
    ];
    body::sweep(
        b,
        Main,
        n,
        &arm.map(|(x, h, r, d)| (v(x, 0., h), d, r)),
        Vec3::Y,
    );
    b.at(v(-0.289, 0., 0.271), Quat::IDENTITY, |b| {
        b.spin(
            Main,
            n,
            &[
                (0.053, 0.),
                (0.082, 0.017),
                (0.079, 0.078),
                (0.093, 0.191),
                (0.089, 0.25),
                (0.061, 0.3),
                (0.042, 0.308),
            ],
        );
        b.disc(Metal, z(-0.111), 0.013, 0.118, 8);
        b.disc(Metal, z(-0.168), 0.004, 0.068, 5);
        b.block(Metal, v(0., 0., -0.165), v(0.054, 0.104, 0.009), 0.01);
        b.disc(Accent, z(0.031), 0.083, 0.012, n);
        b.disc(Metal, v(0.031, 0.033, -0.16), 0.009, 0.173, 6);
        b.at(v(0., -0.086, 0.14), rx(90.), |b| {
            b.disc(Metal, z(-0.017), 0.041, 0.051, n);
            b.disc(Accent, z(0.031), 0.03, 0.017, 8);
        });
    });
    b.block(Metal, v(-0.293, 0., 0.103), v(0.168, 0.26, 0.007), 0.014);
    b.at(v(0.262, 0., 0.423), ry(90.), |b| {
        b.disc(Metal, O, 0.035, 0.177, n);
        b.at(z(0.13), Quat::IDENTITY, |b| {
            b.spin(
                Main,
                b.quality(28, 14),
                &[
                    (0.151, -0.03),
                    (0.168, -0.023),
                    (0.168, 0.023),
                    (0.151, 0.03),
                    (0.131, 0.03),
                    (0.131, -0.03),
                    (0.151, -0.03),
                ],
            );
            for u in circle(6, 0.144) {
                b.rod(
                    Main,
                    (u * 0.18).extend(0.),
                    u.extend(0.),
                    0.011,
                    b.quality(6, 4),
                );
            }
            b.disc(Accent, z(0.044), 0.026, 0.018, 10);
        });
    });
    b.disc(Metal, v(-0.065, 0., 0.512), 0.008, 0.142, 6);
    b.disc(Dark, v(-0.065, 0., 0.541), 0.043, 0.094, n);
    for h in [0.537, 0.632] {
        b.disc(Accent, v(-0.065, 0., h), 0.052, 0.008, n);
    }
    if !b.low {
        for k in [-1., 1.] {
            let path: Vec<_> = (1..9)
                .map(|i| {
                    let (x, h, _, d) = arm[i];
                    let (a, _, c, _) = arm[i - 1];
                    let (e, _, f, _) = arm[i + 1];
                    let across = v(c - f, 0., e - a).normalize();
                    (v(x, 0.002 - d, h) + across * (0.012 * k), 0.004)
                })
                .collect();
            body::taper(b, Accent, 5, &path);
        }
        b.rod(Metal, v(-0.294, 0., 0.558), v(-0.294, 0., 0.634), 0.007, 6);
        b.rod(Accent, v(-0.294, 0., 0.625), v(-0.068, 0., 0.586), 0.002, 4);
        for u in circle(8, 0.044) {
            let p = v(0.225 + u.x, -0.103, 0.248 + u.y);
            b.at(p, ry(-u.to_angle().to_degrees()), |b| {
                b.oval(Accent, O, v(0.026, 0.011, 0.009), 5)
            });
        }
    }
    ["24212A", "9BAFC0", "793D25", "E5B65E"]
}
