//! Split billets, embers and flame. Heat runs along each tongue independently.
use super::*;
use props::{Colors, Seed};

pub(super) fn heat(s: &mut Scene) -> Res<String> {
    let name = "kit_incandescent";
    if !s.materials.contains_key(name) {
        let stops = [
            v(255., 248., 167.),
            v(255., 198., 28.),
            v(254., 128., 4.),
            v(235., 65., 0.),
            v(143., 23., 0.),
            v(40., 15., 12.),
        ];
        let mut rgb = Vec::new();
        for i in 0..64 {
            let t = (i as f32 - 1.).clamp(0., 61.) * 5. / 61.;
            let j = (t as usize).min(4);
            let c = stops[j].lerp(stops[j + 1], t - j as f32);
            for _ in 0..4 {
                rgb.extend(c.to_array().map(|x| x.round() as u8));
            }
        }
        let map = Arc::new(crate::Texture {
            width: 4,
            height: 64,
            rgb,
        });
        let mat = Material {
            name: Some(Arc::from(name)),
            texture: Some(map.clone()),
            color: [0.35; 3],
            finish: Some(Arc::new(crate::Finish {
                emission: [1.; 3],
                strength: 1.74,
                emitter: Some(map),
                ..Default::default()
            })),
            ..Default::default()
        };
        Arc::make_mut(&mut s.materials).insert(name.into(), mat);
    }
    Ok(name.into())
}

fn glow(b: &mut Part, range: [f32; 2], draw: impl FnOnce(&mut Part)) {
    let first = b.meshes[Accent as usize].positions.len();
    draw(b);
    ramp(&mut b.meshes[Accent as usize], first, range);
}

fn embers(b: &mut Part, rng: &mut Seed) {
    b.scale(v(0.465, 0.352, 0.052), |b| {
        b.spin(
            Dark,
            b.quality(12, 7),
            &[(0.81, 0.), (1., 0.42), (0.72, 1.)],
        )
    });
    let count = b.quality(18, 11);
    for i in 0..count {
        let a = i as f32 * 2.4;
        let t = ((i as f32 + 0.4) / count as f32).sqrt();
        let r = (0.103 + rng.jitter(0.042)) * (1.1 - 0.44 * t);
        let p = v(a.cos() * t * 0.44, a.sin() * t * 0.356, r * 0.61);
        let red = 0.49 + rng.jitter(0.107);
        glow(b, [red, 0.89 + rng.jitter(0.078)], |b| {
            b.at(p, rz(rng.jitter(180.)), |b| {
                b.scale(v(r, r * 0.92, r * 0.78), |b| {
                    b.spin(
                        Accent,
                        b.quality(5, 4),
                        &[(0.67, -0.82), (1., 0.), (0.55, 0.72)],
                    )
                });
            });
        });
    }
}

pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, seed: u32) -> Res<Colors> {
    let rng = &mut Seed(seed);
    if kind == "logs" {
        let rows = o.count("rows", 1, 4)?.unwrap_or(2);
        let r = 0.49 / rows as f32;
        for row in 0..rows {
            for col in 0..rows - row {
                let x = (2 * col + row + 1) as f32 * r - 0.49;
                let p = v(x, rng.jitter(0.044), r * (0.98 + 1.69 * row as f32));
                b.at(
                    p,
                    rz(rng.jitter(3.)) * rx(90.) * rz(rng.jitter(180.)),
                    |b| {
                        let n = [16, 14, 8, 8][rows - 1];
                        let length = 0.94 + rng.jitter(0.078);
                        billet(b, rng, n, r, length, false)
                    },
                );
            }
        }
        return Ok(["E5AB66", "AE6837", "533228", "815039"]);
    }
    let style = choice(o, "style", "hearth|campfire|torch|brazier|candle")?;
    let small = matches!(style, "torch" | "candle");
    let logs = o.count("logs", 0, 6)?.unwrap_or(match style {
        "candle" | "torch" => 0,
        "brazier" => 2,
        "campfire" => 4,
        _ => 3,
    });
    let n = o.count("n", 1, 12)?.unwrap_or(match style {
        "candle" => 1,
        "torch" => 4,
        _ => b.quality(7, 4),
    });
    if !small {
        embers(b, rng);
    }
    // Keep every requested flame. Spend the remaining budget on the
    // front billets first, then simplify bark on the less visible ones.
    let coal_cost = if small { 0 } else { 536 };
    let flame_cost = 108 * n + 56 * (n.div_ceil(2) + n.div_ceil(3));
    let available = 3000usize.saturating_sub(coal_cost + flame_cost + 100 * logs);
    let detailed = available / (296 - 100);
    for i in 0..logs {
        let camp = style == "campfire";
        let a = 360. * i as f32 / logs as f32;
        let (p, q) = if camp {
            (rz(a) * v(0.21, 0., 0.255), rz(a) * ry(-44.))
        } else {
            let y = if i % 2 == 0 { -0.163 } else { 0.163 };
            (
                v(
                    rng.jitter(0.04),
                    if i + 1 == logs && i % 2 == 0 && i > 0 {
                        0.
                    } else {
                        y
                    },
                    0.136 + 0.132 * (i / 2) as f32,
                ),
                rz(if i < 2 {
                    rng.jitter(14.)
                } else {
                    54. + rng.jitter(24.)
                }) * ry(90. + rng.jitter(7.)),
            )
        };
        let low = b.low;
        b.low |= i >= detailed;
        b.at(p, q, |b| {
            billet(b, rng, 8, 0.091, if camp { 0.61 } else { 0.79 }, true)
        });
        b.low = low;
    }
    let (width, height) = match style {
        "torch" => (0.72, 1.82),
        "candle" => (0.62, 1.68),
        "brazier" => (0.94, 0.57),
        "campfire" => (1., 0.99),
        _ => (1., 0.81),
    };
    b.scale(v(width, width, height), |b| {
        for i in 0..n {
            let a = i as f32 * 2.4;
            let t = (i as f32 / n as f32).sqrt();
            let p = v(
                a.cos() * t * 0.33,
                a.sin() * t * 0.315,
                if small { 0. } else { 0.08 },
            );
            let h = (1. - 0.54 * t) * (1. + rng.jitter(0.19));
            let r = if n == 1 {
                0.46
            } else {
                (0.186 + rng.jitter(0.048)) * (1. - 0.26 * t)
            };
            let turn = if n == 1 { 0. } else { rng.jitter(28.) };
            b.at(p, rz(turn), |b| {
                let lean = if n == 1 {
                    0.08
                } else {
                    -p.x * 0.42 + rng.jitter(0.117)
                };
                let bend = rng.jitter(0.48) + if i % 2 == 0 { 0.78 } else { -0.78 };
                tongue(b, r, h, lean, bend, Flame::Outer);
                if !b.low && i % 3 == 0 && n > 1 {
                    b.at(v(r * bend * 0.66, -r * 0.14, h * 0.31), rz(41.), |b| {
                        tongue(
                            b,
                            r * 0.51,
                            h * 0.55,
                            lean * 0.5 + r * bend,
                            -bend,
                            Flame::Wisp,
                        )
                    });
                }
                if i % 2 == 0 {
                    b.at(v(0., -0.61 * r, 0.013), rz(-9.), |b| {
                        tongue(b, r * 0.65, h * 0.62, lean * 0.62, bend, Flame::Core)
                    });
                }
            });
        }
    });
    Ok(["50403A", "A29588", "2C1F1D", "FF7818"])
}

pub(super) enum Flame {
    Outer,
    Core,
    Wisp,
}

pub(super) fn tongue(b: &mut Part, r: f32, h: f32, lean: f32, bend: f32, flame: Flame) {
    let (n, range) = match flame {
        Flame::Outer => (7, [0.095, 0.79]),
        Flame::Core => (5, [0.01, 0.37]),
        Flame::Wisp => (5, [0.29, 0.78]),
    };
    let shape: &[(f32, f32)] = &[
        (0., 0.47),
        (0.098, 0.85),
        (0.23, 1.),
        (0.39, 0.84),
        (0.56, 0.48),
        (0.705, 0.39),
        (0.843, 0.21),
        (1., 0.024),
    ];
    let rings = shape
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            if b.low {
                matches!(i, 0 | 2 | 4 | 5 | 7)
            } else {
                n == 7 || !matches!(i, 1 | 6)
            }
        })
        .map(|(_, &(t, f))| {
            let p = v(
                lean * t + bend * r * (8.6 * t).sin() * (0.19 + 0.28 * t),
                r * (0.22 * (5. * t).sin() + bend * t * t * 0.36),
                h * t,
            );
            circle(b.quality(n, 4), r * f)
                .into_iter()
                .map(|u| p + rz(76. * bend * t) * v(u.x, u.y * 0.69, 0.))
                .collect()
        })
        .collect::<Vec<_>>();
    let first = b.meshes[Accent as usize].positions.len();
    glow(b, range, |b| machine::loft(b, Accent, &rings));
    // Heat winds around the shell, exposing hot seams as the tip curls.
    let sides = rings[0].len();
    let uv = &mut b.meshes[Accent as usize].uvs[first..];
    for (i, quad) in uv
        .as_chunks_mut::<6>()
        .0
        .iter_mut()
        .take((rings.len() - 1) * sides)
        .enumerate()
    {
        for (coord, j) in quad.iter_mut().zip([0, 1, 1, 0, 1, 0]) {
            let a = TAU * ((i + j) % sides) as f32 / sides as f32;
            coord[1] += (coord[1] * 0.77).min(0.116) * (2. * a + 0.52).sin();
        }
    }
}

fn end_grain(b: &mut Part, rng: &mut Seed, n: usize, r: f32) {
    let heart = v(rng.jitter(0.094), rng.jitter(0.088), 0.) * r;
    let end = circle(n, 1.)
        .into_iter()
        .map(|u| u * (0.79 + rng.jitter(0.039)))
        .collect::<Vec<_>>();
    b.profile(Main, &end, &[(r, -0.005), (r * 0.96, 0.006)]);
    let rings = if b.low || r < 0.14 { 1 } else { 1 + n / 7 };
    b.at(heart, Quat::IDENTITY, |b| {
        for j in 0..rings {
            let radius = r * (0.19 + 0.2 * j as f32 + rng.jitter(0.037));
            let seam = circle(if n > 8 { 10 } else { 6 }, 1.)
                .into_iter()
                .map(|u| vec2(u.x, u.y * 0.91) * (1. + rng.jitter(0.076)))
                .collect::<Vec<_>>();
            let t = 0.019 * r;
            b.profile(
                Metal,
                &seam,
                &[
                    (radius - t, 0.006),
                    (radius, 0.004),
                    (radius + t, 0.006),
                    (radius, 0.007),
                    (radius - t, 0.006),
                ],
            );
        }
    });
    if !b.low && r > 0.14 {
        for a in [rng.jitter(50.), 170. + rng.jitter(48.)] {
            b.at(O, rz(a), |b| {
                let split = [
                    vec2(0.26, 0.04),
                    vec2(0.79, -0.04),
                    vec2(0.81, 0.028),
                    vec2(0.59, 0.012),
                ]
                .map(|p| p * r);
                b.plate(Dark, &split, &[], 0.003, 0.008)
            })
        }
    }
}

fn billet(b: &mut Part, rng: &mut Seed, sides: usize, r: f32, len: f32, burnt: bool) {
    let n = b.quality(sides, 6);
    let rough = 0.84 / n as f32;
    let outline: Vec<_> = circle(n, r)
        .into_iter()
        .map(|p| vec2(p.x, p.y.min(if burnt { 0.53 * r } else { r })) * (1. + rng.jitter(rough)))
        .collect();
    let l = len * 0.5;
    if b.low {
        b.plate(Dark, &outline, &[], -l, l);
    } else {
        b.profile(
            Dark,
            &outline,
            &[(0.92, -l), (1., -l * 0.93), (0.988, l * 0.95), (0.9, l)],
        );
    }
    for side in [-1., 1.] {
        b.at(z(side * l), rx(if side < 0. { 180. } else { 0. }), |b| {
            if burnt {
                b.disc(Main, v(0., -side * r * 0.16, -0.003), 0.62 * r, 0.006, n);
            } else {
                end_grain(b, rng, n, r);
            }
        });
    }
    let streaks = if burnt {
        b.quality(5, 2)
    } else {
        if r > 0.19 {
            b.quality(6, 1)
        } else if r > 0.14 {
            b.quality(3, 1)
        } else {
            b.quality(2, 1)
        }
    };
    for k in 0..streaks {
        let i = k * n / streaks;
        let p = outline[i];
        let d = outline[(i + 1) % n] - p;
        let mut path = vec![];
        let start = rng.jitter(0.21) - 0.716;
        let end = 0.71 + rng.jitter(0.21);
        for j in 0..b.quality(5, 3) {
            let t = j as f32 / (b.quality(5, 3) - 1) as f32;
            let xy = p + d * (0.5 + rng.jitter(if burnt { 0.41 } else { 0.24 }));
            path.push((
                (xy * 0.992).extend(l * (start + (end - start) * t)),
                r * if j == 0 || j == b.quality(4, 2) {
                    0.019
                } else {
                    0.074 + rng.jitter(0.042)
                },
            ));
        }
        if burnt && k % 2 == 0 {
            glow(b, [0.36, 0.74], |b| body::taper(b, Accent, 4, &path));
        } else if burnt {
            body::taper(b, Metal, 4, &path)
        } else {
            let ridge = path
                .into_iter()
                .map(|(p, r)| (p, r * 1.84, r * 0.65))
                .collect::<Vec<_>>();
            body::sweep(b, Accent, 4, &ridge, d.extend(0.).normalize());
        }
    }
}
