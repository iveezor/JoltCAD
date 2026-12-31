//! Ground that stays sharp at the size of a map. One picture stretched over a
//! landscape is a blur at the feet of a player, so the picture holds small
//! tiles instead. The corners of a tile each lie on one kind of ground, every
//! combination of corners has a tile, and tiles with equal corners fit.
use super::*;
use crate::scene::dress::{Texel, Tile, TileMemo};

/// Kinds of ground: two that mix freely, and those that lie on them.
pub(super) const PATH: u8 = 2;
pub(super) const MUD: u8 = 3;
pub(super) const SHORE: u8 = 4;
pub(super) const ROCK: u8 = 5;
pub(super) const SNOW: u8 = 6;
pub(super) const GREEN: u8 = 7;
const KINDS: usize = 8;

pub(super) struct Paint {
    pub recipe: &'static str,
    pub color: Vec3,
}
pub(super) struct Plan<'a> {
    pub size: Vec2,
    /// Length of a cell in meters.
    pub cell: f32,
    /// Height at a share of the field.
    pub top: &'a (dyn Fn(Vec2) -> f32 + Sync),
    pub slope: &'a (dyn Fn(Vec2) -> Vec2 + Sync),
    /// The kind of ground at a place.
    pub kind: &'a (dyn Fn(Vec2) -> u8 + Sync),
    /// Meters to the nearest line that should run smooth, positive inside.
    pub line: &'a (dyn Fn(Vec2) -> f32 + Sync),
    pub paint: [Paint; KINDS],
    /// Side of the picture for one kind of ground.
    pub res: usize,
    /// Contrast that the style keeps.
    pub keep: f32,
    pub seed: u32,
}
/// Tiles along one side: three grounds at four corners make 9 x 9 of them.
const SIDE: usize = 9;
/// Grounds at the corners of a round sheet on which every window of 2 x 2
/// corners is another one. Each column holds all pairs once, and the columns
/// are shifted against each other by 0, 1, 2 .. 8.
fn corner(row: usize, column: usize) -> usize {
    const PAIRS: [usize; SIDE] = [0, 0, 1, 0, 2, 1, 1, 2, 2];
    let column = column % SIDE;
    PAIRS[(row + column * column.saturating_sub(1) / 2) % SIDE]
}
/// Top left, top right, bottom left, bottom right.
fn window(row: usize, column: usize) -> [usize; 4] {
    [
        corner(row, column),
        corner(row, column + 1),
        corner(row + 1, column),
        corner(row + 1, column + 1),
    ]
}
fn tiles() -> [usize; 81] {
    let mut at = [0; 81];
    for k in 0..81 {
        let w = window(k / SIDE, k % SIDE);
        at[w.iter().fold(0, |a, c| a * 3 + c)] = k;
    }
    at
}

struct Ink {
    edge: Tile,
    inside: Vec<Tile>,
}
impl Ink {
    fn new(p: &Paint, plan: &Plan, salt: u32) -> Self {
        let tile = |k: u32| {
            let seed = plan.seed ^ salt.wrapping_mul(7919) ^ k.wrapping_mul(104_729);
            Tile::new(p.recipe, p.color, seed, plan.cell, plan.keep)
        };
        Self {
            edge: tile(0),
            // Ripples run on from tile to tile, so sand has one pattern.
            inside: if p.recipe == "sand" {
                vec![]
            } else {
                (1..=81).map(tile).collect()
            },
        }
    }
    /// Equal at the rim of every tile, its own further in.
    fn at(&self, memo: &mut [TileMemo], uv: Vec2, tile: usize, own: f32) -> Texel {
        let [a, b, ..] = memo else { unreachable!() };
        let Some(inside) = self.inside.get(tile).filter(|_| own > 0.) else {
            return self.edge.at(a, uv);
        };
        let t = inside.at(b, uv);
        if own >= 1. {
            return t;
        }
        blend(self.edge.at(a, uv), t, own)
    }
}
fn blend(a: Texel, b: Texel, k: f32) -> Texel {
    Texel {
        color: a.color.lerp(b.color, k),
        height: a.height + (b.height - a.height) * k,
        rough: a.rough + (b.rough - a.rough) * k,
        metal: 0.,
    }
}

pub(super) struct Made {
    pub build: Build,
    pub mat: Material,
    /// Meters per picture point.
    pub fine: f32,
}
pub(super) fn build(plan: &Plan) -> Res<Made> {
    let [nx, ny] = (plan.size / plan.cell)
        .to_array()
        .map(|n| n.round().max(4.) as usize);
    let share = |i: usize, j: usize| vec2(i as f32 / nx as f32, j as f32 / ny as f32);
    let w = nx + 1;
    let mut kinds: Vec<u8> = (0..w * (ny + 1))
        .into_par_iter()
        .map(|k| (plan.kind)((share(k % w, k / w) - 0.5) * plan.size))
        .collect();
    // Corners step aside until a way or a shore runs halfway between them.
    // Without that its edge would be a staircase.
    let places: Vec<Vec2> = (0..w * (ny + 1))
        .into_par_iter()
        .map(|k| {
            let (i, j) = (k % w, k / w);
            let p = (share(i, j) - 0.5) * plan.size;
            let d = (plan.line)(p);
            if d.abs() >= plan.cell || i % nx == 0 || j % ny == 0 {
                return p;
            }
            let e = 0.2 * plan.cell;
            let g = vec2(
                (plan.line)(p + vec2(e, 0.)) - (plan.line)(p - vec2(e, 0.)),
                (plan.line)(p + vec2(0., e)) - (plan.line)(p - vec2(0., e)),
            );
            let want = 0.5 * plan.cell * if d < 0. { -1. } else { 1. };
            p + g.normalize_or_zero() * (want - d).clamp(-0.42 * plan.cell, 0.42 * plan.cell)
        })
        .collect();
    // Four pictures at most, for the grounds with the largest share.
    let mut used: Vec<(usize, u8)> = (PATH..KINDS as u8)
        .map(|k| (kinds.iter().filter(|c| **c == k).count(), k))
        .filter(|u| u.0 > 0)
        .collect();
    used.sort_by_key(|u| std::cmp::Reverse(u.0));
    used.truncate(4);
    let mut used: Vec<u8> = used.into_iter().map(|u| u.1).collect();
    used.sort_unstable();
    let plain = |k: u8, i: usize| if k < 2 { k } else { (i % 2) as u8 };
    for (i, k) in kinds.iter_mut().enumerate() {
        if *k >= 2 && !used.contains(k) {
            *k = plain(*k, i);
        }
    }
    // Two of them never share a tile: a strip of bare ground lies between.
    for j in 0..ny {
        for i in 0..nx {
            let c = [
                j * w + i,
                j * w + i + 1,
                (j + 1) * w + i,
                (j + 1) * w + i + 1,
            ];
            let first = c.iter().map(|&c| kinds[c]).filter(|k| *k >= 2).min();
            for c in c {
                if kinds[c] >= 2 && Some(kinds[c]) != first {
                    kinds[c] = plain(kinds[c], c);
                }
            }
        }
    }
    if used.is_empty() {
        used.push(PATH);
    }
    let across = if used.len() > 1 { 2 } else { 1 };
    let side = plan.res * across;
    let find = tiles();
    let mut b = Build::default();
    let inset = 0.5 * SIDE as f32 / plan.res as f32;
    for j in 0..ny {
        for i in 0..nx {
            let at = [(i, j + 1), (i + 1, j + 1), (i, j), (i + 1, j)];
            let ground = at.map(|(i, j)| kinds[j * w + i]);
            let over = ground.iter().copied().find(|k| *k >= 2);
            let sheet = match over {
                Some(k) => used.iter().position(|u| *u == k).unwrap(),
                // Bare ground is on all of them, each a little different.
                None => (mix32((i * 7 + j * 7919) as u32 ^ plan.seed) >> 8) as usize % used.len(),
            };
            let tile = find[ground.iter().fold(0, |a, k| a * 3 + (*k as usize).min(2))];
            let corner = |x: f32, y: f32| {
                let p = vec2((tile % SIDE) as f32 + x, (tile / SIDE) as f32 + y) / SIDE as f32;
                (p + vec2((sheet % across) as f32, (sheet / across) as f32)) / across as f32
            };
            let uv = [
                corner(inset, inset),
                corner(1. - inset, inset),
                corner(inset, 1. - inset),
                corner(1. - inset, 1. - inset),
            ];
            let p = at.map(|(i, j)| places[j * w + i]);
            let z = p.map(|p| (plan.top)(p / plan.size + 0.5));
            let k: [u32; 4] = std::array::from_fn(|c| {
                let g = (plan.slope)(p[c] / plan.size + 0.5);
                b.point(p[c].extend(z[c]), vec3(-g.x, -g.y, 1.), uv[c])
            });
            // The shorter diagonal keeps ridges sharp.
            if (z[2] - z[1]).abs() < (z[3] - z[0]).abs() {
                b.face(k[2], k[3], k[1]);
                b.face(k[2], k[1], k[0]);
            } else {
                b.face(k[2], k[3], k[0]);
                b.face(k[3], k[1], k[0]);
            }
        }
    }
    crate::operation::checkpoint()?;
    let fine = plan.cell * SIDE as f32 / plan.res as f32;
    let mut color = crate::atlas::empty(side as u32);
    let mut normal = crate::atlas::empty(side as u32);
    let mut rough = crate::atlas::empty(side as u32);
    let bare = [0, 1].map(|k| Ink::new(&plan.paint[k], plan, k as u32));
    for (sheet, over) in used.iter().enumerate() {
        crate::operation::checkpoint()?;
        let top = Ink::new(&plan.paint[*over as usize], plan, *over as u32);
        let soft = match *over {
            MUD | SHORE => 0.24,
            GREEN => 0.1,
            _ => 0.14,
        };
        let n = plan.res;
        let texel = |memo: &mut Vec<TileMemo>, x: usize, y: usize| {
            let p = (vec2(x as f32, y as f32) + 0.5) * SIDE as f32 / n as f32;
            let (tile, f) = (p.floor(), p - p.floor());
            let id = tile.y as usize * SIDE + tile.x as usize;
            let [tl, tr, bl, br] = window(tile.y as usize, tile.x as usize);
            let k = f * f * (3. - 2. * f);
            let weigh = |s: usize| {
                let is = |c: usize| f32::from(c == s);
                let up = is(tl) + (is(tr) - is(tl)) * k.x;
                let down = is(bl) + (is(br) - is(bl)) * k.x;
                up + (down - up) * k.y
            };
            // Up is up on the ground too.
            let uv = vec2(f.x, 1. - f.y);
            let rag = memo[0].noise(uv, plan.seed ^ 61);
            let rim = f.min(1. - f).min_element();
            let own = smooth(0.1, 0.19, rim + 0.05 * rag);
            let hard = |w: f32, b: f32, rag: f32| {
                let room = 4. * w * (1. - w);
                smooth(0.5 - b, 0.5 + b, w + 0.42 * rag * room.min(1.))
            };
            let lie = hard(weigh(2), soft, rag);
            let mut t = None;
            if lie < 1. {
                let other = weigh(1) / (weigh(0) + weigh(1)).max(1e-6);
                let mix = hard(other, 0.3, memo[0].noise(uv, plan.seed ^ 977));
                let a = (mix < 1.).then(|| bare[0].at(&mut memo[1..3], uv, id, own));
                let b = (mix > 0.).then(|| bare[1].at(&mut memo[3..5], uv, id, own));
                t = match (a, b) {
                    (Some(a), Some(b)) => Some(blend(a, b, mix)),
                    (a, b) => a.or(b),
                };
            }
            if lie > 0. {
                let over = top.at(&mut memo[5..7], uv, id, own);
                t = Some(t.map_or(over, |t| blend(t, over, lie)));
            }
            t.unwrap()
        };
        let all: Vec<Texel> = (0..n * n)
            .into_par_iter()
            .with_min_len(n)
            .map_init(
                || (0..7).map(|_| TileMemo::new()).collect::<Vec<_>>(),
                |memo, i| texel(memo, i % n, i / n),
            )
            .collect();
        let first = (sheet / across) * n;
        let left = (sheet % across) * n * 3;
        let row = side * 3;
        color.rgb[first * row..(first + n) * row]
            .par_chunks_mut(row)
            .zip(normal.rgb[first * row..(first + n) * row].par_chunks_mut(row))
            .zip(rough.rgb[first * row..(first + n) * row].par_chunks_mut(row))
            .enumerate()
            .for_each(|(y, ((c, m), r))| {
                for x in 0..n {
                    let at = |x: usize, y: usize| &all[y % n * n + x % n];
                    let t = at(x, y);
                    let dx = at(x + 1, y).height - at(x + n - 1, y).height;
                    let dy = at(x, y + n - 1).height - at(x, y + 1).height;
                    let v = vec3(-dx, -dy, 2. * fine).normalize();
                    let k = left + x * 3;
                    c[k..k + 3]
                        .copy_from_slice(&crate::atlas::srgb(t.color.clamp(Vec3::ZERO, Vec3::ONE)));
                    m[k..k + 3].copy_from_slice(
                        &v.to_array().map(|v| ((v * 0.5 + 0.5) * 255.).round() as u8),
                    );
                    r[k..k + 3].fill((t.rough.clamp(0., 1.) * 255.) as u8);
                }
            });
    }
    // An empty corner of the sheet takes the color of its neighbor.
    if used.len() == 3 {
        let (n, row) = (plan.res, side * 3);
        for t in [&mut color, &mut normal, &mut rough] {
            for y in n..2 * n {
                t.rgb.copy_within(y * row..y * row + n * 3, y * row + n * 3);
            }
        }
    }
    rough.compact_red();
    Ok(Made {
        build: b,
        fine,
        mat: Material {
            color: [1.; 3],
            roughness: 1.,
            texture: Some(Arc::new(color)),
            maps: crate::SurfaceMaps {
                normal: Some(Arc::new(normal)),
                roughness: Some(Arc::new(rough)),
                ..Default::default()
            },
            ..Default::default()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_set_of_corners_has_one_tile_and_neighbors_fit() {
        let mut seen = tiles();
        seen.sort_unstable();
        assert!(seen.iter().enumerate().all(|(i, k)| i == *k));
        for k in 0..81 {
            let (r, c) = (k / SIDE, k % SIDE);
            let [_, tr, _, br] = window(r, c);
            let [tl, _, bl, _] = window(r, (c + 1) % SIDE);
            assert_eq!([tr, br], [tl, bl]);
            let [_, _, bl, br] = window(r, c);
            let [tl, tr, ..] = window((r + 1) % SIDE, c);
            assert_eq!([bl, br], [tl, tr]);
        }
    }
}
