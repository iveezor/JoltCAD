//! Small still lifes. Objects stand on Z=0 and show their labels toward -Y.
use super::*;
use props::{Colors, Seed};

const THEMES: &str = "garage|kitchen|study|lab|shop|tavern|kids|camp|office|medieval";
pub(super) fn storage(kind: &str) -> bool {
    matches!(kind, "clutter" | "shelf" | "cabinet" | "drawer" | "box")
}

fn inventory(theme: &str) -> (&'static str, Colors) {
    match theme {
        "garage" => (
            "wrench hammer pliers saw oil tin spray tape battery funnel rag screws",
            ["B53B29", "9BAFC0", "282C31", "D29A36"],
        ),
        "kitchen" => (
            "teapot mug pan milk rolling bowl jar knife board whisk apple pot",
            ["427C75", "9BAFC0", "392E25", "BF5535"],
        ),
        "study" => (
            "book ink quill scroll globe candle folio mug ruler hourglass",
            ["773B31", "CC9440", "202F40", "418177"],
        ),
        "lab" => (
            "flask tube vial burner bottle clamp scale mortar funnel jar",
            ["397D90", "9BAFC0", "243343", "CF6F31"],
        ),
        "shop" => (
            "box bottle tin sack jar roll bag milk spray tape",
            ["9E4135", "759076", "45362C", "DB9E42"],
        ),
        "tavern" => (
            "tankard keg jug bottle goblet candle bowl plate loaf dice",
            ["94422A", "CC9440", "382723", "41694A"],
        ),
        "kids" => (
            "car ball block duck drum train rocket bear cube boat",
            ["D64D37", "38689B", "2A374C", "E6AD35"],
        ),
        "camp" => (
            "lantern canteen axe mug roll pan kettle bottle rope knife",
            ["5C714C", "9BAFC0", "34352F", "C7682B"],
        ),
        "office" => (
            "file binder box pencil phone cup ruler tape book stamp",
            ["355578", "9BAFC0", "242A30", "BC6536"],
        ),
        _ => (
            "shield axe scroll candle jug coin goblet hammer hourglass book",
            ["824332", "CC9440", "372732", "446259"],
        ),
    }
}

pub(super) fn build(
    b: &mut Part,
    kind: &str,
    o: &mut Options,
    places: &snap::Places,
    seed: u32,
    band: bool,
) -> Res<Colors> {
    let theme = if kind != "clutter" && o.get("theme").is_none() {
        "study"
    } else {
        choice(o, "theme", THEMES)?
    };
    let (items, palette) = inventory(theme);
    let mut set = StillLife {
        rng: Seed(seed),
        items: items.split_whitespace().collect(),
    };
    if kind != "clutter" {
        set.furnish(b, kind, o)?;
        return Ok(palette);
    }
    let way = choice(o, "way", "shelf|hang|strew")?;
    let fill = o.number("fill", 0., 1.)?.unwrap_or(0.82);
    let count = (fill * 14.).round().max(1.) as usize;
    if band {
        if way != "shelf" || !places.vias.is_empty() {
            return Err("give two shelf ends or one center for hang or strew".into());
        }
        let axis = (places.mounts[1].p - places.mounts[0].p) / b.w;
        let length = axis.length();
        if length < 0.001 || axis.z.abs() > length * 0.45 {
            return Err("use two distinct shelf ends at similar heights".into());
        }
        let heading = Quat::from_rotation_z(axis.y.atan2(axis.x));
        b.at(axis * 0.5, heading, |b| {
            set.row(b, count, length, axis.z, 0.)
        });
    } else if way == "shelf" {
        set.row(b, count, 1., 0., 0.);
    } else {
        let hang = way == "hang";
        let height = if hang {
            b.height(o, 0.68, 0.1, 5.)?
        } else {
            o.number("d", 0.01 * b.w, 5. * b.w)?
                .map_or(0.65, |x| x / b.w)
        };
        set.scatter(b, count, height, hang);
    }
    Ok(palette)
}

fn dimensions(id: &str) -> (f32, f32) {
    match id {
        "ruler" | "wrench" | "quill" | "knife" | "rolling" | "whisk" => (0.36, 1.48),
        "hammer" | "pliers" | "saw" | "axe" | "board" | "shield" => (0.67, 1.38),
        "book" | "binder" | "file" | "folio" => (0.36, 1.24),
        "pan" | "car" | "train" | "loaf" | "plate" | "rag" => (1.21, 0.64),
        "kettle" | "teapot" | "boat" => (1.24, 1.),
        "oil" | "pot" | "jug" | "canteen" => (1.01, 0.97),
        "tape" | "roll" | "rope" | "scroll" => (0.73, 0.78),
        "funnel" => (0.786, 0.91),
        "tube" | "vial" | "spray" | "candle" | "bottle" | "rocket" => (0.46, 1.23),
        _ => (0.86, 1.07),
    }
}

struct StillLife {
    rng: Seed,
    items: Vec<&'static str>,
}
impl StillLife {
    fn scatter(&mut self, b: &mut Part, count: usize, height: f32, hang: bool) {
        let rows = ((count as f32 * height * if hang { 0.55 } else { 0.95 })
            .sqrt()
            .round() as usize)
            .clamp(1, count);
        let dy = height / rows as f32;
        // Shuffle neighboring pairs together so sets stay readable.
        for i in (1..self.items.len() / 2).rev() {
            let j = (self.rng.jitter(0.499) + 0.5) * (i + 1) as f32;
            self.items.swap(i * 2, j as usize * 2);
            self.items.swap(i * 2 + 1, j as usize * 2 + 1);
        }
        let mut first = 0;
        for row in 0..rows {
            // Space the objects by their silhouettes, keeping paired tools together.
            let cols = (count - first).div_ceil(rows - row);
            let mut layout = vec![];
            let mut span = 0.;
            for i in first..first + cols {
                let id = self.items[i % self.items.len()];
                let (width, h) = dimensions(id);
                let flat = matches!(
                    id,
                    "wrench"
                        | "saw"
                        | "hammer"
                        | "pliers"
                        | "axe"
                        | "knife"
                        | "board"
                        | "ruler"
                        | "shield"
                        | "rolling"
                        | "quill"
                        | "whisk"
                        | "book"
                        | "folio"
                        | "file"
                        | "binder"
                );
                let size = (0.88 + self.rng.jitter(0.105)) / h.sqrt();
                let angle = self.rng.jitter(if hang {
                    if flat { 9. } else { 0. }
                } else {
                    51.
                });
                let footprint = if flat && !hang {
                    width.max(h * angle.to_radians().sin().abs())
                } else {
                    width
                };
                let slot = (footprint + 0.091 + self.rng.jitter(0.057)) * size;
                layout.push((i, id, flat, size, angle, span + slot * 0.5));
                span += slot;
            }
            for (i, id, flat, scale, angle, x) in layout {
                let (width, h) = dimensions(id);
                let extent = if flat || hang { h } else { width };
                let size = (scale / span).min(dy * 0.94 / extent).min(0.39);
                let jitter = self.rng.jitter(if hang { 0.038 } else { 0.135 });
                let y = dy * (row as f32 + 0.5 + jitter) - height * 0.5;
                let pos = v(x / span - 0.5, y, 0.);
                b.at(pos, rz(angle), |b| {
                    if !hang && !flat {
                        self.item(b, id, i, size, true);
                        return;
                    }
                    let lift = match id {
                        "book" | "folio" | "file" | "binder" => 0.35,
                        "pliers" | "saw" => 0.078,
                        "rolling" => 0.13,
                        "wrench" => 0.065,
                        "whisk" | "quill" => 0.051,
                        _ if flat => 0.054,
                        _ => width * 0.46,
                    };
                    b.at(v(0., -size * h * 0.5, size * lift), rx(-90.), |b| {
                        self.item(b, id, i, size, false)
                    });
                    if hang {
                        b.scale(Vec3::splat(size), |b| {
                            if flat {
                                let peg = v(0., h * 0.281, -0.008);
                                b.disc(Dark, peg, 0.079, 0.047, 7);
                                b.disc(Metal, peg, 0.034, lift + 0.147, 6);
                                b.disc(Metal, peg + z(lift + 0.127), 0.049, 0.047, 6)
                            } else {
                                // Wall racks support the cans underneath, not through the lid.
                                b.block(
                                    Dark,
                                    v(0., -h * 0.5 - 0.021, lift),
                                    v(width * 0.985, 0.053, lift * 2.1),
                                    0.024,
                                );
                                b.block(
                                    Metal,
                                    v(0., -h * 0.5 + 0.031, lift * 2.02),
                                    v(width * 0.976, 0.096, 0.038),
                                    0.011,
                                );
                                for side in [-1., 1.] {
                                    b.rod(
                                        Metal,
                                        v(side * width * 0.344, -h * 0.5 - 0.044, 0.),
                                        v(side * width * 0.344, -h * 0.5 - 0.038, lift * 1.82),
                                        0.033,
                                        5,
                                    )
                                }
                            }
                        });
                    }
                });
            }
            first += cols;
        }
    }

    fn row(&mut self, b: &mut Part, count: usize, length: f32, rise: f32, limit: f32) {
        let first = (self.rng.jitter(0.499) + 0.5) * self.items.len() as f32;
        let mut layout = vec![];
        let mut span = 0.;
        for i in 0..count {
            let index = i - i / 5;
            let id = self.items[(first as usize + index) % self.items.len()];
            let (w, h) = dimensions(id);
            let scale = (1. + self.rng.jitter(0.21)) / h.sqrt();
            let width = (w + self.rng.jitter(0.052) + 0.126) * scale;
            layout.push((id, span + width * 0.5, scale));
            span += width;
        }
        for (i, (id, x, scale)) in layout.into_iter().enumerate() {
            let t = x / span - 0.5;
            let size = (length / span).min(length * 0.29) * scale;
            let size = if limit > 0. {
                size.min(limit / dimensions(id).1)
            } else {
                size
            };
            let pos = v(t * length, self.rng.jitter(0.133) * size, t * rise);
            let lean = if i % 4 == 2 && dimensions(id).1 > 1.18 {
                self.rng.jitter(8.)
            } else {
                0.
            };
            b.at(pos, rz(self.rng.jitter(15.)), |b| {
                b.scale(Vec3::splat(size), |b| self.stain(b, id));
                b.at(
                    z(size * 0.105 * lean.to_radians().sin().abs()),
                    ry(lean),
                    |b| self.item(b, id, i, size, false),
                );
            })
        }
    }

    fn stain(&mut self, b: &mut Part, id: &str) {
        let r = match id {
            "tape" | "rope" | "roll" | "scroll" | "funnel" | "hourglass" => 0.132,
            "pan" | "plate" | "loaf" | "rag" | "bowl" | "oil" => 0.312,
            _ => dimensions(id).0 * 0.364,
        };
        let shape = circle(8, r)
            .into_iter()
            .map(|u| vec2(u.x, u.y * 0.79) * (1. + self.rng.jitter(0.18)))
            .collect::<Vec<_>>();
        b.plate(Dark, &shape, &[], -0.007, 0.004);

        if !b.low {
            for _ in 0..3 {
                let p = v(self.rng.jitter(r * 1.33), self.rng.jitter(r * 1.22), -0.003);
                b.disc(Dark, p, r * (0.066 + self.rng.jitter(0.036)), 0.006, 5);
            }
        }
    }

    fn item(&mut self, b: &mut Part, id: &str, i: usize, size: f32, dirt: bool) {
        let c = match id {
            "rag" | "pliers" | "saw" => Main,
            "hammer" | "axe" | "duck" => Accent,
            "bear" => Metal,
            _ => [Main, Accent, Metal, Main, Dark, Accent][i % 6],
        };
        let n = b.quality(16, 6);
        b.scale(Vec3::splat(size), |b| {
            if dirt {
                self.stain(b, id)
            }
            match id {
                "wrench" | "saw" | "pliers" | "hammer" | "axe" | "knife" | "board" | "whisk"
                | "quill" | "ruler" | "rolling" | "shield" => tool(b, id, c, n),
                "car" | "train" | "bear" | "ball" | "apple" | "duck" | "boat" | "rocket"
                | "cube" | "block" | "dice" => toy(b, id, c, n),
                "book" | "folio" | "binder" | "file" | "box" | "bag" | "phone" | "pencil"
                | "battery" | "rag" | "stamp" => desk(b, id, c, n),
                _ => vessel(b, id, c, n),
            }
        });
    }

    fn furnish(&mut self, b: &mut Part, kind: &str, o: &mut Options) -> Res<()> {
        let tall = matches!(kind, "shelf" | "cabinet");
        // Tall hand tools have no support inside an open drawer or on a shelf.
        if self.items[0] == "wrench" {
            if tall {
                self.items.drain(..4);
            } else {
                self.items = vec![
                    "tin", "tape", "rag", "battery", "oil", "screws", "tin", "tape",
                ];
            }
        }
        let d = o
            .number("d", 0.12 * b.w, 2. * b.w)?
            .map_or(if tall { 0.38 } else { 0.7 }, |v| v / b.w);
        let h = b.height(o, if tall { 0.97 } else { 0.3 }, 0.15, 3.)?;
        let t = 0.038;
        b.block(
            Dark,
            v(0., d * 0.5 - t * 0.5, h * 0.5),
            v(0.973, t, h),
            0.005,
        );
        for side in [-1., 1.] {
            b.block(Main, v(side * 0.479, 0., h * 0.5), v(t, d, h), 0.006)
        }
        let rows = if tall { 2 } else { 1 };
        let step = h / rows as f32;
        for j in 0..rows {
            let base = step * j as f32;
            b.block(Main, z(base + t * 0.5), v(0.93, d * 0.982, t), 0.004);
            let low = b.low;
            b.low = true;
            b.at(
                v(0., if tall { -0.062 * d } else { 0.172 * d }, base + t),
                Quat::IDENTITY,
                |b| {
                    self.row(
                        b,
                        if low {
                            3
                        } else if tall {
                            5
                        } else {
                            3
                        },
                        0.89,
                        0.,
                        if tall {
                            (step - 1.5 * t).min(d * 1.24)
                        } else {
                            (step * 1.6).min(d * 1.22)
                        },
                    )
                },
            );
            if !tall {
                b.at(v(0., -0.218 * d, base + t), Quat::IDENTITY, |b| {
                    self.row(b, if low { 2 } else { 4 }, 0.88, 0., 0.79 * d)
                });
            }
            b.low = low;
        }
        if tall {
            b.block(Main, z(h - 0.014), v(1.042, d + 0.04, 0.047), 0.009);
            if kind == "cabinet" {
                for side in [-1., 1.] {
                    b.at(v(side * 0.476, -d * 0.5, 0.), rz(side * 77.), |b| {
                        b.at(v(-side * 0.233, 0., h * 0.5), rx(90.), |b| {
                            b.frame(Main, 0.464, h * 0.96, 0.045, 0., 0.048);
                            b.block(Accent, z(0.012), v(0.394, h * 0.96 - 0.075, 0.027), 0.01);
                            b.disc(Metal, v(-side * 0.17, 0., 0.042), 0.022, 0.058, 7);
                        })
                    })
                }
            }
        } else {
            b.block(
                Main,
                v(0., -d * 0.5, h * 0.49),
                v(0.994, t, h * 0.98),
                0.008,
            );
            if kind == "drawer" {
                for x in [-0.164, 0.164] {
                    b.rod(
                        Metal,
                        v(x, -d * 0.5, h * 0.53),
                        v(x, -d * 0.5 - 0.085, h * 0.53),
                        0.022,
                        7,
                    )
                }
                b.rod(
                    Metal,
                    v(-0.182, -d * 0.5 - 0.083, h * 0.53),
                    v(0.182, -d * 0.5 - 0.083, h * 0.53),
                    0.024,
                    8,
                )
            }
        }
        Ok(())
    }
}

fn tool(b: &mut Part, id: &str, c: Slot, n: usize) {
    b.at(O, rx(90.), |b| {
        let block = |b: &mut Part, s, x, y, w, h| b.block(s, v(x, y, 0.), v(w, h, 0.107), 0.026);
        match id {
            "wrench" => {
                block(b, Metal, 0., 0.68, 0.136, 1.05);
                b.at(v(0., 0.142, 0.), Quat::IDENTITY, |b| {
                    b.plate(Metal, &circle(n, 0.149), &[circle(6, 0.083)], -0.052, 0.052)
                });
                let jaw = [
                    (-0.054, 1.09),
                    (0.054, 1.09),
                    (0.182, 1.22),
                    (0.163, 1.398),
                    (0.087, 1.45),
                    (0.085, 1.27),
                    (0., 1.23),
                    (-0.085, 1.27),
                    (-0.087, 1.45),
                    (-0.163, 1.398),
                    (-0.182, 1.22),
                ]
                .map(|(x, y)| vec2(x, y));
                b.plate(Metal, &jaw, &[], -0.065, 0.065);
                b.block(Dark, v(0., 0.712, 0.054), v(0.044, 0.638, 0.009), 0.012)
            }
            "pliers" => {
                for side in [-1., 1.] {
                    let path = [
                        v(side * 0.177, 0.052, 0.),
                        v(side * 0.194, 0.373, 0.),
                        v(side * 0.041, 0.775, 0.),
                    ];
                    body::taper(
                        b,
                        c,
                        n,
                        &[(path[0], 0.074), (path[1], 0.087), (path[2], 0.057)],
                    );
                    body::taper(
                        b,
                        Metal,
                        6,
                        &[
                            (path[2], 0.054),
                            (v(-side * 0.083, 0.997, 0.), 0.065),
                            (v(-side * 0.037, 1.289, 0.), 0.03),
                        ],
                    );
                }
                b.disc(Dark, v(0., 0.873, -0.077), 0.122, 0.162, n);
                b.disc(Metal, v(0., 0.873, 0.08), 0.046, 0.016, n)
            }
            "hammer" | "axe" => {
                block(b, c, 0., 0.642, 0.136, 1.27);
                block(b, Dark, 0., 0.301, 0.157, 0.54);
                if !b.low {
                    for j in 0..5 {
                        b.block(
                            c,
                            v(0., 0.111 + j as f32 * 0.072, 0.),
                            v(0.163, 0.014, 0.114),
                            0.005,
                        )
                    }
                }
                block(b, Metal, 0., 1.176, 0.59, 0.216);
                if id == "axe" {
                    let edge = [
                        (0.08, 1.116),
                        (0.367, 0.951),
                        (0.382, 1.341),
                        (0.087, 1.267),
                    ]
                    .map(|(x, y)| vec2(x, y));
                    b.plate(Metal, &edge, &[], -0.049, 0.049)
                } else {
                    block(b, Dark, -0.269, 1.17, 0.107, 0.262)
                }
            }
            "saw" | "knife" => {
                let mut blade = vec![vec2(-0.157, 0.322), vec2(0.18, 0.322)];
                if id == "saw" {
                    for j in 0..b.quality(14, 6) {
                        let t = j as f32 / b.quality(14., 6.);
                        blade.extend([
                            vec2(0.17 - 0.163 * t - 0.027 * t * t, 0.37 + t),
                            vec2(0.128 - 0.163 * t - 0.027 * t * t, 0.39 + t),
                        ]);
                    }
                }
                blade.extend([vec2(-0.035, 1.38), vec2(-0.157, 1.29)]);
                b.plate(Metal, &blade, &[], -0.025, 0.025);
                if id == "saw" {
                    b.at(v(0., 0.204, 0.), rz(-14.), |b| {
                        b.plate(
                            c,
                            &rect(0.51, 0.36, 0.079),
                            &[rect(0.31, 0.17, 0.045)],
                            -0.077,
                            0.077,
                        )
                    })
                } else {
                    block(b, c, -0.085, 0.229, 0.138, 0.448)
                }
            }
            "shield" => {
                let rim = [
                    (0., 0.),
                    (0.33, 0.38),
                    (0.35, 1.12),
                    (0., 1.23),
                    (-0.35, 1.12),
                    (-0.33, 0.38),
                ]
                .map(|(x, y)| vec2(x, y));
                b.plate(Metal, &rim, &[], -0.047, 0.053);
                b.plate(
                    c,
                    &rim.map(|p| p * 0.89 + vec2(0., 0.069)),
                    &[],
                    0.05,
                    0.087,
                );
                b.disc(Metal, v(0., 0.68, 0.076), 0.134, 0.054, n)
            }
            "ruler" | "board" => {
                let w = if id == "board" { 0.59 } else { 0.204 };
                block(b, c, 0., 0.671, w, 1.337);
                for i in 0..b.quality(9, 4) {
                    b.block(
                        Dark,
                        v(w * 0.288, 0.09 + i as f32 * 0.127, 0.054),
                        v(w * 0.38, 0.024, 0.009),
                        0.,
                    )
                }
            }
            "rolling" => {
                block(b, Dark, 0., 0.71, 0.083, 1.417);
                b.rod(c, v(0., 0.197, 0.), v(0., 1.22, 0.), 0.13, n)
            }
            "quill" | "whisk" => {
                block(b, c, 0., 0.384, 0.08, 0.762);
                if id == "quill" {
                    b.at(v(0., 0.611, 0.), rz(-12.), |b| {
                        body::sweep(
                            b,
                            Glass,
                            n,
                            &[
                                (O, 0.02, 0.02),
                                (v(0., 0.47, 0.), 0.132, 0.063),
                                (v(0., 0.85, 0.), 0.01, 0.012),
                            ],
                            Vec3::X,
                        )
                    })
                } else {
                    b.at(v(0., 1.025, 0.), Quat::IDENTITY, |b| {
                        b.scale(v(0.54, 1., 1.), |b| b.ring(Metal, 0.333, 0.033, 0., n))
                    })
                }
            }
            _ => unreachable!(),
        }
    })
}

fn toy(b: &mut Part, id: &str, c: Slot, n: usize) {
    let ball = |b: &mut Part, s, p, r| b.oval(s, p, Vec3::splat(r), b.quality(9, 5));
    match id {
        "train" | "car" => {
            b.block(c, z(0.251), v(1.045, 0.541, 0.242), 0.078);
            b.block(Glass, v(-0.092, 0., 0.446), v(0.48, 0.467, 0.234), 0.077);
            if id == "train" {
                b.disc(Dark, v(0.329, 0., 0.366), 0.103, 0.322, n)
            }
            for x in [-0.338, 0.338] {
                b.rod(Dark, v(x, -0.33, 0.159), v(x, 0.33, 0.159), 0.158, n)
            }
        }
        "duck" | "bear" => {
            ball(b, c, z(0.293), 0.317);
            ball(b, c, v(0.069, 0., 0.728), 0.239);
            if id == "bear" {
                for side in [-1., 1.] {
                    ball(b, c, v(side * 0.198 + 0.072, 0., 0.878), 0.096)
                }
            } else {
                b.block(Accent, v(0.115, -0.215, 0.68), v(0.23, 0.259, 0.087), 0.037)
            }
            for x in [-0.023, 0.157] {
                b.disc(Dark, v(x, -0.206, 0.757), 0.034, 0.057, 5)
            }
        }
        "boat" => {
            b.profile(c, &rect(1.144, 0.477, 0.189), &[(0.65, 0.), (1., 0.217)]);
            b.rod(Dark, z(0.181), z(0.965), 0.027, 6);
            b.at(z(0.264), rx(90.), |b| {
                b.plate(
                    Glass,
                    &[vec2(0., 0.), vec2(0.453, 0.034), vec2(0., 0.692)],
                    &[],
                    -0.018,
                    0.018,
                )
            })
        }
        "rocket" => {
            b.spin(
                Glass,
                n,
                &[
                    (0.146, 0.103),
                    (0.201, 0.769),
                    (0.171, 0.941),
                    (0.023, 1.273),
                ],
            );
            for s in [-1., 1.] {
                b.at(v(s * 0.195, 0., 0.226), ry(-s * 22.), |b| {
                    b.block(c, O, v(0.113, 0.168, 0.456), 0.026)
                })
            }
            b.rod(Metal, v(0., -0.163, 0.72), v(0., -0.207, 0.72), 0.077, n);
        }
        "ball" | "apple" => {
            ball(b, c, z(0.382), 0.399);
            if id == "apple" {
                b.rod(Dark, z(0.695), v(0.053, 0., 0.919), 0.033, 5)
            } else {
                b.ring(Glass, 0.393, 0.029, 0.382, n)
            }
        }
        _ => {
            b.block(c, z(0.335), Vec3::splat(0.67), 0.074);
            for j in -1..=1 {
                let x = j as f32 * 0.18;
                b.rod(
                    Glass,
                    v(x, -0.33, 0.335 + x),
                    v(x, -0.35, 0.335 + x),
                    0.052,
                    6,
                )
            }
        }
    }
}
fn desk(b: &mut Part, id: &str, c: Slot, n: usize) {
    match id {
        "book" | "folio" | "binder" | "file" => {
            b.block(Glass, z(0.61), v(0.234, 0.622, 1.15), 0.);
            for side in [-1., 1.] {
                b.block(c, v(side * 0.127, 0., 0.612), v(0.036, 0.699, 1.22), 0.)
            }
            b.block(c, v(0., -0.324, 0.61), v(0.294, 0.109, 1.221), 0.034);
            b.block(Glass, v(0., -0.381, 0.804), v(0.18, 0.016, 0.254), 0.);
            for t in [0.109, 1.126] {
                b.block(Metal, v(0., -0.378, t), v(0.255, 0.017, 0.043), 0.)
            }
            if id == "binder" {
                b.rod(Dark, v(0., -0.371, 0.311), v(0., -0.397, 0.311), 0.066, n)
            }
        }
        "pencil" => {
            b.disc(c, O, 0.282, 0.583, n);
            for i in 0..4 {
                let a = i as f32 * 91.;
                b.at(rz(a) * v(0.094, 0., 0.49), rz(a) * ry(13.), |b| {
                    b.spin(
                        if i % 2 == 0 { Main } else { Glass },
                        5,
                        &[(0.048, 0.), (0.048, 0.498), (0.009, 0.583)],
                    )
                })
            }
        }
        "phone" => {
            b.block(c, z(0.15), v(0.818, 0.643, 0.3), 0.083);
            b.disc(Dark, v(0., -0.104, 0.276), 0.187, 0.042, n);
            b.block(Dark, v(0., 0.149, 0.476), v(0.926, 0.173, 0.137), 0.033);
            for x in [-0.355, 0.355] {
                b.disc(Dark, v(x, 0.149, 0.27), 0.129, 0.236, n)
            }
        }
        "stamp" => {
            b.block(Dark, z(0.116), v(0.77, 0.434, 0.232), 0.042);
            b.spin(
                c,
                n,
                &[
                    (0.14, 0.189),
                    (0.071, 0.503),
                    (0.175, 0.603),
                    (0.127, 0.724),
                ],
            )
        }
        "rag" => {
            for i in 0..3 {
                b.at(z(0.049 + 0.089 * i as f32), rz(9. * i as f32), |b| {
                    b.profile(
                        c,
                        &rect(0.868, 0.593, 0.092),
                        &[(0.925, -0.052), (1., -0.021), (0.992, 0.024), (0.92, 0.052)],
                    );
                    b.block(
                        Glass,
                        v(0.275, -0.292, 0.002),
                        v(0.046, 0.018, 0.063),
                        0.008,
                    )
                })
            }
        }
        _ => {
            b.block(c, z(0.345), v(0.785, 0.563, 0.69), 0.033);
            b.block(
                if id == "battery" { Dark } else { Metal },
                z(0.703),
                v(0.815, 0.588, 0.114),
                0.021,
            );
            b.block(Glass, v(0., -0.281, 0.351), v(0.524, 0.024, 0.322), 0.);
            if id == "battery" {
                for x in [-0.248, 0.248] {
                    b.disc(Metal, v(x, 0., 0.753), 0.067, 0.097, n)
                }
            }
            if id == "bag" {
                b.at(z(0.756), rx(90.), |b| b.ring(Dark, 0.197, 0.031, 0., n))
            }
            if !b.low {
                for j in [-1., 0., 1.] {
                    b.block(
                        Dark,
                        v(0., -0.297, 0.352 + j * 0.068),
                        v(0.359 - 0.073 * j.abs(), 0.017, 0.021),
                        0.,
                    )
                }
            }
        }
    }
}

fn vessel(b: &mut Part, id: &str, c: Slot, n: usize) {
    let label = |b: &mut Part, r: f32, h: f32| {
        b.disc(Glass, z(h * 0.254), r, h * 0.42, n);
        b.disc(Accent, z(h * 0.313), r + 0.006, h * 0.091, n);
        if !b.low {
            b.block(
                c,
                v(0., -r, h * 0.534),
                v(0.82 * r, 0.018, 0.099 * h),
                0.005,
            );
            b.block(
                Dark,
                v(0., -r - 0.012, h * 0.531),
                v(0.54 * r, 0.009, 0.031 * h),
                0.,
            );
        }
    };
    match id {
        "kettle" | "teapot" | "jug" | "canteen" => {
            b.spin(
                c,
                n,
                &[
                    (0.22, 0.),
                    (0.358, 0.202),
                    (0.346, 0.487),
                    (0.17, 0.685),
                    (0.18, 0.77),
                ],
            );
            b.disc(Metal, z(0.757), 0.194, 0.071, n);
            if !b.low {
                b.ring(Glass, 0.355, 0.017, 0.317, n);
                b.ring(Glass, 0.346, 0.009, 0.388, n);
                b.disc(Dark, z(0.804), 0.076, 0.081, n);
            }
            b.at(v(-0.337, 0., 0.45), rx(90.), |b| {
                b.ring(Dark, 0.166, 0.039, 0., n)
            });
            if matches!(id, "kettle" | "teapot") {
                body::taper(
                    b,
                    c,
                    n,
                    &[
                        (v(0.198, 0., 0.28), 0.114),
                        (v(0.459, 0., 0.424), 0.091),
                        (v(0.61, 0., 0.699), 0.057),
                    ],
                )
            }
        }
        "clamp" => {
            b.disc(Dark, O, 0.327, 0.079, n);
            b.disc(Metal, v(-0.148, 0., 0.056), 0.037, 1.084, 6);
            b.rod(Metal, v(-0.192, 0., 0.717), v(0.163, 0., 0.717), 0.044, 6);
            b.at(v(0.226, 0., 0.715), rx(90.), |b| {
                b.ring(c, 0.118, 0.034, 0., n)
            })
        }
        "lantern" => {
            b.spin(Dark, n, &[(0.36, 0.), (0.303, 0.135), (0.205, 0.203)]);
            b.spin(Glass, n, &[(0.19, 0.165), (0.271, 0.294), (0.181, 0.715)]);
            b.spin(c, n, &[(0.311, 0.688), (0.165, 0.857), (0.159, 0.937)]);
            for x in [-0.272, 0.272] {
                b.rod(Metal, v(x, 0., 0.092), v(x, 0., 0.747), 0.033, 6)
            }
            b.at(z(0.815), rx(90.), |b| b.ring(Metal, 0.286, 0.026, 0., n))
        }
        "screws" => {
            b.spin(
                c,
                n,
                &[
                    (0.263, 0.),
                    (0.317, 0.044),
                    (0.299, 0.627),
                    (0.252, 0.686),
                    (0.242, 0.612),
                    (0.27, 0.064),
                ],
            );
            for u in circle(b.quality(6, 3), 0.179) {
                b.at(u.extend(0.583), ry(23. * u.x) * rx(27. * u.y), |b| {
                    b.spin(
                        Metal,
                        6,
                        &[
                            (0.032, 0.),
                            (0.033, 0.206 + u.y * 0.31),
                            (0.071, 0.232 + u.y * 0.31),
                            (0.071, 0.271 + u.y * 0.31),
                        ],
                    )
                })
            }
            label(b, 0.315, 0.657);
        }
        "coin" => {
            for i in 0..b.quality(6, 3) {
                b.disc(
                    Metal,
                    v(0.033 * (i as f32).sin(), 0., 0.084 * i as f32),
                    0.245,
                    0.089,
                    n,
                )
            }
        }
        "bowl" | "mortar" | "plate" | "pan" | "cup" | "mug" | "tankard" => {
            let h = match id {
                "plate" | "pan" => 0.174,
                "bowl" | "mortar" => 0.433,
                _ => 0.721,
            };
            b.spin(
                c,
                n,
                &[
                    (0.225, 0.),
                    (0.341, h * 0.38),
                    (0.358, h),
                    (0.297, h),
                    (0.245, h * 0.37),
                ],
            );
            b.disc(Dark, z(h * 0.45), 0.251, 0.031, n);
            if id == "pan" || id == "mortar" {
                b.rod(Metal, z(h * 0.61), v(0.812, 0., h * 1.42), 0.062, 6)
            }
            if h > 0.6 {
                b.at(v(0.342, 0., 0.403), rx(90.), |b| {
                    b.ring(c, 0.173, 0.047, 0., n)
                })
            }
        }
        "tape" | "rope" | "roll" | "scroll" => {
            b.at(z(0.354), rx(90.), |b| {
                b.spin(
                    c,
                    n,
                    &[
                        (0.35, -0.154),
                        (0.35, 0.154),
                        (0.164, 0.154),
                        (0.164, -0.154),
                        (0.35, -0.154),
                    ],
                );
                if id == "scroll" || id == "roll" {
                    b.disc(Glass, z(-0.181), 0.154, 0.369, n)
                } else {
                    b.ring(Glass, 0.183, 0.03, 0.158, n)
                }
            });
        }
        "globe" | "goblet" | "burner" | "hourglass" | "scale" | "candle" => {
            b.spin(
                Metal,
                n,
                &[(0.325, 0.), (0.259, 0.081), (0.049, 0.14), (0.052, 0.589)],
            );
            match id {
                "globe" => {
                    b.oval(c, z(0.619), Vec3::splat(0.342), n);
                    b.at(z(0.619), rx(90.) * ry(18.), |b| {
                        b.ring(Metal, 0.373, 0.026, 0., n)
                    })
                }
                "hourglass" => b.spin(
                    Glass,
                    n,
                    &[
                        (0.233, 0.079),
                        (0.064, 0.432),
                        (0.248, 0.901),
                        (0.294, 0.951),
                    ],
                ),
                "goblet" => b.spin(
                    c,
                    n,
                    &[
                        (0.066, 0.513),
                        (0.219, 0.635),
                        (0.298, 0.964),
                        (0.26, 0.964),
                        (0.207, 0.748),
                    ],
                ),
                "candle" => {
                    b.disc(Glass, z(0.068), 0.163, 0.884, n);
                    b.disc(Dark, z(0.934), 0.025, 0.092, 5)
                }
                "scale" => {
                    b.rod(Metal, v(-0.38, 0., 0.576), v(0.38, 0., 0.576), 0.035, 6);
                    for x in [-0.297, 0.297] {
                        b.disc(c, v(x, 0., 0.582), 0.151, 0.055, n)
                    }
                }
                _ => b.disc(Dark, z(0.534), 0.133, 0.112, n),
            }
        }
        "loaf" | "sack" => {
            b.oval(c, z(0.275), v(0.505, 0.28, 0.292), n);
            if id == "sack" {
                b.spin(Dark, n, &[(0.225, 0.483), (0.072, 0.609), (0.206, 0.762)])
            }
        }
        "funnel" | "flask" | "bottle" | "milk" | "vial" | "ink" | "tube" => {
            let r = if matches!(id, "flask" | "ink" | "milk") {
                0.316
            } else {
                0.193
            };
            let h = if id == "ink" { 0.498 } else { 1.132 };
            if id == "funnel" {
                b.spin(
                    Metal,
                    n,
                    &[
                        (0.047, 0.),
                        (0.073, 0.422),
                        (0.385, 0.853),
                        (0.342, 0.853),
                        (0.034, 0.44),
                    ],
                )
            } else {
                let slope = if id == "flask" { 0.216 } else { 0.659 };
                b.spin(
                    c,
                    n,
                    &[
                        (0.91 * r, 0.),
                        (r, h * 0.106),
                        (r, h * slope),
                        (0.096, h * 0.817),
                        (0.094, h),
                    ],
                );
                b.disc(Metal, z(h * 0.967), 0.124, 0.086, n);
                if id != "flask" {
                    label(b, r + 0.009, h * 0.94)
                }
            }
        }
        _ => {
            let (r, h) = match id {
                "spray" => (0.191, 1.08),
                "oil" => (0.327, 0.487),
                "keg" | "drum" => (0.379, 0.78),
                _ => (0.312, 0.761),
            };
            b.spin(
                c,
                n,
                &[(r * 0.91, 0.), (r, 0.048), (r, h * 0.91), (r * 0.89, h)],
            );
            b.disc(Metal, z(h - 0.023), r * 0.968, 0.093, n);
            if id == "oil" {
                body::taper(
                    b,
                    Metal,
                    6,
                    &[
                        (z(h), 0.093),
                        (v(0.074, 0., h + 0.244), 0.058),
                        (v(0.421, 0., h + 0.443), 0.023),
                    ],
                );
                b.at(v(-r, 0., 0.354), rx(90.), |b| {
                    b.ring(Dark, 0.144, 0.035, 0., n)
                });
            } else if id == "spray" {
                b.disc(Dark, z(h + 0.049), 0.083, 0.119, n);
                if !b.low {
                    b.ring(Metal, r * 0.961, 0.014, h + 0.036, n);
                    b.rod(
                        Glass,
                        v(0., -0.071, h + 0.123),
                        v(0., -0.088, h + 0.123),
                        0.028,
                        7,
                    );
                    b.rod(
                        Dark,
                        v(0., -0.082, h + 0.123),
                        v(0., -0.094, h + 0.123),
                        0.012,
                        6,
                    );
                }
            }
            if !b.low && matches!(id, "tin" | "oil" | "spray" | "jar") {
                b.ring(Metal, r * 0.98, 0.016, 0.049, n);
                if id == "tin" {
                    b.ring(Metal, r * 0.943, 0.019, h + 0.071, n);
                    b.ring(Dark, r * 0.681, 0.009, h + 0.073, n);
                }
            }
            if id == "keg" || id == "drum" {
                for f in [0.14, 0.83] {
                    b.ring(Metal, r, 0.026, h * f, n)
                }
            } else {
                label(b, r + 0.009, h)
            }
        }
    }
}
