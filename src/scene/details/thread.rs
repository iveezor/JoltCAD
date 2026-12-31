//! Hanging silk, woven fringe and eyelet lacing.
use super::*;
use props::{Colors, Seed};

pub(super) fn build(
    b: &mut Part,
    kind: &str,
    o: &mut Options,
    places: &snap::Places,
    seed: u32,
) -> Res<Colors> {
    if kind == "laces" {
        let a = &places.mounts[0];
        let delta = (places.mounts[1].p - a.p) / b.w;
        let length = delta.length();
        if !places.vias.is_empty() || !(0.7..=16.).contains(&length) {
            return Err("give two lace ends 0.7 to 16 widths apart".into());
        }
        let y = delta / length;
        let x = y
            .cross(a.frame.z_axis)
            .try_normalize()
            .ok_or("run along the front")?;
        let n = ((length * 2.3).round() as usize + 1).clamp(3, b.quality(8, 5));
        let rows: Vec<_> = (0..n)
            .map(|i| (delta * (i as f32 / (n - 1) as f32), x.cross(y)))
            .collect();
        lace(b, x, &rows, 1., false);
        if places.attached() {
            let n = x.cross(y);
            let w = b.w;
            b.warp(|p| {
                let q = a.p + (p - n * p.dot(n)) * w;
                p + n
                    * (places
                        .surface(q, n, (length * 0.5 + 1.) * w)
                        .unwrap_or_default()
                        / w)
            });
        }
        return Ok(["895036", "CC9440", "322121", "EFD3A0"]);
    }
    let fringe = choice(o, "style", "tassel|fringe")? == "fringe";
    let h = b.height(o, if fringe { 1.45 } else { 3.35 }, 1., 10.)?;
    let cap = flag(o, "cap", false)?;
    let mut rng = Seed(seed);
    if fringe {
        let (q, l) = places.edge(b.w)?;
        b.at(O, q, |b| border(b, l, h, cap, &mut rng));
    } else {
        b.at(z(0.205), rx(-90.), |b| tassel(b, h, cap, &mut rng));
    }
    Ok(["BC3342", "E5B65E", "7D1A36", "E3564A"])
}

fn border(b: &mut Part, l: f32, h: f32, cap: bool, rng: &mut Seed) {
    b.block(Main, v(l * 0.5, -0.084, 0.05), v(l, 0.168, 0.1), 0.021);
    b.rod(
        if cap { Metal } else { Accent },
        v(0., -0.134, 0.094),
        v(l, -0.134, 0.094),
        0.036,
        b.quality(8, 5),
    );
    let n = ((l * 14.).round() as usize).clamp(8, 82);
    let n = b.quality(n, n / 2);
    let w = l / n as f32;
    for i in 0..n {
        let x = (i as f32 + 0.5) * w;
        let drop = h * (0.958 + rng.jitter(0.04));
        let wave = rng.jitter(0.22) * w;
        let c = match i % 7 {
            1 | 5 => Accent,
            3 => Dark,
            _ => Main,
        };
        let mut path = vec![];
        for t in [1., 0.67, 0.25, 0.] {
            if b.low && t == 0.25 {
                continue;
            }
            let p = v(
                x + wave * t,
                -0.1 - (drop - 0.1) * t,
                0.065 + 0.037 * (t * 5. + x * 3.).sin(),
            );
            path.push((p, w * (0.55 - 0.14 * t), 0.034));
        }
        body::sweep(b, c, b.quality(4, 3), &path, Vec3::X);
    }
}

fn tassel(b: &mut Part, h: f32, cap: bool, rng: &mut Seed) {
    let n = b.quality(16, 8);
    let knot = (h * 0.32).min(1.03);
    b.scale(v(1., 1., knot), |b| {
        b.spin(
            Main,
            n,
            &[
                (0.19, -0.73),
                (0.286, -0.584),
                (0.31, -0.398),
                (0.252, -0.244),
                (0.114, -0.145),
                (0.072, 0.),
            ],
        );
        b.spin(
            if cap { Metal } else { Dark },
            n,
            &[(0.311, -1.), (0.27, -0.93), (0.202, -0.71), (0.237, -0.648)],
        );
        if !b.low {
            for u in circle(9, 1.) {
                let p = [
                    (0.209, -0.68),
                    (0.304, -0.519),
                    (0.314, -0.397),
                    (0.255, -0.246),
                    (0.086, -0.109),
                ];
                body::taper(b, Main, 4, &p.map(|(r, h)| ((u * r).extend(h), 0.019)));
            }
        }
        // Two plies exchange the outside edge on each twist.
        let m = b.quality(40, 18);
        for side in [-1., 1.] {
            let mut path = vec![];
            for i in 0..m {
                let a = TAU * i as f32 / m as f32;
                let (s, c) = (a * b.quality(9., 5.)).sin_cos();
                let p = (Vec2::from_angle(a) * (0.241 + side * 0.036 * c))
                    .extend(-0.727 + side * 0.036 * s);
                path.push(p);
            }
            let rings: Vec<Vec<_>> = (0..m)
                .map(|i| {
                    let axis = (path[(i + 1) % m] - path[(i + m - 1) % m]).normalize();
                    let x = axis.cross(Vec3::Z).normalize();
                    circle(b.quality(5, 4), 0.044)
                        .iter()
                        .map(|u| path[i] + x * u.x + axis.cross(x) * u.y)
                        .collect()
                })
                .collect();
            for i in 0..m {
                machine::band(
                    b,
                    if side < 0. { Metal } else { Accent },
                    &rings[i],
                    &rings[(i + 1) % m],
                );
            }
        }
    });
    for layer in 0..2 {
        let outer = layer == 1;
        let n = if outer {
            b.quality(42, 20)
        } else {
            b.quality(16, 9)
        };
        for (i, u) in circle(n, 1.).into_iter().enumerate() {
            let phase = rng.jitter(PI);
            let end = h * (0.964 + rng.jitter(0.036));
            let base = if outer { 0.46 } else { 0.308 } + rng.jitter(0.031);
            let mut rings = vec![];
            for t in [1_f32, 0.74, 0.4, 0.14, 0.] {
                if b.low && (t == 0.74 || t == 0.14) {
                    continue;
                }
                let r = 0.139 + (base - 0.139) * t.powf(0.64) + 0.021 * (phase + t * 6.).sin();
                let mid = u * r
                    + u.perp() * (0.042 * t * (phase + t * 4.).sin())
                    + vec2(0.062 * t * t, 0.);
                let depth = if outer { 0.031 } else { 0.078 };
                let width = (TAU * r / n as f32) * (0.77 - 0.48 * t * t * t);
                let z = -knot * 0.88 - (end - knot * 0.88) * t;
                rings.push(
                    [(-0.58, -1.), (1., 0.), (-0.58, 1.)]
                        .map(|(a, b)| (mid + u * (depth * a) + u.perp() * (width * b)).extend(z))
                        .to_vec(),
                );
            }
            let slot = if !outer || i % 11 == 3 {
                Dark
            } else if i % 5 == 1 {
                Accent
            } else {
                Main
            };
            machine::loft(b, slot, &rings);
        }
    }
}

// Each row records the center of the tongue and its outward normal.
pub(super) fn lace(b: &mut Part, x: Vec3, rows: &[(Vec3, Vec3)], w: f32, on_tongue: bool) {
    let at = |i: usize, k: f32, d: f32| rows[i].0 + (x * (0.398 * k) + rows[i].1 * d) * w;
    let sides = b.quality(6, 4);
    for (i, &(_, n)) in rows.iter().enumerate() {
        for k in [-1., 1.] {
            let p = at(i, k, 0.);
            b.at(p, Quat::from_rotation_arc(Vec3::Z, n), |b| {
                b.scale(Vec3::splat(w), |b| {
                    if b.low {
                        b.disc(Metal, z(-0.02), 0.096, 0.061, 6);
                    } else {
                        b.spin(
                            Metal,
                            7,
                            &[
                                (0.096, -0.019),
                                (0.096, 0.035),
                                (0.047, 0.044),
                                (0.047, -0.019),
                                (0.096, -0.019),
                            ],
                        );
                        if !on_tongue {
                            b.disc(Dark, z(-0.016), 0.053, 0.034, 6);
                        }
                    }
                });
            });
            if i > 0 {
                let a = at(i - 1, -k, 0.037);
                let c = at(i, k, 0.034);
                let mid = (a + c) * 0.5 + n * w * if k < 0. { 0.099 } else { 0.026 };
                body::taper(
                    b,
                    Accent,
                    sides,
                    &[(a, 0.033 * w), (mid, 0.034 * w), (c, 0.033 * w)],
                );
            }
        }
    }
    b.rod(
        Accent,
        at(0, -1., 0.037),
        at(0, 1., 0.037),
        0.033 * w,
        sides,
    );
    let &(p, n) = rows.last().unwrap();
    b.at(
        p,
        Quat::from_mat3(&Mat3::from_cols(x, n.cross(x), n)),
        |b| {
            b.scale(Vec3::splat(w), bow);
        },
    );
}
fn bow(b: &mut Part) {
    b.oval(Accent, z(0.143), v(0.144, 0.092, 0.089), b.quality(7, 5));
    for k in [-1., 1.] {
        b.rod(
            Accent,
            v(k * 0.401, 0., 0.029),
            z(0.143),
            0.036,
            b.quality(6, 4),
        );
        let mut path = vec![];
        let n = b.quality(12, 6);
        for i in 0..=n {
            let a = TAU * i as f32 / n as f32;
            let r = 0.37 * (1. - a.cos());
            path.push((
                v(
                    k * r,
                    0.143 * a.sin() + (0.18 + 0.14 * k) * r,
                    0.148 + 0.145 * r + 0.038 * a.sin() + 0.014 * k,
                ),
                0.034,
            ));
        }
        body::taper(b, Accent, b.quality(5, 4), &path);
        let tail = [
            z(0.152),
            v(0.232 * k, -0.146, 0.218),
            v(0.456 * k, -0.409, 0.266),
            v(0.51 * k, -0.617 + 0.119 * k, 0.241),
        ];
        body::taper(b, Accent, b.quality(5, 4), &tail.map(|p| (p, 0.032)));
        if !b.low {
            b.rod(
                Metal,
                tail[3],
                tail[3] + (tail[3] - tail[2]).normalize() * 0.123,
                0.036,
                6,
            );
        }
    }
}
