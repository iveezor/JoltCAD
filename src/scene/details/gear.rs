//! Worn and held equipment, in nominal widths. Hand weapons share a grip.
use super::*;
use body::{sections, sweep, taper};
use machine::loft;
use props::{Colors, Seed};

const STEEL: Colors = ["9BAFC0", "E5B65E", "263041", "A52C3C"];
const LEATHER: Colors = ["8F4A2C", "CC9440", "452535", "D28648"];
const WOOD: Colors = ["885235", "9BAFC0", "382536", "E5B65E"];
const CLOTH: Colors = ["373869", "E5B65E", "1C213D", "A9464F"];

pub(super) fn upright(kind: &str) -> bool {
    matches!(
        kind,
        "helmet"
            | "crown"
            | "hat"
            | "boot"
            | "belt"
            | "sword"
            | "axe"
            | "hammer"
            | "spear"
            | "staff"
            | "bow"
            | "quiver"
            | "potion"
            | "scarf"
            | "pauldron"
    )
}
pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, seed: u32) -> Res<Colors> {
    let rng = &mut Seed(seed);
    Ok(match kind {
        "helmet" => helmet(b, choice(o, "style", "knight|viking|roman|space")?),
        "hat" => hat(b, choice(o, "style", "wizard|straw|top|cowboy|cap")?, rng),
        "crown" => crown(b),
        "boot" => boot(b, choice(o, "style", "leather|armor|sneaker")?),
        "belt" => belt(b, flag(o, "pouch", false)?, rng)?,
        "pouch" => {
            pouch(b);
            LEATHER
        }
        "backpack" => backpack(b),
        "quiver" => quiver(b, rng),
        "scarf" => scarf(b),
        "pauldron" => pauldron(b),
        "sword" => sword(b, choice(o, "style", "long|short|katana|sabre")?),
        "staff" => staff(b, choice(o, "style", "gem|gnarled")? == "gem", rng),
        "axe" | "spear" | "hammer" | "bow" => weapon(b, kind),
        "shield" => shield(b, choice(o, "style", "round|kite|heater")?),
        "potion" => potion(b),
        "gem" => gem(b, choice(o, "style", "round|emerald|heart|crystal")?),
        "key" => key(b),
        "coin" => coin(b),
        _ => unreachable!(),
    })
}
fn stud(b: &mut Part, s: Slot, p: Vec3, r: f32) {
    b.at(p, Quat::IDENTITY, |b| {
        b.spin(
            s,
            b.quality(6, 4),
            &[(r, -0.32 * r), (r, 0.21 * r), (0.66 * r, 0.58 * r)],
        )
    })
}
fn band(b: &mut Part, s: Slot, r: f32, lo: f32, h: f32, n: usize) {
    let t = (h * 0.22).min(r * 0.08);
    if b.low {
        b.disc(s, z(lo), r, h, n)
    } else {
        b.spin(
            s,
            n,
            &[(r - t, lo), (r, lo + t), (r, lo + h - t), (r - t, lo + h)],
        )
    }
}
fn badge(b: &mut Part, s: Slot, r: f32) {
    b.scale(v(0.81, 1., 1.), |b| {
        b.spin(
            s,
            6,
            &[(r, -r * 0.37), (r, r * 0.112), (r * 0.56, r * 0.46)],
        )
    });
}
fn helmet(b: &mut Part, style: &str) -> Colors {
    let n = b.quality(22, 11);
    let space = style == "space";
    let knight = style == "knight";
    b.scale(v(1., 1.106, 1.), |b| {
        b.spin(
            Main,
            n,
            &[
                (0.466, 0.005),
                (0.499, 0.059),
                (0.498, 0.225),
                (0.463, 0.37),
                (0.367, 0.498),
                (0.201, 0.579),
                (0.076, 0.604),
                (0.061, 0.556),
                (0.315, 0.46),
                (0.423, 0.323),
                (0.445, 0.191),
                (0.436, 0.005),
                (0.466, 0.005),
            ],
        );
        b.ring(Metal, 0.49, 0.027, 0.076, n);
        if !knight && style != "roman" {
            stud(b, Main, z(0.588), 0.101);
        }
        if !b.low {
            for i in 0..10 {
                b.at(O, rz(i as f32 * 36. + 18.), |b| {
                    b.at(v(0., -0.493, 0.149), rx(90.), |b| stud(b, Metal, O, 0.021))
                });
            }
        }
    });
    if knight || space {
        if space {
            b.oval(Dark, v(0., -0.129, -0.088), v(0.458, 0.519, 0.45), n);
        } else {
            sections(
                b,
                Dark,
                n,
                &[
                    (v(0., -0.056, -0.457), 0.366, 0.442),
                    (v(0., -0.057, -0.25), 0.43, 0.487),
                    (v(0., -0.074, 0.069), 0.48, 0.522),
                    (z(0.24), 0.418, 0.463),
                ],
            );
        }
        for k in [-1., 1.] {
            b.at(v(k * 0.448, -0.064, 0.012), ry(k * 90.), |b| {
                band(b, Main, 0.151, -0.066, 0.134, b.quality(12, 7));
                stud(b, Metal, z(0.071), 0.094);
                if !b.low {
                    b.disc(Accent, z(0.112), 0.049, 0.024, 8)
                }
            });
        }
        if space {
            b.scale(v(1., 1.116, 1.), |b| {
                band(b, Dark, 0.413, -0.552, 0.124, n);
                b.ring(Main, 0.42, 0.048, -0.448, n)
            });
            b.at(v(0., -0.161, -0.071), rx(90.), |b| {
                b.scale(v(1., 0.855, 1.), |b| b.ring(Metal, 0.431, 0.041, 0.221, n));
                if !b.low {
                    for k in [-1., 1.] {
                        b.block(
                            Accent,
                            v(k * 0.196, -0.29, 0.359),
                            v(0.126, 0.046, 0.041),
                            0.015,
                        );
                    }
                    b.at(v(-0.181, 0.118, 0.464), rz(-32.) * ry(-21.), |b| {
                        b.oval(Main, O, v(0.107, 0.035, 0.019), 9)
                    });
                }
            });
            return ["CFDDE5", "A67436", "193751", "EF7C39"];
        }
        // Short vertical strips keep the two plates convex across the
        // cheeks. Slit inlays and the brass ridge follow the same curve.
        let start = b.meshes.each_ref().map(|m| m.positions.len());
        for top in [false, true] {
            let m = b.quality(12, 6);
            let strips = (0..=m)
                .map(|i| {
                    let u = 2. * i as f32 / m as f32 - 1.;
                    let x = u * 0.548;
                    let (lo, hi) = if top {
                        (0.025 + 0.038 * u.abs(), 0.219 - 0.128 * u * u)
                    } else {
                        (-0.459 + 0.338 * u.powi(4), -0.077 + 0.043 * u.abs())
                    };
                    let front = if top { -0.697 } else { -0.709 };
                    vec![
                        v(x, front + 0.016, lo),
                        v(x, front + 0.136, lo),
                        v(x, front + 0.136, hi),
                        v(x, front + 0.016, hi),
                        v(x, front, hi - 0.012),
                        v(x, front, lo + 0.012),
                    ]
                })
                .collect::<Vec<_>>();
            loft(b, Main, &strips);
        }
        b.at(O, rx(90.), |b| {
            for k in [-1., 1.] {
                for i in 0..4 {
                    let x = k * (0.094 + 0.086 * i as f32);
                    b.at(
                        v(x, -0.244 + 0.013 * i as f32, 0.701),
                        rz(-k * (8. + i as f32 * 3.)),
                        |b| b.block(Dark, O, v(0.036, 0.193 - 0.029 * i as f32, 0.034), 0.016),
                    );
                }
            }
            b.profile(
                Metal,
                &[
                    vec2(0., -0.474),
                    vec2(0.034, -0.28),
                    vec2(0.045, 0.179),
                    vec2(0., 0.246),
                    vec2(-0.045, 0.179),
                    vec2(-0.034, -0.28),
                ],
                &[(1., 0.614), (1., 0.734), (0.6, 0.759)],
            );
        });
        // Only the front plates bend, leaving the dome and hinge pins round.
        for (mesh, i) in b.meshes.iter_mut().zip(start) {
            for [x, y, _] in &mut mesh.positions[i..] {
                *y += 0.878 * x.powi(2) + 0.13 * x.abs();
                *x *= 0.887;
            }
        }
        b.scale(v(1., 1.17, 1.), |b| b.ring(Metal, 0.39, 0.034, -0.454, n));
        b.at(z(0.55), Quat::IDENTITY, |b| {
            band(b, Metal, 0.112, -0.018, 0.13, 10);
            sweep(
                b,
                Accent,
                b.quality(10, 5),
                &[
                    (z(0.091), 0.066, 0.058),
                    (v(0., 0.048, 0.241), 0.104, 0.125),
                    (v(0., 0.263, 0.303), 0.122, 0.169),
                    (v(0., 0.561, 0.225), 0.099, 0.139),
                    (v(0., 0.77, -0.054), 0.074, 0.116),
                    (v(0., 0.896, -0.341), 0.021, 0.019),
                ],
                Vec3::X,
            );
        });
    } else if style == "viking" {
        for k in [-1., 1.] {
            b.at(v(k * 0.405, 0., 0.25), ry(k * 67.), |b| {
                band(b, Metal, 0.196, -0.052, 0.18, 12);
                taper(
                    b,
                    Accent,
                    b.quality(12, 7),
                    &[
                        (z(0.081), 0.164),
                        (z(0.247), 0.142),
                        (v(-k * 0.057, 0., 0.407), 0.095),
                        (v(-k * 0.189, 0., 0.519), 0.061),
                        (v(-k * 0.38, 0., 0.534), 0.008),
                    ],
                );
            });
        }
        b.at(v(0., -0.531, 0.018), rx(90.), |b| {
            b.relief(
                Metal,
                &[
                    vec2(-0.094, -0.376),
                    vec2(0.094, -0.376),
                    vec2(0.057, -0.097),
                    vec2(0.096, 0.134),
                    vec2(0., 0.235),
                    vec2(-0.096, 0.134),
                    vec2(-0.057, -0.097),
                ],
                -0.072,
                0.067,
                0.79,
            );
            stud(b, Dark, z(0.068), 0.031);
        });
        return ["535260", "CC9440", "342323", "F5D7A4"];
    } else {
        for k in [-1., 1.] {
            b.at(v(k * 0.374, -0.187, 0.), rz(48. * k) * rx(90.), |b| {
                let shape = [
                    vec2(-0.115, -0.21),
                    vec2(-0.081, -0.414),
                    vec2(0.119, -0.361),
                    vec2(0.188, 0.061),
                    vec2(-0.139, 0.097),
                ];
                b.relief(Metal, &shape, -0.051, 0.043, 0.937);
                stud(b, Dark, v(0., -0.286, 0.036), 0.027)
            })
        }
        b.at(z(0.323), ry(90.), |b| {
            let mut fan = vec![];
            for i in 0..=12 {
                let a = (i as f32 / 12. - 0.5) * 2.77;
                fan.push(vec2(-a.cos(), a.sin()) * 0.798);
            }
            for i in (0..=12).rev() {
                let a = (i as f32 / 12. - 0.5) * 2.77;
                fan.push(vec2(-a.cos(), a.sin()) * 0.367);
            }
            fan.reverse();
            b.relief(Accent, &fan, -0.085, 0.085, 0.97);
            b.disc(Metal, z(-0.051), 0.36, 0.102, n);
        });
        return ["CC9440", "E5B65E", "51292A", "AC2332"];
    }
    STEEL
}
fn crown(b: &mut Part) -> Colors {
    let n = b.quality(32, 16);
    let ring = |r: f32, h: f32, amp: f32| {
        circle(n, r)
            .iter()
            .enumerate()
            .map(|(i, a)| a.extend(h + amp * (if i % (n / 8) == 0 { 1. } else { 0. })))
            .collect::<Vec<_>>()
    };
    let mut layers = vec![
        ring(0.435, 0., 0.),
        ring(0.468, 0.062, 0.),
        ring(0.484, 0.217, 0.),
        ring(0.516, 0.252, 0.291),
        ring(0.483, 0.242, 0.291),
        ring(0.411, 0.026, 0.),
    ];
    layers.push(layers[0].clone());
    for p in layers.windows(2) {
        super::machine::band(b, Main, &p[0], &p[1]);
    }
    b.ring(Metal, 0.461, 0.026, 0.041, n);
    for i in 0..8 {
        b.at(O, rz(i as f32 * 45.), |b| {
            b.at(v(0., -0.489, 0.19), rx(90.), |b| {
                badge(b, if i % 2 == 0 { Accent } else { Dark }, 0.079)
            });
            if !b.low {
                b.oval(Metal, v(0., -0.5, 0.53), Vec3::splat(0.041), 6)
            }
        });
    }
    ["CC9440", "E5B65E", "286765", "AC213B"]
}
fn hat_trim(b: &mut Part, r: f32, style: &str) {
    if matches!(style, "wizard" | "cowboy") {
        b.at(v(0., -r - 0.009, 0.086), rx(90.), |b| {
            b.frame(Metal, 0.143, 0.105, 0.018, -0.016, 0.021);
            b.rod(Metal, v(-0.061, 0., 0.019), v(0.021, 0., 0.026), 0.008, 6);
        });
        for angle in [-73., -41., 41., 73.] {
            b.at(O, rz(angle), |b| {
                b.oval(
                    Metal,
                    v(0., -r - 0.005, 0.084),
                    v(0.019, 0.011, 0.021),
                    b.quality(7, 4),
                )
            })
        }
    } else {
        b.at(O, rz(48.), |b| {
            let straw = style == "straw";
            let color = if straw { Accent } else { Dark };
            let center = v(0., -r - 0.013, 0.086);
            for sign in [-1., 1.] {
                sweep(
                    b,
                    color,
                    b.quality(10, 5),
                    &[
                        (center, 0.014, 0.017),
                        (center + v(sign * 0.105, 0.004, 0.008), 0.069, 0.029),
                        (center + v(sign * 0.126, 0.01, 0.009), 0.047, 0.008),
                    ],
                    Vec3::Z,
                );
            }
            b.block(color, center, v(0.052, 0.073, 0.081), 0.014);
            if !straw {
                let root = center + v(0., 0.018, 0.018);
                let tip = root + v(0.237, -0.014, 0.411);
                sweep(
                    b,
                    Accent,
                    b.quality(9, 5),
                    &[
                        (root, 0.011, 0.01),
                        (root + v(0.044, -0.016, 0.134), 0.056, 0.016),
                        (root + v(0.08, -0.018, 0.223), 0.078, 0.019),
                        (root + v(0.12, -0.019, 0.292), 0.071, 0.015),
                        (root + v(0.167, -0.019, 0.354), 0.04, 0.01),
                        (tip, 0.006, 0.004),
                    ],
                    Vec3::X,
                );
                taper(
                    b,
                    Metal,
                    5,
                    &[
                        (root, 0.007),
                        (root + v(0.044, -0.032, 0.134), 0.006),
                        (root + v(0.08, -0.037, 0.223), 0.005),
                        (root + v(0.137, -0.032, 0.317), 0.004),
                        (tip, 0.002),
                    ],
                );
            }
        })
    }
}

fn cap_seams(b: &mut Part, r: f32) {
    stud(b, Accent, z(0.513), 0.046);
    if !b.low {
        for j in 0..6 {
            b.at(O, rz(j as f32 * 60. + 30.), |b| {
                taper(
                    b,
                    Dark,
                    4,
                    &[
                        (v(0., -r, 0.064), 0.006),
                        (v(0., -r * 0.925, 0.255), 0.007),
                        (v(0., -r * 0.668, 0.409), 0.006),
                        (v(0., -r * 0.331, 0.494), 0.006),
                        (z(0.521), 0.005),
                    ],
                );
                b.at(v(0.087, -0.337, 0.357), rx(53.), |b| {
                    b.ring(Accent, 0.019, 0.006, 0., 9)
                });
            });
        }
    }
    b.at(v(0., -0.438, 0.218), rx(73.), |b| badge(b, Metal, 0.104));
}

fn hat(b: &mut Part, style: &str, rng: &mut Seed) -> Colors {
    let n = b.quality(24, 12);
    let cap = style == "cap";
    let straw = style == "straw";
    let cowboy = style == "cowboy";
    let wizard = style == "wizard";
    let r = if cap {
        0.457
    } else if style == "top" {
        0.37
    } else {
        0.277
    };
    let brim = if cap { 0.433 } else { 0.5 };
    let pitch = rng.jitter(0.085);
    let rake = rng.jitter(0.047);
    b.scale(v(1., 1.117, 1.), |b| {
        if cap {
            b.at(v(0., -0.353, 0.), Quat::IDENTITY, |b| {
                b.scale(v(1., 0.731, 1.), |b| band(b, Main, brim, -0.018, 0.044, n))
            })
        } else {
            b.spin(
                Main,
                n,
                &[
                    (r * 0.8, -0.016),
                    (brim - 0.014, -0.013),
                    (brim, 0.002),
                    (brim - 0.017, 0.023),
                    (r * 0.79, 0.031),
                    (r * 0.8, -0.016),
                ],
            );
            if !b.low {
                b.ring(
                    if straw { Metal } else { Dark },
                    brim - 0.011,
                    0.009,
                    0.009,
                    n,
                )
            }
        }
        if wizard {
            let tilt = rng.jitter(0.04);
            sweep(
                b,
                Main,
                n,
                &[
                    (O, r, r),
                    (z(0.12), 0.25, 0.25),
                    (v(-0.021, 0., 0.158), 0.248, 0.243),
                    (v(-0.012, 0., 0.191), 0.215, 0.217),
                    (v(-0.033, 0., 0.218), 0.226, 0.222),
                    (v(-0.039, 0., 0.32), 0.183, 0.18),
                    (v(-0.066, 0.018, 0.44), 0.158, 0.15),
                    (v(-0.045, 0.026, 0.472), 0.137, 0.126),
                    (v(-0.062, 0.031, 0.51), 0.136, 0.131),
                    (v(0.028, 0.056, 0.675), 0.083, 0.089),
                    (v(0.168, 0.082, 0.744), 0.052, 0.048),
                    (v(0.292, 0.1, 0.609 + tilt), 0.014, 0.012),
                ],
                Vec3::Y,
            );
        } else if cap || straw {
            b.spin(
                Main,
                n,
                &[
                    (r * 0.945, 0.011),
                    (r, 0.067),
                    (r * 0.923, r * 0.559),
                    (r * 0.667, r * 0.896),
                    (r * 0.33, r * 1.081),
                    (r * 0.094, r * 1.133),
                ],
            );
            if cap {
                cap_seams(b, r);
            } else if !b.low {
                for t in [0.34, 0.392, 0.446] {
                    b.ring(Metal, t, 0.005, 0.03, 24)
                }
            }
        } else if cowboy {
            b.spin(
                Main,
                n,
                &[
                    (r, 0.011),
                    (r * 0.967, 0.13),
                    (r * 0.86, 0.295),
                    (r * 0.82, 0.352),
                    (r * 0.71, 0.375),
                    (r * 0.52, 0.341),
                    (r * 0.27, 0.281),
                ],
            );
        } else {
            b.spin(
                Main,
                n,
                &[
                    (r, 0.011),
                    (r * 0.962, 0.134),
                    (r * 0.937, 0.299),
                    (r * 1.036, 0.542),
                    (r * 1.051, 0.579),
                    (r, 0.602),
                    (r * 0.874, 0.589),
                ],
            );
        }
        if !cap {
            b.spin(
                if straw { Accent } else { Dark },
                n,
                &[(r + 0.009, 0.036), (r + 0.003, 0.072), (r - 0.003, 0.132)],
            );
            hat_trim(b, r, style);
        }
    });
    b.warp(|p| {
        let lift = if cowboy {
            0.168 * (p.x.abs() * 2.).powi(4) - 0.13 * p.y * p.y
        } else if wizard || straw {
            (0.082 * (8. * p.x + 4. * p.y + pitch * 8.).sin() + rake) * p.truncate().length()
        } else if cap {
            -0.24 * p.x * p.x
        } else {
            0.
        };
        let pinch = if cowboy {
            0.26 * ((p.z - 0.16) * 5.).clamp(0., 1.) * (-((p.y + 0.133) * 13.).powi(2)).exp()
        } else {
            0.
        };
        v(
            p.x * (1. - pinch) + p.z * rake,
            p.y,
            p.z + lift + pitch * p.x,
        )
    });
    match style {
        "wizard" => CLOTH,
        "cap" => ["B62B34", "FFF0C9", "222738", "25344D"],
        "straw" => ["ECC279", "C18C4B", "88522F", "A14632"],
        "cowboy" => LEATHER,
        _ => ["363141", "CC9440", "902740", "E4C88A"],
    }
}

fn leather(b: &mut Part) -> Colors {
    let n = b.quality(16, 10);
    let sole: Vec<_> = circle(n, 1.)
        .into_iter()
        .map(|p| {
            let y = p.y.signum() * p.y.abs().powf(0.82);
            vec2(
                0.51 * p.x.signum() * p.x.abs().powf(0.78) * (1. - 0.22 * (y + 0.3).max(0.)),
                1.14 * y,
            )
        })
        .collect();
    b.at(v(0., -0.491, 0.), Quat::IDENTITY, |b| {
        b.profile(
            Dark,
            &sole,
            &[(0.958, 0.063), (1., 0.087), (1., 0.178), (0.97, 0.201)],
        );
        b.profile(
            Main,
            &sole,
            &[(1.005, 0.161), (1.012, 0.198), (0.978, 0.222)],
        );
        if !b.low {
            for i in 0..n {
                let a = sole[i] * 1.011;
                let c = sole[(i + 1) % n] * 1.011;
                b.rod(
                    Accent,
                    a.lerp(c, 0.23).extend(0.185),
                    a.lerp(c, 0.77).extend(0.185),
                    0.009,
                    4,
                );
            }
        }
    });
    b.block(Dark, v(0., 0.213, 0.045), v(0.673, 0.681, 0.09), 0.133);
    b.at(v(0., -0.974, 0.), Quat::IDENTITY, |b| {
        b.scale(v(1., 1.33, 1.), |b| b.disc(Dark, O, 0.46, 0.087, n));
    });
    let mut sections = vec![];
    for (y, h, w, d) in [
        (-0.49, 0.199_f32, 0.49, 1.106),
        (-0.49, 0.339, 0.478, 1.086),
        (-0.436, 0.496, 0.451, 1.01),
        (-0.322, 0.613, 0.417, 0.825),
        (-0.136, 0.746, 0.396, 0.641),
        (-0.051, 0.911, 0.373, 0.52),
        (-0.035, 0.975, 0.402, 0.516),
        (-0.01, 1.054, 0.368, 0.478),
        (-0.012, 1.118, 0.391, 0.481),
        (0., 1.187, 0.363, 0.449),
        (0., 1.552, 0.4, 0.479),
        (0., 1.831, 0.442, 0.518),
    ] {
        if b.low && (h == 0.975 || h == 1.118) {
            continue;
        }
        sections.push(
            circle(n, 1.)
                .iter()
                .map(|p| {
                    let x = p.x * w * (1. - 0.22 * (p.y + 0.3).max(0.) * (1. - h).max(0.));
                    let crease = if (0.91..1.19).contains(&h) {
                        x * 0.056 * (p.y * 4. + h * 23.).sin()
                    } else {
                        0.
                    };
                    v(x, y + d * p.y, h + crease)
                })
                .collect(),
        );
    }
    loft(b, Main, &sections);
    b.scale(v(1., 1.17, 1.), |b| {
        b.spin(
            Dark,
            n,
            &[
                (0.432, 1.743),
                (0.458, 1.765),
                (0.458, 1.88),
                (0.433, 1.912),
                (0.369, 1.91),
                (0.349, 1.823),
            ],
        );
        if !b.low {
            b.spin(
                Main,
                n,
                &[(0.459, 1.747), (0.47, 1.77), (0.47, 1.823), (0.454, 1.836)],
            );
        }
    });
    let mut rows = vec![];
    let mut tongue = vec![];
    for (y, h, a) in [
        (-1.238, 0.646, 67.),
        (-1.051, 0.677, 68.),
        (-0.807, 0.787, 52.),
        (-0.617, 0.971, 24.),
        (-0.527, 1.21, 4.),
        (-0.538, 1.445, -5.),
        (-0.558, 1.666, -6.),
        (-0.588, 1.937, -7.),
    ] {
        let normal = rx(-a) * Vec3::NEG_Y;
        let p = v(0., y, h);
        let mut outline = vec![];
        for u in rect(if h > 1.9 { 0.43 } else { 0.527 }, 0.121, 0.034) {
            outline.push(p + Vec3::X * u.x - normal * (0.033 + u.y + 0.75 * u.x * u.x));
        }
        tongue.push(outline);
        if h > 0.65 && h < 1.9 && !(b.low && (h == 0.787 || h == 1.445)) {
            rows.push((p - normal * 0.006, normal));
        }
    }
    loft(b, Dark, &tongue);
    thread::lace(b, Vec3::X, &rows, 0.437, true);
    b.warp(|p| p + z(0.44 * (-p.y - 1.22).max(0.).powi(2)));
    ["894329", "CC9440", "341E1B", "E9B878"]
}

fn boot(b: &mut Part, style: &str) -> Colors {
    if style == "leather" {
        return leather(b);
    }
    let armor = style == "armor";
    let shoe = style == "sneaker";
    let n = b.quality(14, 8);
    b.at(v(0., -0.486, 0.), Quat::IDENTITY, |b| {
        b.scale(v(1., 2.29, 1.), |b| {
            band(b, if shoe { Metal } else { Dark }, 0.51, 0., 0.21, n);
            if !b.low {
                b.ring(if shoe { Accent } else { Metal }, 0.502, 0.012, 0.142, n);
            }
        })
    });
    sections(
        b,
        Main,
        n,
        &[
            (v(0., -0.493, 0.172), 0.493, 1.121),
            (v(0., -0.489, 0.344), 0.491, 1.103),
            (v(0., -0.457, 0.531), 0.471, 1.009),
            (v(0., -0.248, 0.679), 0.419, 0.732),
            (v(0., -0.038, 0.898), 0.395, 0.527),
        ],
    );
    let h = if shoe { 0.913 } else { 1.87 };
    b.scale(v(1., 1.173, 1.), |b| {
        if !shoe {
            b.spin(
                Main,
                n,
                &[
                    (0.34, 0.438),
                    (0.401, 0.722),
                    (0.364, 0.981),
                    (0.405, 1.244),
                    (0.445, h),
                    (0.397, h),
                    (0.34, 1.056),
                ],
            );
        }
        let r = if shoe { 0.386 } else { 0.453 };
        band(b, Dark, r, h - 0.139, 0.166, n);
        b.ring(if shoe { Main } else { Metal }, r, 0.025, h + 0.019, n);
    });
    if armor {
        for i in 0..3 {
            b.at(
                v(0., -0.724 - i as f32 * 0.224, 0.602 - 0.047 * i as f32),
                rx(14.),
                |b| {
                    b.oval(
                        if i == 0 { Metal } else { Main },
                        z(0.071),
                        v(0.445 - 0.033 * i as f32, 0.302, 0.125),
                        b.quality(10, 6),
                    );
                },
            );
        }
        b.at(v(0., -0.445, 1.391), rx(94.), |b| {
            b.relief(
                Main,
                &[
                    vec2(0., -0.624),
                    vec2(0.297, -0.196),
                    vec2(0.342, 0.438),
                    vec2(0., 0.616),
                    vec2(-0.342, 0.438),
                    vec2(-0.297, -0.196),
                ],
                -0.068,
                0.108,
                0.836,
            );
            badge(b, Metal, 0.118);
        });
    } else if shoe {
        for i in 0..4 {
            let y = -0.972 + i as f32 * 0.133;
            for k in [-1., 1.] {
                b.rod(
                    Metal,
                    v(k * 0.192, y, 0.69 + i as f32 * 0.063),
                    v(-k * 0.19, y + 0.126, 0.753 + i as f32 * 0.063),
                    0.022,
                    b.quality(6, 4),
                );
            }
        }
        sections(
            b,
            Metal,
            b.quality(16, 8),
            &[
                (v(0., -1.224, 0.154), 0.37, 0.421),
                (v(0., -1.226, 0.353), 0.369, 0.42),
                (v(0., -1.255, 0.531), 0.268, 0.311),
                (v(0., -1.232, 0.579), 0.139, 0.182),
            ],
        );
    }
    b.warp(|p| {
        v(
            p.x * (1. - 0.214 * (p.y + 0.613).max(0.)),
            p.y,
            p.z + 0.234 * (-p.y - 1.19).max(0.).powi(2),
        )
    });
    if shoe {
        ["B9323B", "FFF2DB", "283348", "D05B4A"]
    } else {
        STEEL
    }
}

fn pouch(b: &mut Part) {
    pocket(b, false)
}

fn pocket(b: &mut Part, sewn: bool) {
    // A softly squared gusset, pinched under the fold and pulled down at the center.
    let mut rings = vec![];
    for (y, w, d) in [
        (-0.474, 0.258, 0.105),
        (-0.446, 0.379, 0.169),
        (-0.36, 0.463, 0.234),
        (-0.188, 0.507, 0.262),
        (0.052, 0.49, 0.254),
        (0.252, 0.456, 0.212),
        (0.374, 0.405, 0.163),
    ] {
        let ring = circle(
            if sewn {
                b.quality(8, 6)
            } else {
                b.quality(14, 8)
            },
            1.,
        )
        .iter()
        .map(|p| {
            let x = p.x.signum() * p.x.abs().powf(0.7) * w;
            let z = 0.235 - p.y.signum() * p.y.abs().powf(0.69) * d;
            v(x, y + x * x * (0.18 - y * 0.22) + x * 0.029, z)
        })
        .collect();
        rings.push(ring);
    }
    loft(b, Main, &rings);
    let edge = |x: f32| v(x, -0.128 + 0.98 * x * x + x * 0.033, 0.541 - 0.46 * x * x);
    let n = if sewn {
        b.quality(5, 3)
    } else {
        b.quality(10, 5)
    };
    let lip: Vec<_> = (0..=n)
        .map(|i| edge((i as f32 / n as f32 - 0.5) * 0.931))
        .collect();
    let mut fold = vec![];
    for (y, d) in [
        (0.354, 0.005),
        (0.47, 0.067),
        (0.462, 0.243),
        (0.426, 0.396),
        (0.277, 0.484),
        (0.128, 0.517),
        (0., 0.541),
    ] {
        let row = lip
            .iter()
            .map(|p| {
                let x = p.x;
                let y = if y == 0. {
                    p.y
                } else {
                    y - 0.07 * x * x + x * 0.033
                };
                v(x, y, d - (d - 0.2) * 1.35 * x * x)
            })
            .collect::<Vec<_>>();
        let mut section = row.clone();
        let normal = if d < 0.1 {
            v(0., -0.018, 0.034)
        } else if y > 0.4 {
            v(0., -0.042, -0.01)
        } else {
            z(-0.04)
        };
        section.extend(row.iter().rev().map(|p| *p + normal));
        section.reverse();
        fold.push(section);
    }
    // Stitch corresponding edges, capping each end across the thickness.
    for pair in fold.windows(2) {
        machine::band(b, Dark, &pair[0], &pair[1]);
    }
    for (j, end) in [fold.first().unwrap(), fold.last().unwrap()]
        .into_iter()
        .enumerate()
    {
        for i in 0..n {
            let k = end.len() - 1 - i;
            let [a, c, d, e] = [end[i], end[i + 1], end[k - 1], end[k]];
            if j == 0 {
                b.tri(Dark, a, d, c);
                b.tri(Dark, a, e, d);
            } else {
                b.tri(Dark, a, c, d);
                b.tri(Dark, a, d, e);
            }
        }
    }
    if sewn {
        b.block(Accent, v(0., -0.055, 0.544), v(0.164, 0.37, 0.047), 0.057);
        stud(b, Metal, v(0., -0.149, 0.568), 0.056);
        return;
    }
    body::taper(
        b,
        Accent,
        b.quality(5, 3),
        &lip.iter()
            .map(|p| (*p + v(0., 0.021, 0.002), 0.009))
            .collect::<Vec<_>>(),
    );
    for x in [-0.266, 0.266] {
        b.at(v(x, 0.344, 0.057), ry(90.), |b| {
            b.frame(Main, 0.238, 0.41, 0.044, -0.072, 0.072);
        });
    }
    let strap = [
        (0.195, 0.5, 0.153),
        (0.064, 0.543, 0.159),
        (-0.13, 0.56, 0.146),
        (-0.232, 0.534, 0.147),
        (-0.341, 0.476, 0.128),
        (-0.386, 0.444, 0.046),
    ];
    let rows: Vec<_> = strap
        .map(|(y, d, w)| {
            rect(w, 0.038, 0.)
                .iter()
                .map(|u| v(u.x, y, d + u.y))
                .collect()
        })
        .into();
    loft(b, Main, &rows);
    b.at(v(0., -0.208, 0.557), rx(17.), |b| {
        b.frame(Metal, 0.239, 0.149, 0.029, -0.02, 0.024);
        b.rod(Metal, v(-0.021, 0.063, 0.02), v(0., -0.08, 0.031), 0.012, 6);
    });
    stud(b, Metal, v(0., 0.093, 0.552), 0.033);
}

fn waist_buckle(b: &mut Part) {
    b.at(v(0., -0.409, 0.), rx(90.), |b| {
        b.plate(
            Metal,
            &rect(0.268, 0.189, 0.032),
            &[rect(0.225, 0.148, 0.018)],
            -0.014,
            0.017,
        );
        b.rod(
            Metal,
            v(-0.066, -0.085, 0.011),
            v(-0.066, 0.085, 0.011),
            0.015,
            8,
        );
        b.rod(
            Metal,
            v(0.119, -0.067, 0.008),
            v(0.119, 0.067, 0.008),
            0.019,
            10,
        );
        taper(
            b,
            Metal,
            b.quality(8, 5),
            &[
                (v(-0.071, 0., 0.022), 0.014),
                (v(0.012, 0., -0.013), 0.012),
                (v(0.117, 0., 0.035), 0.012),
                (v(0.146, 0., 0.017), 0.006),
            ],
        );
        if !b.low {
            b.at(v(-0.066, 0., 0.014), rx(90.), |b| {
                b.disc(Metal, z(-0.023), 0.023, 0.046, 10)
            });
        }
    });
}

fn belt(b: &mut Part, pocket: bool, rng: &mut Seed) -> Res<Colors> {
    let n = b.quality(32, 16);
    let tip = 0.525 + rng.jitter(0.019);
    // Cut the tongue while flat. Fold the leather, holes and eyelets
    // together around the waist before fitting the buckle and keeper.
    let mut outline = vec![vec2(-0.091, -0.062)];
    let holes = [0.012, 0.096, 0.18, 0.264, 0.348, 0.432];
    for x in holes {
        outline.push(vec2(x, -0.065))
    }
    outline.extend([vec2(tip, -0.021), vec2(tip, 0.021)]);
    for x in holes.into_iter().rev() {
        outline.push(vec2(x, 0.065))
    }
    outline.push(vec2(-0.091, 0.062));
    let cuts = holes.map(|x| {
        circle(b.quality(8, 5), 0.013)
            .into_iter()
            .map(|u| u + vec2(x, 0.))
            .collect()
    });
    b.perforate(Main, &outline, &cuts, 0., 0.024)?;
    for x in holes {
        b.at(v(x, 0., 0.024), Quat::IDENTITY, |b| {
            b.ring(Dark, 0.015, 0.004, 0., b.quality(8, 5));
            b.disc(Dark, z(-0.024), 0.014, 0.005, 6)
        });
    }
    b.warp(|p| {
        let (s, c) = (p.x * 1.93).sin_cos();
        let r = 0.493 + p.z + 0.021 * ((p.x - 0.388) * 7.).clamp(0., 1.).powi(2);
        v(s * r, -0.772 * c * r, p.y)
    });
    b.scale(v(1., 0.772, 1.), |b| {
        b.spin(
            Main,
            n,
            &[
                (0.47, -0.069),
                (0.496, -0.071),
                (0.5, -0.059),
                (0.5, 0.059),
                (0.496, 0.071),
                (0.47, 0.071),
                (0.47, -0.069),
            ],
        );
        if !b.low {
            for h in [-0.055, 0.055] {
                b.ring(Accent, 0.499, 0.004, h, n)
            }
        }
        for angle in [-25., 24.] {
            b.at(O, rz(angle), |b| {
                b.at(v(0., -0.496, 0.), ry(90.), |b| {
                    b.plate(
                        Dark,
                        &rect(0.18, 0.093, 0.018),
                        &[rect(0.142, 0.067, 0.013)],
                        -0.023,
                        0.023,
                    );
                    b.disc(Metal, v(0., -0.048, 0.), 0.01, 0.012, 6);
                })
            });
        }
    });
    waist_buckle(b);
    if pocket {
        b.at(v(0.381, -0.237, -0.103), rz(46.) * rx(90.), |b| {
            b.scale(Vec3::splat(0.32), pouch)
        })
    }
    Ok(LEATHER)
}
fn backpack(b: &mut Part) -> Colors {
    b.profile(
        Main,
        &rect(0.933, 1.263, 0.174),
        &[(0.835, -0.05), (1., 0.118), (0.959, 0.427), (0.843, 0.559)],
    );
    b.at(v(0., -0.278, 0.433), Quat::IDENTITY, |b| {
        b.scale(v(0.76, 0.582, 0.527), |b| pocket(b, true))
    });
    b.at(v(0., 0.434, 0.193), Quat::IDENTITY, |b| {
        b.scale(v(0.942, 0.527, 0.813), |b| {
            b.relief(Dark, &rect(1., 0.965, 0.229), 0.007, 0.525, 0.91)
        })
    });
    for k in [-1., 1.] {
        b.block(
            Accent,
            v(k * 0.248, 0.348, 0.591),
            v(0.102, 0.582, 0.063),
            0.028,
        );
        b.at(v(k * 0.248, 0.167, 0.628), Quat::IDENTITY, |b| {
            b.frame(Metal, 0.144, 0.106, 0.021, -0.02, 0.026)
        });
        sweep(
            b,
            Dark,
            b.quality(6, 4),
            &[
                (v(k * 0.236, -0.53, 0.054), 0.052, 0.026),
                (v(k * 0.376, -0.24, -0.331), 0.058, 0.031),
                (v(k * 0.332, 0.357, -0.36), 0.078, 0.03),
                (v(k * 0.255, 0.611, -0.162), 0.08, 0.035),
                (v(k * 0.226, 0.567, 0.081), 0.078, 0.035),
            ],
            Vec3::X,
        );
    }
    b.at(v(0., 0.702, 0.25), ry(90.), |b| {
        let n = b.quality(11, 7);
        band(b, Main, 0.169, -0.548, 1.096, n);
        for k in [-1., 1.] {
            band(b, Dark, 0.182, k * 0.296 - 0.047, 0.094, n);
        }
        if !b.low {
            for d in [-0.545, 0.545] {
                b.ring(Accent, 0.092, 0.014, d, n)
            }
        }
    });
    ["627657", "CC9440", "512D24", "B97140"]
}
fn quiver(b: &mut Part, rng: &mut Seed) -> Colors {
    let n = b.quality(14, 8);
    b.spin(
        Main,
        n,
        &[
            (0.361, 0.),
            (0.461, 0.215),
            (0.489, 3.146),
            (0.43, 3.146),
            (0.39, 2.39),
        ],
    );
    band(b, Dark, 0.453, 0.016, 0.252, n);
    band(b, Dark, 0.513, 2.843, 0.296, n);
    for h in [0.24, 2.889, 3.128] {
        b.ring(Metal, 0.486, 0.027, h, n);
    }
    sweep(
        b,
        Dark,
        b.quality(7, 4),
        &[
            (v(0.351, 0., 0.338), 0.089, 0.046),
            (v(1.219, 0., 0.943), 0.091, 0.045),
            (v(1.294, 0., 1.971), 0.084, 0.044),
            (v(0.408, 0., 2.802), 0.086, 0.046),
        ],
        Vec3::Y,
    );
    for i in 0..5 {
        b.at(
            z(2.533),
            rz(72. * i as f32) * ry(18. + rng.jitter(5.)),
            |b| {
                let h = 1.72 + rng.jitter(0.129);
                b.disc(Accent, O, 0.033, h, b.quality(7, 4));
                for k in [-1., 1.] {
                    b.at(z(h - 0.21), rx(90.), |b| {
                        let mut f = [
                            vec2(0.016, -0.239),
                            vec2(0.147, -0.118),
                            vec2(0.122, 0.198),
                            vec2(0.021, 0.145),
                        ];
                        if k < 0. {
                            for p in &mut f {
                                p.x *= k
                            }
                            f.reverse()
                        }
                        b.plate(
                            if i % 2 == 0 { Dark } else { Metal },
                            &f,
                            &[],
                            -0.012,
                            0.012,
                        );
                    })
                }
            },
        )
    }
    LEATHER
}
fn scarf(b: &mut Part) -> Colors {
    let n = b.quality(22, 10);
    for i in 0..2 {
        b.at(
            z(i as f32 * 0.164),
            ry(if i == 0 { 12. } else { -9. }),
            |b| {
                b.spin(
                    Main,
                    n,
                    &[
                        (0.382, -0.105),
                        (0.484, -0.078),
                        (0.521, 0.006),
                        (0.486, 0.089),
                        (0.375, 0.126),
                        (0.33, 0.071),
                        (0.344, -0.087),
                        (0.382, -0.105),
                    ],
                )
            },
        )
    }
    b.oval(
        Accent,
        v(-0.255, -0.407, -0.012),
        v(0.189, 0.154, 0.197),
        b.quality(12, 7),
    );
    for k in [-1., 1.] {
        let len = if k < 0. { 0.723 } else { 1.054 };
        b.at(v(-0.244, -0.414, 0.), ry(k * 17.) * rx(171.), |b| {
            sections(
                b,
                Main,
                b.quality(10, 6),
                &[
                    (O, 0.094, 0.045),
                    (v(0., 0.064, 0.2), 0.122, 0.036),
                    (v(0.073, 0.098, len * 0.62), 0.136, 0.046),
                    (v(0.048, 0.161, len), 0.14, 0.033),
                ],
            );
            b.block(
                Accent,
                v(0.048, 0.156, len - 0.081),
                v(0.284, 0.073, 0.051),
                0.018,
            );
            if !b.low {
                for j in -3..=3 {
                    b.disc(
                        Main,
                        v(0.048 + 0.038 * j as f32, 0.16, len - 0.026),
                        0.014,
                        0.109 + 0.012 * (j % 2) as f32,
                        5,
                    )
                }
            }
        })
    }
    b.warp(|p| p + z(0.027 * (p.x * 11. + p.y * 6.7).sin()));
    ["A7273B", "CC9440", "621738", "E1593F"]
}
fn pauldron(b: &mut Part) -> Colors {
    let n = b.quality(17, 8);
    b.scale(v(1., 0.894, 1.), |b| {
        for i in 0..3 {
            let h = -(i as f32) * 0.171;
            let r = 0.487 - 0.027 * i as f32;
            b.at(z(h), ry(i as f32 * 9.), |b| {
                b.spin(
                    Main,
                    n,
                    &[
                        (r, 0.),
                        (r - 0.013, 0.124),
                        (r * 0.75, 0.31),
                        (r * 0.39, 0.418),
                        (r * 0.17, 0.445),
                    ],
                );
                b.ring(Metal, r, 0.027, 0.024, n);
            })
        }
        for i in 0..8 {
            b.at(O, rz(45. * i as f32), |b| {
                b.at(v(0., -0.471, 0.113), rx(82.), |b| stud(b, Metal, O, 0.032))
            });
        }
    });
    b.at(v(0., -0.361, 0.215), rx(59.), |b| badge(b, Accent, 0.111));
    STEEL
}

fn grip(b: &mut Part, slot: Slot) {
    let n = b.quality(12, 7);
    b.disc(Dark, z(-0.337), 0.071, 0.674, n);
    if !b.low {
        for i in -2..=2 {
            b.at(z(0.112 * i as f32), ry(-8.), |b| {
                b.ring(slot, 0.071, 0.004, 0., 7)
            });
        }
    }
    for d in [-0.367, 0.308] {
        band(b, slot, 0.093, d, 0.061, n)
    }
}
fn sword(b: &mut Part, style: &str) -> Colors {
    let katana = style == "katana";
    let sabre = style == "sabre";
    let short = style == "short";
    let n = b.quality(12, 7);
    grip(b, Metal);
    if katana {
        band(b, Dark, 0.245, 0.343, 0.086, n);
        b.ring(Metal, 0.243, 0.014, 0.39, n);
        band(b, Metal, 0.104, -0.439, 0.098, n);
    } else {
        let guard = [
            vec2(-0.532, -0.122),
            vec2(-0.44, -0.114),
            vec2(-0.216, -0.039),
            vec2(0., -0.113),
            vec2(0.216, -0.039),
            vec2(0.44, -0.114),
            vec2(0.532, -0.122),
            vec2(0.5, 0.004),
            vec2(0.181, 0.094),
            vec2(0., 0.155),
            vec2(-0.181, 0.094),
            vec2(-0.5, 0.004),
        ];
        b.at(z(0.401), rx(90.), |b| {
            b.relief(Metal, &guard, -0.073, 0.081, 0.882);
            badge(b, Accent, 0.103);
            if !b.low {
                for x in [-0.462, 0.462] {
                    stud(b, Dark, v(x, -0.04, 0.081), 0.024)
                }
            }
        });
        b.at(z(-0.46), rx(90.), |b| {
            b.spin(
                Metal,
                n,
                &[
                    (0.092, -0.096),
                    (0.137, -0.055),
                    (0.137, 0.056),
                    (0.098, 0.101),
                ],
            );
            b.at(z(0.1), Quat::IDENTITY, |b| badge(b, Accent, 0.067));
        });
        if sabre {
            sweep(
                b,
                Metal,
                b.quality(8, 5),
                &[
                    (v(0.461, 0., 0.334), 0.065, 0.061),
                    (v(0.471, 0., 0.072), 0.047, 0.059),
                    (v(0.36, 0., -0.241), 0.03, 0.044),
                    (z(-0.429), 0.051, 0.054),
                ],
                Vec3::Y,
            );
        }
    }
    let len = if short {
        2.18
    } else if katana {
        3.75
    } else {
        4.18
    };
    let w = if short {
        0.164
    } else if katana {
        0.092
    } else {
        0.137
    };
    let curve = if katana {
        0.438
    } else if sabre {
        0.716
    } else {
        0.
    };
    let blade = |t: f32| v(curve * t * t, 0., 0.43 + len * t);
    let profile = if katana || sabre {
        vec![
            vec2(-1., -0.51),
            vec2(0.46, -0.72),
            vec2(1., 0.),
            vec2(0.46, 0.72),
            vec2(-1., 0.51),
        ]
    } else {
        vec![
            vec2(-1., 0.),
            vec2(-0.68, -0.585),
            vec2(0., -1.),
            vec2(0.68, -0.585),
            vec2(1., 0.),
            vec2(0.68, 0.585),
            vec2(0., 1.),
            vec2(-0.68, 0.585),
        ]
    };
    let rings = [
        (0., 0.91),
        (0.049, 1.03),
        (0.29, 0.948),
        (0.614, 0.84),
        (0.887, 0.684),
        (1., 0.017),
    ]
    .map(|(t, r)| {
        profile
            .iter()
            .map(|p| blade(t) + v(p.x * w, p.y * 0.041, 0.) * r)
            .collect()
    });
    loft(b, Main, &rings);
    if !b.low {
        for k in [-1., 1.] {
            let path = [(0.065, 1.), (0.31, 0.94), (0.61, 0.836), (0.823, 0.722)].map(|(t, r)| {
                (
                    blade(t) + v(0., k * r * if katana || sabre { 0.027 } else { 0.038 }, 0.),
                    r * 0.012,
                )
            });
            taper(b, Dark, 5, &path);
        }
    }
    STEEL
}
fn weapon(b: &mut Part, kind: &str) -> Colors {
    let n = b.quality(12, 7);
    grip(b, Accent);
    if kind == "bow" {
        for k in [-1., 1.] {
            let path = [
                (0., 0.352, 0.087),
                (0.081, 0.704, 0.104),
                (0.36, 1.12, 0.082),
                (0.76, 1.661, 0.067),
                (0.984, 2.272, 0.058),
                (1.132, 2.86, 0.04),
                (1.122, 3.152, 0.033),
                (0.981, 3.396, 0.019),
            ]
            .map(|(x, h, r)| (v(x, 0., h * k), r, r * 0.69));
            sweep(b, Main, n, &path, Vec3::X);
            for i in [1, 6] {
                let (a, r, _) = path[i];
                b.at(a, ry(k * 14.), |b| {
                    band(b, Accent, r + 0.011, -0.067, 0.134, 8)
                });
            }
        }
        b.rod(Dark, v(1.123, 0., -3.145), v(1.123, 0., 3.145), 0.009, 5);
        return WOOD;
    }
    let spear = kind == "spear";
    let h = if spear { 4.27 } else { 1.751 };
    let bot = if spear { -3.604 } else { -0.67 };
    band(b, Main, 0.065, bot, h - bot, n);
    band(b, Metal, 0.089, bot - 0.063, 0.187, n);
    band(b, Metal, 0.113, h - 0.261, 0.414, n);
    b.ring(Accent, 0.118, 0.019, h - 0.212, n);
    if spear {
        let blade = [(0., 0.091), (0.24, 0.228), (0.438, 0.194), (1.477, 0.007)].map(|(t, r)| {
            circle(4, r)
                .iter()
                .map(|a| v(a.x, a.y * 0.333, h + t))
                .collect()
        });
        loft(b, Metal, &blade);
        taper(
            b,
            Accent,
            6,
            &[(z(h), 0.067), (z(h + 0.259), 0.084), (z(h + 0.973), 0.01)],
        );
        taper(b, Metal, 8, &[(z(bot), 0.08), (z(bot - 0.322), 0.005)]);
        if !b.low {
            for k in [-1., 1.] {
                taper(
                    b,
                    Dark,
                    6,
                    &[
                        (z(h - 0.234), 0.063),
                        (v(0.174, 0.064 * k, h - 0.487), 0.04),
                        (v(0.322, 0.149 * k, h - 0.843), 0.021),
                    ],
                )
            }
        }
    } else if kind == "hammer" {
        b.at(z(h), ry(90.), |b| {
            b.profile(
                Metal,
                &rect(0.443, 0.399, 0.058),
                &[
                    (0.88, -0.576),
                    (1., -0.535),
                    (0.871, -0.359),
                    (0.866, 0.36),
                    (1., 0.535),
                    (0.863, 0.572),
                ],
            );
            b.block(Dark, O, v(0.451, 0.424, 0.343), 0.048);
            for d in [-0.413, 0.413] {
                b.block(Accent, z(d), v(0.423, 0.402, 0.072), 0.058)
            }
        });
        b.at(v(0., -0.212, h), rx(90.), |b| badge(b, Accent, 0.131));
    } else {
        b.at(z(h), rx(90.), |b| {
            let outline = [
                vec2(-0.229, -0.096),
                vec2(0.078, -0.114),
                vec2(0.319, -0.24),
                vec2(0.416, -0.476),
                vec2(0.585, -0.349),
                vec2(0.693, -0.096),
                vec2(0.722, 0.192),
                vec2(0.647, 0.471),
                vec2(0.482, 0.32),
                vec2(0.138, 0.184),
                vec2(-0.263, 0.158),
            ];
            b.relief(Metal, &outline, -0.081, 0.086, 0.895);
            b.relief(
                Accent,
                &[
                    vec2(0.537, -0.226),
                    vec2(0.639, -0.037),
                    vec2(0.668, 0.188),
                    vec2(0.616, 0.331),
                    vec2(0.581, 0.205),
                    vec2(0.576, 0.041),
                ],
                0.077,
                0.093,
                0.936,
            );
            b.block(Dark, O, v(0.219, 0.352, 0.242), 0.044);
            stud(b, Accent, z(0.118), 0.067);
        })
    }
    WOOD
}
fn staff(b: &mut Part, gem: bool, rng: &mut Seed) -> Colors {
    let n = b.quality(9, 6);
    grip(b, Accent);
    for k in [-1., 1.] {
        let h = if k > 0. { 3.46 } else { 4.38 };
        let steps = b.quality(6, 4);
        let path = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let f = if gem { 0. } else { t * 0.154 };
                (
                    v(
                        f * (t * 8. + k).sin(),
                        f * (t * 11.).cos(),
                        k * (0.316 + t * h),
                    ),
                    0.067 + t * if k > 0. { 0.047 } else { 0. } + rng.jitter(0.008) * t,
                )
            })
            .collect::<Vec<_>>();
        taper(b, Main, n, &path);
        b.at(path.last().unwrap().0, Quat::IDENTITY, |b| {
            if k < 0. {
                band(b, Accent, 0.081, -0.143, 0.238, n)
            } else {
                band(b, Accent, 0.145, -0.201, 0.256, n);
                if gem {
                    b.spin(
                        Metal,
                        7,
                        &[
                            (0.039, 0.113),
                            (0.225, 0.438),
                            (0.19, 0.676),
                            (0.013, 1.036),
                        ],
                    )
                }
                for j in 0..if gem { 3 } else { 4 } {
                    b.at(O, rz(j as f32 * if gem { 120. } else { 90. }), |b| {
                        let tip = if gem { 0.594 } else { 0.502 + rng.jitter(0.31) };
                        let end = if gem {
                            0.193
                        } else {
                            0.424 + rng.jitter(0.149)
                        };
                        taper(
                            b,
                            if gem { Accent } else { Main },
                            b.quality(7, 5),
                            &[
                                (O, 0.078),
                                (v(0.163, 0., 0.192), 0.069),
                                (v(0.253, 0.031, 0.351), 0.073),
                                (v(end, 0.119, tip), 0.017),
                            ],
                        );
                    })
                }
            }
        });
    }
    ["78412B", "38CED0", "382637", "CC9440"]
}
fn shield(b: &mut Part, style: &str) -> Colors {
    let n = b.quality(18, 10);
    let shape = match style {
        "round" => circle(n, 0.5),
        "kite" => vec![
            vec2(0., -1.026),
            vec2(0.299, -0.49),
            vec2(0.474, 0.037),
            vec2(0.495, 0.275),
            vec2(0.398, 0.486),
            vec2(0.243, 0.604),
            vec2(0., 0.669),
            vec2(-0.243, 0.604),
            vec2(-0.398, 0.486),
            vec2(-0.495, 0.275),
            vec2(-0.474, 0.037),
            vec2(-0.299, -0.49),
        ],
        _ => vec![
            vec2(0., -0.686),
            vec2(0.293, -0.449),
            vec2(0.441, -0.183),
            vec2(0.494, 0.079),
            vec2(0.494, 0.524),
            vec2(-0.494, 0.524),
            vec2(-0.494, 0.079),
            vec2(-0.441, -0.183),
            vec2(-0.293, -0.449),
        ],
    };
    let outline = |r: f32| shape.iter().map(|p| *p * r).collect::<Vec<_>>();
    b.relief(Main, &outline(0.963), 0.086, 0.168, 0.97);
    b.rim(
        Metal,
        &shape,
        &outline(0.987),
        &outline(0.884),
        [0.081, 0.171, 0.194],
    );
    if !b.low {
        for p in shape.iter().step_by(if style == "round" { 3 } else { 1 }) {
            stud(b, Dark, (*p * 0.94).extend(0.193), 0.015);
        }
    }
    if style == "round" {
        b.spin(
            Metal,
            n,
            &[
                (0.197, 0.151),
                (0.201, 0.18),
                (0.161, 0.193),
                (0.125, 0.274),
                (0.069, 0.303),
            ],
        );
        b.ring(Dark, 0.151, 0.016, 0.207, n);
        for i in 0..8 {
            b.at(O, rz(i as f32 * 45.), |b| {
                b.relief(
                    Accent,
                    &[
                        vec2(0.171, 0.),
                        vec2(0.32, -0.078),
                        vec2(0.424, 0.),
                        vec2(0.29, 0.017),
                    ],
                    0.154,
                    0.181,
                    0.928,
                )
            })
        }
    } else {
        let h = if style == "kite" { -0.752 } else { -0.489 };
        let cross = [
            vec2(0., h),
            vec2(0.078, -0.251),
            vec2(0.037, 0.064),
            vec2(0.345, 0.008),
            vec2(0.289, 0.128),
            vec2(0.345, 0.243),
            vec2(0.041, 0.179),
            vec2(0.114, 0.388),
            vec2(0., 0.341),
            vec2(-0.114, 0.388),
            vec2(-0.041, 0.179),
            vec2(-0.345, 0.243),
            vec2(-0.289, 0.128),
            vec2(-0.345, 0.008),
            vec2(-0.037, 0.064),
            vec2(-0.078, -0.251),
        ];
        b.relief(Metal, &cross, 0.151, 0.186, 0.932);
        b.at(v(0., 0.114, 0.191), Quat::IDENTITY, |b| {
            badge(b, Accent, 0.084)
        });
    }
    b.rod(
        Dark,
        v(0., -0.158, 0.),
        v(0., 0.158, 0.),
        0.025,
        b.quality(10, 6),
    );
    for y in [-0.159, 0.159] {
        b.disc(Dark, v(0., y, -0.014), 0.037, 0.143, 8)
    }
    ["33537A", "E5B65E", "492F2A", "BB3740"]
}

fn potion(b: &mut Part) -> Colors {
    let n = b.quality(14, 8);
    b.spin(
        Main,
        n,
        &[
            (0.292, 0.),
            (0.401, 0.067),
            (0.491, 0.242),
            (0.497, 0.461),
            (0.427, 0.646),
            (0.231, 0.793),
            (0.178, 0.851),
            (0.174, 1.062),
        ],
    );
    b.spin(
        Glass,
        n,
        &[
            (0.31, 0.007),
            (0.42, 0.074),
            (0.502, 0.233),
            (0.513, 0.472),
            (0.444, 0.657),
            (0.248, 0.802),
            (0.193, 0.86),
            (0.197, 1.087),
        ],
    );
    band(b, Dark, 0.163, 0.977, 0.309, n);
    band(b, Metal, 0.246, 0.948, 0.172, n);
    b.ring(Dark, 0.214, 0.032, 0.903, n);
    b.ring(Metal, 0.353, 0.026, 0.039, n);
    b.at(v(0., -0.496, 0.447), rx(90.), |b| {
        stud(b, Metal, O, 0.143);
        b.at(z(0.067), Quat::IDENTITY, |b| badge(b, Accent, 0.104));
    });
    if !b.low {
        for (x, y, r) in [
            (-0.263, 0.57, 0.055),
            (-0.307, 0.429, 0.032),
            (0.224, 0.293, 0.024),
        ] {
            b.oval(
                Accent,
                v(
                    x,
                    -(0.49_f32 * 0.49 - x * x - (y - 0.365) * (y - 0.365)).sqrt(),
                    y,
                ),
                Vec3::splat(r),
                7,
            )
        }
    }
    ["AD1B5D", "E5B65E", "693824", "FFB8B5"]
}
fn gem(b: &mut Part, style: &str) -> Colors {
    let shape = match style {
        "round" => circle(b.quality(16, 9), 0.5),
        "emerald" => rect(0.967, 1.286, 0.197),
        "crystal" => circle(6, 0.5),
        _ => [
            (0., -0.524),
            (0.444, -0.033),
            (0.51, 0.154),
            (0.454, 0.321),
            (0.323, 0.417),
            (0.162, 0.409),
            (0., 0.276),
            (-0.162, 0.409),
            (-0.323, 0.417),
            (-0.454, 0.321),
            (-0.51, 0.154),
            (-0.444, -0.033),
        ]
        .map(|(x, y)| vec2(x, y))
        .to_vec(),
    };
    let crystal = style == "crystal";
    let h = if crystal { 1.429 } else { 0.329 };
    let steps = &[
        (0.068, -0.269),
        (0.999, 0.011),
        (1., 0.057),
        (0.826, h * 0.612),
        (0.536, h),
    ];
    b.profile(Main, &shape, if b.low { &steps[1..] } else { steps });
    if !b.low {
        b.profile(
            Metal,
            &shape,
            &[
                (1.046, -0.047),
                (1.071, 0.031),
                (1.013, 0.076),
                (0.943, 0.037),
                (1.046, -0.047),
            ],
        );
        {
            for p in shape.iter().step_by(shape.len().div_ceil(4)) {
                b.oval(Metal, (*p * 0.945).extend(0.085), v(0.041, 0.041, 0.076), 6)
            }
        }
    }
    if style == "heart" {
        ["C0264D", "E5B65E", "59152E", "F38293"]
    } else {
        ["27A899", "E5B65E", "142D40", "8DF7FF"]
    }
}
fn key(b: &mut Part) -> Colors {
    let n = b.quality(20, 10);
    b.rim(
        Main,
        &circle(n, 0.496),
        &circle(n, 0.463),
        &circle(n, 0.339),
        [-0.05, 0.058, 0.103],
    );
    b.at(v(0., -0.384, 0.), rx(90.), |b| {
        b.disc(Main, O, 0.099, 1.697, b.quality(10, 6));
        for d in [0.189, 0.335, 1.606] {
            band(b, Metal, 0.14, d, 0.101, b.quality(10, 5))
        }
    });
    let teeth = [
        vec2(0.052, -2.007),
        vec2(0.416, -2.007),
        vec2(0.416, -1.86),
        vec2(0.242, -1.86),
        vec2(0.242, -1.791),
        vec2(0.382, -1.791),
        vec2(0.382, -1.623),
        vec2(0.054, -1.623),
    ];
    b.relief(Main, &teeth, -0.062, 0.066, 0.982);
    b.at(v(0., -0.361, 0.088), Quat::IDENTITY, |b| {
        badge(b, Accent, 0.132)
    });
    if !b.low {
        for a in [-57., 0., 57.] {
            b.at(O, rz(a), |b| stud(b, Metal, v(0., 0.403, 0.099), 0.039))
        }
    }
    ["CC9440", "E5B65E", "41372F", "BA2937"]
}
fn coin(b: &mut Part) -> Colors {
    let n = b.quality(28, 14);
    band(b, Main, 0.5, 0., 0.085, n);
    b.ring(Metal, 0.446, 0.029, 0.083, n);
    if !b.low {
        for i in 0..16 {
            b.at(O, rz(i as f32 * 22.5), |b| {
                stud(b, Metal, v(0., 0.377, 0.086), 0.017)
            });
        }
    }
    let star = (0..16)
        .map(|i| Vec2::from_angle(i as f32 * PI / 8.) * [0.341, 0.142, 0.243, 0.142][i % 4])
        .collect::<Vec<_>>();
    b.relief(Metal, &star, 0.084, 0.127, 0.736);
    stud(b, Main, z(0.126), 0.076);
    ["A67436", "E5B65E", "774327", "E6B849"]
}
