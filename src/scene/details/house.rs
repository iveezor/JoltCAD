//! Building details. Local XY lies in the mounting plane, +Z faces out.
//! Standing parts use the same coordinates with the ground as the plane.
use super::*;
use props::{Colors, Seed};

pub(super) fn direction(kind: &str, style: &str) -> Option<Vec3> {
    match kind {
        "lantern" if style == "hanging" => Some(Vec3::NEG_Z),
        "lantern" if style == "standing" => Some(Vec3::Z),
        "chimney" | "column" | "finial" | "fence" | "stairs" => Some(Vec3::Z),
        _ if props::standing(kind) => Some(Vec3::Z),
        _ => None,
    }
}
pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, seed: u32) -> Res<Colors> {
    let rng = &mut Seed(seed);
    match kind {
        "window" => window(b, o, rng),
        "door" => door(b, o, rng),
        "shingles" => shingles(b, o, rng),
        "stones" => stones(b, o, rng),
        "chimney" => chimney(b, o, rng),
        "awning" => awning(b, o, rng),
        "sign" => sign(b, o, rng),
        "lantern" => lantern(b, o, rng),
        "flowerbox" => Ok(flowers(b, rng)),
        "column" => column(b, o, rng),
        "finial" => finial(b, o, rng),
        "ornament" => ornament(b, o, rng),
        _ => unreachable!(),
    }
}
/// Opening cut, bead, glass and frame share a spring line. Gothic heads
/// follow two circular arcs with their centers on opposite jambs.
fn opening(style: &str, h: f32, inset: f32, n: usize) -> Vec<Vec2> {
    let r = 0.5 - inset;
    let bottom = inset - h * 0.5;
    match style {
        "round" => circle(2 * n, r),
        "arched" | "gothic" => {
            let mut p = vec![vec2(-r, bottom), vec2(r, bottom)];
            let gothic = style == "gothic";
            let spring = h * 0.5 - if gothic { 0.5 * 3f32.sqrt() } else { 0.5 };
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let a = t.min(1. - t) * if gothic { TAU / 3. } else { PI };
                let (sin, cos) = a.sin_cos();
                let (x, y) = if gothic {
                    (2. * cos - 1., 2. * sin)
                } else {
                    (cos, sin)
                };
                p.push(vec2(
                    if i * 2 == n {
                        0.
                    } else if t < 0.5 {
                        x * r
                    } else {
                        -x * r
                    },
                    spring + r * y,
                ));
            }
            p
        }
        _ => rect(2. * r, -2. * bottom, 0.),
    }
}
fn frame(b: &mut Part, style: &str, h: f32, n: usize) {
    let cut = |d| opening(style, h, d, n);
    if b.low {
        b.plate(Main, &cut(0.), &[cut(0.081)], 0., 0.104);
    } else {
        b.rim(Main, &cut(0.), &cut(0.014), &cut(0.079), [0., 0.091, 0.115]);
        b.plate(Metal, &cut(0.09), &[cut(0.112)], 0.012, 0.078);
        b.plate(Dark, &cut(0.076), &[cut(0.105)], 0.007, 0.062);
    }
}
fn window(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let style = choice(o, "style", "cottage|shop|arched|gothic|round")?;
    let shutters = flag(o, "shutters", false)?;
    b.light = flag(o, "lit", false)?;
    let (height, min) = match style {
        "shop" => (0.78, 0.48),
        "gothic" => (1.95, 1.34),
        "round" => (1., 0.6),
        _ => (1.32, 0.8),
    };
    let h = b.height(o, height, min, 3.)?;
    // Keep the fanlight circular even on a tall sash.
    let height = if style == "arched" { h } else { height };
    b.scale(v(1., h / height, 1.), |b| {
        let h = height;
        let n = if style == "arched" {
            b.quality(24, 12)
        } else {
            b.quality(12, 6)
        };
        frame(b, style, h, n);
        let pane = opening(style, h, 0.065, n);
        b.plate(Accent, &pane, &[], 0.003, 0.025);
        b.plate(Glass, &opening(style, h, 0.071, n), &[], 0.032, 0.044);
        let gauge = 1. + rng.jitter(0.074);
        let bar = |b: &mut Part, a: Vec2, c: Vec2, r: f32, depth: f32| {
            let diff = c - a;
            b.at(
                ((a + c) * 0.5).extend(depth),
                rz(diff.to_angle().to_degrees()),
                |b| b.block(Main, O, v(diff.length(), r * gauge, 0.041), 0.),
            );
        };
        if style == "round" {
            for i in 0..4 {
                let d = Vec2::from_angle(i as f32 * PI / 4.) * 0.423;
                bar(b, -d, d, 0.028, 0.059 + 0.002 * i as f32)
            }
            b.plate(Metal, &circle(n, 0.188), &[circle(n, 0.161)], 0.047, 0.091);
            b.disc(Metal, z(0.049), 0.063, 0.055, 8);
        } else {
            let bot = -h * 0.5 + 0.07;
            let top = match style {
                "arched" => h * 0.5 - 0.5,
                "gothic" => h * 0.5 - 0.866,
                _ => -bot,
            };
            let cols = match style {
                "shop" => 4,
                "gothic" => 3,
                _ => 2,
            };
            let rail = if style == "shop" {
                top * 0.38
            } else if style == "cottage" {
                top * 0.333
            } else {
                top
            };
            for i in 1..cols {
                let x = 0.852 * (i as f32 / cols as f32 - 0.5);
                bar(
                    b,
                    vec2(x, bot),
                    vec2(x, top + 0.005),
                    if cols == 2 { 0.054 } else { 0.032 },
                    0.068,
                );
            }
            bar(b, vec2(-0.427, rail), vec2(0.427, rail), 0.043, 0.064);
            match style {
                "arched" => {
                    for i in 1..4 {
                        let p = vec2(0., top);
                        bar(
                            b,
                            p,
                            p + Vec2::from_angle(i as f32 * PI * 0.25) * 0.422,
                            0.022,
                            0.059,
                        );
                    }
                    b.disc(Main, v(0., top, 0.053), 0.055, 0.036, 8);
                    bar(b, vec2(-0.42, -0.211), vec2(0.42, -0.211), 0.03, 0.063);
                }
                "gothic" => {
                    for (k, r) in [(0., 0.145), (-0.189, 0.093), (0.189, 0.093)] {
                        let y = if k == 0. { top + 0.426 } else { top + 0.178 };
                        b.at(v(k, y, 0.), Quat::IDENTITY, |b| {
                            b.plate(Main, &circle(n, r), &[circle(n, r - 0.029)], 0.048, 0.085)
                        });
                    }
                    for sign in [-1., 1.] {
                        bar(
                            b,
                            vec2(0.191 * sign, top),
                            vec2(0.191 * sign, top + 0.11),
                            0.025,
                            0.064,
                        );
                        bar(
                            b,
                            vec2(0.20 * sign, top + 0.252),
                            vec2(0.111 * sign, top + 0.354),
                            0.025,
                            0.064,
                        );
                    }
                    for i in -1..=1 {
                        let x = i as f32 * 0.284;
                        for d in [-1., 1.] {
                            bar(
                                b,
                                vec2(x + 0.135 * d, top - 0.116),
                                vec2(x, top + 0.018),
                                0.027,
                                0.063,
                            );
                        }
                    }
                }
                "cottage" => bar(b, vec2(-0.42, -rail), vec2(0.42, -rail), 0.029, 0.061),
                _ => (),
            }
            b.block(
                Main,
                v(0., -h * 0.5 + 0.018, 0.096),
                v(1.108, 0.079, 0.192),
                0.011,
            );
            if !b.low {
                b.block(
                    Metal,
                    v(0., -h * 0.5 - 0.026, 0.081),
                    v(1.036, 0.031, 0.151),
                    0.008,
                );
                for x in [-0.39, 0.39] {
                    b.block(
                        Main,
                        v(x, -h * 0.5 - 0.084, 0.046),
                        v(0.088, 0.108, 0.092),
                        if style == "arched" { 0. } else { 0.015 },
                    );
                }
            }
        }
        for side in [-1., 1.] {
            if shutters {
                b.at(v(side * 0.747, 0., 0.), rz(rng.jitter(2.7)), |b| {
                    for i in -1..=1 {
                        b.block(
                            if i == 0 { Main } else { Metal },
                            v(0.149 * i as f32, 0., 0.032),
                            v(0.144, h * 0.94 + rng.jitter(0.031), 0.064),
                            0.012,
                        )
                    }
                    for d in [-1., 1.] {
                        let y = d * h * 0.307;
                        b.block(
                            Dark,
                            v(-side * 0.012, y, 0.069),
                            v(0.471, 0.049, 0.026),
                            0.013,
                        );
                        if !b.low {
                            for x in [-0.171, 0.171] {
                                b.disc(Metal, v(x, y, 0.075), 0.013, 0.018, 5);
                            }
                        }
                    }
                })
            }
        }
    });
    let pane = if b.light { "FFAD51" } else { "123941" };
    Ok(["", "92613F", "372E2E", pane])
}

fn door(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let style = choice(o, "style", "plank|panel|arched|shop")?;
    let lit = flag(o, "lit", false)?;
    b.light = lit;
    let window = flag(o, "window", style == "shop" || lit)?;
    let panel = matches!(style, "panel" | "shop");
    let arched = style == "arched";
    let h = b.height(o, 2., 1.25, 3.2)?;
    let n = b.quality(24, 12);
    frame(b, style, h, n);
    b.plate(Dark, &opening(style, h, 0.063, n), &[], 0.001, 0.032);
    let bot = -h * 0.5 + 0.083;
    if !panel {
        let top = |x: f32| {
            if arched {
                h * 0.5 - 0.5 + (0.408_f32.powi(2) - x * x).max(0.).sqrt()
            } else {
                -bot
            }
        };
        let count = b.quality(7, 5);
        for i in 0..count {
            let x = -0.405 + 0.81 * i as f32 / count as f32;
            let a = x + 0.002;
            let c = x + 0.81 / count as f32 - 0.002;
            let slot = if rng.jitter(1.) > 0.32 { Main } else { Metal };
            let mut plank = vec![vec2(a, bot), vec2(c, bot), vec2(c, top(c))];
            if arched {
                for j in 1..n {
                    let x = 0.408 * (PI * j as f32 / n as f32).cos();
                    if x > a && x < c {
                        plank.push(vec2(x, top(x)));
                    }
                }
            }
            plank.push(vec2(a, top(a)));
            b.plate(slot, &plank, &[], 0.021, 0.071 + rng.jitter(0.005))
        }
        for y in [-h * 0.327, h * if arched { 0.153 } else { 0.321 }] {
            b.at(v(-0.441, y, 0.), Quat::IDENTITY, |b| {
                let strap = [
                    vec2(0., -0.037),
                    vec2(0.294, -0.016),
                    vec2(0.329, -0.043),
                    vec2(0.399, 0.),
                    vec2(0.329, 0.043),
                    vec2(0.294, 0.016),
                    vec2(0., 0.037),
                ];
                b.plate(Dark, &strap, &[], 0.063, 0.105);
                b.rod(
                    Dark,
                    v(0., -0.067, 0.112),
                    v(0., 0.067, 0.112),
                    0.027,
                    b.quality(7, 4),
                );
                if !b.low {
                    for x in [0.065, 0.164, 0.329] {
                        b.disc(
                            Accent,
                            v(x, 0., 0.101),
                            0.012,
                            0.012,
                            if arched { 5 } else { 6 },
                        );
                    }
                }
            })
        }
    } else {
        b.block(Metal, z(0.044), v(0.817, -2. * bot, 0.055), 0.012);
        for i in [-1., 1.] {
            for j in [-1., 1.] {
                if j > 0. && window {
                    continue;
                }
                b.at(v(i * 0.19, j * h * 0.213, 0.), Quat::IDENTITY, |b| {
                    b.frame(Main, 0.326, h * 0.358, 0.038, 0.053, 0.104);
                    b.relief(
                        Metal,
                        &rect(0.228, h * 0.34 - 0.086, 0.013),
                        0.061,
                        0.095,
                        0.817,
                    );
                });
            }
        }
    }
    if window {
        let (w, size, y) = if style == "shop" {
            (0.671, h * 0.37, 0.211 * h)
        } else {
            (0.394, 0.262, 0.212 * h)
        };
        b.at(v(0., y, 0.), Quat::IDENTITY, |b| {
            b.frame(Main, w, size, 0.04, 0.059, 0.128);
            b.block(
                if lit { Accent } else { Dark },
                z(0.084),
                v(w - 0.054, size - 0.055, 0.024),
                0.,
            );
            b.block(Glass, z(0.102), v(w - 0.072, size - 0.071, 0.011), 0.);
            for x in [-0.173, 0.173] {
                b.block(Main, v(x * w, 0., 0.112), v(0.021, size - 0.061, 0.023), 0.)
            }
            b.block(Main, z(0.116), v(w - 0.07, 0.024, 0.022), 0.);
        })
    }
    let handle = v(0.306, (-0.027 + rng.jitter(0.018)) * h, 0.069);
    b.at(handle, Quat::IDENTITY, |b| {
        b.block(Dark, z(0.024), v(0.081, 0.184, 0.049), 0.023);
        b.disc(
            if lit { Metal } else { Accent },
            v(0., 0.033, 0.036),
            0.022,
            0.061,
            b.quality(8, 5),
        );
        b.oval(
            if lit { Metal } else { Accent },
            v(0., 0.033, 0.102),
            v(0.045, 0.047, 0.039),
            b.quality(8, 5),
        );
        if !b.low {
            b.disc(
                if lit { Metal } else { Accent },
                v(0., -0.042, 0.043),
                0.015,
                0.013,
                6,
            );
        }
    });
    b.block(
        Main,
        v(0., -h * 0.5 + 0.009, 0.167),
        v(1.126, 0.081, 0.334),
        0.013,
    );
    if !b.low {
        b.block(
            Metal,
            v(0., -h * 0.5 - 0.048, 0.214),
            v(1.21, 0.054, 0.428),
            0.016,
        );
    }
    Ok(["", "935334", "352E30", "CC9440"])
}
fn ridge_caps(b: &mut Part, rng: &mut Seed, h: f32, scale: f32, thick: f32) {
    let count = b.quality(6, 4);
    let slices = b.quality(5, 3);
    let arc = |i| Vec2::from_angle(PI * i as f32 / slices as f32);
    let arch = (0..=slices)
        .map(arc)
        .chain((0..=slices).rev().map(|i| arc(i) * 0.68))
        .collect::<Vec<_>>();
    for i in 0..count {
        let span = 1. / count as f32;
        let x = (i as f32 + 0.5) * span - 0.5;
        let r = (0.72 + rng.jitter(0.036)) * scale;
        let slot = if i % 3 == 1 { Main } else { Accent };
        b.at(v(x, h * 0.5, thick * 1.2), ry(90.) * rz(90.), |b| {
            b.profile(
                slot,
                &arch,
                &[(r, -0.568 * span), (r * 0.845, 0.568 * span)],
            );
        })
    }
}

fn shingles(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let style = choice(o, "style", "wood|slate|clay|thatch")?;
    let ridge = flag(o, "ridge", false)?;
    let edge = flag(o, "edge", false)?;
    let h = b.height(o, 0.72, 0.18, 3.)?;
    let cols = o.count("cols", 3, 24)?.unwrap_or(b.quality(12, 9));
    let rows = o.count("rows", 2, 20)?.unwrap_or(b.quality(7, 5));
    let dx = 1. / cols as f32;
    let dy = h / rows as f32;
    let scale = dx.min(dy);
    let thick = 0.114 * scale;
    let tiles = cols * rows + rows / 2;
    let simple = b.low || tiles > 88;
    b.block(
        Dark,
        v(0., -0.065 * dy, thick * 0.67),
        v(1., h + 0.20 * dy, thick * 1.34),
        0.,
    );
    for j in 0..rows {
        let stagger = j % 2;
        // At very high counts a continuous course preserves the broken
        // eave line without spending twelve faces per tiny hidden box.
        if tiles > 205 || b.low && tiles > 120 {
            let mut outline = vec![vec2(-0.5, dy)];
            for k in 0..=cols {
                outline.push(vec2(k as f32 * dx - 0.5, dy * (rng.jitter(0.094) - 0.13)));
            }
            outline.push(vec2(0.5, dy));
            let y = j as f32 * dy - h * 0.5;
            b.at(
                v(0., y, thick * 2.),
                rx((-thick * 1.63 / dy).atan().to_degrees()),
                |b| b.plate(rng.tone(), &outline, &[], 0., thick),
            );
            continue;
        }
        let mut left = -0.5;
        for i in 0..cols + stagger {
            let right = if i + 1 == cols + stagger {
                0.5
            } else {
                -0.5 + dx * (i as f32 + 1. - 0.5 * stagger as f32 + rng.jitter(0.078))
            };
            let x = (left + right) * 0.5;
            let w = (right - left) * 0.983;
            left = right;
            let y = -h * 0.5 + j as f32 * dy + rng.jitter(0.061 * dy) - 0.073 * dy;
            let len = h.mul_add(0.5, -y).min(1.55 * dy);
            let slot = rng.tone();
            let lift = thick * (2.06 + rng.jitter(0.38));
            let tilt = (-lift / len).atan().to_degrees();
            b.at(
                v(x, y, lift + thick * 0.35),
                rx(tilt) * ry(rng.jitter(1.65)),
                |b| {
                    if style == "clay" && !simple {
                        let shape = [
                            vec2(-0.5, 0.04),
                            vec2(-0.22, 0.36),
                            vec2(0.15, 0.),
                            vec2(0.5, 0.12),
                            vec2(0.5, 0.28),
                            vec2(0.22, 0.21),
                            vec2(-0.167, 0.674),
                            vec2(-0.447, 0.49),
                        ];
                        let section: Vec<_> =
                            shape.iter().map(|p| *p * vec2(w, scale * 0.69)).collect();
                        b.at(O, rx(90.), |b| b.plate(slot, &section, &[], -len, 0.))
                    } else {
                        let r = w * 0.5;
                        let cut = w.min(scale)
                            * if style == "slate" {
                                0.31
                            } else {
                                0.095 + rng.jitter(0.045)
                            };
                        let mut tile = vec![vec2(-r, len)];
                        if simple {
                            tile.extend([vec2(-r, 0.), vec2(r, rng.jitter(0.04 * dy))]);
                        } else if style == "thatch" {
                            for k in 0..=5 {
                                tile.push(vec2(
                                    w * (k as f32 * 0.2 - 0.5),
                                    dy * (rng.jitter(0.071) - if k % 2 == 0 { 0.143 } else { 0. }),
                                ))
                            }
                        } else {
                            tile.extend([
                                vec2(-r, cut),
                                vec2(-r + cut * 0.78, rng.jitter(0.025 * dy)),
                                vec2(
                                    0.,
                                    if style == "slate" {
                                        -0.121 * scale
                                    } else {
                                        rng.jitter(0.056 * dy)
                                    },
                                ),
                                vec2(r - cut, rng.jitter(0.04 * dy)),
                                vec2(r, cut * 1.18),
                            ]);
                        }
                        tile.push(vec2(r, len));
                        b.plate(
                            slot,
                            &tile,
                            &[],
                            0.,
                            if style == "thatch" {
                                thick * 2.1
                            } else {
                                thick
                            },
                        );
                    }
                },
            )
        }
    }
    for x in [-0.49, 0.49] {
        b.block(
            Dark,
            v(x, -0.07 * dy, thick * 1.29),
            v(0.022, h + 0.2 * dy, thick * 2.58),
            0.,
        );
    }
    b.block(
        Dark,
        v(0., h * 0.5, thick * 1.134),
        v(1.002, dy * 0.16, thick * 2.268),
        0.,
    );
    if edge {
        for x in [-0.5, 0.5] {
            b.block(
                Metal,
                v(x, -0.022 * dy, thick * 1.9),
                v(0.322 * dx, h + 0.24 * dy, 3.8 * thick),
                0.003,
            )
        }
    }
    if ridge {
        ridge_caps(b, rng, h, scale, thick);
    }
    Ok(match style {
        "clay" => ["C35A32", "A4432C", "642D29", "DC7842"],
        "slate" => ["51627B", "3E4C66", "2B323D", "728599"],
        "thatch" => ["C89851", "AC783C", "724D33", "DFB765"],
        _ => ["925436", "783D2D", "4E3027", "AB6944"],
    })
}

fn stones(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let style = choice(o, "style", "quoin|arch|patch")?;
    let h = b.height(
        o,
        match style {
            "quoin" => 3.,
            "arch" => 0.5,
            _ => 0.707,
        },
        0.21,
        7.,
    )?;
    if style == "arch" {
        let n = b.quality(13, 9);
        let step = PI / n as f32;
        b.scale(v(1., 2. * h, 1.), |b| {
            for i in 0..n {
                let key = i == n / 2;
                let a = (i as f32 + 0.5) * step;
                let r = if key { 0.55 } else { 0.49 + rng.jitter(0.018) };
                let t = if key {
                    0.327
                } else {
                    0.372 + rng.jitter(0.007)
                };
                let s = if key { Accent } else { rng.tone() };
                let vtx = |x: f32, d: f32| Vec2::from_angle(x * step) * d - vec2(0.43, 0.);
                let shape = [
                    vtx(-0.461, t),
                    vtx(-0.47, r - 0.017),
                    vtx(-0.35, r),
                    vtx(0.391, r),
                    vtx(0.463, r - 0.01),
                    vtx(0.455, t),
                ];
                b.at(
                    (Vec2::from_angle(a) * 0.43).extend(0.),
                    rz(a.to_degrees()),
                    |b| {
                        b.relief(
                            s,
                            &shape,
                            0.,
                            if key {
                                0.121
                            } else {
                                0.084 + rng.jitter(0.014)
                            },
                            0.884,
                        )
                    },
                )
            }
        });
    } else {
        let quoin = style == "quoin";
        let rows = if quoin { 8 } else { 5 };
        let dy = h / rows as f32;
        for j in 0..rows {
            let y = (j as f32 + 0.5) * dy - h * 0.5;
            let cols = if quoin { 1 } else { [2, 3, 4, 3, 1][j] };
            let mut left = if quoin {
                0.
            } else {
                -0.125 * cols as f32 + rng.jitter(0.086)
            };
            for _ in 0..cols {
                let w = if quoin {
                    if j % 2 == 0 { 0.991 } else { 0.604 }
                } else {
                    0.25
                } + rng.jitter(0.021);
                let x = left + w * 0.5;
                let depth = if quoin { 0.135 } else { 0.04 } + rng.jitter(0.012);
                b.at(v(x, y, 0.), rz(rng.jitter(1.74)), |b| {
                    let r = if b.low {
                        0.
                    } else {
                        dy * (0.126 + rng.jitter(0.054))
                    };
                    b.relief(
                        rng.tone(),
                        &rect(w * 0.965, dy * 0.935, r),
                        0.,
                        depth,
                        0.874,
                    );
                });
                left += w;
                if quoin {
                    let d = 1.57 - w;
                    b.block(
                        Metal,
                        v(-0.058, y, -d * 0.5 + 0.046),
                        v(0.157, dy * 0.919, d + 0.139),
                        0.038,
                    )
                }
            }
        }
    }
    Ok(["", "948579", "72665C", "C9AE90"])
}

fn chimney(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let stone = choice(o, "style", "brick|stone")? == "stone";
    let pots = o.count("pots", 1, 3)?.unwrap_or(2);
    let h = b.height(o, 2.3, 1., 6.)?;
    let height = h - 0.58;
    let count = if stone { 6 } else { 9 };
    let dz = height / count as f32;
    b.block(Dark, z(height * 0.5), v(0.936, 0.632, height), 0.);
    for j in 0..count {
        let z = (j as f32 + 0.5) * dz;
        let first = if j % 2 == 0 { 0.34 } else { 0.61 } + rng.jitter(0.066);
        for (x, w) in [
            (first * 0.5 - 0.5, first),
            (0.5 - (1. - first) * 0.5, 1. - first),
        ] {
            b.at(
                v(x, 0., z),
                rz(rng.jitter(if stone { 1.92 } else { 0.89 })),
                |b| {
                    b.block(
                        rng.tone(),
                        O,
                        v(w - 0.017, 0.69 + rng.jitter(0.033), dz * 0.917),
                        0.021,
                    )
                },
            )
        }
    }
    b.block(Accent, z(height + 0.044), v(1.14, 0.842, 0.125), 0.039);
    if !b.low {
        b.block(Metal, z(height - 0.072), v(1.054, 0.736, 0.058), 0.015);
    }
    let n = b.quality(10, 6);
    for j in 0..pots {
        let r = 0.298 / (pots as f32).sqrt();
        let x = (j as f32 + 0.5) / pots as f32 - 0.5;
        b.at(v(x, 0., height + 0.078), ry(rng.jitter(3.)), |b| {
            b.scale(v(r, r, 1.), |b| {
                b.spin(
                    Main,
                    n,
                    if b.low {
                        &[(0.92, 0.), (0.68, 0.493), (0.49, 0.493), (0.48, 0.18)]
                    } else {
                        &[
                            (0.986, 0.),
                            (0.97, 0.081),
                            (0.742, 0.164),
                            (0.676, 0.363),
                            (0.75, 0.492),
                            (0.545, 0.492),
                            (0.51, 0.172),
                        ]
                    },
                );
                b.disc(Dark, z(0.153), 0.574, 0.052, n);
                if !b.low {
                    b.ring(Metal, 0.727, 0.073, 0.439, n);
                }
            })
        });
    }
    Ok(if stone {
        ["978578", "79695E", "5E514D", "BDAB99"]
    } else {
        ["B85334", "914536", "5A433C", "D08453"]
    })
}
fn awning(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let d = o
        .number("d", 0.12 * b.w, 1.5 * b.w)?
        .map_or(0.465, |d| d / b.w);
    let n = b.quality(11, 9);
    let w = 1. / n as f32;
    let fall = d * 0.50;
    let dip = d * (0.096 + rng.jitter(0.021));
    for i in 0..n {
        let s = if i % 2 == 0 { Main } else { Accent };
        let x = w * (i as f32 + 0.5) - 0.5;
        let path = |t: f32| vec2(t * d, -fall * t - 4. * dip * t * (1. - t));
        let steps = b.quality(5, 2);
        let mut side = vec![];
        for j in 0..=steps {
            side.push(path(j as f32 / steps as f32) - vec2(0., 0.007))
        }
        for j in (0..=steps).rev() {
            side.push(path(j as f32 / steps as f32))
        }
        b.at(v(x, 0., 0.), ry(-90.), |b| {
            b.plate(s, &side, &[], -w * 0.499, w * 0.499)
        });
        let steps = b.quality(8, 3);
        let mut hem = vec![vec2(-w * 0.5, 0.)];
        for j in 0..=steps {
            let a = PI * j as f32 / steps as f32;
            hem.push(vec2(-a.cos() * w * 0.5, -w * (0.401 + 0.414 * a.sin())));
        }
        hem.push(vec2(w * 0.5, 0.));
        b.at(v(x, -fall - 0.001, d), rx(2. + rng.jitter(1.9)), |b| {
            b.plate(s, &hem, &[], -0.006, 0.002)
        });
    }
    b.rod(
        Dark,
        v(-0.51, -fall - 0.012, d - 0.011),
        v(0.51, -fall - 0.012, d - 0.011),
        0.013,
        b.quality(8, 5),
    );
    b.block(Metal, v(0., -0.009, 0.009), v(1.035, 0.044, 0.018), 0.003);
    for x in [-0.468, 0.468] {
        b.block(
            Dark,
            v(x, -fall * 0.737, 0.012),
            v(0.038, fall * 1.55, 0.024),
            0.,
        );
        b.rod(
            Metal,
            v(x, -fall * 1.387, 0.01),
            v(x, -fall - 0.014, d - 0.011),
            0.01,
            6,
        );
        if !b.low {
            b.rod(
                Metal,
                v(x, -fall * 0.57, 0.015),
                v(x, -fall * 1.22 - 0.006, d * 0.417),
                0.007,
                5,
            );
            b.oval(
                Accent,
                v(x.signum() * 0.514, -fall - 0.012, d - 0.011),
                Vec3::splat(0.018),
                6,
            )
        }
    }
    Ok(["AC3733", "8A552F", "413036", "FFE4AE"])
}
fn shield() -> Vec<Vec2> {
    vec![
        vec2(0., -0.567),
        vec2(0.29, -0.403),
        vec2(0.439, -0.17),
        vec2(0.5, 0.34),
        vec2(0.236, 0.362),
        vec2(0., 0.484),
        vec2(-0.236, 0.362),
        vec2(-0.5, 0.34),
        vec2(-0.439, -0.17),
        vec2(-0.29, -0.403),
    ]
}
fn sign(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let style = choice(o, "style", "board|shield|round")?;
    let shape = match style {
        "board" => rect(1., 0.6, 0.079),
        "shield" => shield(),
        _ => circle(b.quality(16, 12), 0.5),
    };
    b.block(Dark, z(0.029), v(0.11, 0.514, 0.058), 0.034);
    b.rod(
        Dark,
        v(0., 0.071, 0.038),
        v(0., 0.071, 1.338),
        0.024,
        b.quality(7, 5),
    );
    b.oval(
        Metal,
        v(0., 0.071, 1.344),
        v(0.049, 0.048, 0.067),
        b.quality(6, 5),
    );
    if !b.low {
        for y in [-0.178, 0.183] {
            b.disc(Metal, v(0., y, 0.05), 0.022, 0.033, 5)
        }
        b.tube(
            Dark,
            0.017,
            5,
            &[
                v(0., 0.071, 0.076),
                v(0., 0.245, 0.087),
                v(0., 0.363, 0.167),
                v(0., 0.408, 0.29),
                v(0., 0.349, 0.467),
                v(0., 0.159, 0.754),
                v(0., 0.093, 0.941),
                v(0., 0.093, 1.096),
                v(0., 0.149, 1.179),
                v(0., 0.231, 1.176),
                v(0., 0.266, 1.112),
                v(0., 0.228, 1.071),
            ],
        )?;
    }
    b.at(v(0., 0., 0.722), ry(-90.), |b| {
        let off = if style == "board" { 0.533 } else { 0.608 };
        b.at(v(0., -off, 0.), rz(rng.jitter(1.8)), |b| {
            b.plate(Main, &shape, &[], -0.039, 0.039);
            let inside = shape.iter().map(|p| *p * 0.912).collect::<Vec<_>>();
            b.plate(
                Metal,
                &shape.iter().map(|p| *p * 1.009).collect::<Vec<_>>(),
                &[inside],
                -0.046,
                0.046,
            );
            if !b.low {
                let r = if style == "board" { 0.391 } else { 0.265 };
                for x in [-r, r] {
                    for y in [-0.191, 0.191] {
                        b.disc(Accent, v(x, y, -0.048), 0.019, 0.096, 5);
                    }
                }
            }
        });
        for x in [-0.298, 0.298] {
            if b.low {
                b.rod(Dark, v(x, 0.07, 0.), v(x, -0.29, 0.), 0.014, 4);
            } else {
                for i in 0..4 {
                    b.at(
                        v(x, 0.053 - i as f32 * 0.102, 0.),
                        ry(if i % 2 == 0 { 0. } else { 90. }),
                        |b| {
                            b.scale(v(0.57, 1., 1.), |b| {
                                b.plate(Dark, &circle(6, 0.075), &[circle(6, 0.055)], -0.008, 0.008)
                            })
                        },
                    );
                }
            }
        }
    });
    Ok(["", "A67436", "343039", "E9BA65"])
}
fn lantern(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let style = choice(o, "style", "wall|hanging|standing")?;
    b.light = flag(o, "lit", false)?;
    let (base, pose) = match style {
        "wall" => {
            b.block(Dark, z(0.079), v(0.31, 0.909, 0.158), 0.085);
            b.rod(Dark, v(0., 0.299, 0.124), v(0., 0.299, 0.97), 0.057, 6);
            b.rod(Metal, v(0., -0.151, 0.103), v(0., 0.299, 0.706), 0.038, 5);
            (v(0., -1.716, 0.839), rx(-90.))
        }
        "hanging" => {
            b.disc(Dark, O, 0.258, 0.131, 8);
            b.rod(Metal, z(0.111), z(0.649), 0.041, 6);
            (z(2.586), rx(180.))
        }
        _ => (O, Quat::IDENTITY),
    };
    let spin = rng.jitter(9.);
    b.at(base, pose * rz(spin), |b| {
        let n = 6;
        b.spin(
            Dark,
            n,
            &[(0.397, 0.), (0.454, 0.081), (0.447, 0.168), (0.363, 0.236)],
        );
        b.spin(Glass, n, &[(0.333, 0.216), (0.438, 1.216)]);
        b.spin(
            if b.light { Accent } else { Dark },
            n,
            &[(0.261, 0.19), (0.355, 1.167)],
        );
        for p in circle(n, 1.) {
            b.rod(
                Dark,
                (p * 0.325).extend(0.182),
                (p * 0.439).extend(1.217),
                0.034,
                4,
            );
        }
        b.spin(
            Dark,
            n,
            &[
                (0.497, 1.14),
                (0.571, 1.211),
                (0.281, 1.432),
                (0.155, 1.613),
            ],
        );
        b.disc(Metal, z(1.567), 0.193, 0.083, b.quality(9, 6));
        if !b.low {
            b.ring(Metal, 0.429, 0.024, 0.139, n);
            b.ring(Metal, 0.541, 0.024, 1.228, n);
            b.ring(Dark, 0.405, 0.025, 0.866, n);
            for p in circle(6, 0.295) {
                b.oval(Metal, p.extend(1.409), Vec3::splat(0.041), 5);
            }
        }
        b.at(z(1.821), rx(90.), |b| {
            b.plate(
                Metal,
                &circle(b.quality(12, 7), 0.216),
                &[circle(b.quality(12, 7), 0.14)],
                -0.031,
                0.031,
            )
        })
    });
    Ok([
        "",
        "A67436",
        "342F35",
        if b.light { "FFAE3D" } else { "719DAC" },
    ])
}
fn flowers(b: &mut Part, rng: &mut Seed) -> Colors {
    b.block(Main, v(0., -0.06, 0.12), v(0.958, 0.18, 0.24), 0.024);
    b.block(Dark, v(0., 0.028, 0.123), v(0.995, 0.047, 0.246), 0.011);
    b.block(Main, v(0., 0.033, 0.126), v(0.937, 0.041, 0.249), 0.009);
    for x in [-0.36, 0.36] {
        b.block(Dark, v(x, -0.076, 0.247), v(0.039, 0.215, 0.019), 0.);
        b.rod(Dark, v(x, -0.29, 0.013), v(x, -0.143, 0.24), 0.019, 5);
    }
    let n = b.quality(6, 4);
    for i in 0..n {
        let x = ((i as f32 + 0.5) / n as f32 - 0.5) * 0.94;
        let p = v(x, 0.043, 0.113 + rng.jitter(0.048));
        let bud = p + v(
            rng.jitter(0.054),
            0.134 + rng.jitter(0.069),
            0.075 + rng.jitter(0.084),
        );
        b.rod(Metal, p, bud, 0.014, 4);
        for k in 0..b.quality(3, 2) {
            let a = 120. * k as f32 + rng.jitter(38.);
            let tip = p + ry(a) * v(0.133 + rng.jitter(0.054), 0.089 + rng.jitter(0.09), 0.);
            b.at(
                p,
                Quat::from_rotation_arc(Vec3::Z, (tip - p).normalize()),
                |b| {
                    b.scale(v(1., 0.432, 1.), |b| {
                        b.spin(
                            Metal,
                            4,
                            &[
                                (0.009, 0.),
                                (0.064, p.distance(tip) * 0.627),
                                (0.008, p.distance(tip)),
                            ],
                        )
                    })
                },
            )
        }
        b.at(bud, rx(-26. + rng.jitter(33.)) * ry(rng.jitter(43.)), |b| {
            let mut petals = circle(b.quality(10, 6), 0.063);
            for p in petals.iter_mut().step_by(2) {
                *p *= 0.49;
            }
            b.plate(Accent, &petals, &[], -0.022, 0.015);
            if !b.low {
                b.disc(Main, z(0.012), 0.019, 0.018, 5);
            }
        })
    }
    ["D2994A", "487633", "603729", "E44155"]
}
fn column(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let style = choice(o, "style", "doric|ionic|broken")?;
    let broken = style == "broken";
    let h = b.height(o, if broken { 2.45 } else { 5.4 }, 1.5, 15.)?;
    let n = b.quality(18, 9);
    b.relief(Main, &rect(1., 1., 0.023), 0., 0.134, 0.948);
    b.spin(
        Main,
        n,
        &[
            (0.47, 0.124),
            (0.448, 0.221),
            (0.369, 0.285),
            (0.359, 0.393),
        ],
    );
    if !b.low {
        b.ring(Metal, 0.406, 0.056, 0.256, n);
    }
    let mut flute = circle(b.quality(48, 24), 0.353);
    for (i, p) in flute.iter_mut().enumerate() {
        if i % 2 == 0 {
            *p *= 0.854 + rng.jitter(0.022);
        }
    }
    let top = if broken { h } else { h - 0.402 };
    b.profile(
        Main,
        &flute,
        &[
            (1., 0.329),
            (0.994, 0.329 + (top - 0.329) * 0.317),
            (0.846, top),
        ],
    );
    if broken {
        let phi = rng.jitter(4.);
        b.warp(|p| {
            if p.z < h - 0.001 {
                return p;
            }
            let a = p.y.atan2(p.x);
            v(
                p.x,
                p.y,
                p.z - 0.19 + p.x * 0.62 + 0.106 * (a * 4. + phi).sin() + 0.06 * (a * 9.).cos(),
            )
        });
    } else {
        b.spin(
            Main,
            n,
            &[
                (0.315, top - 0.087),
                (0.334, top - 0.031),
                (0.33, top + 0.063),
                (0.46, h - 0.134),
                (0.461, h - 0.072),
            ],
        );
        b.relief(Main, &rect(1., 1., 0.027), h - 0.105, h, 0.939);
        if !b.low {
            b.ring(Metal, 0.317, 0.028, top, n);
        }
        if style == "ionic" {
            for x in [-1., 1.] {
                let y = h - 0.234;
                b.rod(
                    Main,
                    v(x * 0.37, -0.436, y),
                    v(x * 0.37, 0.436, y),
                    0.168,
                    b.quality(12, 7),
                );
                for d in [-1., 1.] {
                    b.at(v(x * 0.37, d * 0.436, y), rx(90.), |b| {
                        b.ring(Metal, 0.105, 0.029, 0., b.quality(10, 6));
                        b.disc(Main, z(-0.042), 0.047, 0.084, 6);
                    })
                }
            }
        }
    }
    Ok(["", "C49D6D", "867665", "D6C19A"])
}
fn finial(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let style = choice(o, "style", "spire|ball|cross|crocket")?;
    let n = b.quality(12, 6);
    b.relief(Main, &rect(1., 1., 0.066), 0., 0.174, 0.887);
    b.spin(
        Main,
        n,
        &[
            (0.431, 0.167),
            (0.286, 0.289),
            (0.198, 0.518),
            (0.278, 0.655),
        ],
    );
    if !b.low {
        b.ring(Metal, 0.294, 0.069, 0.653, n);
    }
    let h = 1.067 + rng.jitter(0.061);
    match style {
        "ball" => b.oval(Main, z(h - 0.048), v(0.494, 0.494, 0.465), b.quality(16, 8)),
        "cross" => {
            let mut p = vec![];
            for i in 0..4 {
                let len = if i == 0 { 0.67 } else { 0.469 };
                for q in [
                    vec2(-0.077, 0.079),
                    vec2(-0.081, len * 0.746),
                    vec2(-0.149, len),
                    vec2(0.149, len),
                    vec2(0.081, len * 0.746),
                ] {
                    p.push(Vec2::from_angle(i as f32 * PI * 0.5).rotate(vec2(q.x, -q.y)))
                }
            }

            // Four flared tips around a narrow crossing.
            b.at(z(1.30), rx(90.), |b| {
                b.relief(Main, &p, -0.074, 0.074, 0.9);
                b.disc(Metal, z(0.054), 0.133, 0.059, n);
                b.oval(
                    Accent,
                    z(0.113),
                    v(0.091, 0.09, 0.045 + rng.jitter(0.011)),
                    b.quality(8, 5),
                );
            })
        }
        _ => {
            b.spin(
                Main,
                n,
                &[
                    (0.245, 0.633),
                    (0.337, h - 0.161),
                    (0.279, h),
                    (0.026, 2.08),
                ],
            );
            if !b.low {
                b.oval(Accent, z(2.063), Vec3::splat(0.068), 8);
            }
            if style == "crocket" {
                for j in 0..b.quality(2, 1) {
                    for i in 0..4 {
                        b.at(
                            z(0.891 + j as f32 * 0.463),
                            rz(90. * i as f32 + 45. * j as f32),
                            |b| {
                                b.at(v(0.19 - j as f32 * 0.09, 0., 0.), ry(47.), |b| {
                                    b.spin(Metal, 5, &[(0.055, 0.), (0.122, 0.249), (0.015, 0.427)])
                                });
                                b.oval(
                                    Main,
                                    v(0.426 - j as f32 * 0.09, 0., 0.217),
                                    v(0.066, 0.076, 0.111),
                                    5,
                                )
                            },
                        )
                    }
                }
            }
        }
    }
    Ok(["", "A67436", "4F4036", "E8BD68"])
}

fn ornament(b: &mut Part, o: &mut Options, rng: &mut Seed) -> Res<Colors> {
    let style = choice(o, "style", "rosette|scroll|crest|lionhead|border")?;
    let n = b.quality(12, 8);
    match style {
        "rosette" => {
            let mut shape = circle(b.quality(32, 16), 0.494);
            for p in shape.iter_mut().step_by(2) {
                *p *= 0.86;
            }
            b.relief(Main, &shape, 0., 0.057, 0.9);
            for i in 0..8 {
                b.at(O, rz(i as f32 * 45. + rng.jitter(1.93)), |b| {
                    b.at(v(0.254, 0., 0.068), ry(9.), |b| {
                        b.oval(Metal, O, v(0.177, 0.084, 0.062), b.quality(7, 5))
                    })
                });
            }
            b.ring(Dark, 0.131, 0.021, 0.131, n);
            b.oval(Accent, z(0.129), v(0.118, 0.118, 0.084), b.quality(8, 6));
        }
        "scroll" => {
            let count = b.quality(24, 13);
            let turns = 1.32 + rng.jitter(0.07);
            for i in [0., 180.] {
                let mut curve = vec![];
                for j in 0..=count {
                    let t = j as f32 / count as f32;
                    let a = PI + t * TAU * turns;
                    let r = 0.244 - 0.214 * t;
                    curve.push(vec2(0.244, 0.) + Vec2::from_angle(a) * r);
                }
                let path: Vec<_> = curve.iter().map(|p| rz(i) * p.extend(0.037)).collect();
                b.tube(Metal, 0.036, b.quality(6, 4), &path)?;
                b.oval(Accent, *path.last().unwrap(), Vec3::splat(0.047), 5);
                b.at(O, rz(i), |b| {
                    b.plate(
                        Main,
                        &[
                            vec2(-0.057, 0.),
                            vec2(0.034, -0.207),
                            vec2(0.18, -0.31),
                            vec2(0.135, -0.228),
                            vec2(0.018, 0.),
                        ],
                        &[],
                        0.,
                        0.046,
                    );
                })
            }
            b.disc(Accent, O, 0.064, 0.089, 8);
        }
        "crest" => {
            b.relief(Main, &shield(), 0., 0.098, 0.893);
            if !b.low {
                b.profile(Dark, &shield(), &[(0.829, 0.089), (0.818, 0.117)]);
            }
            b.profile(Metal, &shield(), &[(0.767, 0.084), (0.763, 0.132)]);
            let lily = [
                vec2(0., -0.308),
                vec2(0.066, -0.194),
                vec2(0.057, -0.14),
                vec2(0.122, -0.012),
                vec2(0.217, -0.082),
                vec2(0.245, 0.019),
                vec2(0.155, 0.087),
                vec2(0.057, 0.015),
                vec2(0.1, 0.165),
                vec2(0., 0.305),
                vec2(-0.1, 0.165),
                vec2(-0.057, 0.015),
                vec2(-0.155, 0.087),
                vec2(-0.245, 0.019),
                vec2(-0.217, -0.082),
                vec2(-0.122, -0.012),
                vec2(-0.057, -0.14),
                vec2(-0.066, -0.194),
            ];
            b.relief(Accent, &lily, 0.129, 0.203, 0.849 + rng.jitter(0.05));
            b.block(Main, v(0., -0.108, 0.198), v(0.24, 0.063, 0.05), 0.016)
        }
        "lionhead" => {
            let mut mane = circle(b.quality(32, 20), 0.5);
            for (i, p) in mane.iter_mut().enumerate() {
                *p *= if i % 2 == 0 { 1. } else { 0.802 } + rng.jitter(0.05);
                p.y = p.y * 1.104 - 0.044;
            }
            b.profile(Main, &mane, &[(0.959, 0.), (1., 0.097), (0.548, 0.223)]);
            b.oval(
                Metal,
                v(0., 0.017, 0.174),
                v(0.289, 0.346, 0.145),
                b.quality(10, 6),
            );
            for x in [-1., 1.] {
                b.oval(Metal, v(x * 0.262, 0.226, 0.172), v(0.11, 0.121, 0.056), 6);
                b.oval(Dark, v(x * 0.137, 0.048, 0.307), v(0.048, 0.039, 0.031), 5);
                b.at(v(x * 0.133, 0.118, 0.305), rz(22. * x), |b| {
                    b.oval(Metal, O, v(0.137, 0.055, 0.061), 6)
                });
                b.oval(
                    Accent,
                    v(x * 0.073, -0.127, 0.34),
                    v(0.113, 0.089, 0.092),
                    b.quality(8, 6),
                );
            }
            b.oval(Metal, v(0., -0.206, 0.288), v(0.145, 0.092, 0.091), 6);
            b.oval(Dark, v(0., -0.066, 0.401), v(0.084, 0.051, 0.067), 6);
            // Knocker hangs below the muzzle.
            b.at(v(0., -0.309, 0.), Quat::IDENTITY, |b| {
                b.ring(Accent, 0.125, 0.024, 0.356, n)
            });
        }
        _ => unreachable!(),
    }
    Ok(["", "B27C3B", "503429", "EDC373"])
}
/// Two attached ends, in normalized widths relative to the first pivot.
/// Timber and mouldings follow the face. Fence posts and stair risers stay
/// plumb, including on an uphill or downhill run.
pub(super) fn span(
    b: &mut Part,
    kind: &str,
    o: &mut Options,
    places: &snap::Places,
    seed: u32,
) -> Res<Colors> {
    if !places.vias.is_empty() {
        return Err(format!("use exactly two points at=start/end for {kind}"));
    }
    let start = &places.mounts[0];
    let delta = (places.mounts[1].p - start.p) / b.w;
    let rng = &mut Seed(seed);
    if !delta.is_finite() || delta.length() < 0.25 {
        return Err("separate the two ends by at least a quarter width or use a smaller w=".into());
    }
    if matches!(kind, "beam" | "ornament") {
        let length = delta.length();
        let x = delta.normalize();
        let y = start
            .frame
            .z_axis
            .cross(x)
            .try_normalize()
            .ok_or("give two points along the mounting face")?;
        let frame = Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)));
        if kind == "beam" {
            b.at(O, frame, |b| {
                b.at(z(0.5), ry(90.), |b| {
                    let mut outline = rect(1., 1., b.quality(0.13, 0.));
                    for p in &mut outline {
                        if p.x < 0. {
                            p.x += rng.jitter(0.058);
                        }
                        p.y += rng.jitter(0.033);
                    }
                    let mut steps = vec![(1., 0.)];
                    if !b.low {
                        steps.extend([(0.937, length * 0.36), (0.99, length * 0.655)])
                    }
                    steps.push((1., length));
                    b.profile(Main, &outline, &steps);
                });
                if !b.low {
                    for (u, k) in [(0.145, 1.), (0.699, -1.)] {
                        let y = k * (0.215 + rng.jitter(0.052));
                        let a = length * u;
                        let c = length * (u + 0.166);
                        b.plate(
                            Dark,
                            &[
                                vec2(a, y),
                                vec2((a + c) * 0.5, y - 0.044),
                                vec2(c, y - 0.006),
                                vec2((a + c) * 0.5, y - 0.019),
                            ],
                            &[],
                            0.896,
                            1.029,
                        );
                    }
                }
                let inset = (length * 0.218).min(0.847);
                for x in [inset, length - inset] {
                    let r = (length * 0.131).min(0.121);
                    let y = rng.jitter(0.151);
                    b.at(v(x, y, 0.797), rz(rng.jitter(45.)), |b| {
                        if b.low {
                            b.disc(Dark, O, r, 0.344, 5)
                        } else {
                            b.spin(Dark, 8, &[(r, 0.), (r, 0.302), (r * 0.802, 0.344)])
                        }
                    });
                }
            });
            Ok(["", "A67436", "55301F", "C2813D"])
        } else {
            choice(o, "style", "border")?;
            let count = (length * 1.294).round().clamp(1., 64.) as usize;
            let pitch = length / count as f32;
            b.at(O, frame, |b| {
                b.block(Main, v(length * 0.5, 0., 0.071), v(length, 1., 0.142), 0.);
                for y in [-0.417, 0.417] {
                    b.block(
                        Metal,
                        v(length * 0.5, y, 0.174),
                        v(length, 0.082, 0.098),
                        0.,
                    )
                }
                for i in 0..count {
                    let x = (i as f32 + 0.5) * pitch;
                    let a = rng.jitter(4.);
                    b.at(v(x, 0., 0.135), rz(a), |b| {
                        b.relief(
                            Metal,
                            &[
                                vec2(0., -0.34),
                                vec2(0.482 * pitch, 0.),
                                vec2(0., 0.34),
                                vec2(-0.482 * pitch, 0.),
                            ],
                            0.,
                            0.105,
                            0.687,
                        );
                        if !b.low {
                            b.oval(Accent, z(0.11), v(0.136 * pitch, 0.119, 0.074), 6);
                        }
                    })
                }
            });
            Ok(["", "B27C3B", "483634", "E7B968"])
        }
    } else {
        let l = delta.truncate().length();
        if l < 0.24 {
            return Err("separate the two ends horizontally by at least 0.24 widths".into());
        }
        let down = delta.z < 0.;
        let (origin, up) = if down { (delta, -delta) } else { (O, delta) };
        let colors = if kind == "stairs" {
            let wood = choice(o, "style", "stone|wood")? == "wood";
            let rise = up.z;
            if rise < 0.045 {
                return Err("stairs need two different landing heights".into());
            }
            let steps = o
                .count("steps", 2, 48)?
                .unwrap_or((rise * b.w / 0.175).round().clamp(2., 32.) as usize);
            let dx = l / steps as f32;
            let dz = rise / steps as f32;
            b.at(origin, rz(up.truncate().to_angle().to_degrees()), |b| {
                for j in 0..steps {
                    let z = (j + 1) as f32 * dz;
                    // Project the nosing past the riser even on the two
                    // end treads where the regular spacing is clipped.
                    let a = if j == 0 {
                        if wood { 0.026 * dx } else { 0. }
                    } else {
                        (j as f32 + 0.004) * dx
                    };
                    let c = if j + 1 == steps {
                        l
                    } else {
                        (j as f32 + 0.996) * dx
                    };
                    let x = (a + c) * 0.5;
                    let width = 1. + rng.jitter(0.018);
                    let depth = if wood { dz * 0.29 } else { z };
                    b.block(
                        if wood {
                            if rng.jitter(1.) < 0.53 { Main } else { Accent }
                        } else {
                            rng.tone()
                        },
                        v(x, 0., z - depth * 0.5),
                        v(c - a, width, depth),
                        0.011,
                    );
                    if !b.low {
                        b.block(
                            if wood { Dark } else { Main },
                            v(a + dx * 0.052, 0., z - 0.141 * dz),
                            v(dx * 0.152, width * 1.023, dz * 0.235),
                            0.006,
                        );
                        if wood {
                            for y in [-0.392, 0.392] {
                                b.disc(Metal, v(x, y, z - 0.04 * dz), 0.013, 0.045 * dz, 5)
                            }
                        }
                    }
                }
                if wood {
                    b.block(
                        Dark,
                        v(dx * 0.075, 0., dz * 0.39),
                        v(dx * 0.15, 0.899, dz * 0.78),
                        0.,
                    );
                    for y in [-0.39, 0.39] {
                        b.at(v(0., y, 0.), rx(90.), |b| {
                            b.plate(
                                Dark,
                                &[
                                    vec2(dx * 0.047, 0.),
                                    vec2(dx * 0.98, 0.),
                                    vec2(l - dx * 0.043, rise - dz * 0.98),
                                    vec2(l - dx * 0.043, rise - dz * 0.18),
                                    vec2(dx * 0.9, 0.89 * dz),
                                    vec2(dx * 0.047, 0.89 * dz),
                                ],
                                &[],
                                -0.044,
                                0.044,
                            )
                        });
                    }
                }
            });
            if wood {
                ["A96332", "414149", "573528", "C07B43"]
            } else {
                ["", "978E83", "534A43", "BAAB99"]
            }
        } else {
            let style = choice(o, "style", "picket|rail|iron")?;
            let iron = style == "iron";
            let h = b.height(o, 8.5, 2., 40.)?;
            if l < 2.5 {
                return Err("a fence needs at least 2.5 widths between posts".into());
            }
            b.at(origin, rz(up.truncate().to_angle().to_degrees()), |b| {
                let count = (l / 15.).ceil().clamp(1., 32.) as usize;
                for j in 0..=count {
                    let t = j as f32 / count as f32;
                    let high = h * (1.031 + rng.jitter(0.028));
                    b.at(v(t * l, 0., t * up.z), Quat::IDENTITY, |b| {
                        let post = rect(1., 1., b.quality(0.083, 0.));
                        b.profile(Main, &post, &[(1., 0.), (1., high - 0.37), (0.395, high)]);
                        if !b.low {
                            b.block(Metal, z(high - 0.507), v(1.122, 1.122, 0.161), 0.033);
                        }
                        if iron {
                            b.oval(Accent, z(high + 0.113), Vec3::splat(0.314), b.quality(7, 5));
                        }
                    });
                }
                for f in [0.259, 0.749] {
                    let r = if iron { 0.125 } else { 0.307 };
                    b.at(
                        v(l * 0.5, 0.017, up.z * 0.5 + h * f),
                        ry(-up.z.atan2(l).to_degrees()),
                        |b| {
                            b.block(
                                if iron { Main } else { Dark },
                                O,
                                v(up.length(), 0.298, 2. * r),
                                0.,
                            )
                        },
                    );
                }
                if style != "rail" {
                    let per = ((l / count as f32 - 1.) / 1.56).round().clamp(1., 12.) as usize;
                    for j in 0..count {
                        for i in 0..per {
                            let x = j as f32 * l / count as f32
                                + 0.5
                                + (l / count as f32 - 1.) * (i as f32 + 0.5) / per as f32;
                            let high = h * (0.88 + rng.jitter(0.049));
                            let a = if iron { 0. } else { rng.jitter(2.43) };
                            b.at(
                                v(x, if iron { 0. } else { -0.204 }, up.z * x / l),
                                ry(a),
                                |b| {
                                    if iron {
                                        b.disc(Main, z(0.14), 0.11, high, b.quality(5, 4));
                                        if b.low {
                                            b.spin(
                                                Accent,
                                                4,
                                                &[(0.27, high), (0.027, high + 0.817)],
                                            )
                                        } else {
                                            b.spin(
                                                Accent,
                                                4,
                                                &[
                                                    (0.096, high),
                                                    (0.297, high + 0.27),
                                                    (0.027, high + 0.817),
                                                ],
                                            );
                                        }
                                    } else {
                                        b.at(O, rx(90.), |b| {
                                            b.plate(
                                                if rng.jitter(1.) > 0.57 { Accent } else { Main },
                                                &[
                                                    vec2(-0.476, 0.169),
                                                    vec2(0.476, 0.169),
                                                    vec2(0.476, high - 0.488),
                                                    vec2(0., high),
                                                    vec2(-0.476, high - 0.488),
                                                ],
                                                &[],
                                                -0.096,
                                                0.096,
                                            );
                                            if !b.low {
                                                for f in [0.259, 0.749] {
                                                    b.disc(
                                                        Metal,
                                                        v(0., h * f, 0.069),
                                                        0.075,
                                                        0.066,
                                                        5,
                                                    )
                                                }
                                            }
                                        })
                                    }
                                },
                            )
                        }
                    }
                }
            });
            if iron {
                ["414149", "A67436", "302C33", "CC9440"]
            } else {
                ["", "694634", "79422A", "C2813D"]
            }
        };
        Ok(colors)
    }
}
