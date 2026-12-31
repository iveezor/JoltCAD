//! Rounded relief. The stems rise out of the wood and return under the leaves.
use super::*;
use props::{Colors, Seed};

pub(super) fn build(
    b: &mut Part,
    o: &mut Options,
    places: &snap::Places,
    seed: u32,
    band: bool,
) -> Res<Colors> {
    let style = choice(
        o,
        "style",
        "acanthus|scroll|rosette|sunburst|lyre|knot|glyph|dentil|egg",
    )?;
    let pediment = flag(o, "pediment", false)?;
    let h = b.height(o, if pediment { 0.45 } else { 1. }, 0.08, 5.)?;
    let mut rng = Seed(seed);
    if band {
        if !places.vias.is_empty() || pediment {
            return Err("use two ends for a band or one center for a pediment".into());
        }
        let (a, c) = (&places.mounts[0], &places.mounts[1]);
        let span = (c.p - a.p) / b.w;
        let x = span.try_normalize().ok_or("give different band ends")?;
        let y = a
            .frame
            .z_axis
            .cross(x)
            .try_normalize()
            .ok_or("run the band along a surface")?;
        let q = Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)));
        let mut sample = Part::new(true, b.w);
        motif(&mut sample, style, &mut Seed(seed));
        let cost = sample
            .meshes
            .iter()
            .map(|m| m.indices.len() / 3)
            .sum::<usize>();
        let length = span.length();
        let count = (length.round() as usize).clamp(1, (b.quality(2830, 1260) / cost).max(1));
        let width = length / count as f32;
        b.at(span * 0.5, q, |b| {
            for side in [-1., 1.] {
                b.block(
                    Dark,
                    v(0., side * h * 0.445, 0.016),
                    v(length, 0.069 * h, 0.048),
                    0.019,
                );
                b.block(
                    Main,
                    v(0., side * h * 0.448, 0.052),
                    v(length, 0.037 * h, 0.043),
                    0.016,
                );
            }
            let low = b.low;
            b.low = true;
            for i in 0..count {
                b.at(
                    v((i as f32 + 0.5) * width - length * 0.5, 0., 0.),
                    Quat::IDENTITY,
                    |b| {
                        b.scale(v(width, h, 1.), |b| motif(b, style, &mut rng));
                    },
                )
            }
            b.low = low;
        });
    } else {
        b.scale(v(1., h, if pediment { 0.56 } else { 1. }), |b| {
            if pediment {
                for side in [-1., 1.] {
                    let path: Vec<_> = [
                        (0.493, -0.36),
                        (0.41, -0.35),
                        (0.31, -0.26),
                        (0.243, -0.049),
                        (0.22, 0.154),
                        (0.177, 0.267),
                        (0.116, 0.27),
                        (0.087, 0.157),
                        (0.121, 0.072),
                        (0.148, 0.134),
                    ]
                    .into_iter()
                    .map(|(x, y)| (v(side * x, y, 0.056), 0.058, 0.037))
                    .collect();
                    body::sweep(b, Main, b.quality(8, 5), &path, Vec3::Z);
                    b.oval(
                        Accent,
                        v(side * 0.134, 0.129, 0.089),
                        v(0.034, 0.063, 0.037),
                        7,
                    );
                }
                b.block(Main, v(0., -0.419, 0.043), v(1., 0.103, 0.092), 0.019);
                b.block(Dark, v(0., -0.48, 0.017), v(0.937, 0.032, 0.05), 0.012);
                b.at(z(0.042), rx(-90.), |b| {
                    b.spin(
                        Main,
                        10,
                        &[
                            (0.076, -0.22),
                            (0.018, 0.16),
                            (0.051, 0.204),
                            (0.03, 0.244),
                            (0.062, 0.331),
                            (0.009, 0.497),
                        ],
                    )
                });
                b.at(v(0., -0.142, 0.031), Quat::IDENTITY, |b| {
                    b.scale(v(0.41, 0.588, 0.86), |b| motif(b, style, &mut rng))
                });
            } else {
                motif(b, style, &mut rng)
            }
        });
    }
    Ok(["995A32", "BD8040", "57301F", "D5A35B"])
}

fn leaf(b: &mut Part, reach: f32, width: f32, bend: f32) {
    let path: Vec<_> = [
        (0., 0.028, 0.21),
        (0.33, 0.052, 0.84),
        (0.65, 0.091, 1.),
        (0.87, 0.069, 0.54),
        (1., 0.024, 0.045),
    ]
    .into_iter()
    .map(|(t, h, r)| (v(bend * t * t, t * reach, h), 0.048 * r + 0.009, width * r))
    .collect();
    body::sweep(b, Main, b.quality(7, 4), &path, Vec3::Z);
    if !b.low {
        let rib: Vec<_> = path
            .iter()
            .map(|&(p, r, _)| (p + z(r * 0.93), r * 0.229))
            .collect();
        body::taper(b, Metal, 5, &rib)
    }
}

fn motif(b: &mut Part, style: &str, rng: &mut Seed) {
    let n = b.quality(8, 5);
    let phase = rng.jitter(0.035);
    match style {
        "rosette" | "sunburst" => {
            let sun = style == "sunburst";
            let count = if sun { 14 } else { 8 };
            for i in 0..count {
                let size = if i % 2 == 0 { 0.488 } else { 0.421 + phase };
                b.at(O, rz(i as f32 * 360. / count as f32), |b| {
                    leaf(b, size, if sun { 0.047 } else { 0.109 }, phase)
                });
            }
            b.ring(Metal, 0.145, 0.022, 0.083, n * 2);
            b.oval(Accent, z(0.088), v(0.128, 0.128, 0.096), n * 2);
        }
        "acanthus" => {
            for side in [-1., 1.] {
                for i in 0..3 {
                    let f = i as f32;
                    b.at(
                        v(0., -0.405 + 0.18 * f, 0.),
                        rz(side * (69. - 18. * f)),
                        |b| leaf(b, 0.457 - f * 0.029, 0.103, side * (0.183 + phase)),
                    );
                }
            }
            b.at(v(0., -0.409, 0.031), Quat::IDENTITY, |b| {
                leaf(b, 0.87, 0.104, phase)
            });
            b.oval(Accent, v(0., -0.389, 0.071), v(0.144, 0.091, 0.064), n);
        }
        "lyre" | "scroll" => {
            let lyre = style == "lyre";
            for side in [-1., 1.] {
                let mut path = vec![
                    (v(-side * 0.091, -0.374, 0.046), 0.077),
                    (v(side * 0.134, -0.365, 0.056), 0.083),
                    (v(side * 0.283, -0.302, 0.071), 0.075),
                    (v(side * 0.372, -0.181, 0.06), 0.072),
                ];
                let steps = b.quality(23, 12);
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let a = TAU * t * 1.15 - 0.551;
                    let r = (0.21 + phase) * (1. - t * 0.86);
                    path.push((
                        v(
                            side * (0.216 + r * a.cos()),
                            0.176 + r * a.sin(),
                            0.05 + 0.044 * t,
                        ),
                        0.069 - 0.044 * t,
                    ));
                }
                body::taper(b, Main, n, &path);
                b.oval(Accent, path.last().unwrap().0, Vec3::splat(0.041), n);
                if !lyre {
                    b.at(v(0., -0.327, 0.012), rz(side * 22.), |b| {
                        leaf(b, 0.41, 0.089, side * 0.124)
                    })
                }
            }
            if lyre {
                b.rod(
                    Main,
                    v(-0.244, 0.164, 0.013),
                    v(0.244, 0.164, 0.013),
                    0.035,
                    n,
                );
                for x in -2..=2 {
                    let x = x as f32 * 0.063;
                    b.rod(Metal, v(x, -0.36, 0.065), v(x, 0.163, 0.041), 0.011, 5)
                }
            }
        }
        "knot" => {
            // A trefoil closes on itself. Alternate over and under at each crossing.
            let steps = b.quality(76, 36);
            let center = |a: f32| {
                v(
                    0.151 * (a.sin() + 2. * (2. * a).sin()),
                    0.151 * (a.cos() - 2. * (2. * a).cos()),
                    0.097 + (0.073 + phase * 0.18) * (3. * a).sin(),
                )
            };
            let rings: Vec<Vec<_>> = (0..steps)
                .map(|i| {
                    let a = TAU * i as f32 / steps as f32;
                    let p = center(a);
                    let tangent = (center(a + 0.001) - center(a - 0.001)).normalize();
                    let x = tangent.cross(Vec3::Z).normalize();
                    let y = tangent.cross(x);
                    circle(n, 1.)
                        .into_iter()
                        .map(|u| p + x * (0.056 * u.x) + y * (0.053 * u.y))
                        .collect()
                })
                .collect();
            for i in 0..steps {
                machine::band(b, Main, &rings[i], &rings[(i + 1) % steps]);
            }
        }
        "glyph" => {
            for a in [0., 180.] {
                b.at(O, rz(a), |b| {
                    body::taper(
                        b,
                        Main,
                        n,
                        &[
                            (v(-0.337, -0.358, 0.024), 0.018),
                            (v(-0.341, 0.173, 0.059), 0.063),
                            (v(0., 0.419, 0.072), 0.07),
                            (v(0.195, 0.26, 0.049), 0.036),
                        ],
                    );
                    b.rod(
                        Metal,
                        v(-0.354, -0.196, 0.059),
                        v(0.138, 0.137, 0.059),
                        0.037,
                        n,
                    );
                });
            }
            b.oval(Accent, z(0.079), Vec3::splat(0.082), n);
        }
        _ => {
            for x in [-0.32, 0., 0.32] {
                if style == "dentil" {
                    b.at(v(x, 0., 0.), Quat::IDENTITY, |b| {
                        b.profile(
                            Main,
                            &rect(0.244, 0.763, 0.026),
                            &[(0.92, 0.), (1., 0.114), (0.87, 0.162)],
                        )
                    });
                } else {
                    b.at(v(x, 0., 0.), Quat::IDENTITY, |b| {
                        b.oval(Main, z(0.037), v(0.121, 0.364, 0.124), n);
                        b.scale(v(0.139, 0.416, 0.211), |b| {
                            b.ring(Metal, 1., 0.119, 0.131, n * 2)
                        });
                    });
                }
            }
        }
    }
}
