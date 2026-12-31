//! `shader`: color, gloss and relief worked out by formula for every texel,
//! the way a node graph or a fragment shader does it.
use super::area::{Area, along};
use super::canvas::Spot;
use super::formula::{self, INPUTS, LANES, Lane, Pass, WIDTH, input};
use super::*;
use glam::Quat;

const OPTIONS: [&str; 9] = [
    "at", "radius", "path", "ring", "side", "mirror", "flow", "res", "seed",
];
/// Upright box of a part and the turn into it.
struct Own<'a> {
    turn: Quat,
    mid: Vec3,
    half: Vec3,
    id: f32,
    bend: Option<grain::Bend>,
    /// The limbs under a carved skin and the way into its own space.
    skin: Option<(&'a grain::Grains, glam::Mat4)>,
}
/// Whether this is an option. The same word can name a step of the formula.
fn option(token: &str, all: &[&str]) -> bool {
    let Some((name, v)) = token.split_once('=') else {
        return false;
    };
    let plain = |v: &str| v.split(['/', ',']).all(|n| n.parse::<f32>().is_ok());
    let fits = match name {
        "at" | "path" => v.contains(',') && plain(v),
        "radius" | "res" | "seed" => v.parse::<f32>().is_ok(),
        "ring" => v
            .split_once(':')
            .is_some_and(|(k, v)| k.len() == 1 && plain(v)),
        "side" => v.chars().all(|c| c.is_ascii_lowercase()) && v.len() > 2,
        "mirror" => matches!(v, "x" | "y" | "z"),
        "flow" => matches!(v, "x" | "y" | "z" | "down") || v.contains(',') && plain(v),
        _ => false,
    };
    let word = |c: char| !c.is_ascii_alphanumeric() && c != '_';
    let named = |t: &&str| t.split(word).any(|w| w == name) && **t != *token;
    // Flow is given and set by the same word.
    fits && (name == "flow" || !all.iter().any(named))
}
pub(super) fn display(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        12.92 * c.max(0.)
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    }
}
fn light(c: f32) -> f32 {
    if c <= 0.040_45 {
        c.max(0.) / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(super) fn run(s: &mut Scene, selector: &str, rest: &[&str]) -> Res<String> {
    let flat = s.style.is_some_and(|s| {
        !matches!(
            s.painted(),
            crate::scene::dress::Finish::Full | crate::scene::dress::Finish::Painted(_)
        )
    });
    if flat {
        return Err(
            "this style uses flat colors or pixels. Use mat or dress instead of shader".into(),
        );
    }
    let (options, text): (Vec<&str>, Vec<&str>) = rest.iter().partition(|t| option(t, rest));
    let text = text.join(" ");
    let mut o = crate::parse::Options::parse(&options, &OPTIONS)?;
    let res = o.count("res", 64, 4096)?;
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let mut seen = Seen::default();
    let told = canvas::book(s, selector, res, |s, canvas| {
        page(s, canvas, selector, o.clone(), &text, seed, &mut seen)
    })?;
    if told.is_empty() {
        return Err(format!(
            "the shader touches nothing of {selector:.40}, check at= radius= side="
        ));
    }
    let mut out = format!("shader {selector:.40}, {told}");
    if seen.lo < f32::INFINITY {
        out += &format!(", height {:.2}..{:.2} mm", seen.lo * 1e3, seen.hi * 1e3);
        if seen.steep * 5 > seen.all {
            out += ". The relief is too steep on much of it: lower height or widen the pattern";
        }
    }
    Ok(out)
}
/// Heights by formula at places of a surface that is about to be carved: each
/// place with its normal, `cell` the finest thing that can show there.
pub(in crate::scene) fn heights(
    text: &str,
    seed: u32,
    places: &[(Vec3, Vec3)],
    grains: &grain::Grains,
    cell: f32,
) -> Res<Vec<f32>> {
    let (lo, hi) = places
        .iter()
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.0), hi.max(p.0))
        });
    let size = (hi - lo).max(Vec3::splat(1e-6));
    let extent = size.max_element();
    let none = |list: &str| Err(format!("on({list}) has no use in carve"));
    let program = formula::compile(
        text,
        seed,
        [looks::chip(extent, cell).0, cell, extent],
        vec![size.max_position()],
        &none,
    )?;
    let fits = ["p", "q", "o", "w", "n", "id", "grain", "height"];
    let odd = INPUTS
        .iter()
        .find(|i| program.uses(i.0) && !fits.contains(&i.0));
    if let Some(i) = odd {
        return Err(format!("carve knows {}, not {}", fits.join(" "), i.0));
    }
    let out = program.given("height").ok_or("carve needs height=")?.at[0] as usize;
    let mid = (lo + hi) * 0.5;
    let along = program.uses("grain");
    let run = |r: &mut Vec<Lane>, some: &[(Vec3, Vec3)], next: bool| {
        let mut share = [0f32; LANES];
        for (i, (p, n)) in some.iter().enumerate() {
            let mut put = |name: &str, v: Vec3| {
                let at = input(name);
                (0..3).for_each(|k| r[at + k][i] = v[k]);
            };
            put("p", *p);
            put("q", (*p - lo) / size);
            put("o", *p - mid);
            put("w", (*p - lo) / size);
            put("n", *n);
            if along {
                let (a, b, k) = grains.at(*p, 0.06 * extent);
                put("grain", if next { b } else { a });
                share[i] = k;
            }
            r[input("id")][i] = 0.37;
        }
        program.run(r, &[0; LANES], Pass::First);
        (r[out], share)
    };
    let done: Vec<f32> = places
        .par_chunks(LANES)
        .map_init(
            || vec![[0f32; LANES]; program.registers.max(WIDTH)],
            |r, some| {
                let (mut h, share) = run(r, some, false);
                if share.iter().any(|k| *k > 0.) {
                    let (other, _) = run(r, some, true);
                    for i in 0..some.len() {
                        h[i] += (other[i] - h[i]) * share[i];
                    }
                }
                h[..some.len()].to_vec()
            },
        )
        .flatten_iter()
        .map(|h| if h.is_finite() { h } else { 0. })
        .collect();
    Ok(done)
}
/// What several places in one texel add up to.
#[derive(Clone, Copy, Default)]
struct Mean {
    share: f32,
    height: f32,
    color: Vec3,
    glow: Vec3,
    rough: f32,
    metal: f32,
}
/// Lowest and highest relief, texels too steep to show it and all of them.
pub(super) struct Seen {
    lo: f32,
    hi: f32,
    steep: usize,
    all: usize,
}
impl Default for Seen {
    fn default() -> Self {
        Self {
            lo: f32::INFINITY,
            hi: f32::NEG_INFINITY,
            steep: 0,
            all: 0,
        }
    }
}
fn page(
    s: &mut Scene,
    mut canvas: Canvas,
    selector: &str,
    mut o: crate::parse::Options,
    text: &str,
    seed: u32,
    told: &mut Seen,
) -> Res<Option<canvas::Told>> {
    let area = Area::read(&mut o, &canvas)?;
    if !paint(s, &mut canvas, selector, &area, text, seed, told)? {
        return Ok(None);
    }
    canvas.store(s, "shader").map(Some)
}
/// The formula on every texel of a picture, or false when it touched none.
pub(super) fn paint(
    s: &Scene,
    canvas: &mut Canvas,
    selector: &str,
    area: &Area,
    text: &str,
    seed: u32,
    told: &mut Seen,
) -> Res<bool> {
    let names: Vec<String> = canvas.parts().iter().map(|p| p.0.clone()).collect();
    let copies = canvas.followers();
    let on = |list: &str| -> Res<Arc<[f32]>> {
        let ids = s.select(list).map_err(|e| format!("on({list}): {e}"))?;
        let mark = |id: &String| {
            ids.contains(id)
                || copies
                    .iter()
                    .any(|(copy, of)| of == id && ids.contains(copy))
        };
        let hit: Vec<f32> = names.iter().map(|id| f32::from(mark(id))).collect();
        // It may be on another picture.
        let all = s.select(selector)?;
        if hit.iter().all(|h| *h == 0.) && !ids.iter().any(|id| all.contains(id)) {
            return Err(format!("on({list}) names no part of {selector}"));
        }
        Ok(hit.into())
    };
    let (lo, hi) = canvas.bounds();
    let size = (hi - lo).max(Vec3::splat(1e-6));
    let extent = size.max_element();
    let (chip, rim) = looks::chip(extent, canvas.texel);
    let program = {
        let long = |d: &Draw| {
            let (a, b) = d.mesh.bounds(None).unwrap_or_default();
            let (size, turn, _) = d.matrix.to_scale_rotation_translation();
            let mut most = Vec3::ZERO;
            most[((b - a) * size.abs()).max_position()] = 1.;
            (turn * most).abs().max_position()
        };
        let long = canvas.parts().iter().map(|p| long(&p.1)).collect();
        formula::compile(text, seed, [chip, canvas.texel, extent], long, &on)?
    };
    let needs = |n: &str| program.uses(n);
    if (needs("line") || needs("along")) && area.path.is_empty() && area.ring.is_none() {
        return Err("line and along need path=x,y,z/x,y,z/.. or ring=z:HEIGHT".into());
    }
    let corners = ["cavity", "edge"].map(needs);
    let shape = if corners != [false; 2] {
        looks::shape(canvas, rim, 0.09 * extent, corners)?
    } else {
        vec![]
    };
    let own: Vec<Own> = canvas
        .parts()
        .iter()
        .map(|(id, d)| {
            let (sc, turn, _) = d.matrix.to_scale_rotation_translation();
            let (a, b) = d.mesh.bounds(None).unwrap_or_default();
            let name = id.bytes().fold(seed, |h, b| {
                crate::parse::mix32(h.wrapping_mul(31) ^ u32::from(b))
            });
            let mid = d.matrix.transform_point3((a + b) * 0.5);
            let skin = s.grains(id);
            Own {
                skin: skin.map(|g| (g, d.matrix.inverse())),
                bend: ((program.uses("grain") || program.uses("side")) && skin.is_none())
                    .then(|| grain::Bend::new(d, turn.inverse(), mid)),
                turn: turn.inverse(),
                mid,
                half: ((b - a) * 0.5 * sc.abs()).max(Vec3::splat(1e-6)),
                id: noise::unit(name),
            }
        })
        .collect();
    crate::operation::stage("shader");
    let step = 0.6 * canvas.texel;
    let outs = ["color", "glow", "rough", "metal", "height", "mask"].map(|n| program.given(n));
    let [color, glow, rough, metal, height, mask] = outs;
    let used: Vec<(&str, usize, usize)> = INPUTS
        .iter()
        .filter(|i| program.uses(i.0))
        .map(|i| (i.0, input(i.0), i.1 as usize))
        .collect();
    // Where the texels lie, moved a little along the surface for the slope.
    let place =
        |r: &mut [Lane], spots: &[Spot], base: usize, by: &dyn Fn(&Spot) -> Vec3, all: bool| {
            for (i, t) in spots.iter().enumerate() {
                let p = t.p + by(t);
                let me = &own[t.item as usize];
                let local = me.turn * (p - me.mid);
                for &(name, at, width) in &used {
                    let v = match name {
                        "p" => p,
                        "q" => (p - lo) / size,
                        "o" => local,
                        "grain" => match (&me.skin, &me.bend) {
                            (Some((g, back)), _) => g.at(back.transform_point3(p), 0.).0,
                            (_, Some(b)) => b.grain(local),
                            _ => local,
                        },
                        "w" => local / me.half * 0.5 + 0.5,
                        "uv" => {
                            // Across and up as seen from outside.
                            let n = me.turn * t.n;
                            let a = n.abs();
                            if a.z > a.x && a.z > a.y {
                                vec3(local.x, local.y * n.z.signum(), 0.)
                            } else if a.y >= a.x {
                                vec3(-local.x * n.y.signum(), local.z, 0.)
                            } else {
                                vec3(local.y * n.x.signum(), local.z, 0.)
                            }
                        }
                        "line" | "along" => {
                            let l = area.line(p, t.n, f32::INFINITY).unwrap_or([1e9, 0., 0.]);
                            Vec3::splat(if name == "line" { l[0] } else { l[1] })
                        }
                        _ if !all => continue,
                        "n" => t.n,
                        "side" => {
                            let n = me.turn * t.n;
                            me.bend.as_ref().map_or(n, |b| b.side(n))
                        }
                        "flow" => along(area.flow, t.n),
                        "color" => t.color.map(display),
                        "glow" => t.glow.map(display),
                        "rough" => Vec3::splat(t.rough),
                        "metal" => Vec3::splat(t.metal),
                        "id" => Vec3::splat(me.id),
                        "cavity" => Vec3::splat(shape[base + i][0]),
                        "edge" => Vec3::splat(shape[base + i][1]),
                        _ => Vec3::ZERO,
                    };
                    (0..width).for_each(|k| r[at + k][i] = v[k]);
                }
            }
        };
    let token = crate::operation::token();
    let around = |t: &Spot| {
        let u = t.n.any_orthonormal_vector();
        (u, t.n.cross(u))
    };
    const CHUNK: usize = 16 * LANES;
    // The relief comes from the heights of neighbours in the picture, which
    // costs nothing more. A texel without any looks around by itself.
    let slopes = |r: &mut [Lane], spots: &[Spot], h: formula::Value| {
        let mut items = [0u16; LANES];
        items.iter_mut().zip(spots).for_each(|(i, t)| *i = t.item);
        let mut grad = [Vec3::ZERO; LANES];
        place(r, spots, 0, &|_| Vec3::ZERO, true);
        // Differences both ways keep round shapes round.
        for (side, sign) in [(0, 1.), (0, -1.), (1, 1.), (1, -1.)] {
            let way = |t: &Spot| {
                let (u, v) = around(t);
                if side == 0 { u } else { v }
            };
            place(r, spots, 0, &|t| way(t) * (sign * step), false);
            program.run(r, &items, Pass::Relief);
            for (i, t) in spots.iter().enumerate() {
                let h = r[h.at[0] as usize][i] * sign / (2. * step);
                grad[i] += way(t) * if h.is_finite() { h } else { 0. };
            }
        }
        grad
    };
    // Places inside a texel, no two in one row or column.
    let inside: &[(f32, f32)] = if canvas.spots.len() > 8 << 20 {
        &[(0., 0.)]
    } else {
        &[
            (-0.125, -0.375),
            (0.375, -0.125),
            (0.125, 0.375),
            (-0.375, 0.125),
        ]
    };
    let canvas_texel = canvas.texel;
    // How much of the formula shows at each texel, and its height.
    let done: Vec<(f32, f32)> = canvas
        .spots
        .par_chunks_mut(CHUNK)
        .enumerate()
        .map_init(
            || vec![[0f32; LANES]; program.registers.max(WIDTH)],
            |r, (c, chunk)| {
                let mut told = Vec::with_capacity(chunk.len());
                if token.cancelled() {
                    return told;
                }
                for (k, spots) in chunk.chunks_mut(LANES).enumerate() {
                    let base = c * CHUNK + k * LANES;
                    let mut items = [0u16; LANES];
                    items.iter_mut().zip(&*spots).for_each(|(i, t)| *i = t.item);
                    // A pattern finer than a texel turns into its mean, and
                    // the edge of a mask into a clean line.
                    let mut sum = [Mean::default(); LANES];
                    for (n, by) in inside.iter().enumerate() {
                        let shift = |t: &Spot| {
                            let (u, v) = around(t);
                            (u * by.0 + v * by.1) * canvas_texel
                        };
                        place(r, spots, base, &shift, n == 0);
                        program.run(r, &items, if n == 0 { Pass::First } else { Pass::Again });
                        for (i, (m, t)) in sum.iter_mut().zip(&*spots).enumerate() {
                            let get =
                                |v: formula::Value| Vec3::from(v.at.map(|a| r[a as usize][i]));
                            let k = area.share(t) * mask.map_or(1., |m| get(m).x.clamp(0., 1.));
                            let k = if k > 0. { k } else { 0. };
                            m.share += k;
                            let h = height.map_or(0., |h| get(h).x);
                            m.height += if h.is_finite() { h } else { 0. };
                            let tone = |v: Option<formula::Value>, was: Vec3| {
                                (v.map(get).filter(|c| c.is_finite()))
                                    .map_or(was, |c| c.map(light).min(Vec3::ONE))
                            };
                            let plain = |v: Option<formula::Value>, was: f32, lo: f32| {
                                (v.map(|v| get(v).x).filter(|v| v.is_finite()))
                                    .map_or(was, |v| v.clamp(lo, 1.))
                            };
                            m.color += k * tone(color, t.color);
                            m.glow += k * tone(glow, t.glow);
                            m.rough += k * plain(rough, t.rough, 0.02);
                            m.metal += k * plain(metal, t.metal, 0.);
                        }
                    }
                    for (t, m) in spots.iter_mut().zip(&sum) {
                        let k = m.share / inside.len() as f32;
                        told.push((k, m.height / inside.len() as f32));
                        if k == 0. {
                            continue;
                        }
                        t.color = t.color.lerp(m.color / m.share, k);
                        t.glow = t.glow.lerp(m.glow / m.share, k);
                        t.rough += (m.rough / m.share - t.rough) * k;
                        t.metal += (m.metal / m.share - t.metal) * k;
                    }
                }
                told
            },
        )
        .flatten_iter()
        .collect();
    token.check()?;
    if let Some(value) = height {
        let slope = canvas.slope(&done.iter().map(|d| d.1).collect::<Vec<_>>());
        let alone: Vec<usize> = (0..done.len())
            .filter(|&i| slope[i].is_none() && done[i].0 > 0.)
            .collect();
        let own: Vec<Vec3> = alone
            .par_chunks(LANES)
            .map_init(
                || vec![[0f32; LANES]; program.registers.max(WIDTH)],
                |r, ids| {
                    let mut some: Vec<Spot> =
                        ids.iter().map(|&i| canvas.spots[i].clone()).collect();
                    let n = some.len();
                    some.resize(n, some[0].clone());
                    slopes(r, &some, value)[..n].to_vec()
                },
            )
            .flatten_iter()
            .collect();
        let mut slope: Vec<Vec3> = slope.into_iter().map(Option::unwrap_or_default).collect();
        alone.iter().zip(own).for_each(|(&i, g)| slope[i] = g);
        for ((t, g), (k, h)) in canvas.spots.iter_mut().zip(slope).zip(&done) {
            if *k == 0. {
                continue;
            }
            told.lo = told.lo.min(*h);
            told.hi = told.hi.max(*h);
            told.steep += usize::from(g.length_squared() > 4.);
            let g = g.clamp_length_max(2.5) * *k;
            if g != Vec3::ZERO {
                t.bump = (t.bump - g).normalize_or(t.bump);
            }
        }
    }
    told.all += canvas.spots.len();
    Ok(done.iter().any(|d| d.0 > 0.))
}
