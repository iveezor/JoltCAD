//! Small objects, built upright from their contact plane. Colors are shared
//! across all instances (including separate calls in the same scene).
use super::*;
use crate::scene::style::Style;

pub(super) type Colors = [&'static str; 4];
pub(super) const OAK: Colors = ["AE6937", "414149", "593226", "DFAB60"];
pub(super) const IVORY: Colors = ["E2D2AE", "B39973", "382625", "FFF0CE"];

/// The wet skin of an eye, clear enough to leave a pupil black.
pub(super) fn cornea(s: &mut Scene) -> String {
    let key = "kit_cornea";
    Arc::make_mut(&mut s.materials)
        .entry(key.into())
        .or_insert_with(|| Material {
            name: Some(Arc::from(key)),
            color: [1.; 3],
            roughness: 0.02,
            finish: Some(Arc::new(crate::Finish {
                transmission: 1.,
                ior: 1.38,
                thickness: 0.001,
                ..Default::default()
            })),
            ..Default::default()
        });
    key.into()
}

/// A round iris with fibers, a pale ring around the pupil and a dark edge.
/// The corners of the picture are white for the light in the eye.
pub(super) fn iris(s: &mut Scene, color: Vec3) -> String {
    let [r, g, b] = atlas::srgb(color);
    let key = format!("kit_iris_{r:02x}{g:02x}{b:02x}");
    let make = || {
        const N: usize = 128;
        let dice = |i: usize, n: u32| {
            crate::parse::mix32(i as u32 * 977 + n) as f32 / u32::MAX as f32 * 2. - 1.
        };
        // Threads of two widths, bent a little on their way out.
        let thread = |turn: f32, count: usize, n: u32| {
            let at = turn.rem_euclid(1.) * count as f32;
            let (i, f) = (at as usize, at.fract());
            let f = f * f * (3. - 2. * f);
            dice(i % count, n) * (1. - f) + dice((i + 1) % count, n) * f
        };
        let rgb = (0..N * N)
            .flat_map(|i| {
                let p = vec2((i % N) as f32 + 0.5, (i / N) as f32 + 0.5) / N as f32;
                if p.max_element() < 0.08 {
                    return [255; 3];
                }
                let q = (p - 0.5) * 2.;
                let (far, turn) = (q.length(), q.y.atan2(q.x) / TAU);
                let bent = turn + 0.003 * (far * 9.).sin();
                let line = 0.5 * thread(bent, 61, 3) + 0.4 * thread(bent, 23, 5);
                let step = |a: f32, b: f32| {
                    let t = ((far - a) / (b - a)).clamp(0., 1.);
                    t * t * (3. - 2. * t)
                };
                let glow = 1.45 - 0.8 * step(0.45, 0.95);
                let edge = 1. - 0.93 * step(0.8, 0.98);
                let warm = Vec3::new(1.06, 1., 0.88).lerp(Vec3::ONE, step(0.5, 0.8));
                let c = color * warm * (glow * edge * (1. + 0.75 * line).max(0.2));
                atlas::srgb(c.clamp(Vec3::ZERO, Vec3::ONE))
            })
            .collect();
        Material {
            name: Some(Arc::from(key.as_str())),
            texture: Some(Arc::new(crate::Texture {
                width: N as u32,
                height: N as u32,
                rgb,
            })),
            color: [1.; 3],
            roughness: 0.3,
            ..Default::default()
        }
    };
    if !s.materials.contains_key(&key) {
        let made = make();
        Arc::make_mut(&mut s.materials).insert(key.clone(), made);
    }
    key
}

pub(super) fn finish(
    s: &mut Scene,
    colors: Colors,
    slot: Slot,
    given: &[&str; 5],
    host: &str,
    light: bool,
) -> Res<String> {
    let i = slot as usize;
    let flat = matches!(s.style, Some(Style::Cartoon | Style::LowPoly));
    if slot == Glass && !flat || !given[i].is_empty() || slot == Main && colors[0].is_empty() {
        return material(s, slot, given[i], host, light, false);
    }
    // Thin stylized panes take the lamp color without transmissive optics.
    let hex = if slot == Glass { colors[3] } else { colors[i] };
    let mut color = parse::hex_linear(hex)?;
    let metal = !flat
        && matches!(
            hex,
            "414149" | "473E3A" | "9BAFC0" | "E5B65E" | "CC9440" | "A67436"
        );
    let lit = light && matches!(slot, Accent | Glass);
    let roughness = if flat {
        0.75
    } else if metal {
        0.33
    } else if matches!(hex, "286765" | "35737C" | "719DAC") {
        0.22
    } else {
        0.68
    };
    let mut key = format!("kit_{hex}");
    if flat {
        key.push_str("_flat");
    }
    if lit {
        key.push_str("_lit");
    }
    if s.style == Some(Style::Cartoon) {
        key.push_str("_toon");
        let c = Vec3::from(color);
        color = (c * 1.22 - Vec3::splat(c.min_element() * 0.16))
            .min(Vec3::ONE)
            .into();
    }
    if !s.materials.contains_key(&key) {
        let m = Material {
            name: Some(Arc::from(key.as_str())),
            color,
            metallic: if metal { 1. } else { 0. },
            roughness,
            finish: lit.then(|| {
                Arc::new(crate::Finish {
                    emission: color,
                    strength: 1.4,
                    ..Default::default()
                })
            }),
            ..Default::default()
        };
        Arc::make_mut(&mut s.materials).insert(key.clone(), m);
    }
    Ok(key)
}

pub(super) struct Seed(pub u32);
impl Seed {
    pub fn jitter(&mut self, r: f32) -> f32 {
        self.0 = self.0.wrapping_add(0x9e3779b9);
        (mix32(self.0) as f32 / u32::MAX as f32 * 2. - 1.) * r
    }
    pub fn tone(&mut self) -> Slot {
        let f = self.jitter(1.);
        if f < -0.56 {
            Metal
        } else if f > 0.54 {
            Accent
        } else {
            Main
        }
    }
}
impl Part {
    pub(super) fn oval(&mut self, s: Slot, p: Vec3, r: Vec3, n: usize) {
        self.at(p, Quat::IDENTITY, |b| {
            b.scale(r, |b| {
                if n <= 6 {
                    b.spin(s, n, &[(0.45, -0.91), (1., 0.), (0.45, 0.91)])
                } else {
                    b.spin(
                        s,
                        n,
                        &[
                            (0.32, -0.96),
                            (0.82, -0.59),
                            (1., 0.),
                            (0.82, 0.59),
                            (0.32, 0.96),
                        ],
                    )
                }
            })
        });
    }
    /// Tapered moulding with its broad face in the XY plane.
    pub(super) fn relief(&mut self, s: Slot, outline: &[Vec2], lo: f32, hi: f32, lip: f32) {
        if self.low {
            self.plate(s, outline, &[], lo, hi)
        } else {
            self.profile(
                s,
                outline,
                &[(1., lo), (1., lo + (hi - lo) * 0.7), (lip, hi)],
            )
        }
    }
    pub(super) fn ring(&mut self, s: Slot, r: f32, t: f32, h: f32, n: usize) {
        self.spin(
            s,
            n,
            &[(r - t, h), (r, h - t), (r + t, h), (r, h + t), (r - t, h)],
        )
    }
    // Deform all coincident corners identically before shading.
    pub(super) fn warp(&mut self, f: impl Fn(Vec3) -> Vec3) {
        for mesh in &mut self.meshes {
            for p in &mut mesh.positions {
                *p = f(Vec3::from(*p)).into();
            }
        }
    }
}
pub(super) fn standing(kind: &str) -> bool {
    matches!(
        kind,
        "barrel"
            | "crate"
            | "sack"
            | "basket"
            | "pot"
            | "jar"
            | "bottle"
            | "candle"
            | "books"
            | "produce"
            | "bucket"
            | "cushion"
            | "scroll"
            | "skull"
            | "bone"
    )
}
pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, seed: u32) -> Res<Colors> {
    let rng = &mut Seed(seed);
    let colors = match kind {
        "barrel" | "bucket" => cooper(b, rng, kind == "bucket")?,
        "crate" => crate_box(b, rng),
        "sack" => sack(b, rng),
        "basket" => basket(b, rng)?,
        "pot" | "jar" | "bottle" => vessel(b, rng, kind)?,
        "candle" => candle(b, rng, flag(o, "lit", true)?),
        "books" => books(b, rng, choice(o, "style", "stack|row")? == "row"),
        "produce" => produce(b, rng, choice(o, "style", "bread|apples|vegetables")?),
        "cushion" => cushion(b, rng),
        "scroll" => scroll(b, rng),
        "skull" => skull(b, rng)?,
        "bone" => bone(b, rng),
        _ => unreachable!(),
    };
    // A tilted, rounded or fluted underside may have no vertex at its
    // mathematical minimum. Seat the actual sampled mesh, in either LOD.
    let bottom = b
        .meshes
        .iter()
        .flat_map(|m| &m.positions)
        .map(|p| p[2])
        .fold(f32::INFINITY, f32::min);
    b.warp(|p| p - z(bottom));
    Ok(colors)
}

fn cooper(b: &mut Part, rng: &mut Seed, bucket: bool) -> Res<Colors> {
    let h = if bucket { 0.97 } else { 1.38 };
    let n = b.quality(14, 7);
    let phase = rng.jitter(12.);
    let radius = |u: f32| {
        if bucket {
            0.38 + 0.115 * u
        } else {
            0.5 - 0.38 * (u - 0.5).powi(2)
        }
    };
    let half = PI / n as f32;
    // Each stave is a sector of a hollow, swollen cask with a small gap.
    for i in 0..n {
        let a = half * 0.969;
        let outer = 1. + rng.jitter(0.014);
        let point = |angle: f32, r: f32| Vec2::from_angle(angle) * r;
        let shape = [
            point(-a, 0.87),
            point(-a, outer),
            point(a, outer),
            point(a, 0.87),
        ];
        let beveled = [
            shape[0],
            point(-a, outer - 0.026),
            point(-a * 0.87, outer),
            point(a * 0.87, outer),
            point(a, outer - 0.026),
            shape[3],
        ];
        let slot = if rng.jitter(1.) > 0.4 { Accent } else { Main };
        let top = h + rng.jitter(0.017);
        b.at(O, rz(phase + i as f32 * 360. / n as f32), |b| {
            let mut steps = vec![(radius(0.), 0.)];
            if !bucket {
                for &u in if b.low {
                    &[0.5][..]
                } else {
                    &[0.18, 0.36, 0.55, 0.76, 0.91]
                } {
                    steps.push((radius(u), h * u))
                }
            }
            steps.push((radius(1.), top));
            b.profile(slot, if b.low { &shape } else { &beveled }, &steps)
        });
    }
    let hoops: &[f32] = if b.low || bucket {
        &[0.12, 0.88]
    } else {
        &[0.072, 0.273, 0.717, 0.936]
    };
    for &u in hoops {
        let width = if bucket { 0.043 } else { 0.035 };
        let a = radius(u - width / h) + 0.017;
        let d = radius(u + width / h) + 0.017;
        b.at(z(h * u), rz(phase + half.to_degrees()), |b| {
            let mut profile = vec![
                (a - 0.042, -width),
                (a, -width),
                (d, width),
                (d - 0.042, width),
                (a - 0.042, -width),
            ];
            if !b.low {
                profile.insert(2, (a + 0.007, -width + 0.009));
                profile.insert(3, (d + 0.007, width - 0.009));
            }
            b.spin(Metal, n, &profile);
        });
        if !b.low {
            let shift = rng.jitter(12.);
            for i in 0..6 {
                b.at(O, rz(shift + i as f32 * 60.), |b| {
                    b.at(v(0., -radius(u) - 0.005, h * u), rx(90.), |b| {
                        b.spin(Metal, 6, &[(0.021, 0.), (0.021, 0.022), (0.014, 0.028)])
                    })
                });
            }
        }
    }
    if bucket {
        b.disc(Dark, z(0.01), 0.37, 0.08, n);
        let tilt = rng.jitter(0.31);
        let path: Vec<_> = (0..=8)
            .map(|i| {
                let a = PI * i as f32 / 8.;
                v(0.529 * a.cos(), tilt * a.sin(), 0.86 + 0.5 * a.sin())
            })
            .collect();
        b.tube(Metal, 0.017, b.quality(5, 3), &path)?;
        if !b.low {
            b.at(v(0., tilt, 1.351), ry(90.), |b| {
                b.spin(
                    Dark,
                    10,
                    &[
                        (0.036, -0.155),
                        (0.052, -0.129),
                        (0.042, 0.),
                        (0.052, 0.129),
                        (0.036, 0.155),
                    ],
                );
                for side in [-1., 1.] {
                    b.ring(Metal, 0.046, 0.009, side * 0.116, 10)
                }
            });
            for x in [-1., 1.] {
                b.at(v(x * 0.49, 0., 0.86), ry(x * 90.), |b| {
                    b.block(Metal, O, v(0.174, 0.143, 0.04), 0.034);
                    b.ring(Metal, 0.071, 0.014, 0.024, 10);
                });
                b.rod(
                    Metal,
                    v(x * 0.465, 0., 0.86),
                    v(x * 0.541, 0., 0.86),
                    0.059,
                    7,
                );
            }
        }
    } else {
        b.spin(Dark, n, &[(0.38, 0.024), (0.474, 0.69), (0.379, h - 0.061)]);
        for i in -2..=2 {
            let y = i as f32 * 0.143;
            let bound = |dy: f32| (0.38f32.powi(2) - (y + dy).powi(2)).sqrt();
            let (a, c) = (bound(-0.069), bound(0.069));
            b.plate(
                if i == 1 { Accent } else { Main },
                &[
                    vec2(-a, y - 0.069),
                    vec2(a, y - 0.069),
                    vec2(c, y + 0.069),
                    vec2(-c, y + 0.069),
                ],
                &[],
                h - 0.083,
                h - 0.043 + rng.jitter(0.003),
            )
        }
        if !b.low {
            b.at(v(0.18, 0., h - 0.063), Quat::IDENTITY, |b| {
                b.disc(Dark, O, 0.063, 0.043, 10);
                b.disc(Accent, z(0.039), 0.045, 0.017, 9);
            });
            b.at(v(0., -0.49, h * 0.49), rx(90.), |b| {
                b.spin(Dark, 12, &[(0.081, -0.012), (0.071, 0.027)]);
                b.spin(Accent, 9, &[(0.058, 0.022), (0.049, 0.052)]);
            });
        }
    }
    Ok(["A65F32", "414149", "482B21", "C98343"])
}

fn crate_box(b: &mut Part, rng: &mut Seed) -> Colors {
    b.block(Dark, z(0.447), v(0.86, 0.86, 0.826), 0.02);
    for i in 0..4 {
        b.at(O, rz(90. * i as f32), |b| {
            if !b.low {
                for j in 0..4 {
                    b.block(
                        Main,
                        v(0., -0.434, 0.45 + (j as f32 - 1.5) * 0.19),
                        v(0.88, 0.052 + rng.jitter(0.009), 0.181),
                        0.,
                    )
                }
            } else {
                b.block(Main, v(0., -0.444, 0.45), v(0.89, 0.035, 0.79), 0.)
            }
            b.block(
                Accent,
                v(-0.442, -0.442, 0.45),
                v(0.115, 0.115, 0.90),
                0.012,
            );
            for h in [0.061, 0.839] {
                b.block(Accent, v(0., -0.464, h), v(0.805, 0.084, 0.12), 0.);
            }
            // Trim the ends of the brace against both rails and uprights.
            let brace = [
                vec2(-0.386, -0.32),
                vec2(-0.286, -0.32),
                vec2(0.386, 0.237),
                vec2(0.386, 0.32),
                vec2(0.286, 0.32),
                vec2(-0.386, -0.237),
            ];
            b.at(
                v(0., -0.455, 0.45),
                rx(90.) * ry(if i % 2 == 0 { 0. } else { 180. }),
                |b| {
                    b.plate(Accent, &brace, &[], -0.043, 0.043);
                },
            );
            for side in [-1., 1.] {
                for h in [0.064, 0.836] {
                    b.at(v(side * 0.399, -0.499, h), rx(90.), |b| {
                        b.block(Metal, O, v(0.205, 0.089, 0.031), 0.018);
                        if !b.low {
                            for x in [-0.058, 0.058] {
                                b.disc(Dark, v(x, 0., 0.011), 0.017, 0.012, 6)
                            }
                        }
                    });
                }
            }
        })
    }
    for j in 0..5 {
        b.block(
            if j == 3 { Accent } else { Main },
            v((j as f32 - 2.) * 0.17, 0., 0.857 + rng.jitter(0.008)),
            v(0.162, 0.81, 0.057),
            0.,
        )
    }
    OAK
}
fn sack(b: &mut Part, rng: &mut Seed) -> Colors {
    let n = b.quality(32, 16);
    let phase = rng.jitter(3.);
    // Folds flatten under the load, gather at the tie and fan back out.
    let profile = [
        (0.34, 0., 0.02),
        (0.46, 0.054, 0.044),
        (0.51, 0.19, 0.045),
        (0.48, 0.41, 0.034),
        (0.46, 0.63, 0.066),
        (0.389, 0.84, 0.109),
        (0.28, 0.964, 0.175),
        (0.126, 1.051, 0.12),
        (0.125, 1.113, 0.11),
        (0.194, 1.194, 0.19),
        (0.245, 1.27, 0.24),
        (0.217, 1.268, 0.24),
        (0.068, 1.11, 0.),
    ];
    let rings = profile
        .into_iter()
        .enumerate()
        .filter(|(j, _)| !b.low || !matches!(j, 1 | 3 | 5 | 9))
        .map(|(_, (r, h, f))| {
            circle(n, 1.)
                .into_iter()
                .map(|u| {
                    let a = u.y.atan2(u.x);
                    let crease = (a * 7. + phase + h * 2.4).cos() + 0.42 * (a * 11. - h * 4.).sin();
                    let p = u * (r * (1. + f * crease));
                    p.extend(h + ((h - 1.12_f32).max(0.) * 0.36) * (a * 4. + phase).sin())
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    machine::loft(b, Main, &rings);
    for i in 0..3 {
        b.at(z(1.046 + 0.03 * i as f32), ry((i as f32 - 1.) * 5.), |b| {
            b.ring(
                if i == 1 { Accent } else { Dark },
                0.144,
                0.021,
                0.,
                b.quality(16, 9),
            )
        });
    }
    for side in [-1., 1.] {
        let len = 0.216 + rng.jitter(0.081);
        let path = [
            (v(0., -0.14, 1.07), 0.029),
            (v(0.096 * side, -0.211, 1.044), 0.021),
            (v(0.134 * side, -0.298, 0.968), 0.022),
            (v(0.15 * side, -0.442, 1.07 - len), 0.017),
            (v(0.16 * side, -0.448, 1.036 - len), 0.029),
        ];
        body::taper(b, Dark, b.quality(7, 4), &path);
    }
    b.oval(
        Dark,
        v(0., -0.154, 1.076),
        v(0.071, 0.061, 0.052),
        b.quality(9, 5),
    );
    let lean = rng.jitter(0.122);
    b.warp(|p| {
        v(
            p.x + lean * p.z - 0.68 * (p.z - 0.7).max(0.).powi(2),
            p.y * 0.82,
            p.z,
        )
    });
    ["CBA26C", "916135", "704430", "EFC98A"]
}

fn basket(b: &mut Part, rng: &mut Seed) -> Res<Colors> {
    let n = b.quality(14, 7);
    let mut contour = circle(n, 1.);
    for p in &mut contour {
        *p *= 1. + rng.jitter(0.024);
    }
    b.profile(
        Main,
        &contour,
        &[
            (0.32, 0.),
            (0.428, 0.18),
            (0.495, 0.54),
            (0.456, 0.541),
            (0.39, 0.19),
            (0.295, 0.057),
        ],
    );
    for i in 0..b.quality(12, 6) {
        let a = i as f32 * 360. / b.quality(12., 6.);
        b.at(O, rz(a), |b| {
            b.rod(Dark, v(0.368, 0., 0.096), v(0.493, 0., 0.56), 0.024, 4)
        })
    }
    for (r, h) in [(0.356, 0.058), (0.50, 0.554)] {
        b.ring(Accent, r, 0.042, h, n);
    }
    if !b.low {
        for i in 0..3 {
            let t = i as f32 * 0.108;
            b.ring(
                if i == 1 { Main } else { Accent },
                0.442 + t * 0.18,
                0.022,
                0.202 + t,
                10,
            )
        }
    }
    let path: Vec<_> = (0..=9)
        .map(|i| {
            let a = PI * i as f32 / 9.;
            v(0.487 * a.cos(), 0., 0.48 + 0.566 * a.sin())
        })
        .collect();
    b.tube(Accent, 0.038, b.quality(6, 4), &path)?;
    b.warp(|p| v(p.x, p.y * 0.78, p.z));
    Ok(["BF7830", "855322", "875321", "E6AE5A"])
}
fn vessel(b: &mut Part, rng: &mut Seed, kind: &str) -> Res<Colors> {
    let n = b.quality(16, 9);
    let tilt = rng.jitter(0.044);
    let colors = match kind {
        "pot" => {
            b.spin(
                Main,
                n,
                if b.low {
                    &[
                        (0.29, 0.),
                        (0.494, 0.37),
                        (0.31, 0.78),
                        (0.265, 0.78),
                        (0.43, 0.37),
                        (0.25, 0.06),
                    ]
                } else {
                    &[
                        (0.24, 0.),
                        (0.302, 0.04),
                        (0.474, 0.256),
                        (0.5, 0.41),
                        (0.46, 0.55),
                        (0.313, 0.71),
                        (0.31, 0.784),
                        (0.262, 0.78),
                        (0.272, 0.699),
                        (0.443, 0.40),
                        (0.246, 0.067),
                    ]
                },
            );
            b.ring(Accent, 0.313, 0.048, 0.785, n);
            if !b.low {
                b.ring(Dark, 0.45, 0.02, 0.566, 16);
            }
            for x in [-1., 1.] {
                b.tube(
                    Main,
                    0.039,
                    b.quality(6, 4),
                    &[
                        v(x * 0.305, 0., 0.733),
                        v(x * 0.485, 0., 0.785),
                        v(x * 0.559, 0., 0.7),
                        v(x * 0.527, 0., 0.591),
                        v(x * 0.45, 0., 0.517),
                    ],
                )?;
            }
            ["B85534", "DB9460", "68302A", "E9AC65"]
        }
        "jar" => {
            let h = 1.03 + tilt;
            let mut body = vec![
                (0.328, 0.),
                (0.48, 0.185),
                (0.498, 0.59),
                (0.434, 0.805),
                (0.29, 0.927),
                (0.283, h),
            ];
            if !b.low {
                body.insert(1, (0.365, 0.047));
            }
            b.spin(Glass, n, &body);
            b.spin(
                Main,
                n,
                &[
                    (0.302, 0.035),
                    (0.435, 0.18),
                    (0.451, 0.53),
                    (0.425, 0.666 + tilt),
                ],
            );
            b.ring(Accent, 0.289, 0.04, h - 0.032, n);
            b.spin(
                Dark,
                n,
                &[
                    (0.338, h - 0.012),
                    (0.346, h + 0.051),
                    (0.222, h + 0.12),
                    (0.04, h + 0.136),
                ],
            );
            b.spin(
                Accent,
                b.quality(10, 6),
                &[(0.052, h + 0.11), (0.1, h + 0.19), (0.054, h + 0.24)],
            );
            if !b.low {
                for (r, z) in [(0.488, 0.183), (0.465, 0.73)] {
                    b.ring(Accent, r, 0.016, z, 14);
                }
            }
            ["143F42", "E1AE64", "254051", "EFC483"]
        }
        _ => {
            let h = 2.39 + tilt * 3.;
            let mut shape = vec![
                (0.413, 0.),
                (0.501, 0.133),
                (0.49, 1.235),
                (0.186, 1.727),
                (0.174, h),
            ];
            if !b.low {
                shape.insert(3, (0.426, 1.432));
            }
            b.spin(Main, n, &shape);
            b.ring(Dark, 0.19, 0.055, h - 0.042, n);
            b.spin(
                Metal,
                b.quality(10, 6),
                &[(0.132, h - 0.02), (0.155, h + 0.16), (0.134, h + 0.183)],
            );
            if !b.low {
                b.spin(Accent, n, &[(0.512, 0.344), (0.504, 1.083)]);
                b.ring(Dark, 0.18, 0.021, h - 0.169, n);
                b.at(v(0., -0.494, 0.697), rx(90.), |b| {
                    b.relief(Dark, &circle(10, 0.226), -0.048, 0.048, 0.82);
                    b.plate(Metal, &circle(4, 0.129), &[], 0.035, 0.061);
                })
            }
            ["286765", "BA7740", "193F44", "E5C88B"]
        }
    };
    b.warp(|p| v(p.x + tilt * p.z, p.y, p.z));
    Ok(colors)
}

fn candle(b: &mut Part, rng: &mut Seed, lit: bool) -> Colors {
    let h = 1.92 + rng.jitter(0.34);
    let n = b.quality(22, 11);
    let dip = rng.jitter(3.);
    let melt = |a: f32| {
        0.046 * (3. * a + dip).sin() + 0.071 * (2. * a - dip).cos() + 0.028 * (7. * a).sin()
    };
    b.spin(
        Main,
        n,
        &[
            (0.46, 0.),
            (0.50, 0.058),
            (0.492, h - 0.24),
            (0.498, h - 0.047),
            (0.47, h),
            (0.42, h + 0.01),
            (0.36, h - 0.052),
            (0.27, h - 0.173),
        ],
    );
    b.warp(|p| p + z(melt(p.y.atan2(p.x)) * ((p.z - h + 0.19) / 0.2).clamp(0., 1.)));
    b.disc(Metal, z(h - 0.186), 0.301, 0.081, n);
    body::taper(
        b,
        Dark,
        6,
        &[
            (z(h - 0.17), 0.036),
            (v(0.029, 0., h + 0.011), 0.031),
            (v(-0.019, 0., h + 0.132), 0.024),
        ],
    );
    for i in 0..b.quality(9, 4) {
        let a = i as f32 * TAU / b.quality(9., 4.) + rng.jitter(0.23);
        let top = h + melt(a);
        let len = if i % 3 == 1 { 0.97 } else { 0.42 } + rng.jitter(0.21);
        let w = 0.077 + rng.jitter(0.025);
        let offset = rng.jitter(0.05);
        b.at(O, Quat::from_rotation_z(a), |b| {
            let path = [
                (1., 0.29),
                (0.93, 0.87),
                (0.82, 0.74),
                (0.61, 0.52),
                (0.25, 0.73),
                (0.09, 1.48),
                (0., 0.86),
            ];
            let rings = path
                .into_iter()
                .enumerate()
                .filter(|(i, _)| !b.low || i % 2 == 0)
                .map(|(_, (t, f))| {
                    (
                        v(
                            if t == 0. { 0.442 } else { 0.48 },
                            offset * t,
                            top - t * len,
                        ),
                        w * f * 0.73,
                        w * f,
                    )
                })
                .collect::<Vec<_>>();
            body::sections(b, Metal, b.quality(7, 5), &rings);
        })
    }
    if lit {
        b.light = true;
        b.at(z(h + 0.029), ry(rng.jitter(8.)), |b| {
            fire::tongue(b, 0.16, 0.66, 0.045, 0.51, fire::Flame::Outer);
            b.at(v(0., -0.096, 0.009), Quat::IDENTITY, |b| {
                fire::tongue(b, 0.079, 0.29, 0.01, 0.4, fire::Flame::Core)
            });
        })
    }
    ["EDCB91", "FFE7B9", "382624", "FFAD3E"]
}

fn books(b: &mut Part, rng: &mut Seed, row: bool) -> Colors {
    let covers = [Main, Dark, Metal, Main, Dark];
    let count = if row { 5 } else { 3 };
    let mut offset = if row { -0.5 } else { 0. };
    for (i, &cover) in covers[..count].iter().enumerate() {
        let thick = 0.19 + rng.jitter(0.042);
        let w = 1. + rng.jitter(if row { 0.18 } else { 0.08 });
        let d = 0.714 + rng.jitter(0.062);
        let (pos, pose) = if row {
            (v(offset + thick * 0.5, rng.jitter(0.061), w * 0.5), ry(90.))
        } else {
            (
                v(rng.jitter(0.047), rng.jitter(0.054), offset + thick * 0.5),
                rz(rng.jitter(14.)),
            )
        };
        b.at(pos, pose, |b| {
            b.scale(v(w, d, thick), |b| {
                let groups = b.quality(4, 1);
                for j in 0..groups {
                    let h = 0.80 / groups as f32;
                    let width = 0.938 + rng.jitter(0.017);
                    b.block(
                        Accent,
                        v(0., -0.007 + rng.jitter(0.008), h * (j as f32 + 0.5) - 0.4),
                        v(width, 0.94, h * 0.979),
                        0.,
                    );
                }
                for side in [-1., 1.] {
                    b.block(
                        cover,
                        z(side * 0.442),
                        v(1., 1., 0.116),
                        b.quality(0.024, 0.),
                    );
                }
                // The raised sewing supports follow the rounded back of the binding.
                b.at(v(0., -0.472, 0.), ry(90.), |b| {
                    b.scale(v(0.504, 0.112, 1.), |b| {
                        b.spin(cover, b.quality(12, 7), &[(1., -0.502), (1., 0.502)]);
                        for &t in if b.low {
                            &[-0.36, 0.36][..]
                        } else {
                            &[-0.408, -0.279, 0.279, 0.408]
                        } {
                            b.spin(
                                Accent,
                                b.quality(10, 6),
                                &[(1.053, t - 0.012), (1.053, t + 0.012)],
                            );
                        }
                    })
                });
                if !b.low {
                    b.at(v(0., -0.581, 0.), rx(90.), |b| {
                        b.block(
                            if i % 2 == 0 { Dark } else { Main },
                            O,
                            v(0.362, 0.49, 0.025),
                            0.04,
                        );
                        for j in [-1., 0., 1.] {
                            b.block(
                                Accent,
                                v(0., 0.101 * j, 0.013),
                                v(0.226 - 0.078 * j.abs(), 0.043, 0.012),
                                0.01,
                            );
                        }
                    });
                    if !row {
                        b.at(z(0.496), Quat::IDENTITY, |b| {
                            b.plate(
                                Accent,
                                &rect(0.86, 0.811, 0.055),
                                &[rect(0.832, 0.772, 0.047)],
                                0.,
                                0.014,
                            );
                            b.at(O, rz(45.), |b| {
                                b.plate(
                                    Accent,
                                    &rect(0.22, 0.22, 0.012),
                                    &[rect(0.16, 0.16, 0.)],
                                    0.,
                                    0.013,
                                )
                            });
                        });
                    }
                    if i % 2 == 0 {
                        b.at(v(0.489, 0.18, -0.079), ry(17.), |b| {
                            b.plate(
                                if i == 0 { Metal } else { Main },
                                &[
                                    vec2(-0.05, -0.053),
                                    vec2(0.105, -0.053),
                                    vec2(0.072, 0.),
                                    vec2(0.105, 0.053),
                                    vec2(-0.05, 0.053),
                                ],
                                &[],
                                0.,
                                0.044,
                            );
                        });
                    }
                }
            })
        });
        offset += thick + 0.003;
    }
    ["873528", "246060", "383554", "E4C188"]
}

fn produce(b: &mut Part, rng: &mut Seed, style: &str) -> Colors {
    if style == "bread" {
        for i in 0..3 {
            let pos = [
                v(0.015, -0.185, 0.),
                v(-0.033, 0.171, 0.),
                v(0.019, 0.022, 0.231),
            ][i];
            let yaw = if i == 2 { -22. } else { 4. } + rng.jitter(8.);
            b.at(pos, rz(yaw), |b| {
                b.scale(v(1. + rng.jitter(0.106), 0.4, 0.33), |b| {
                    b.spin(
                        if i == 0 { Main } else { Metal },
                        b.quality(12, 7),
                        &[
                            (0.372, 0.),
                            (0.5, 0.317),
                            (0.458, 0.618),
                            (0.295, 0.871),
                            (0.126, 0.93),
                        ],
                    )
                });
                if !b.low {
                    for x in [-0.23, 0., 0.23] {
                        b.at(
                            v(x, 0., 0.298 - x * x * 0.442),
                            ry(58. * x) * rz(-27.),
                            |b| b.oval(Accent, O, v(0.042, 0.107, 0.039), 6),
                        )
                    }
                }
            })
        }
        ["BE5D21", "DB8734", "8B4625", "FFE49C"]
    } else if style == "apples" {
        for i in 0..7 {
            let a = i as f32 * TAU / 5. + rng.jitter(0.07);
            let center = if i == 6 {
                v(0.019, 0.014, 0.299)
            } else if i == 5 {
                O
            } else {
                Vec2::from_angle(a).extend(0.) * 0.345
            };
            b.at(center, rz(a.to_degrees()), |b| {
                let r = 1. + rng.jitter(0.078);
                b.scale(Vec3::splat(r), |b| {
                    let s = if i == 2 || i == 5 { Metal } else { Main };
                    b.spin(
                        s,
                        b.quality(8, 5),
                        if b.low {
                            &[(0.072, 0.), (0.18, 0.192), (0.105, 0.322)]
                        } else {
                            &[
                                (0.064, 0.),
                                (0.15, 0.083),
                                (0.18, 0.206),
                                (0.141, 0.308),
                                (0.079, 0.326),
                                (0.025, 0.285),
                            ]
                        },
                    );
                    if !b.low || i == 6 {
                        b.rod(Dark, z(0.283), v(0.033, 0., 0.39), 0.013, 4);
                        if i % 2 == 0 {
                            b.at(v(-0.05, 0.009, 0.356), ry(14.), |b| {
                                b.plate(
                                    Accent,
                                    &[
                                        vec2(-0.092, 0.),
                                        vec2(-0.011, -0.052),
                                        vec2(0.082, 0.),
                                        vec2(0.003, 0.049),
                                    ],
                                    &[],
                                    0.,
                                    0.014,
                                )
                            })
                        }
                    }
                })
            })
        }
        ["C73629", "E89631", "573522", "709239"]
    } else {
        for i in 0..5 {
            let p = v(
                -0.126,
                (i % 3) as f32 * 0.156 - if i < 3 { 0.156 } else { 0.076 },
                if i < 3 { 0.107 } else { 0.26 },
            );
            b.at(p, rz(rng.jitter(11.)) * ry(90.), |b| {
                b.spin(
                    if i == 2 { Metal } else { Main },
                    b.quality(8, 5),
                    &[
                        (0.019, -0.377),
                        (0.078, 0.018),
                        (0.101, 0.222),
                        (0.062, 0.283),
                    ],
                );
                for j in 0..b.quality(3, 1) {
                    b.at(
                        z(0.26),
                        rz(j as f32 * 120.) * ry(23. + rng.jitter(9.)),
                        |b| {
                            b.spin(
                                if j == 0 { Dark } else { Accent },
                                4,
                                &[
                                    (0.018, 0.),
                                    (0.058, 0.146),
                                    (0.011, 0.214 + rng.jitter(0.033)),
                                ],
                            )
                        },
                    )
                }
            })
        }

        ["E67425", "F3AD32", "365730", "769440"]
    }
}
fn cushion(b: &mut Part, rng: &mut Seed) -> Colors {
    let n = b.quality(40, 16);
    let mut contour = circle(n, 0.5);
    for p in &mut contour {
        *p *= (0.996 + rng.jitter(0.014)) / (p.abs().max_element() * 2.).powf(0.88);
        p.y *= 0.79;
    }
    b.profile(
        Main,
        &contour,
        &[
            (0.38, 0.),
            (0.73, 0.021),
            (0.92, 0.094),
            (1., 0.16),
            (0.956, 0.217),
            (0.81, 0.29),
            (0.59, 0.341),
            (0.32, 0.353),
            (0.18, 0.307),
            (0.068, 0.274),
        ],
    );
    b.profile(
        Accent,
        &contour,
        &[
            (0.96, 0.141),
            (1.026, 0.147),
            (1.036, 0.166),
            (0.99, 0.182),
            (0.96, 0.141),
        ],
    );
    b.oval(Metal, z(0.302), v(0.065, 0.065, 0.037), b.quality(9, 5));
    let offset = rng.jitter(2.);
    b.warp(|p| {
        let a = p.y.atan2(p.x);
        let crimp = (a * 8. + offset).sin() * 0.019 + (a * 14.).cos() * 0.008;
        let r = p.truncate().length();
        let pinch = (-((r - 0.115) * 13.).powi(2)).exp();
        let corner = (p.x * p.y).abs().powi(4) * 42.;
        v(
            p.x,
            p.y,
            p.z + corner * (1. + 0.5 * (3. * a).sin()) + crimp * pinch * (p.z * 4.).min(1.),
        )
    });
    ["A43241", "DCA14A", "653537", "F4BE61"]
}
fn scroll(b: &mut Part, rng: &mut Seed) -> Colors {
    let n = b.quality(14, 8);
    b.at(z(0.152), ry(90.), |b| {
        b.spin(
            Main,
            n,
            &[
                (0.086, -0.5),
                (0.144, -0.5),
                (0.144, 0.5),
                (0.085, 0.5),
                (0.086, -0.5),
            ],
        );
        b.spin(
            Metal,
            n,
            &[
                (0.081, -0.483),
                (0.081, 0.489),
                (0.042, 0.489),
                (0.042, -0.483),
                (0.081, -0.483),
            ],
        );
        let t = rng.jitter(0.063);
        b.spin(Dark, n, &[(0.152, t - 0.077), (0.152, t + 0.077)]);
        b.at(v(-0.159, -0.064, t), ry(-90.) * rx(22.), |b| {
            b.spin(
                Accent,
                b.quality(10, 6),
                &[(0.085, -0.042), (0.097, 0.), (0.088, 0.024)],
            );
            if !b.low {
                b.ring(Main, 0.061, 0.008, 0.024, 10);
                b.disc(Main, z(0.019), 0.032, 0.013, 4);
            }
        });
        if !b.low {
            for d in [-0.417, 0.417] {
                b.ring(Metal, 0.144, 0.009, d, 12)
            }
        }
    });
    ["EFD69D", "B38245", "862526", "CB4232"]
}
fn skull(b: &mut Part, rng: &mut Seed) -> Res<Colors> {
    // Occiput behind the orbits. The mask has three real openings backed
    // by a recessed dark plane, with a separate maxilla and hinged jaw.
    let mut holes = vec![];
    for x in [-1., 1.] {
        holes.push(
            circle(b.quality(9, 6), 1.)
                .iter()
                .map(|p| {
                    vec2(
                        x * 0.21 + p.x * 0.145,
                        0.702 + p.y * 0.143 + x * p.x * 0.025,
                    )
                })
                .collect(),
        );
    }
    holes.push(vec![
        vec2(-0.086, 0.413),
        vec2(0., 0.444),
        vec2(0.086, 0.413),
        vec2(0.016, 0.607),
        vec2(-0.016, 0.607),
    ]);
    let face = [
        vec2(-0.22, 0.298),
        vec2(0.22, 0.298),
        vec2(0.27, 0.455),
        vec2(0.43, 0.517),
        vec2(0.456, 0.649),
        vec2(0.413, 0.867),
        vec2(0.3, 1.018),
        vec2(0., 1.086),
        vec2(-0.3, 1.018),
        vec2(-0.413, 0.867),
        vec2(-0.456, 0.649),
        vec2(-0.43, 0.517),
        vec2(-0.27, 0.455),
    ];
    // Short triangles follow the curvature beside the nose and cheekbones.
    let mut mask = Ok(());
    b.at(O, rx(90.), |b| {
        mask = b.perforate(Main, &face, &holes, 0.212, 0.62);
        // Separate recess floors avoid a long diagonal across both eyes.
        for ring in &holes {
            let center = ring.iter().copied().sum::<Vec2>() / ring.len() as f32;
            let floor: Vec<_> = ring.iter().map(|p| center + (*p - center) * 1.06).collect();
            b.plate(Dark, &floor, &[], 0.493, 0.557);
        }
    });
    mask?;
    b.warp(|p| {
        let temple = 0.79 * p.x * p.x;
        let forehead = (p.z - 0.883).max(0.) * 0.627;
        v(p.x, p.y + temple + forehead, p.z)
    });
    let n = b.quality(12, 8);
    b.at(v(0., 0.084, 0.816), Quat::IDENTITY, |b| {
        b.scale(v(0.486, 0.601, 0.577), |b| {
            b.spin(
                Main,
                n,
                if b.low {
                    &[(0.57, -0.88), (1., 0.), (0.83, 0.68), (0.35, 0.97)]
                } else {
                    &[
                        (0.44, -0.896),
                        (0.86, -0.612),
                        (1., -0.094),
                        (0.968, 0.36),
                        (0.738, 0.76),
                        (0.32, 0.966),
                    ]
                },
            );
        })
    });
    if !b.low {
        for x in [-1., 1.] {
            b.at(v(x * 0.19, -0.559, 0.881), rz(18. * x) * ry(-8. * x), |b| {
                b.oval(Main, O, v(0.203, 0.073, 0.064), 7)
            });
            b.rod(
                Main,
                v(x * 0.394, -0.416, 0.567),
                v(x * 0.396, 0.007, 0.529),
                0.069,
                6,
            );
        }
    }
    b.block(Metal, v(0., -0.459, 0.226), v(0.395, 0.25, 0.202), 0.089);
    b.at(v(0., -0.454, 0.), Quat::IDENTITY, |b| {
        b.profile(
            Main,
            &rect(0.541, 0.312, 0.108),
            &[(0.72, 0.), (1., 0.121), (0.951, 0.172)],
        )
    });
    for x in [-1., 1.] {
        b.rod(
            Main,
            v(0.2 * x, -0.396, 0.097),
            v(0.316 * x, -0.036, 0.197),
            0.088,
            b.quality(6, 4),
        );
        b.rod(
            Main,
            v(0.312 * x, -0.063, 0.15),
            v(0.333 * x, -0.032, 0.521),
            0.089,
            b.quality(6, 4),
        );
    }
    let count = b.quality(7, 5);
    for i in 0..count {
        let a = i as f32 / (count - 1) as f32 * 2. - 1.;
        b.at(
            v(a * 0.204, -0.596 + 0.097 * a * a, 0.249),
            rz(a * 39.),
            |b| {
                b.block(
                    Accent,
                    O,
                    v(0.453 / count as f32, 0.095, 0.172 + rng.jitter(0.012)),
                    0.01,
                )
            },
        )
    }
    Ok(IVORY)
}
fn bone(b: &mut Part, rng: &mut Seed) -> Colors {
    let n = b.quality(10, 6);
    b.at(z(0.10848), ry(90.), |b| {
        b.spin(
            Main,
            n,
            &[
                (0.091, -0.41),
                (0.059, -0.21),
                (0.051, 0.084),
                (0.074, 0.341),
                (0.088, 0.416),
            ],
        )
    });
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            b.oval(
                Main,
                v(x * (0.392 + rng.jitter(0.016)), y * 0.068, 0.10848),
                v(0.11, 0.096, 0.113),
                b.quality(8, 6),
            );
        }
    }
    b.warp(|p| v(p.x, p.y + 0.036 * (1. - 4. * p.x * p.x), p.z));
    IVORY
}
