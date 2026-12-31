//! Whole looks in one command: a base surface, what shows through where hands
//! and weather wore it off, and what collected in the seams and on top.
use super::area::{self, Area};
use super::canvas::Spot;
use super::noise::{Cells, fbm, noise, scratched, smooth, worn};
use super::*;
use crate::{rays::Tree, scene::dress};
use glam::{IVec3, ivec3};

#[derive(Clone, Copy)]
struct Look {
    name: &'static str,
    /// Dress recipe of the surface and of what lies under it.
    base: &'static str,
    under: &'static str,
    /// Usual color, 0 for the one of the recipe.
    tint: u32,
    wear: f32,
    chips: f32,
    rust: f32,
    grime: f32,
    dust: f32,
    moss: f32,
    snow: f32,
    drips: f32,
    fade: f32,
    /// Clear varnish on top, 1 is a piano.
    gloss: f32,
    /// Sculpted detail that belongs to it, as an `etch` command.
    etch: &'static str,
}
const NONE: Look = Look {
    name: "keep",
    base: "",
    under: "",
    tint: 0,
    wear: 0.,
    chips: 0.,
    rust: 0.,
    grime: 0.,
    dust: 0.,
    moss: 0.,
    snow: 0.,
    drips: 0.,
    fade: 0.,
    gloss: 0.,
    etch: "",
};
const fn look(
    name: &'static str,
    base: &'static str,
    under: &'static str,
    wear: f32,
    chips: f32,
) -> Look {
    Look {
        name,
        base,
        under,
        wear,
        chips,
        grime: 0.35,
        fade: 0.3,
        ..NONE
    }
}
#[rustfmt::skip]
const LOOKS: &[Look] = &[
    Look { wear: 0.5, grime: 0.4, fade: 0.3, ..NONE },
    Look { rust: 0.4, drips: 0.35, dust: 0.1, ..look("worn-paint", "paint", "steel", 0.55, 0.4) },
    Look { grime: 0.2, fade: 0.15, ..look("clean-paint", "paint", "steel", 0.12, 0.) },
    Look { gloss: 1., grime: 0.12, fade: 0., ..look("enamel", "paint", "steel", 0.06, 0.) },
    Look { rust: 0.8, drips: 0.5, ..look("rusty-metal", "iron", "steel", 0.25, 0.) },
    Look { tint: 0x979a9b, grime: 0.35, etch: "scratches", ..look("battle-steel", "steel", "steel", 0.4, 0.) },
    Look { tint: 0x404044, grime: 0.4, ..look("dark-iron", "iron", "steel", 0.4, 0.) },
    Look { tint: 0xb07b3f, rust: 0.2, grime: 0.55, ..look("bronze", "steel", "steel", 0.5, 0.) },
    Look { tint: 0xdfa844, grime: 0.35, fade: 0.1, ..look("gold", "steel", "steel", 0.4, 0.) },
    Look { tint: 0x9a6b3f, grime: 0.35, dust: 0.1, fade: 0.1, ..look("planks", "planks", "", 0.3, 0.) },
    Look { tint: 0x6b4528, grime: 0.3, ..look("fine-wood", "oak", "", 0., 0.) },
    Look { gloss: 0.75, tint: 0x7f3a1e, grime: 0.15, fade: 0.05, ..look("veneer", "oak", "", 0., 0.) },
    Look { tint: 0x8a7763, grime: 0.55, fade: 0.3, ..look("old-wood", "oak", "", 0., 0.) },
    Look { tint: 0x4f8a72, grime: 0.4, fade: 0.4, ..look("painted-wood", "paint", "oak", 0.5, 0.55) },
    Look { tint: 0x7a766e, grime: 0.3, dust: 0.1, fade: 0.3, ..look("raw-rock", "rock", "", 0.3, 0.) },
    Look { tint: 0x8a877d, grime: 0.35, moss: 0.55, fade: 0.3, ..look("mossy-stone", "rock", "", 0., 0.) },
    Look { tint: 0xa69d8e, grime: 0.35, dust: 0.1, fade: 0.3, ..look("old-stone", "rock", "", 0.4, 0.) },
    Look { tint: 0x6a4e34, grime: 0.15, fade: 0., ..look("bark", "rock", "", 0., 0.) },
    Look { tint: 0xa8512e, grime: 0.15, fade: 0., ..look("strata", "rock", "", 0., 0.) },
    Look { tint: 0x7a6a5c, grime: 0.15, fade: 0., ..look("hide", "leather", "", 0., 0.) },
    Look { tint: 0xc9bfa8, grime: 0.3, fade: 0.2, ..look("plaster", "rock", "", 0.3, 0.) },
    Look { tint: 0xd8c49a, grime: 0.15, fade: 0., ..look("parchment", "fabric", "", 0.35, 0.) },
    Look { tint: 0x9c4a34, grime: 0.3, dust: 0.1, fade: 0.2, ..look("brickwork", "brick", "", 0.2, 0.) },
    Look { tint: 0xe4e1dc, grime: 0.2, fade: 0., ..look("marble", "marble", "", 0.2, 0.) },
    Look { tint: 0x8f8f8b, grime: 0.3, dust: 0.1, fade: 0.2, ..look("concrete", "concrete", "", 0.2, 0.) },
    Look { tint: 0xb5603c, grime: 0.25, fade: 0.1, ..look("terracotta", "rock", "", 0.3, 0.) },
    Look { tint: 0x2f7f78, grime: 0.12, fade: 0., ..look("ceramic", "marble", "", 0.3, 0.) },
    Look { tint: 0xd2b78a, grime: 0.1, fade: 0., ..look("sand", "rock", "", 0., 0.) },
    Look { tint: 0x4f3a29, grime: 0.15, fade: 0., ..look("soil", "rock", "", 0., 0.) },
    Look { tint: 0xd9a184, grime: 0.08, fade: 0., ..look("skin", "leather", "", 0., 0.) },
    Look { tint: 0xa8693f, grime: 0.3, fade: 0., ..look("verdigris", "steel", "", 0.4, 0.) },
    Look { tint: 0x6b4528, grime: 0.3, fade: 0.2, ..look("leather", "leather", "leather", 0.45, 0.) },
    Look { tint: 0x8a8272, grime: 0.25, fade: 0.15, ..look("cloth", "fabric", "", 0., 0.) },
    Look { tint: 0x4a4d52, grime: 0.2, fade: 0.1, ..look("plastic", "plastic", "", 0.35, 0.) },
    Look { tint: 0x242628, grime: 0.3, dust: 0.1, ..look("rubber", "rubber", "", 0.35, 0.) },
    Look { tint: 0x74747a, grime: 0.2, snow: 0.7, fade: 0.2, ..look("snowy-rock", "rock", "", 0., 0.) },
];
/// Surfaces written as formulas, `name: formula` in one line each. Given are
/// T the color, K how much finer than usual, W the wear and R the relief.
fn recipe(name: &str) -> Option<&'static str> {
    include_str!("looks.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| l.split_once(": ").filter(|(n, _)| *n == name))
        .and_then(|(_, text)| match text.trim().strip_prefix('=') {
            Some(other) => recipe(other),
            None => Some(text.trim()),
        })
}
pub(super) fn names() -> String {
    LOOKS.iter().map(|l| l.name).collect::<Vec<_>>().join("|")
}

/// What makes a surface read from across a room: how strong its grain is, and
/// clouds or folds as large as the part itself.
struct Mood {
    grain: f32,
    relief: f32,
    cloud: f32,
    fold: f32,
}
impl Look {
    fn mood(&self) -> Mood {
        if self.gloss > 0. {
            // Varnish fills the pores and gets wiped.
            return Mood {
                grain: if self.base == "oak" { 1.15 } else { 0.3 },
                relief: 0.08,
                cloud: 0.,
                fold: 0.,
            };
        }
        let [grain, relief, cloud, fold] = match self.base {
            "oak" => [1.1, 1., 0.1, 0.],
            "planks" => [1.75, 1.6, 0.1, 0.],
            "leather" => [1.7, 1.7, 0.42, 0.],
            "fabric" => [0.8, 0.9, 0.3, 1.],
            "steel" | "iron" => [1.3, 1., 0.22, 0.],
            "paint" => [1., 1., 0.12, 0.],
            "brick" | "concrete" | "rock" => [1.35, 1.2, 0.14, 0.],
            _ => [1., 1., 0., 0.],
        };
        Mood {
            grain,
            relief,
            cloud,
            fold,
        }
    }
}

/// The grain of a finished part. Every board and stone in it is cut from
/// another place.
struct Made {
    solid: dress::Solid,
    upright: Quat,
    piece: Vec<u32>,
    size: f32,
}
impl Made {
    fn new(stuff: intake::Stuff, d: &Draw, seed: u32, texel: f32) -> Self {
        let m = &d.mesh;
        let mut name: HashMap<[u32; 3], u32> = HashMap::new();
        let mut root: Vec<u32> = vec![];
        let ids: Vec<u32> = (m.positions.iter())
            .map(|p| {
                *name.entry(p.map(f32::to_bits)).or_insert_with(|| {
                    root.push(root.len() as u32);
                    root.len() as u32 - 1
                })
            })
            .collect();
        fn top(root: &mut [u32], mut i: u32) -> u32 {
            while root[i as usize] != i {
                root[i as usize] = root[root[i as usize] as usize];
                i = root[i as usize];
            }
            i
        }
        let faces = m.indices.as_chunks::<3>().0;
        for t in faces {
            let [a, b, c] = t.map(|i| top(&mut root, ids[i as usize]));
            root[b as usize] = a;
            let c = top(&mut root, c);
            root[c as usize] = a;
        }
        let piece = (faces.iter())
            .map(|t| crate::parse::mix32(top(&mut root, ids[t[0] as usize]) ^ seed))
            .collect();
        let (a, b) = d.mesh.bounds(None).unwrap_or_default();
        let size = ((b - a) * d.matrix.to_scale_rotation_translation().0.abs()).max_element();
        let scale = (size / 1.5).clamp(0.15, 1.);
        let color = Some(Vec3::from(d.mat.color));
        Self {
            solid: dress::Solid::new(stuff.recipe, color, scale, seed, 0.2, texel),
            upright: stuff.upright,
            piece,
            size,
        }
    }
    fn at(&self, p: Vec3, n: Vec3, face: u32) -> dress::Texel {
        let h = self.piece[face as usize];
        let away = vec3(
            (h & 255) as f32,
            (h >> 8 & 255) as f32,
            (h >> 16 & 255) as f32,
        );
        let p = self.upright * p + away / 64. * self.size;
        self.solid.at(p, self.upright * n, 2)
    }
    fn shade(&self, face: u32) -> f32 {
        1. + 0.12 * ((self.piece[face as usize] >> 24) as f32 / 127.5 - 1.)
    }
}

/// How large a chip is and how far an edge reaches on a thing of this size:
/// paint flakes in millimeters, on a crate as on a truck.
pub(super) fn chip(extent: f32, texel: f32) -> (f32, f32) {
    let k = extent.max(1e-6).sqrt();
    ((0.0035 * k).max(1.5 * texel), (0.02 * k).max(4. * texel))
}

/// How deep in a corner and how close to an outer edge every texel lies. What
/// nobody needs of the two is 0.
pub(super) fn shape(canvas: &Canvas, rim: f32, deep: f32, needs: [bool; 2]) -> Res<Vec<[f32; 2]>> {
    crate::operation::stage("corners");
    let draws = canvas.draws();
    let (scene, all) = canvas.scene()?;
    let own: Vec<Tree> = draws
        .par_iter()
        .map(|d| Tree::swift(std::slice::from_ref(d)))
        .collect::<Res<_>>()?;
    let n = canvas.size as usize;
    let mut index = vec![u32::MAX; n * n];
    for (k, s) in canvas.spots.iter().enumerate() {
        index[s.px as usize] = k as u32;
    }
    let token = crate::operation::token();
    let one = |s: &Spot, rays: usize, want: [bool; 2]| -> [f32; 2] {
        let u = s.n.any_orthonormal_vector();
        let v = s.n.cross(u);
        // A turn of its own at each texel hides the few directions. It has no
        // rhythm, or the texels measured first would show as stripes.
        let turn = (crate::parse::mix32(s.px ^ 0x5bd1) >> 8) as f32 / (1 << 24) as f32;
        let mut found = needs.map(|n| if n { -1. } else { 0. });
        if want[0] && needs[0] {
            let mut dark = 0.;
            let start = s.p + s.n * (0.004 * deep + 1e-6);
            for i in 0..rays {
                let t = (i as f32 + 0.5) / rays as f32;
                let a = std::f32::consts::TAU * (i as f32 * 0.618_034 + turn);
                let (r, z) = (t.sqrt(), (1. - t).sqrt());
                let d = u * (r * a.cos()) + v * (r * a.sin()) + s.n * z;
                if let Some(h) = all.cast(scene, start, d, deep) {
                    dark += 1. - h.distance / deep;
                }
            }
            found[0] = (dark / rays as f32 * 1.6).min(1.);
        }
        if want[1] && needs[1] {
            // Look around from just under the skin: near an outer edge many
            // ways lead out again soon. Thin parts look less far.
            let me = std::slice::from_ref(&draws[s.item as usize]);
            let tree = &own[s.item as usize];
            let from = s.p - s.n * (0.01 * rim);
            let thick = tree
                .cast(me, from, -s.n, 8.5 * rim)
                .map_or(1.7 * rim, |h| (0.2 * h.distance).min(1.7 * rim));
            let mut out = 0.;
            for i in 0..rays {
                let t = (i as f32 + 0.5) / rays as f32;
                let a = std::f32::consts::TAU * (i as f32 * 0.618_034 + turn);
                let z = 0.08 + 0.6 * t;
                let r = (1. - z * z).sqrt();
                let d = u * (r * a.cos()) + v * (r * a.sin()) - s.n * z;
                if let Some(h) = tree.cast(me, from, d, thick) {
                    out += 1. - h.distance / thick;
                }
            }
            // What a round bar shows all around does not count.
            found[1] = ((out / rays as f32 - 0.075) * 4.8).clamp(0., 1.);
        }
        found
    };
    // A few texels are measured. The rest lean on them where these agree and
    // are measured as well where something happens.
    let spots = &canvas.spots;
    let other = |s: &Spot, i: usize, j: usize, least: f32| {
        let k = if i < n && j < n {
            index[j * n + i]
        } else {
            u32::MAX
        };
        let o = spots.get(k as usize)?;
        (o.item == s.item && o.n.dot(s.n) >= least).then_some(k as usize)
    };
    // What the measured texels around say, and whether that is enough.
    let near = |s: &Spot, step: usize, from: &[[f32; 2]]| -> [Option<(f32, bool)>; 2] {
        let (x, y) = (s.px as usize % n, s.px as usize / n);
        let (i0, j0) = (x / step * step, y / step * step);
        let mut all = [None; 4];
        for (c, (i, j)) in [(0, 0), (step, 0), (0, step), (step, step)]
            .into_iter()
            .enumerate()
        {
            let (i, j) = (i0 + i, j0 + j);
            let far = (x.abs_diff(i) as f32, y.abs_diff(j) as f32);
            let w = (1. - far.0 / step as f32) * (1. - far.1 / step as f32) + 1e-3;
            all[c] = other(s, i, j, 0.6).map(|k| (from[k], w));
        }
        // Few rays leave noise, which is no reason to look closer.
        [(0, 0.2), (1, 0.34)].map(|(c, most)| {
            let (mut sum, mut w, mut lo, mut hi) = (0., 0., f32::MAX, f32::MIN);
            for (v, k) in all.iter().flatten().filter(|(v, _)| v[c] >= 0.) {
                sum += v[c] * k;
                w += k;
                lo = lo.min(v[c]);
                hi = hi.max(v[c]);
            }
            (w > 0.).then_some((sum / w, w > 0.9 && hi - lo < most))
        })
    };
    let first = if n >= 1024 { 8 } else { 4 };
    let mut out: Vec<[f32; 2]> = vec![[-1.; 2]; spots.len()];
    let mut step = first;
    while step >= 2 {
        let from = out.clone();
        let on = |s: &Spot, step: usize| {
            (s.px as usize % n).is_multiple_of(step) && (s.px as usize / n).is_multiple_of(step)
        };
        out.par_iter_mut()
            .zip(spots)
            .with_min_len(512)
            .filter(|(v, s)| v[0] < 0. && on(s, step))
            .for_each(|(v, s)| {
                if token.cancelled() {
                    return;
                }
                if step == first {
                    // Many texels lean on the first ones.
                    *v = one(s, 28, [true; 2]);
                    return;
                }
                let known = near(s, 2 * step, &from).map(|k| k.filter(|k| k.1));
                let more = one(s, 16, known.map(|k| k.is_none()));
                *v = [0, 1].map(|c| known[c].map_or(more[c], |k| k.0));
            });
        token.check()?;
        if step == first {
            // Neighbors that say about the same share their rays.
            let from = out.clone();
            (out.par_iter_mut().zip(spots).with_min_len(512))
                .filter(|(_, s)| on(s, step))
                .for_each(|(v, s)| {
                    let (x, y) = (s.px as usize % n, s.px as usize / n);
                    let mine = *v;
                    let mut sum = mine;
                    let mut w = [1f32; 2];
                    for j in [y.wrapping_sub(step), y, y + step] {
                        for i in [x.wrapping_sub(step), x, x + step] {
                            if (i, j) == (x, y) {
                                continue;
                            }
                            let Some(k) = other(s, i, j, 0.8) else {
                                continue;
                            };
                            for c in 0..2 {
                                let gap = (from[k][c] - mine[c]) / [0.12, 0.2][c];
                                let share = 1. / (1. + gap.powi(4));
                                sum[c] += from[k][c] * share;
                                w[c] += share;
                            }
                        }
                    }
                    *v = [sum[0] / w[0], sum[1] / w[1]];
                });
        }
        step /= 2;
    }
    let from = out;
    let around = |s: &Spot, from: &[[f32; 2]]| {
        let (x, y) = (s.px as usize % n, s.px as usize / n);
        let (mut sum, mut w) = ([0f32; 2], 0f32);
        for j in y.saturating_sub(1)..(y + 2).min(n) {
            for i in x.saturating_sub(1)..(x + 2).min(n) {
                let k = index[j * n + i];
                if k == u32::MAX {
                    continue;
                }
                let (o, v) = (&spots[k as usize], from[k as usize]);
                if v[0] < 0. || o.item != s.item || o.n.dot(s.n) < 0.6 {
                    continue;
                }
                sum[0] += v[0];
                sum[1] += v[1];
                w += 1.;
            }
        }
        (w > 0.).then(|| [sum[0] / w, sum[1] / w])
    };
    let full: Vec<[f32; 2]> = (spots.par_iter().zip(&from))
        .map(|(s, v)| {
            if v[0] >= 0. {
                *v
            } else {
                match near(s, 2, &from) {
                    [Some(dark), Some(edge)] => [dark.0, edge.0],
                    _ => one(s, 16, [true; 2]),
                }
            }
        })
        .collect();
    Ok(spots
        .par_iter()
        .map(|s| around(s, &full).unwrap())
        .collect())
}

/// Where water runs down with dirt: from under every ledge, bolt and seam,
/// fading on its way. Dirt that starts nowhere looks like a stamp.
struct Runs {
    cell: f32,
    found: Cells<f32>,
}
impl Runs {
    fn new(canvas: &Canvas, shape: &[[f32; 2]], extent: f32, seed: u32) -> Self {
        let cell = (extent / 150.).max(1.6 * canvas.texel);
        let mut found: Cells<f32> = Cells::default();
        for (s, [dark, _]) in canvas.spots.iter().zip(shape) {
            let v = found.entry((s.p / cell).floor().as_ivec3()).or_default();
            *v = v.max(smooth(0.3, 0.8, *dark) * (1. - s.n.z.max(0.).powi(2)));
        }
        let mut order: Vec<IVec3> = found.keys().copied().collect();
        order.sort_unstable_by_key(|c| (-c.z, c.x, c.y));
        for c in order {
            let up = |x, y| found.get(&(c + ivec3(x, y, 1))).copied();
            // Straight down, or along the slope where nothing is above.
            let above = up(0, 0).or_else(|| {
                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .into_iter()
                    .filter_map(|(x, y)| up(x, y))
                    .reduce(f32::max)
            });
            let far = 0.5 + noise(vec3(c.x as f32, c.y as f32, 7.) * 0.43, seed ^ 23);
            let long = extent * (0.05 + 0.2 * far.clamp(0., 1.));
            let left = above.unwrap_or(0.) - cell / long;
            let v = found.get_mut(&c).unwrap();
            *v = v.max(left);
        }
        Self { cell, found }
    }
    fn at(&self, p: Vec3) -> f32 {
        let q = p / self.cell - 0.5;
        let (i, f) = (q.floor(), q - q.floor());
        let (mut sum, mut w) = (0., 1e-6);
        for k in 0..8 {
            let c = ivec3(k & 1, k >> 1 & 1, k >> 2);
            if let Some(v) = self.found.get(&(i.as_ivec3() + c)) {
                let near = Vec3::ONE - (f - c.as_vec3()).abs();
                let share = near.x * near.y * near.z;
                sum += v * share;
                w += share;
            }
        }
        sum / w
    }
}

/// Position and normal of a texel in the upright frame of its part.
struct Frame {
    turn: glam::Quat,
    at: Vec3,
    /// Longest side of the part, wood runs along it.
    long: usize,
    /// Its middle line, for stuff with a grain.
    bend: Option<grain::Bend>,
}

/// The size asked for with res=.
pub(super) fn size(rest: &[&str]) -> Res<Option<usize>> {
    let res = rest.iter().find(|o| o.starts_with("res="));
    crate::parse::Options::parse(res.map_or(&[], std::slice::from_ref), &["res"])?
        .count("res", 64, 4096)
}
pub(super) fn run(s: &mut Scene, selector: &str, name: &str, rest: &[&str]) -> Res<String> {
    let told = canvas::book(s, selector, size(rest)?, |s, c| page(s, c, name, rest))?;
    Ok(format!("coat {name}, {told}"))
}
fn page(s: &mut Scene, mut canvas: Canvas, name: &str, rest: &[&str]) -> Res<Option<canvas::Told>> {
    let mut look = *LOOKS
        .iter()
        .find(|l| l.name == name)
        .ok_or_else(|| format!("coat S {}", names()))?;
    let finish = s.style.map_or(dress::Finish::Full, |s| s.painted());
    let keep = match finish {
        dress::Finish::Full => 1.,
        dress::Finish::Painted(k) => k,
        _ => {
            return Err(
                "this style uses flat colors or pixels. Use mat or dress instead of coat".into(),
            );
        }
    };
    let mut keys = vec![
        "tint", "under", "scale", "wear", "chips", "rust", "grime", "dust", "moss", "snow",
        "drips", "fade", "vary", "relief", "seed", "res", "rim", "amount",
    ];
    keys.extend(area::AREA);
    let mut o = crate::parse::Options::parse(rest, &keys)?;
    o.take("res");
    let area = Area::read(&mut o, &canvas)?;
    // Moss and dust have a color of their own: k:RRGGBB.
    let mut colored = |key: &str, slot: &mut f32| -> Res<Option<Vec3>> {
        let Some(v) = o.take(key) else {
            return Ok(None);
        };
        let (k, c) = v.split_once(':').unwrap_or((v, ""));
        *slot = crate::parse::bounded(k, 0., 1., key)?;
        let color = (!c.is_empty()).then(|| crate::parse::hex_linear(c).map(Vec3::from));
        color.transpose()
    };
    let moss_tint = colored("moss", &mut look.moss)?;
    let dust_tint = colored("dust", &mut look.dust)?.unwrap_or(vec3(0.36, 0.3, 0.22));
    let vary = o.number("vary", 0., 1.)?;
    for (key, slot) in [
        ("wear", &mut look.wear),
        ("chips", &mut look.chips),
        ("rust", &mut look.rust),
        ("grime", &mut look.grime),
        ("snow", &mut look.snow),
        ("drips", &mut look.drips),
        ("fade", &mut look.fade),
    ] {
        if let Some(v) = o.number(key, 0., 1.)? {
            *slot = v;
        }
    }
    let scale = o.number("scale", 0.01, 100.)?.unwrap_or(1.);
    let relief = o.number("relief", 0., 4.)?.unwrap_or(1.) * keep;
    let amount = o.number("amount", 0., 1.)?.unwrap_or(1.);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let tint = o
        .take("tint")
        .map(|v| crate::parse::hex_linear(v).map(Vec3::from))
        .transpose()?;
    let (under, under_tint) = match o.take("under") {
        None => (look.under, None),
        Some(v) => {
            let (r, c) = v.split_once(':').map_or((v, None), |(r, c)| (r, Some(c)));
            if !dress::known(r) {
                return Err(format!(
                    "unknown surface {r:.32} for under, see dress recipes"
                ));
            }
            let c = c.map(|c| crate::parse::hex_linear(c).map(Vec3::from));
            (r, c.transpose()?)
        }
    };
    let (lo, hi) = canvas.bounds();
    let extent = (hi - lo).max_element();
    let (size, reach) = chip(extent, canvas.texel);
    let size = size * scale;
    // Rough stuff with nothing named under it is stone, wood or cloth, not paint.
    let (rough, metal) = {
        let (mut rough, mut metal) = (0., 0.);
        for s in &canvas.spots {
            rough += s.rough;
            metal += s.metal;
        }
        let n = canvas.spots.len().max(1) as f32;
        (rough / n, metal / n)
    };
    let raw = look.name == "keep" && under.is_empty() && rough > 0.72 && metal < 0.3;
    // Hands round off wood and stone far wider than they rub off paint.
    let soft = look.under.is_empty() && look.name != "keep" || raw || keep < 1.;
    let rim = o
        .number("rim", 1e-5, 100.)?
        .unwrap_or(if soft { 2.5 * reach } else { reach });
    let rgb =
        |c: u32| Vec3::from([c >> 16, c >> 8, c].map(|c| crate::media::srgb_to_linear_u8(c as u8)));
    let tint = tint.or((look.tint != 0).then(|| rgb(look.tint)));
    let texel = canvas.texel;
    let brush = |kind: &str, color: Option<Vec3>| {
        // Its own chips and stains would ignore the shape of the model.
        let wear = if kind == "paint" { 0. } else { 0.2 };
        // Clothes and belts are finer than the recipes for sacks and saddles.
        let fine = match kind {
            "fabric" => 0.3,
            "leather" => 0.5,
            _ => 1.,
        };
        (!kind.is_empty()).then(|| dress::Solid::new(kind, color, fine * scale, seed, wear, texel))
    };
    // Real gold and bronze are bright and pale. A deep yellow looks like plastic.
    let tint = tint.map(|c| {
        let [least, green, blue] = match look.name {
            "gold" => [0.86, 0.55, 0.19],
            "bronze" => [0.6, 0.42, 0.16],
            _ => return c,
        };
        let c = c * (least / c.x.max(1e-3)).max(1.);
        vec3(c.x, c.y.max(green * c.x), c.z.max(blue * c.x)).min(Vec3::ONE)
    });
    let base = brush(look.base, tint);
    let mood = look.mood();
    let metals = matches!(look.base, "steel" | "iron");
    // The same stuff rubbed bright, when nothing else lies under it.
    let rubbed = under == look.base;
    let below = brush(under, under_tint.or(if rubbed { tint } else { None }));
    let bright = if rubbed { 1.7 } else { 1. };
    let rust = brush("rust", (look.name == "bronze").then(|| rgb(0x4f9c86))).unwrap();
    let shape = shape(&canvas, rim, 0.09 * extent, [true; 2])?;
    let runs = (look.grime.max(look.drips) > 0.).then(|| Runs::new(&canvas, &shape, extent, seed));
    let glossy = look.gloss * keep;
    if look.gloss > 0. {
        canvas.varnish(look.gloss);
    }
    let frames: Vec<Frame> = canvas
        .items
        .iter()
        .map(|(_, d)| {
            let (sc, turn, at) = d.matrix.to_scale_rotation_translation();
            let (a, b) = d.mesh.bounds(None).unwrap_or_default();
            Frame {
                turn: turn.inverse(),
                at,
                long: ((b - a) * sc.abs()).max_position(),
                bend: matches!(look.base, "oak" | "planks" | "steel" | "iron")
                    .then(|| grain::Bend::new(d, turn.inverse(), at)),
            }
        })
        .collect();
    let middles: Vec<Vec3> = (canvas.items.iter().zip(&frames))
        .map(|((_, d), f)| {
            let (a, b) = d.mesh.bounds(None).unwrap_or_default();
            f.turn * (d.matrix.transform_point3((a + b) * 0.5) - f.at)
        })
        .collect();
    // Shingles, planks and stones made from one part are never all alike.
    let alike = |d: &Draw| {
        let (a, b) = d.mesh.bounds(None).unwrap_or_default();
        let about = |v: f32| (v.max(1e-4).log2() * 3.).round() as i32;
        (d.mesh.indices.len(), (b - a).to_array().map(about))
    };
    let mut rows: HashMap<_, usize> = HashMap::new();
    for d in canvas.chosen() {
        *rows.entry(alike(d)).or_default() += 1;
    }
    let natural = if look.base.is_empty() {
        canvas.new_to_paint() && rough > 0.5 && metal < 0.3
    } else {
        look.under.is_empty()
    };
    let hues: Vec<Vec3> = (canvas.items.iter())
        .map(|(id, d)| {
            let own = rows.get(&alike(d)).is_some_and(|n| *n >= 6);
            // Plates of a hull come from different sheets, a little.
            let k = vary.unwrap_or(match (own, natural) {
                (true, true) => 0.4,
                (true, false) if look.gloss == 0. => 0.12,
                _ => 0.,
            });
            let seed = (id.bytes()).fold(seed ^ 0x51, |h, b| crate::parse::mix32(h ^ u32::from(b)));
            let dice = |n: u32| crate::parse::mix32(seed ^ n) as f32 / u32::MAX as f32 * 2. - 1.;
            let warm = 0.26 * k * dice(2);
            vec3(1. + warm, 1., 1. - warm) * (0.85 * k * dice(1)).exp2()
        })
        .collect();
    let kit: Vec<Option<Made>> = (canvas.items.iter())
        .map(|(id, d)| {
            let stuff = intake::stuff(s, id).filter(|_| look.name == "keep")?;
            (d.mat.texture.is_none()).then(|| Made::new(stuff, d, seed, texel))
        })
        .collect();
    let mossy = moss_tint.map_or_else(
        || match keep < 1. {
            true => [rgb(0x42591f), rgb(0x829c40)],
            false => [vec3(0.022, 0.036, 0.01), vec3(0.085, 0.1, 0.026)],
        },
        |c| [c * 0.45, c * 1.15],
    );
    let step = 0.6 * canvas.texel;
    let f = 1. / extent;
    // Stains have the size stains have, on a crate as on a truck.
    let island = (extent / 7.).min(0.16 * scale).max(12. * canvas.texel);
    let canvas_texel = canvas.texel;
    // A finished surface keeps its colors, and chips show what they cover.
    let flakes = look.name == "keep" && keep == 1. && !raw;
    crate::operation::stage("coat");
    let work = |at: usize, t: &mut Spot, surface: bool| {
        let share = area.share(t) * amount;
        if share <= 0.003 {
            return;
        }
        let [dark, edge] = shape[at];
        let before = t.clone();
        let frame = &frames[t.item as usize];
        let place = |p: Vec3| {
            let p = frame.turn * (p - frame.at);
            frame.bend.as_ref().map_or(p, |b| b.straight(p))
        };
        let turned = frame.turn * t.n;
        let (u, v) = {
            let u = t.n.any_orthonormal_vector();
            (u, t.n.cross(u))
        };
        // The normal of a recipe surface at this place.
        let lay = |b: &dress::Solid, t: &Spot, amount: f32| {
            let c = b.at(place(t.p), turned, frame.long);
            let hu = b.at(place(t.p + u * step), turned, frame.long).height;
            let hv = b.at(place(t.p + v * step), turned, frame.long).height;
            let grad = (u * (hu - c.height) + v * (hv - c.height)) * (amount / step);
            (c, grad.clamp_length_max(1.5))
        };
        let soft = |c: Vec3, mean: Vec3| {
            // Painted styles keep the big shapes and soften the grain. Their
            // colors are richer, but metal would turn to mustard.
            let c = mean + (c - mean) * (0.62 + 0.38 * keep);
            let gray = Vec3::splat(crate::media::luma(c));
            let rich = if metals { 1. } else { 1.15 - 0.15 * keep };
            gray.lerp(c, rich).max(Vec3::ZERO)
        };
        let blend = |t: &mut Spot| {
            if share < 1. {
                t.color = before.color.lerp(t.color, share);
                t.glow = before.glow.lerp(t.glow, share);
                t.rough = before.rough + (t.rough - before.rough) * share;
                t.metal = before.metal + (t.metal - before.metal) * share;
                t.bump = before.bump.lerp(t.bump, share).normalize_or(t.n);
            }
        };
        let q = t.p * f;
        if surface {
            if let Some(kit) = &kit[t.item as usize] {
                let p = place(t.p);
                let at = |d: Vec3| kit.at(p + frame.turn * d, turned, t.face);
                let c = at(Vec3::ZERO);
                let grad =
                    u * (at(u * step).height - c.height) + v * (at(v * step).height - c.height);
                let change = c.color / kit.solid.color.max(Vec3::splat(1e-4));
                t.color *= Vec3::ONE.lerp(change, 0.45 + 0.55 * keep) * kit.shade(t.face);
                t.rough = (t.rough + c.rough) * 0.5;
                t.bump = (t.bump - (grad * relief / step).clamp_length_max(1.)).normalize_or(t.n);
                return blend(t);
            }
            let Some(b) = &base else { return };
            let (mut c, mut grad) = lay(b, t, relief * mood.relief);
            let mut figure = 1.;
            if look.name == "veneer" {
                // Two leaves of one log, opened like a book, and a shimmer
                // across the grain.
                let i = t.item as usize;
                let mut p = place(t.p) - middles[i];
                for k in (0..3).filter(|k| *k != frame.long) {
                    p[k] = p[k].abs() + 0.013 * (k + 1) as f32;
                }
                c = b.at(p, turned, frame.long);
                let along = p[frame.long];
                p[frame.long] = 0.;
                let w = p * 9. / scale + Vec3::splat(along * 1.3 / scale);
                let arch = fbm(
                    w + Vec3::splat(0.4 * (along * 3. / scale).cos()),
                    3,
                    seed ^ 37,
                );
                let silk = noise(p * 5. / scale + Vec3::splat(along * 26. / scale), seed ^ 38);
                figure = 1. + 0.42 * arch + 0.14 * silk;
            }
            // Dark stuff needs more of its grain to show any.
            let dim = 1. - smooth(0.02, 0.16, crate::media::luma(b.color));
            let grain = mood.grain + 0.5 * dim * (mood.grain - 1.).max(0.);
            let change = soft(c.color, b.color) / b.color.max(Vec3::splat(1e-4));
            let change = change.max(Vec3::splat(0.05)).powf(grain);
            t.color = (b.color * change.min(Vec3::splat(3.)) * figure).min(Vec3::splat(0.95));
            if mood.fold > 0. {
                // Cloth gives in broad soft dents with a crease here and there.
                let height = |d: Vec3| {
                    let p = (t.p + d) * f;
                    let p = vec3(p.x * 4.2, p.y * 4.2, p.z * 3.1);
                    let bent = p + Vec3::splat(0.7 * noise(p * 0.8, seed ^ 81));
                    0.55 + 0.8 * noise(bent, seed ^ 82) - 0.5 * noise(bent * 0.9, seed ^ 83).abs()
                };
                let (e, mid) = (0.004 * extent, height(Vec3::ZERO));
                let slope = u * (height(u * e) - mid) + v * (height(v * e) - mid);
                let deep = 0.012 * extent * mood.fold * relief;
                grad += (slope * (deep / e)).clamp_length_max(0.3);
                t.color *= 1. + 0.12 * mood.fold * (mid - 0.45);
            }
            // Paint out in the weather loses its shine long before it chips.
            let chalk = match look.base == "paint" && look.gloss == 0. {
                true => 0.06 + 0.3 * look.wear,
                false => 0.,
            };
            let own = c.rough + chalk * (1. - c.metal);
            t.rough = own + (0.1 + 0.1 * own - own) * glossy;
            t.metal = c.metal;
            t.bump = (t.n - grad).normalize_or(t.n);
            t.glow = Vec3::ZERO;
            return blend(t);
        }
        let broad = fbm(q * 4., 3, seed ^ 31);
        let fine = fbm(q * 22., 3, seed ^ 47);
        t.color = (t.color * hues[t.item as usize]).min(Vec3::ONE);
        if look.fade > 0. {
            let k = look.fade * (0.35 * broad + 0.12 * fine * keep);
            t.color *= 1. + k;
            // Sun bleaches what faces up.
            let sun = look.fade * 0.22 * smooth(0.2, 1., t.n.z);
            t.color = t
                .color
                .lerp(Vec3::splat(crate::media::luma(t.color) * 1.15 + 0.02), sun);
        }
        // Hands, rain and rags leave no surface equally glossy.
        let smudge = fbm(
            vec3(t.p.x, t.p.y, t.p.z * 0.45) / island * 1.7,
            4,
            seed ^ 55,
        );
        let dull = 1. - 0.75 * look.gloss;
        t.rough = (t.rough + (0.16 * smudge * keep + 0.05 * fine) * dull).clamp(0.05, 1.);
        t.color *= 1. + (0.09 * smudge + 0.05 * broad) * keep * dull;
        // What runs down a wall, in threads of its own width.
        let run = runs.as_ref().map_or(0., |r| {
            let stands = (1. - t.n.z.abs()).max(0.).sqrt();
            let thread = |k: f32, n: u32| noise(vec3(q.x * k, q.y * k, q.z * 1.6), seed ^ n);
            let torn = 0.6 * thread(42., 13) + 0.4 * thread(110., 14);
            let k = r.at(t.p);
            smooth(0.12, 0.75, k + 0.75 * torn) * smooth(0., 0.25, k) * stands
        });
        // Boots, rain and splashes keep the foot of things dirtier.
        let low = 1.
            - smooth(
                0.,
                0.24,
                (t.p.z - lo.z) / (hi.z - lo.z).max(1e-6) + 0.1 * broad,
            );
        if mood.cloud > 0. {
            // Handling leaves darker, duller fields with soft ends, mostly
            // where hands and rain get to.
            let k = smooth(-0.35, 0.75, 0.7 * fbm(q * 5., 5, seed ^ 61) + 0.45 * broad);
            let place = (0.4 + 0.9 * dark + 0.5 * low + 0.6 * run).min(1.4);
            let k = k * place * mood.cloud * (0.35 + 1.3 * look.grime).min(1.2);
            t.color *= 1. - k;
            t.rough = (t.rough + 0.55 * k).min(1.);
            if look.base == "fabric" {
                // Sun and rubbing pale it in soft fields, damp darkens others.
                let field = fbm(q * 2.6, 4, seed ^ 87) + 0.3 * fbm(q * 9., 3, seed ^ 88);
                let pale = 0.42 * smooth(0.12, 0.75, field) * keep;
                let damp = 0.34 * smooth(0.15, 0.8, -field) * keep;
                let gray = Vec3::splat(crate::media::luma(t.color));
                let worn = t.color.lerp(gray, 0.18) * 1.6 + 0.015;
                t.color = t.color.lerp(worn, pale) * (1. - damp);
            }
            if look.base == "leather" {
                // A hide takes dye unevenly and pales where it is rubbed.
                let hide = fbm(q * 2.4, 5, seed ^ 87) + 0.45 * fbm(q * 9., 4, seed ^ 88);
                let pale = smooth(-0.1, 0.65, hide) * (0.3 + 0.9 * look.wear) * keep;
                let deep = smooth(0.05, 0.7, -hide) * 0.42 * keep;
                let gray = Vec3::splat(crate::media::luma(t.color));
                let rubbed = t.color.lerp(gray, 0.22) * 1.75 + 0.012;
                t.color = t.color.lerp(rubbed, pale.min(0.8)) * (1. - deep);
                t.rough = (t.rough + 0.1 * pale).min(1.);
            }
        }
        let mut bare = 0f32;
        let solid = below.is_none() && !flakes;
        let scratch = if look.wear > 0. && !solid {
            let thin = [canvas_texel / size, 1.];
            0.75 * scratched(t.p / size, t.n, thin, 0.55 * look.wear, seed ^ 17)
        } else {
            0.
        };
        if !solid && (look.wear > 0. || look.chips > 0.) {
            bare = worn(t.p / size, edge, look.wear, look.chips, seed ^ 91);
            // Gloss goes long before the paint does.
            let touched = look.wear * smooth(0.1, 0.8, edge);
            t.rough += 0.1 * touched * (0.5 - t.rough);
        }
        if !solid && !rubbed && bare < 0.99 && look.chips > 0. && t.metal < 0.5 {
            // Primer peeks out around a chip.
            let (wear, chips) = (1.1 * look.wear, 1.3 * look.chips);
            let ring = worn(t.p / size, edge, wear, chips, seed ^ 91) - bare;
            if ring > 0. {
                let gray = Vec3::splat(crate::media::luma(t.color));
                let primer = t.color.lerp(gray, 0.6) * 0.6 + vec3(0.13, 0.12, 0.11);
                t.color = t.color.lerp(primer, 0.75 * ring);
                t.rough += (0.75 - t.rough) * ring;
            }
        }
        if bare > 0.01 && bare < 0.99 && !rubbed {
            // The paint ends in a small step.
            let at = |d: Vec3| {
                let p = (t.p + d * canvas_texel) / size;
                worn(p, edge, look.wear, look.chips, seed ^ 91)
            };
            let slope = u * (at(u) - at(-u)) + v * (at(v) - at(-v));
            t.bump = (t.bump + slope * (0.35 * relief)).normalize_or(t.n);
        }
        let off = bare.max(scratch);
        if off > 0. {
            // A dark line where the layer above breaks off.
            let lip = if rubbed { 0. } else { 4. * bare * (1. - bare) };
            let (color, rough, metal, grad) = if let Some(b) = &below {
                let (c, grad) = lay(b, t, relief);
                let shine = soft(c.color, b.color) * bright;
                let rough = if rubbed { 0.7 * c.rough } else { c.rough };
                (shine.min(Vec3::splat(0.95)), rough, c.metal, grad)
            } else {
                // Nobody said what lies under it: metal shines, the rest
                // shows a pale layer of its own hue.
                let gray = Vec3::splat(crate::media::luma(t.color));
                let pale = t.color.lerp(gray, 0.3) * 1.5 + 0.07;
                let steel = t.color.lerp(gray, 0.3) * 1.6 + 0.1;
                let c = pale.lerp(steel, t.metal).min(Vec3::splat(0.9));
                let rough = 0.62 + (0.6 * t.rough - 0.62) * t.metal;
                (c, rough, t.metal, Vec3::ZERO)
            };
            t.color = t.color.lerp(color, off) * (1. - 0.4 * lip);
            t.rough += (rough - t.rough) * off;
            t.metal += (metal - t.metal) * off;
            t.bump = t
                .bump
                .lerp((t.n - grad).normalize_or(t.n), off)
                .normalize_or(t.n);
        }
        if solid && look.wear > 0. {
            // Nothing else lies under it: edges get rubbed and catch light.
            let score = edge * (1. + 0.5 * broad) + (0.2 * broad + 0.25 * fine) * keep;
            let from = 0.85 - 0.8 * look.wear;
            let k = smooth(from, from + 0.4, score) * (0.45 + 0.55 * look.wear);
            // Wood gets a polish from hands and no chalk.
            let wood = matches!(look.base, "oak" | "planks");
            let k = if wood { 0.75 * k * edge } else { k };
            let gray = Vec3::splat(crate::media::luma(t.color));
            let rubbed = if wood {
                t.color.lerp(gray, 0.06) * 1.45 + 0.012
            } else {
                t.color.lerp(gray, 0.25) * 1.75 + 0.045
            };
            let steel = t.color.lerp(gray, 0.35) * 1.8 + 0.16;
            let shine = rubbed.lerp(steel, t.metal).min(Vec3::splat(0.95));
            t.color = t.color.lerp(shine, k);
            t.rough *= 1. - 0.4 * k * t.metal;
        }
        let streak = if look.drips > 0. { run } else { 0. };
        if look.rust > 0. {
            // Whole paint keeps the water out.
            let open = if solid { 1. } else { 0.55 };
            let score =
                1.2 * dark + 0.35 * bare + open * (broad + 0.5 * fine) + 0.5 * streak * look.drips;
            let from = 1.1 - 1.4 * look.rust;
            let mut k = smooth(from, from + 0.28, score);
            if bare > 0. || !solid && look.chips + look.wear > 0. {
                // Water creeps under the paint around every chip.
                let (wear, chips) = (1.3 * look.wear, 2.2 * look.chips);
                let ring = worn(t.p / size, edge, wear, chips, seed ^ 91);
                let wet = look.rust + 0.8 * broad + 0.4 * fine;
                k = k.max((ring - 0.75 * bare) * smooth(0.1, 0.8, wet));
            }
            if k > 0. {
                let (c, grad) = lay(&rust, t, relief);
                let old = smooth(-0.35, 0.45, 0.7 * broad + 0.8 * fine);
                let shade = 0.3 + 0.75 * old;
                t.color = t.color.lerp(soft(c.color, rust.color) * shade, k);
                t.rough += (c.rough.max(0.75) - t.rough) * k;
                t.metal *= 1. - k;
                t.bump = t
                    .bump
                    .lerp((t.n - grad).normalize_or(t.n), k)
                    .normalize_or(t.n);
            }
        }
        if look.drips > 0. {
            let k = 0.8 * look.drips * streak;
            let c = if look.rust > 0. {
                vec3(0.16, 0.06, 0.025)
            } else {
                vec3(0.05, 0.045, 0.04)
            };
            t.color = t.color.lerp(t.color * 0.35 + c * 0.5, k);
            t.rough += (0.8 - t.rough) * k * 0.6;
        }
        if look.grime > 0. {
            let deep = smooth(0.05, 0.6, dark + 0.12 * broad + 0.08 * fine);
            let film = 0.55 * run + 0.22 * low * (0.7 + 0.6 * fine) * (1. - look.gloss);
            // Oil and soot from hands and rags: ragged fields, thin in the
            // middle, that hold on to corners and around every chip.
            let soil =
                fbm(q * 3.1 + 0.35 * fine, 6, seed ^ 0x9d) + 0.35 * fbm(q * 17., 4, seed ^ 0x9e);
            let soil = smooth(0.02, 0.62, soil + 0.5 * dark + 0.22 * low - 0.12 * edge);
            let soil = soil * (0.75 + 0.5 * fine) * 0.72 * (1. - look.gloss) * keep;
            let film = film.max(soil * smooth(0.1, 0.5, look.grime));
            let k = look.grime * (deep + (1. - deep) * film.clamp(0., 1.));
            t.color = t.color.lerp(t.color * 0.22 + vec3(0.012, 0.009, 0.006), k);
            t.rough += (0.88 - t.rough) * k * 0.7;
            t.metal *= 1. - 0.6 * k;
        }
        let up = t.bump.z;
        if look.dust > 0. {
            let k = look.dust * (smooth(0.35, 0.95, up) * (0.75 + 0.35 * broad) + 0.35 * dark);
            let k = k.clamp(0., 0.9);
            t.color = t.color.lerp(dust_tint, k);
            t.rough += (0.95 - t.rough) * k;
            t.metal *= 1. - k;
        }
        if look.moss > 0. && t.metal > 0.4 {
            // On metal it is tarnish: it starts in seams and round rivets,
            // runs down from there and thins out to a dark stain.
            let salt = fbm(q * 34., 3, seed ^ 71);
            let cloud = fbm(q * 5.5 + 0.3 * salt, 4, seed ^ 72);
            let score = 1.25 * dark + 0.5 * run + 0.42 * cloud + 0.3 * salt - 0.55 * edge;
            let from = 0.95 - 0.95 * look.moss;
            let stain = smooth(from - 0.35, from + 0.1, score);
            let k = smooth(from, from + 0.45, score) * (0.8 + 0.3 * salt).clamp(0., 0.92);
            let gray = Vec3::splat(crate::media::luma(mossy[1]));
            let c = mossy[0].lerp(mossy[1], 0.45 + 0.8 * salt).max(Vec3::ZERO);
            t.color *= 1. - 0.5 * stain;
            t.color = t.color.lerp(c.lerp(gray, 0.25) * 0.8, k);
            t.rough += (0.86 - t.rough) * (0.35 * stain).max(k);
            t.metal *= 1. - 0.9 * k;
        } else if look.moss > 0. {
            let tuft = fbm(q * 60., 2, seed ^ 71);
            let clump = fbm(q * 13., 2, seed ^ 72);
            let patch = 0.55 * broad + 0.3 * clump + (0.22 - 0.14 * f32::from(keep < 1.)) * tuft;
            let score = 0.7 * smooth(0.1, 0.9, up) + 0.6 * dark + patch;
            let from = 1.05 - 0.95 * look.moss;
            let k = smooth(from, from + 0.2, score);
            if k > 0. {
                // A cushion: light in the middle, dark where it ends.
                let thick = 1. - 0.45 * (4. * k * (1. - k)) * (1. - 0.5 * k);
                let c = mossy[0].lerp(mossy[1], 0.5 + 0.7 * tuft) * thick;
                t.color = t.color.lerp(c.max(Vec3::ZERO), k);
                t.rough += (0.97 - t.rough) * k;
                t.metal *= 1. - k;
                let e = 0.12 / 60. * extent;
                let slope = |d: Vec3| (fbm((t.p + d * e) * f * 60., 2, seed ^ 71) - tuft) * 0.6;
                let soft = (t.n - (u * slope(u) + v * slope(v)) * 1.4 * relief).normalize_or(t.n);
                t.bump = t.bump.lerp(soft, k).normalize_or(t.n);
            }
        }
        if look.snow > 0. {
            let from = 0.95 - 0.95 * look.snow;
            let k = smooth(from, from + 0.12, t.n.z + 0.22 * broad + 0.08 * fine);
            t.color = t.color.lerp(vec3(0.86, 0.9, 0.95), k);
            t.rough += (0.55 - t.rough) * k;
            t.metal *= 1. - k;
            t.bump = t.bump.lerp(t.n, 0.85 * k).normalize_or(t.n);
        }
        blend(t);
    };
    match recipe(look.name) {
        // A surface written as a formula, in the language of `shader`.
        Some(text) => {
            let c = tint.unwrap_or(rgb(look.tint)).map(shader::display);
            let text = format!(
                "T=vec3({:.4},{:.4},{:.4}) K={:.4} W={:.3} R={:.3} mask={amount:.3} {text}",
                c.x,
                c.y,
                c.z,
                1. / scale,
                look.wear,
                relief
            );
            shader::paint(
                s,
                &mut canvas,
                "*",
                &area,
                &text,
                seed,
                &mut Default::default(),
            )?;
        }
        None => canvas.paint(|i, t| work(i, t, true))?,
    }
    if !look.etch.is_empty() && keep > 0.5 {
        let seed = format!("seed={seed}");
        let mut more = vec![seed.as_str()];
        more.extend(rest.iter().filter(|o| {
            o.split_once('=')
                .is_some_and(|(k, _)| area::AREA.contains(&k))
        }));
        etch::apply(&mut canvas, look.etch, &more, &[])?;
    }
    canvas.paint(|i, t| work(i, t, false))?;
    canvas.store(s, "coat").map(Some)
}
