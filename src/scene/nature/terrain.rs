//! Ground as a height field: noise shaped to a landscape, worn by running
//! water, leveled for places and paths, painted by slope and height.
use super::base::{self, Base, Soil};
use super::*;
use crate::scene::coat::noise::{cells, fbm, noise};

const N: usize = 257;
/// From this length on, in meters, the ground is laid out in tiles.
const MAP: f32 = 60.;
struct Field {
    h: Vec<f32>,
    size: Vec2,
}
impl Field {
    /// Height at a place given in shares of the field.
    fn at(&self, p: Vec2) -> f32 {
        let q = (p * (N - 1) as f32).clamp(Vec2::ZERO, Vec2::splat((N - 1) as f32 - 1e-3));
        let (i, f) = (q.floor(), q - q.floor());
        let k = i.y as usize * N + i.x as usize;
        let a = self.h[k] + (self.h[k + 1] - self.h[k]) * f.x;
        let b = self.h[k + N] + (self.h[k + N + 1] - self.h[k + N]) * f.x;
        a + (b - a) * f.y
    }
    /// Takes bumps shorter than a few steps of a player out of gentle ground.
    fn calm(&mut self, wide: f32) {
        let reach = (wide * (N - 1) as f32 / self.size).max(Vec2::ONE);
        let mut soft = self.h.clone();
        for _ in 0..3 {
            for (r, step) in [(reach.x, 1), (reach.y, N)] {
                let old = soft.clone();
                let r = r.round() as isize;
                soft.par_iter_mut().enumerate().for_each(|(i, v)| {
                    let at = if step == 1 { i % N } else { i / N } as isize;
                    let sum: f32 = (-r..=r)
                        .map(|d| {
                            let to = (at + d).clamp(0, N as isize - 1) - at;
                            old[(i as isize + to * step as isize) as usize]
                        })
                        .sum();
                    *v = sum / (2 * r + 1) as f32;
                });
            }
        }
        let field = Self {
            h: soft,
            size: self.size,
        };
        self.h.par_iter_mut().enumerate().for_each(|(i, h)| {
            let p = vec2((i % N) as f32, (i / N) as f32) / (N - 1) as f32;
            let steep = smooth(0.7, 1.2, field.slope(p).length());
            *h = field.h[i] + (*h - field.h[i]) * steep;
        });
    }
    fn slope(&self, p: Vec2) -> Vec2 {
        let e = 1. / (N - 1) as f32;
        let d = |v: Vec2| self.at(p + v) - self.at(p - v);
        vec2(d(vec2(e, 0.)), d(vec2(0., e))) / (2. * e * self.size)
    }
    /// Drops of water carry soil down and leave it where they slow.
    fn erode(&mut self, drops: usize, seed: u32) {
        let mut dice = Dice::new(seed, 907);
        let cell = self.size / (N - 1) as f32;
        let unit = cell.min_element();
        for _ in 0..drops {
            let mut p = vec2(dice.next(), dice.next()) * (N - 2) as f32;
            let (mut d, mut speed, mut water, mut soil) = (Vec2::ZERO, 1f32, 1f32, 0f32);
            for _ in 0..48 {
                let i = p.floor();
                let k = i.y as usize * N + i.x as usize;
                let f = p - i;
                let [a, b, c, e] = [self.h[k], self.h[k + 1], self.h[k + N], self.h[k + N + 1]];
                let g = vec2(
                    (b - a) * (1. - f.y) + (e - c) * f.y,
                    (c - a) * (1. - f.x) + (e - b) * f.x,
                ) / unit;
                let here =
                    (a * (1. - f.x) + b * f.x) * (1. - f.y) + (c * (1. - f.x) + e * f.x) * f.y;
                d = (d * 0.1 - g * 0.9).normalize_or(vec2(dice.span(-1., 1.), dice.span(-1., 1.)));
                let q = p + d;
                if q.min_element() < 0. || q.max_element() >= (N - 2) as f32 {
                    break;
                }
                let j = q.floor();
                let l = j.y as usize * N + j.x as usize;
                let u = q - j;
                let there = (self.h[l] * (1. - u.x) + self.h[l + 1] * u.x) * (1. - u.y)
                    + (self.h[l + N] * (1. - u.x) + self.h[l + N + 1] * u.x) * u.y;
                let fall = (there - here) / unit;
                let room = (-fall).max(0.01) * speed * water * 4.;
                let change = if soil > room || fall > 0. {
                    if fall > 0. {
                        fall.min(soil)
                    } else {
                        (soil - room) * 0.3
                    }
                } else {
                    -((room - soil) * 0.25).min(-fall)
                };
                soil -= change;
                for (o, w) in [
                    (0, (1. - f.x) * (1. - f.y)),
                    (1, f.x * (1. - f.y)),
                    (N, (1. - f.x) * f.y),
                    (N + 1, f.x * f.y),
                ] {
                    self.h[k + o] += change * w * unit;
                }
                speed = (speed * speed + (-fall) * 0.4).max(0.).sqrt().min(4.);
                water *= 0.97;
                p = q;
            }
        }
    }
}

/// Round line through points: distance, and the closest place.
pub(super) struct Way {
    points: Vec<Vec2>,
    pub half: f32,
}
impl Way {
    pub fn read(v: &str, width: f32) -> Res<Self> {
        let (list, width) = match v.rsplit_once(':') {
            Some((l, w)) => (l, crate::parse::number(w, "path width")?),
            None => (v, width),
        };
        let raw = list
            .split('/')
            .map(|p| crate::parse::split::<2>(p, "path").map(Vec2::from))
            .collect::<Res<Vec<_>>>()?;
        if !(2..=64).contains(&raw.len()) || !(1e-3..=1e4).contains(&width) {
            return Err("path=x,y/x,y/..:width needs 2..64 points".into());
        }
        let last = raw.len() as isize - 1;
        let mut points = vec![];
        for i in 0..last {
            let p = |k: isize| raw[(i + k).clamp(0, last) as usize];
            let (a, b, c, d) = (p(-1), p(0), p(1), p(2));
            for k in 0..10 {
                let t = k as f32 / 10.;
                let e = (2. * a - 5. * b + 4. * c - d) * t * t;
                let f = (3. * b - a - 3. * c + d) * t * t * t;
                points.push(0.5 * (2. * b + (c - a) * t + e + f));
            }
        }
        points.push(raw[last as usize]);
        Ok(Self {
            points,
            half: 0.5 * width,
        })
    }
    pub fn shifted(mut self, by: Vec2) -> Self {
        self.points.iter_mut().for_each(|p| *p += by);
        self
    }
    /// Around a map, against the clock.
    pub fn ring(lo: Vec2, hi: Vec2) -> Self {
        Self {
            points: vec![lo, vec2(hi.x, lo.y), hi, vec2(lo.x, hi.y), lo],
            half: 0.,
        }
    }
    pub fn long(&self) -> f32 {
        self.points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }
    /// The place after so many meters, and the way ahead.
    pub fn point(&self, mut run: f32) -> (Vec2, Vec2) {
        for w in self.points.windows(2) {
            let long = w[0].distance(w[1]);
            if run <= long && long > 0. {
                return (w[0].lerp(w[1], run / long), (w[1] - w[0]) / long);
            }
            run -= long;
        }
        let [.., a, b] = self.points[..] else {
            unreachable!()
        };
        let d = (b - a).normalize_or(Vec2::X);
        (b + d * run, d)
    }
    pub fn near(&self, p: Vec2) -> (f32, Vec2) {
        self.points
            .windows(2)
            .map(|w| {
                let e = w[1] - w[0];
                let t = ((p - w[0]).dot(e) / e.length_squared().max(1e-12)).clamp(0., 1.);
                let q = w[0] + e * t;
                (q.distance(p), q)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
    }
}

struct Theme {
    ground: [u32; 2],
    dirt: u32,
    rock: [u32; 2],
    shore: u32,
    /// Snow lies above this share of the height.
    snow: f32,
    /// Slope where rock shows.
    steep: f32,
}
fn theme(name: &str) -> Res<Theme> {
    let t = Theme {
        ground: [0x4f6d2a, 0x7b8a3a],
        dirt: 0x7a6040,
        rock: [0x7c756b, 0x57524c],
        shore: 0xc8b182,
        snow: 9.,
        steep: 0.62,
    };
    Ok(match name {
        "grass" => t,
        "desert" => Theme {
            ground: [0xd6ab6a, 0xc3935a],
            dirt: 0xb58450,
            rock: [0xb0633c, 0x8a4a2e],
            ..t
        },
        "snow" => Theme {
            ground: [0xe9eff5, 0xd5e0ec],
            dirt: 0xa9a59c,
            rock: [0x6a6e76, 0x474b53],
            shore: 0xb9c4cc,
            steep: 0.85,
            ..t
        },
        "rock" => Theme {
            ground: [0x7d776c, 0x68635a],
            dirt: 0x6b5f50,
            steep: 0.45,
            ..t
        },
        "moss" => Theme {
            ground: [0x3f5a22, 0x5d7330],
            dirt: 0x4d4030,
            rock: [0x5e625a, 0x41453f],
            steep: 0.8,
            ..t
        },
        _ => return Err("theme=grass|desert|snow|rock|moss".into()),
    })
}

fn shape(kind: &str, size: Vec2, high: f32, seed: u32, detail: usize) -> Vec<f32> {
    let wide = size.max_element();
    let mut dice = Dice::new(seed, 5);
    let move_ = vec3(dice.span(0., 90.), dice.span(0., 90.), 3.3);
    (0..N * N)
        .into_par_iter()
        .map(|i| {
            let u = vec2((i % N) as f32, (i / N) as f32) / (N - 1) as f32;
            let q = ((u - 0.5) * size / wide).extend(0.) + move_;
            let base = |k: f32, o: u32| fbm(q * k, o, seed);
            let ridge = |k: f32| {
                let (mut sum, mut gain, mut f, mut w) = (0., 0.55, k, 1.);
                for o in 0..6 {
                    let v = 1. - noise(q * f, seed ^ (o * 77 + 9)).abs() * 1.25;
                    let v = v * v * w;
                    w = (v * 1.8).clamp(0., 1.);
                    sum += v * gain;
                    gain *= 0.5;
                    f *= 2.07;
                }
                sum
            };
            let middle = (u - 0.5).length() * 2.;
            high * match kind {
                "hills" => 0.5 + 0.62 * base(3.2, 5) + 0.12 * base(9., 3),
                "mountains" => {
                    let low = smooth(-0.55, 0.45, base(1.9, 3) + 0.35 - 0.45 * middle);
                    (ridge(2.6) * low).max(0.02 * base(8., 3)) + 0.04 * base(12., 3)
                }
                "dunes" => {
                    // Stretch the windward side and compress the slip face.
                    // Broaden crests when the grid cannot sample a short slope.
                    let wind = ((u - 0.5) * size / wide).dot(vec2(0.94, 0.34));
                    let cycles = (detail as f32 / 10.).clamp(1.25, 2.65);
                    let phase = TAU * (wind * cycles + 0.29 * base(1.7, 2) + move_.x.fract());
                    let crest = 0.5 - 0.5 * (phase - 0.46 * (1. - phase.cos())).cos();
                    let ripple = (wind * TAU * 21. + 3. * base(5., 2)).sin()
                        * smooth(64., 140., detail as f32);
                    0.08 + crest * (0.68 + 0.36 * base(1.9, 2))
                        + 0.08 * base(2., 2)
                        + 0.006 * ripple
                }
                "island" => {
                    let round = middle + 0.22 * base(3., 3);
                    let land = 1. - smooth(0.42, 0.92, round);
                    land * (0.35 + 0.75 * (0.5 + 0.7 * base(3.4, 5)).max(0.))
                        - 0.22 * smooth(0.6, 1., round)
                }
                "canyon" => {
                    let river =
                        (q.y - move_.y + 0.17 * (q.x * 5.).sin() + 0.12 * base(2.4, 3)).abs();
                    let wall = smooth(0.035, 0.24, river + 0.05 * base(8., 3));
                    let steps = wall * 4.;
                    let step = (steps.floor() + smooth(0.25, 0.7, steps.fract())) / 4.;
                    0.25 * wall + 0.7 * step + 0.05 * base(6., 4)
                }
                _ => 0.5 + 0.5 * base(2.4, 4),
            }
        })
        .collect()
}

pub(super) fn run(s: &mut Scene, name: &str, kind: &str, rest: &[&str]) -> Res<()> {
    let (share, drops, usual) = match kind {
        "hills" => (0.12, 22_000, "grass"),
        "mountains" => (0.34, 60_000, "grass"),
        "dunes" => (0.05, 0, "desert"),
        "island" => (0.12, 26_000, "grass"),
        "canyon" => (0.16, 16_000, "desert"),
        "plain" => (0.012, 0, "grass"),
        _ => return Err("terrain ID hills|mountains|dunes|island|canyon|plain".into()),
    };
    let mut o = Options::parse(
        rest,
        &[
            "size", "height", "seed", "detail", "path", "flat", "water", "theme", "res", "at",
            "base", "edge", "pond", "slope",
        ],
    )?;
    let size = match o.take("size") {
        None => Vec2::splat(40.),
        Some(v) if v.contains(',') => Vec2::from(crate::parse::split::<2>(v, "size")?),
        Some(v) => Vec2::splat(crate::parse::number(v, "size")?),
    };
    if !(size.min_element() >= 0.1 && size.max_element() <= 1e4) {
        return Err("size is 0.1..10000 m".into());
    }
    let wide = size.max_element();
    let high = o.number("height", 1e-3, 5e3)?.unwrap_or(share * wide);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    // Low poly ground shows its faces.
    let usual_detail = if s.style == Some(style::Style::LowPoly) {
        40
    } else {
        96
    };
    let asked = o.count("detail", 8, 512)?;
    let detail = asked.unwrap_or(usual_detail);
    let o_res = o.count("res", 64, 4096)?;
    let theme_name = o.take("theme").unwrap_or(usual);
    let mut look = theme(theme_name)?;
    // Loose sand slides instead of showing rock.
    let sandy = kind == "dunes";
    if kind == "mountains" && look.snow > 1. {
        look.snow = 0.62;
    }
    let water = o.number("water", -1e4, 1e4)?;
    let mut pond = o
        .take("pond")
        .map(|v| pond::Pond::read(v, wide, seed))
        .transpose()?;
    if pond.is_some() && water.is_some() {
        return Err("choose water= or pond=".into());
    }
    let water = water.or((kind == "island" && pond.is_none()).then_some(0.03 * high));
    let detail = pond.as_ref().map_or(detail, |p| {
        detail.max((8. * wide / p.radius).ceil() as usize)
    });
    let place_at = at(&mut o)?;
    let below = o.take("base").map(Base::read).transpose()?;
    // How far the outline wanders in and out, as a share of the disc.
    let (round, wander) = match o.take("edge").unwrap_or("square") {
        "square" => (false, 0.),
        "round" => (true, 0.),
        "natural" => (true, 0.2),
        _ => return Err("edge=square|round|natural".into()),
    };
    let road = o.take("path");
    let path = road.map(|v| Way::read(v, 0.05 * wide)).transpose()?;
    let flats: Vec<[f32; 3]> = o
        .take("flat")
        .map(|v| {
            v.split('/')
                .map(|p| crate::parse::split::<3>(p, "flat"))
                .collect::<Res<_>>()
        })
        .transpose()?
        .unwrap_or_default();
    // A hillside: the ground climbs to the back.
    let climb = o
        .number("slope", -60., 60.)?
        .unwrap_or(0.)
        .to_radians()
        .tan();
    crate::operation::stage("terrain");
    let mut f = Field {
        h: shape(kind, size, high, seed, detail),
        size,
    };
    if drops > 0 {
        f.erode(drops, seed);
    }
    let flat_look = s.style.is_some_and(|s| {
        !matches!(
            s.surface(),
            crate::scene::dress::Finish::Full | crate::scene::dress::Finish::Painted(_)
        )
    });
    let low_poly = s.style == Some(style::Style::LowPoly);
    // At the size of a map one picture is a blur at the feet of a player.
    let map = !flat_look && !low_poly && !round && below.is_none() && wide >= MAP;
    if wide >= MAP {
        // Nobody likes to run over bumps, and steep places stay rough.
        f.calm(2.4);
    }
    let place_of = |i: usize| (vec2((i % N) as f32, (i / N) as f32) / (N - 1) as f32 - 0.5) * size;
    if climb != 0. {
        let low = -0.5 * size.y * climb.signum();
        for (i, h) in f.h.iter_mut().enumerate() {
            *h += (place_of(i).y - low) * climb;
        }
    }
    let share_of = |p: Vec2| (p / size + 0.5).clamp(Vec2::ZERO, Vec2::ONE);
    for [x, y, r] in &flats {
        let c = vec2(*x, *y);
        let level = f.at(share_of(c));
        for (i, h) in f.h.iter_mut().enumerate() {
            let k = 1. - smooth(*r, 1.6 * r, place_of(i).distance(c));
            *h += (level - *h) * k;
        }
    }
    if let Some(way) = &path {
        // Level across, gentle along.
        let old = Field {
            h: f.h.clone(),
            size,
        };
        let level = |q: Vec2| {
            let steps = 9;
            (0..steps)
                .map(|i| {
                    let a = i as f32 / steps as f32 * TAU;
                    old.at(share_of(q + vec2(a.cos(), a.sin()) * 1.5 * way.half))
                })
                .sum::<f32>()
                / steps as f32
        };
        f.h = (0..N * N)
            .into_par_iter()
            .map(|i| {
                let (d, q) = way.near(place_of(i));
                let k = 1. - smooth(0.9 * way.half, 2.4 * way.half, d);
                if k > 0. {
                    old.h[i] + (level(q) - 0.02 * way.half - old.h[i]) * k
                } else {
                    old.h[i]
                }
            })
            .collect();
    }
    if let Some(p) = &mut pond {
        if (p.center.abs() / size).max_element() >= 0.5 {
            return Err("pond center must be on the terrain".into());
        }
        // Average around the shore so a single ridge cannot raise the lake.
        let sum: f32 = (0..32)
            .map(|i| {
                let a = i as f32 * TAU / 32.;
                f.at(share_of(p.center + vec2(a.cos(), a.sin()) * p.radius))
            })
            .sum();
        p.level = (sum / 32.).min(f.at(share_of(p.center))) - 0.045 * p.radius;
        for (i, z) in f.h.iter_mut().enumerate() {
            *z = p.carve(place_of(i), *z);
        }
    }
    // Rock walls are carved and painted from all sides, not from above.
    let carved = !flat_look
        && !low_poly
        && !map
        && (below.is_some() || matches!(kind, "canyon" | "mountains" | "island"));
    let budget = (14 * detail * detail / 10).clamp(400, 19_900);
    let detail = if carved { detail.max(176) } else { detail };
    let res = o_res.unwrap_or(if carved { 2048 } else { 1024 });
    let mut b = Build::default();
    let [nx, ny] = {
        let k = size / wide * detail as f32;
        [k.x.round().max(4.) as usize, k.y.round().max(4.) as usize]
    };
    for j in 0..=ny {
        for i in 0..=nx {
            let mut u = vec2(i as f32 / nx as f32, j as f32 / ny as f32);
            if round {
                // The square drawn in to a disc, cells stay cells.
                let q = 2. * u - 1.;
                let k = (1. - 0.5 * vec2(q.y, q.x).powf(2.)).max(Vec2::ZERO);
                let d = q * vec2(k.x.sqrt(), k.y.sqrt());
                let far = d.length();
                // Bays and points, stronger toward the rim.
                let bay = fbm((d / far.max(1e-6)).extend(4.2) * 1.6, 3, seed ^ 71);
                let bay = (0.5 + bay).clamp(0., 1.) * wander * far * far;
                u = 0.5 + 0.5 * d * (1. - bay);
            }
            let g = f.slope(u);
            let p = (u - 0.5) * size;
            b.point(p.extend(f.at(u)), vec3(-g.x, -g.y, 1.), vec2(u.x, 1. - u.y));
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let k = (j * (nx + 1) + i) as u32;
            let w = nx as u32 + 1;
            // The shorter diagonal keeps ridges sharp.
            let z = |k: u32| b.0.positions[k as usize][2];
            let mut long = (z(k) - z(k + w + 1)).abs() < (z(k + 1) - z(k + w)).abs();
            // The corners of a disc are flat, so cut through them.
            if round && (i == 0 || i == nx - 1) && (j == 0 || j == ny - 1) {
                long = (i == 0) == (j == 0);
            }
            // A cell bent by the outline is cut so that it never folds over.
            if wander > 0. {
                let at = |k: u32| Vec3::from(b.0.positions[k as usize]).truncate();
                let turn = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
                let [p, q, r, s] = [k, k + 1, k + w + 1, k + w].map(at);
                let open = |long: bool| match long {
                    true => turn(p, q, r).min(turn(p, r, s)),
                    false => turn(p, q, s).min(turn(q, r, s)),
                };
                if open(long) <= 0. {
                    long = !long;
                }
            }
            if long {
                b.face(k, k + 1, k + w + 1);
                b.face(k, k + w + 1, k + w);
            } else {
                b.face(k, k + 1, k + w);
                b.face(k + 1, k + w + 1, k + w);
            }
        }
    }
    let rim: Vec<Vec3> = {
        let w = nx + 1;
        let edge = (0..nx)
            .chain((0..ny).map(|j| j * w + nx))
            .chain((1..=nx).rev().map(|i| ny * w + i))
            .chain((1..=ny).rev().map(|j| j * w));
        edge.map(|k| b.0.positions[k].into()).collect()
    };
    let (lo, hi) =
        f.h.iter()
            .fold((f32::MAX, f32::MIN), |a, h| (a.0.min(*h), a.1.max(*h)));
    let hex =
        |c: u32| Vec3::from([c >> 16, c >> 8, c].map(|c| crate::media::srgb_to_linear_u8(c as u8)));
    // The ground at a place, over rock that is painted here or given.
    let ground = |p: Vec2, z: f32, g: f32, given: Option<Vec3>| -> land::Cover {
        // Patterns keep their size in meters, but never finer than the map.
        let unit = (0.02 * wide).clamp(0.4, 8.).max(8. * wide / res as f32);
        let q = p.extend(1.7) / unit;
        let broad = fbm(q * 0.35, 3, seed ^ 3);
        // Every face shows one spot of the picture, so grain would be speckle.
        let fine = fbm(q * 3., 3, seed ^ 17) * if low_poly { 0.3 } else { 1. };
        let mut c = hex(look.ground[0]).lerp(hex(look.ground[1]), 0.5 + 0.9 * broad + 0.35 * fine);
        c *= 1. + 0.28 * fine;
        let mut h = 0.012 * unit * fine;
        let mut rough = 0.95;
        // Patches of bare soil.
        let mut soil = smooth(0.42, 0.6, broad + 0.35 * fine + 0.35 * g) * 0.75;
        if sandy && !low_poly {
            // Wind ripples, wiped out where the sand slides.
            let cycles = (res as f32 / 7.).min(46.);
            let phase = p.dot(vec2(0.94, 0.34)) / wide * cycles * TAU;
            let wave = (phase + 3.5 * broad + 0.44 * fine).sin() * (1. - smooth(0.48, 1.1, g));
            c *= 1. + 0.09 * wave;
            h += 0.019 * wide / cycles * wave;
            soil *= 0.3;
        }
        c = c.lerp(hex(look.dirt) * (1. + 0.3 * fine), soil);
        let stone = if sandy {
            0.
        } else {
            let k = g + 0.25 * fine + 0.12 * broad;
            smooth(look.steep, look.steep + 0.18, k)
        };
        if let Some(rock) = given {
            c = c.lerp(rock, stone);
            h *= 1. - stone;
        } else if stone > 0. {
            let tall = vec3(q.x, q.y, z / unit * 2.4);
            let k = cells(tall * 0.9 + 0.2 * fine, seed ^ 8);
            let crack = smooth(0., 0.12, k.edge);
            let band = fbm(vec3(0.3 * q.x, 0.3 * q.y, z / unit * 3.), 3, seed ^ 21);
            let r =
                hex(look.rock[1]).lerp(hex(look.rock[0]), 0.55 + 0.7 * band + 0.3 * (k.id - 0.5));
            c = c.lerp(r * (0.5 + 0.5 * crack) * (1. + 0.25 * fine), stone);
            h += (0.05 * unit * crack - h) * stone;
            rough -= 0.12 * stone;
        }
        let up = (z - lo) / (hi - lo).max(1e-6);
        let snow = smooth(look.snow, look.snow + 0.1, up + 0.1 * broad + 0.05 * fine)
            * (1. - smooth(0.8, 1.15, g));
        c = c.lerp(vec3(0.82, 0.87, 0.93), snow);
        rough -= 0.35 * snow;
        let mut buried = 0f32;
        if let Some(w) = water {
            let deep = (0.05 * high).max(0.02 * wide * 0.2);
            let wet = 1. - smooth(w + 0.4 * deep, w + 1.4 * deep, z + 0.3 * deep * fine);
            let wet = if given.is_some() {
                wet * (1. - 0.8 * stone)
            } else {
                wet
            };
            c = c.lerp(hex(look.shore) * (1. + 0.12 * fine), wet);
            buried = buried.max(wet);
            let damp = 1. - smooth(w, w + 0.4 * deep, z);
            c *= 1. - 0.45 * damp;
            rough -= 0.4 * damp;
        }
        if let Some(way) = &path {
            let d = way.near(p).0 + 0.35 * way.half * fine;
            let k = 1. - smooth(0.75 * way.half, 1.15 * way.half, d);
            let k = if given.is_some() { k * (1. - stone) } else { k };
            let track = (-((d / way.half - 0.45) / 0.16).powi(2)).exp();
            let soil = hex(look.dirt) * (1.12 + 0.3 * fine - 0.22 * track);
            c = c.lerp(soil, k);
            h += (0.02 * unit * (fine - track) - h) * k;
        }
        if let Some(pit) = &pond {
            let wet = pit.wet(p, broad + fine * 0.6);
            c = c.lerp(
                hex(look.dirt).lerp(vec3(0.15, 0.245, 0.047), 0.57 + 0.23 * broad)
                    * (0.78 + 0.38 * fine),
                wet * 0.85,
            );
            rough -= 0.37 * wet;
            if sandy {
                // An oasis: grass as far as the ground water reaches.
                let green = pit.bank(p, 0.8 * broad + 0.5 * fine);
                let grass = hex(0x4f7a2c).lerp(hex(0x8f9a48), 0.45 + 0.8 * broad + 0.5 * fine);
                c = c.lerp(grass * (1. + 0.3 * fine), 0.92 * green);
            }
        }
        // What lies on the rock hides it.
        let bare = stone * (1. - snow) * (1. - buried);
        land::Cover {
            color: c.max(Vec3::ZERO),
            height: h,
            rough,
            stone: bare,
        }
    };
    let texel = |x: usize, y: usize| {
        let u = vec2(x as f32 + 0.5, res as f32 - y as f32 - 0.5) / res as f32;
        let c = ground((u - 0.5) * size, f.at(u), f.slope(u).length(), None);
        (c.color, c.height, c.rough)
    };
    let soil = Soil {
        turf: if water.is_some_and(|w| rim.iter().all(|p| p.z < w)) {
            hex(look.shore) * 0.7
        } else {
            hex(look.ground[0]).lerp(hex(look.ground[1]), 0.4)
        },
        dirt: hex(look.dirt) * 0.8,
        rock: look.rock.map(hex),
    };
    let mut count = b.faces();
    let mut fine = wide / res as f32;
    let mut more = String::new();
    if carved {
        let slab = Base {
            depth: 0.06 * wide,
            hanging: false,
        };
        let block = below.as_ref().unwrap_or(&slab);
        let under = base::build(block, &rim, false, wander > 0., seed, lo)?;
        let desert = theme_name == "desert";
        let tall = hi - lo + block.depth * if block.hanging { 0.6 } else { 0.3 };
        let layer = (tall / 7.5).clamp(0.012 * wide, 0.08 * wide);
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::hash::DefaultHasher::new();
            (kind, rest).hash(&mut h);
            h.finish()
        };
        let plan = land::Land {
            size,
            top: &|p| f.at(share_of(p)),
            cover: &|p, z, g, rock| ground(p, z, g, Some(rock)),
            layer,
            depth: layer
                * match (desert, kind) {
                    (true, _) => 0.95,
                    (_, "mountains") => 0.32,
                    _ => 0.7,
                },
            outside: match block.hanging {
                true => 1.,
                false if water.is_some() || pond.is_some() => 0.05,
                false => 0.5,
            },
            look: if desert { "strata" } else { "raw-rock" },
            rock: soil.rock[0],
            soil,
            earth: match (desert || theme_name == "rock", block.hanging) {
                (true, _) => 0.,
                (_, true) => 0.16 * block.depth,
                _ => 0.5 * block.depth,
            },
            block: below.is_some(),
            tris: budget,
            res,
            seed,
            key,
        };
        count = land::build(s, name, &*b.finish()?, &under, &plan)?;
        let o = Arc::make_mut(&mut s.objects).get_mut(name);
        o.ok_or("land is gone")?.position = place_at;
        if below.is_some() {
            more = ", one piece with its block".into();
        }
    } else if map {
        // Cells of a good step, so that paths keep their shape.
        let cell = match asked {
            Some(n) => wide / n as f32,
            None => (wide / 100.).clamp(1.5, 2.).max(wide / 256.),
        };
        // Meters inside the ring that ground water keeps green.
        let green = |pit: &pond::Pond, p: Vec2| -> f32 {
            let wild = fbm(p.extend(7.3) / 9., 3, seed ^ 23);
            (1.66 + 0.3 * wild - pit.distance(p)) * pit.radius
        };
        let kind_at = |p: Vec2| -> u8 {
            let u = share_of(p);
            let (z, g) = (f.at(u), f.slope(u).length());
            let broad = fbm(p.extend(1.7) / 14., 3, seed ^ 3);
            let loose = fbm(p.extend(5.1) / 5., 2, seed ^ 17);
            if path.as_ref().is_some_and(|w| w.near(p).0 < w.half) {
                return ground::PATH;
            }
            if let Some(pit) = &pond {
                if pit.distance(p) < if sandy { 1.03 } else { 1.16 } {
                    return ground::MUD;
                }
                if sandy && green(pit, p) > 0. {
                    return ground::GREEN;
                }
            }
            if water.is_some_and(|w| z < w + 0.03 * high.min(40.) * (1. + broad)) {
                return ground::SHORE;
            }
            let up = (z - lo) / (hi - lo).max(1e-6);
            if !sandy && g + 0.2 * loose > look.steep + 0.09 {
                return ground::ROCK;
            }
            if up + 0.1 * broad > look.snow + 0.05 {
                return ground::SNOW;
            }
            // Loose drifts of the second ground, no blots.
            let grit = noise(p.extend(2.9) * 1.7, seed ^ 5);
            u8::from(broad + 0.6 * loose + 0.8 * grit > 0.12)
        };
        let line = |p: Vec2| -> f32 {
            let way = path.as_ref().map(|w| w.half - w.near(p).0);
            let banks = pond.as_ref().map(|pit| {
                let d = pit.distance(p);
                let rim = if sandy { 1.03 } else { 1.16 };
                let shore = (rim - d) * pit.radius;
                if sandy && d > 1.3 {
                    green(pit, p)
                } else {
                    shore
                }
            });
            [way, banks]
                .into_iter()
                .flatten()
                .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                .unwrap_or(f32::MIN)
        };
        let paint = |recipe, color| ground::Paint { recipe, color };
        let [first, second] = match theme_name {
            "desert" => ["sand", "dirt"],
            "snow" => ["snow", "snow"],
            "rock" => ["rock", "dirt"],
            "moss" => ["grass", "dirt"],
            _ => ["grass", "grass"],
        };
        let made = ground::build(&ground::Plan {
            size,
            cell,
            top: &|u| f.at(u),
            slope: &|u| f.slope(u),
            kind: &kind_at,
            line: &line,
            paint: [
                paint(first, hex(look.ground[0])),
                paint(second, hex(look.ground[0]).lerp(hex(look.ground[1]), 0.55)),
                paint("dirt", hex(look.dirt)),
                paint("dirt", hex(look.dirt) * 0.45),
                paint("sand", hex(look.shore)),
                paint("rock", hex(look.rock[0])),
                paint("snow", vec3(0.82, 0.87, 0.93)),
                paint("grass", hex(0x5f8430)),
            ],
            res: o_res.unwrap_or(2048).min(2048),
            keep: match s.style.map(|s| s.surface()) {
                Some(crate::scene::dress::Finish::Painted(keep)) => keep,
                _ => 1.,
            },
            seed,
        })?;
        count = made.build.faces();
        fine = made.fine;
        let mat = s.alloc_generated("terrain", made.mat)?;
        place(s, name, made.build.finish()?, mat, place_at)?;
    } else {
        let mut mat = picture(res, wide, texel);
        if flat_look && (low_poly || !sandy) {
            mat.maps = Default::default();
            mat.roughness = 0.95;
        }
        if low_poly {
            b.facet();
        }
        let mat = s.alloc_generated("terrain", mat)?;
        place(s, name, b.finish()?, mat, place_at)?;
    }
    if let Some(below) = below.as_ref().filter(|_| !carved) {
        let mesh = base::build(below, &rim, low_poly, wander > 0., seed, lo)?;
        count += mesh.indices.len() / 3;
        let mut mat = base::paint(below, &rim, &soil, (res / 2).max(256), seed, low_poly);
        if flat_look {
            mat.maps = Default::default();
            mat.roughness = 0.95;
        }
        let mat = s.alloc_generated("soil", mat)?;
        place(s, &format!("{name}.base"), mesh, mat, place_at)?;
        more = format!(", {name}.base below it");
    }
    if let (Some(road), Some(way)) = (road, &path) {
        let points = road.rsplit_once(':').map_or(road, |r| r.0);
        intake::way(s, name, &format!("{points}:{}", 2. * way.half));
    }
    if let Some(w) = water {
        let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
            .map(|(x, y)| vec3(x * size.x, y * size.y, w));
        let plain = !round && below.is_none();
        let mesh = base::water(if plain { &corners } else { &rim }, w, below.is_some())?;
        count += mesh.indices.len() / 3;
        let mat = s.alloc_generated(
            "water",
            Material {
                color: [0.02, 0.13, 0.17],
                roughness: 0.06,
                finish: Some(Arc::new(crate::Finish {
                    alpha: crate::Alpha::Blend,
                    opacity: 0.8,
                    ..Default::default()
                })),
                ..Default::default()
            },
        )?;
        place(s, &format!("{name}.water"), mesh, mat, place_at)?;
    }
    if let Some(pit) = &pond {
        let (mesh, mat) = pit.water(&rim, res, seed)?;
        count += mesh.indices.len() / 3;
        let mat = s.alloc_generated("pond", mat)?;
        place(s, &format!("{name}.water"), mesh, mat, place_at)?;
        more += &format!(", pond {name}.water at z={:.3}", place_at.z + pit.level);
    }
    s.texture_budget()?;
    say(format!(
        "terrain {name}: {kind} {:.1} x {:.1} m, height {:.2}..{:.2}, {count} triangles, {:.1} cm per pixel{}{more}",
        size.x,
        size.y,
        lo + place_at.z,
        hi + place_at.z,
        100. * fine,
        if water.is_some() {
            format!(", water is {name}.water")
        } else {
            String::new()
        }
    ));
    Ok(())
}
