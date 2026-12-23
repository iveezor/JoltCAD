//! Finished surfaces from one command. A recipe writes color, roughness,
//! metalness and relief from the same height field, and metric UVs keep every
//! part at the same real-world scale. The document style decides how much
//! detail survives: full PBR, painterly, a small palette or a flat color.
use super::*;
use glam::{IVec2, Vec2, ivec2, vec2, vec3};
use rayon::prelude::*;
use std::sync::{LazyLock, Mutex, Weak};

pub(super) const HELP: &str = "dress S recipe [tint=RRGGBB] [scale=1] [wear=.35] [relief=1] [seed=1] [size=1024] [texels=per_metre] [grain=auto|u|v] [name=material]
dress recipes";

/// Name, tile width in metres, default color, and whether grain has a direction.
const RECIPES: &[(&str, f32, u32, bool)] = &[
    ("planks", 1.2, 0x9a6b3f, true),
    ("oak", 1.0, 0xa87b4c, true),
    ("bark", 1.0, 0x5b4636, true),
    ("brick", 0.9, 0x8c5140, false),
    ("blocks", 1.6, 0x9b948a, false),
    ("cobble", 1.2, 0x7c7a76, false),
    ("concrete", 2.0, 0x9a9892, false),
    ("plaster", 2.0, 0xd8d0c2, false),
    ("tiles", 0.6, 0xdfe6e6, false),
    ("roof", 1.2, 0x8a4634, false),
    ("marble", 1.5, 0xe4e1dc, false),
    ("granite", 0.6, 0x8d8783, false),
    ("steel", 0.5, 0xb4b8bc, true),
    ("iron", 0.5, 0x4a4a4d, false),
    ("rust", 0.8, 0x8a4a26, false),
    ("paint", 0.8, 0x2f6b8a, false),
    ("copper", 0.6, 0xc4764e, false),
    ("leather", 0.4, 0x6d432b, false),
    ("fabric", 0.25, 0x6f7480, false),
    ("rubber", 0.3, 0x1d1d1f, false),
    ("plastic", 0.4, 0xc23b32, false),
    ("asphalt", 1.0, 0x3b3b3d, false),
    ("dirt", 2.0, 0x6a4f38, false),
    ("sand", 2.0, 0xc9ab7c, false),
    ("grass", 1.5, 0x4f7a2f, false),
    ("snow", 2.0, 0xeaf0f5, false),
    ("scales", 0.4, 0x4d6b46, false),
];

#[derive(Clone, Copy, Default)]
struct Texel {
    color: Vec3,
    /// Metres above the mean surface.
    height: f32,
    rough: f32,
    metal: f32,
}

fn mixed(p: IVec2, seed: u32) -> u32 {
    let a = (p.x as u32).wrapping_mul(0x8da6_b343)
        ^ (p.y as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    crate::parse::mix32(a)
}
fn hash(p: IVec2, seed: u32) -> f32 {
    mixed(p, seed) as f32 / u32::MAX as f32
}
fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Repeat a lattice step. Most lookups are already in range, and a division
/// for each would cost more than the noise itself.
fn wrap(p: IVec2, cells: IVec2) -> IVec2 {
    if p.x >= 0 && p.y >= 0 && p.x < cells.x && p.y < cells.y {
        p
    } else {
        p.rem_euclid(cells)
    }
}
/// Unit directions for gradient noise.
static TURNS: LazyLock<[Vec2; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| Vec2::from_angle(i as f32 / 256. * std::f32::consts::TAU))
});
/// Gradient noise that repeats after `cells` steps, about -1..1.
fn noise(uv: Vec2, cells: IVec2, seed: u32) -> f32 {
    let p = uv * cells.as_vec2();
    let i = p.floor();
    let f = p - i;
    let i = i.as_ivec2();
    let turns = &*TURNS;
    let w = f * f * f * (f * (f * 6. - 15.) + 10.);
    let corner = |x: i32, y: i32| {
        let h = mixed(wrap(i + ivec2(x, y), cells), seed);
        turns[(h >> 24) as usize].dot(f - vec2(x as f32, y as f32))
    };
    let a = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * w.x;
    let b = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * w.x;
    (a + (b - a) * w.y) * 1.5
}
struct Cell {
    near: f32,
    /// Distance to the border with the next cell.
    edge: f32,
    id: f32,
}
fn cells(uv: Vec2, cells: IVec2, seed: u32) -> Cell {
    let p = uv * cells.as_vec2();
    let i = p.floor().as_ivec2();
    let point = |c: IVec2| {
        let k = wrap(c, cells);
        c.as_vec2() + 0.15 + 0.7 * vec2(hash(k, seed), hash(k, seed ^ 0x55aa))
    };
    let (mut a, mut b, mut home) = (f32::MAX, f32::MAX, i);
    for y in -1..=1 {
        for x in -1..=1 {
            let c = i + ivec2(x, y);
            let d = p.distance(point(c));
            if d < a {
                (b, a, home) = (a, d, c);
            } else {
                b = b.min(d);
            }
        }
    }
    Cell {
        near: a,
        edge: (b - a) * 0.5,
        id: hash(home.rem_euclid(cells), seed ^ 0x1234),
    }
}
/// One rectangle of a running bond: position inside it, distance to its edge
/// in metres, and a stable random value.
struct Block {
    edge: f32,
    id: f32,
    row: i32,
}
fn bond(uv: Vec2, tile: f32, grid: IVec2, shift: f32, seed: u32) -> Block {
    let row = (uv.y * grid.y as f32).floor() as i32;
    let p = vec2(
        uv.x * grid.x as f32 + shift * row.rem_euclid(2) as f32,
        uv.y * grid.y as f32,
    );
    let k = ivec2(p.x.floor() as i32, row).rem_euclid(grid);
    let f = p - p.floor();
    let inside = f.min(1. - f) / grid.as_vec2() * tile;
    Block {
        edge: inside.min_element(),
        id: hash(k, seed),
        row,
    }
}

struct Brush {
    base: Vec3,
    wear: f32,
    seed: u32,
    tile: f32,
    octaves: u32,
}
impl Brush {
    fn fbm(&self, uv: Vec2, x: i32, y: i32, salt: u32) -> f32 {
        let (mut sum, mut gain, mut total) = (0., 1., 0.);
        for o in 0..self.octaves {
            sum += gain
                * noise(
                    uv,
                    ivec2(x, y) << o as i32,
                    self.seed ^ salt.wrapping_add(o * 977),
                );
            total += gain;
            gain *= 0.5;
        }
        sum / total * 1.4
    }
    /// Fine lines along U, as in timber and brushed metal.
    fn streaks(&self, uv: Vec2, x: i32, y: i32, salt: u32) -> f32 {
        noise(uv, ivec2(x, y), self.seed ^ salt) * 0.6
            + noise(uv, ivec2(x * 2, y * 3), self.seed ^ salt ^ 7) * 0.4
    }
    /// Growth rings cut lengthwise: narrow dark late wood after a slow fade,
    /// bunched and spread by the shape of the log, with fine open pores.
    fn timber(&self, uv: Vec2, board: u32, across: i32) -> (f32, f32) {
        let s = self.seed ^ board;
        let bow = noise(uv, ivec2(1, 2), s) * 1.6 + noise(uv, ivec2(3, 5), s ^ 3) * 0.35;
        let wobble = noise(uv, ivec2(5, 40), s ^ 11) * 0.22;
        let ring = (uv.y * across as f32 + bow * 1.8 + wobble).rem_euclid(1.);
        let line = ring.powi(3) * (1. - smooth(0.9, 1., ring));
        let strong = 0.55 + 0.45 * noise(uv, ivec2(2, across), s ^ 29);
        let pore = self.streaks(uv, 9, 260, s ^ 17).max(0.);
        (line * strong * 1.3, pore)
    }
    fn texel(&self, kind: &str, uv: Vec2) -> Texel {
        let (base, wear, tile, s) = (self.base, self.wear, self.tile, self.seed);
        let macro_tone = 1. + 0.12 * self.fbm(uv, 2, 2, 3);
        let fine = self.fbm(uv, 24, 24, 5);
        let mut t = Texel {
            color: base * macro_tone,
            height: 0.,
            rough: 0.7,
            metal: 0.,
        };
        match kind {
            "planks" | "oak" => {
                let boards = if kind == "oak" { 1 } else { 8 };
                let b = bond(uv, tile, ivec2(1, boards), 0.37, s);
                let board = (b.id * 1e6) as u32;
                let (ring, pore) = self.timber(uv, board, if boards == 1 { 22 } else { 40 });
                let tone = if boards == 1 { 1. } else { 0.72 + 0.5 * b.id };
                t.color *= tone * (1. - 0.42 * ring) * (1. - 0.4 * pore);
                t.color.z *= 1. - 0.12 * ring;
                t.rough = 0.5 + 0.18 * ring + 0.25 * pore;
                t.height = -0.0004 * ring - 0.0006 * pore;
                if boards > 1 {
                    let gap = 1. - smooth(0.0008, 0.0045, b.edge + 0.0008 * fine);
                    let dirt = (1. - smooth(0., 0.025, b.edge)) * wear;
                    t.color *= (1. - 0.88 * gap) * (1. - 0.45 * dirt);
                    t.height -= 0.004 * gap;
                    t.rough += 0.3 * gap;
                }
                let scuff = smooth(0.35, 0.8, self.fbm(uv, 4, 9, 40)) * wear;
                t.color = t.color.lerp(Vec3::splat(luma(t.color)) * 1.25, 0.5 * scuff);
                t.rough += 0.2 * scuff;
            }
            "bark" => {
                let warped = uv + vec2(0.04 * noise(uv, ivec2(4, 8), s), 0.02 * fine);
                let c = cells(warped, ivec2(4, 16), s);
                let ridge = smooth(0.02, 0.3, c.edge);
                t.color *= 0.35 + 0.75 * ridge * (0.75 + 0.4 * c.id) + 0.18 * fine;
                t.height = 0.018 * ridge + 0.004 * fine;
                t.rough = 0.92;
            }
            "brick" | "blocks" => {
                let brick = kind == "brick";
                let grid = if brick { ivec2(4, 12) } else { ivec2(2, 4) };
                let b = bond(uv, tile, grid, 0.5, s);
                let chip = self.fbm(uv, 14, 14, 9);
                let joint = if brick { 0.005 } else { 0.007 };
                let e = b.edge + (0.0025 + 0.004 * wear) * chip.min(0.2);
                let face = smooth(joint, joint * 2.2, e);
                let mut body = base * (0.62 + 0.62 * b.id) * macro_tone * (1. + 0.22 * fine);
                if brick {
                    // Kiln position shifts some bricks toward plum or ash.
                    let burn = smooth(0.7, 1., (b.id * 7.3).fract());
                    body = body.lerp(vec3(0.12, 0.085, 0.085), 0.65 * burn);
                }
                let mortar = vec3(0.30, 0.285, 0.26) * (1. + 0.25 * fine);
                t.color = mortar.lerp(body, face);
                t.height = 0.009 * face + (0.0012 + 0.002 * f32::from(!brick)) * fine;
                t.rough = 0.95 - 0.14 * face;
                let soot = smooth(0.1, 0.8, self.fbm(uv, 3, 2, 77)) * wear;
                t.color *= 1. - 0.45 * soot;
            }
            "cobble" => {
                let c = cells(uv + 0.006 * fine, ivec2(8, 8), s);
                let dome = smooth(0.03, 0.4, c.edge);
                let stone = base * (0.6 + 0.7 * c.id) * (1. + 0.25 * fine);
                let soil = vec3(0.09, 0.075, 0.055) * (1. + 0.4 * fine);
                t.color = soil.lerp(stone, smooth(0.03, 0.1, c.edge));
                t.height = 0.028 * dome.sqrt() + 0.0015 * fine;
                t.rough = 0.92 - 0.25 * dome;
            }
            "concrete" | "plaster" => {
                let rough = kind == "concrete";
                let blot = self.fbm(uv, 3, 3, 21);
                let pit = cells(uv, ivec2(46, 46), s);
                let wide = 0.05 + 0.3 * (pit.id - 0.8).max(0.);
                let hole = (1. - smooth(wide, wide * 1.9, pit.near + 0.04 * fine))
                    * f32::from(rough && pit.id > 0.8);
                let stain = smooth(0.05, 0.9, self.fbm(uv, 5, 2, 33)) * wear;
                t.color *=
                    (1. + 0.13 * blot + 0.06 * fine) * (1. - 0.55 * hole) * (1. - 0.4 * stain);
                t.height = 0.0012 * fine + 0.002 * blot - 0.004 * hole;
                t.rough = 0.86 - 0.1 * blot;
                let crack = 1.
                    - smooth(
                        0.,
                        0.012,
                        (self.fbm(uv, 2, 2, 60)).abs() + 0.02 * (1. - wear),
                    );
                t.color *= 1. - 0.6 * crack * wear;
                t.height -= 0.002 * crack * wear;
            }
            "tiles" => {
                let b = bond(uv, tile, ivec2(4, 4), 0., s);
                let face = smooth(0.0012, 0.0034, b.edge);
                let grout = Vec3::splat(0.42 - 0.25 * wear) * (1. + 0.2 * fine);
                t.color = grout.lerp(base * (0.92 + 0.12 * b.id), face);
                t.height = 0.0022 * face + 0.0002 * self.fbm(uv, 6, 6, 8);
                t.rough = 0.9 - 0.76 * face + 0.12 * wear * face * (0.5 + 0.5 * macro_tone);
            }
            "roof" => {
                let rows = 6;
                let b = bond(uv, tile, ivec2(6, rows), 0.5, s);
                let f = (uv.y * rows as f32).fract();
                let x = (uv.x * 6. + 0.5 * b.row.rem_euclid(2) as f32).fract();
                // Each course lies over the one below, with a rounded lip.
                let lip = 0.9 - 0.3 * (2. * x - 1.).abs().powi(3);
                let over = smooth(lip, lip + 0.05, f);
                t.color = base * (0.65 + 0.6 * b.id) * macro_tone * (1. + 0.2 * fine);
                t.color *= (1. - 0.65 * over) * (0.75 + 0.35 * f);
                t.height = 0.016 * f * (1. - over) + 0.001 * fine;
                t.rough = 0.88;
            }
            "marble" => {
                let warp = vec2(self.fbm(uv, 3, 3, 4), self.fbm(uv, 3, 3, 14)) * 0.16;
                let vein = 1. - smooth(0., 0.16, self.fbm(uv + warp, 2, 3, 24).abs());
                let hair = 1. - smooth(0., 0.05, self.fbm(uv + warp, 5, 4, 34).abs());
                t.color = base * (1. - 0.05 * macro_tone);
                t.color = t.color.lerp(
                    base * vec3(0.3, 0.31, 0.34),
                    0.75 * vein.powi(2) + 0.3 * hair,
                );
                t.rough = 0.13 + 0.2 * wear * macro_tone;
            }
            "granite" => {
                let a = cells(uv, ivec2(60, 60), s);
                let b = cells(uv, ivec2(110, 110), s ^ 5);
                let fleck = 0.35 + 1.1 * a.id * (0.5 + 0.5 * b.id);
                t.color *= fleck;
                t.rough = 0.22 + 0.25 * wear + 0.1 * b.id;
                t.height = 0.0001 * a.id;
            }
            "steel" => {
                let line = self.streaks(uv, 3, 340, 2);
                let smudge = self.fbm(uv, 3, 3, 12);
                t.metal = 1.;
                t.color = base * (1. + 0.05 * line);
                t.rough = 0.3 + 0.07 * line + 0.16 * wear * (0.5 + smudge);
                t.height = 0.000025 * line;
                let scratch = 1. - smooth(0., 0.02, (noise(uv, ivec2(3, 5), s ^ 81)).abs());
                t.rough += 0.12 * scratch * wear;
            }
            "iron" => {
                t.metal = 0.92;
                t.color *= 1. + 0.15 * fine;
                t.rough = 0.56 + 0.14 * fine + 0.1 * wear;
                t.height = 0.0006 * fine + 0.0004 * self.fbm(uv, 60, 60, 6);
            }
            "rust" | "paint" | "copper" => {
                let field = match kind {
                    // Chips cluster where a broad field says the part gets hit.
                    "paint" => 0.6 * self.fbm(uv, 3, 3, 50) + 0.75 * self.fbm(uv, 13, 13, 51),
                    // Verdigris runs down and gathers in soft patches.
                    "copper" => 0.8 * self.fbm(uv, 7, 3, 50) + 0.4 * fine,
                    _ => self.fbm(uv, 5, 5, 50) + 0.35 * fine,
                };
                let cover = match kind {
                    "rust" => 0.35 + 1.1 * wear,
                    "paint" => -0.86 + 0.95 * wear,
                    _ => -0.7 + 1.2 * wear,
                };
                let soft = match kind {
                    "copper" => 0.42,
                    "paint" => 0.05,
                    _ => 0.12,
                };
                let film = smooth(-soft, soft, field + cover);
                match kind {
                    "rust" => {
                        let ore = vec3(0.36, 0.13, 0.045).lerp(base, 0.55);
                        let ore = ore * (0.55 + 0.6 * (0.5 + 0.5 * fine)) * macro_tone;
                        t.color = vec3(0.33, 0.33, 0.34).lerp(ore, film);
                        t.metal = 1. - film;
                        t.rough = 0.42 + 0.48 * film;
                        t.height = 0.0012 * film * (1. + 0.8 * fine);
                    }
                    "paint" => {
                        // Bare metal shows through chips, with rust around them.
                        let halo = smooth(-0.32, -0.02, field + cover) - film;
                        let orange = vec3(0.3, 0.11, 0.04);
                        t.color = (base * macro_tone).lerp(orange, 0.75 * halo * wear.sqrt());
                        t.color = t.color.lerp(vec3(0.38, 0.37, 0.36), film);
                        t.metal = film;
                        t.rough = 0.34 + 0.05 * fine + 0.35 * halo + 0.12 * film;
                        t.height = 0.0007 * (1. - film) + 0.00005 * fine;
                    }
                    _ => {
                        let verdigris = vec3(0.13, 0.42, 0.33) * (0.75 + 0.4 * fine);
                        let tarnish = 1. - 0.45 * smooth(-0.7, 0.1, field + cover);
                        t.color = (base * macro_tone * tarnish).lerp(verdigris, film);
                        t.metal = 1. - film;
                        t.rough = 0.3 + 0.55 * film;
                        t.height = 0.0004 * film;
                    }
                }
            }
            "leather" => {
                let c = cells(uv + 0.004 * fine, ivec2(56, 56), s);
                let pad = smooth(0.0, 0.22, c.edge);
                let rub = smooth(0.1, 0.8, self.fbm(uv, 3, 3, 70)) * wear;
                t.color *= 0.62 + 0.42 * pad + 0.5 * rub;
                t.height = 0.0005 * pad;
                t.rough = 0.62 - 0.14 * pad - 0.12 * rub;
            }
            "fabric" => {
                let n = 32.;
                let p = uv * n;
                let over = (p.x.floor() + p.y.floor()) as i32 % 2 == 0;
                let (a, b) = if over { (p.y, p.x) } else { (p.x, p.y) };
                let thread = (std::f32::consts::PI * a.fract()).sin();
                let bow = (std::f32::consts::PI * b.fract()).sin();
                let yarn = hash(ivec2(a.floor() as i32, i32::from(over)), s);
                t.color *=
                    (0.5 + 0.5 * thread * bow.sqrt()) * (0.85 + 0.3 * yarn) * (1. + 0.12 * fine);
                t.height = 0.0012 * thread * (0.4 + 0.6 * bow);
                t.rough = 0.95;
            }
            "rubber" | "plastic" => {
                let soft = kind == "rubber";
                t.height = 0.00003 * self.fbm(uv, 60, 60, 6);
                let scratch = 1. - smooth(0., 0.012, noise(uv, ivec2(7, 3), s ^ 31).abs());
                t.rough = if soft { 0.8 } else { 0.32 } + 0.05 * fine + 0.2 * scratch * wear;
                t.color *= 1. + 0.5 * wear * scratch * luma(Vec3::splat(0.1));
            }
            "asphalt" => {
                let a = cells(uv, ivec2(70, 70), s);
                let stone = smooth(0.0, 0.25, a.edge);
                t.color = base * (0.5 + 0.9 * a.id * stone) * macro_tone;
                t.height = 0.003 * stone * (0.5 + a.id);
                t.rough = 0.93 - 0.1 * stone;
            }
            "dirt" => {
                let clod = self.fbm(uv, 9, 9, 15);
                let p = cells(uv, ivec2(30, 30), s);
                let wide = 0.1 + 1.1 * (p.id - 0.78).max(0.);
                let pebble =
                    (1. - smooth(wide * 0.7, wide, p.near + 0.05 * fine)) * f32::from(p.id > 0.78);
                t.color *= 1. + 0.35 * clod + 0.15 * fine;
                t.color = t.color.lerp(
                    base.lerp(Vec3::splat(0.16), 0.6) * (0.5 + 1.2 * (p.id * 9.7).fract()),
                    pebble,
                );
                t.height = 0.014 * clod + 0.003 * fine + 0.012 * pebble;
                t.rough = 0.96 - 0.2 * pebble;
            }
            "sand" => {
                let bend = 0.05 * noise(uv, ivec2(3, 3), s) + 0.012 * fine;
                let wave = ((uv.y + bend) * 18. * std::f32::consts::TAU).sin();
                let grit = hash((uv * 1024.).as_ivec2(), s);
                t.color *= 1. + 0.07 * wave + 0.22 * (grit - 0.5);
                t.height = 0.007 * (0.5 + 0.5 * wave).powf(1.4) + 0.001 * fine;
                t.rough = 0.95;
            }
            "grass" => {
                let mut top = 0f32;
                for layer in 0..5u32 {
                    let bent = uv + vec2(0.02 * noise(uv, ivec2(9, 9), s ^ layer), 0.);
                    let lean = [0, 1, -1, 2, -2][layer as usize] as f32;
                    let q = vec2((bent.x + lean * bent.y).rem_euclid(1.), bent.y);
                    let blade = noise(q, ivec2(110, 12), s ^ (layer * 71 + 5)).max(0.);
                    top = top.max(blade * (0.7 + 0.08 * layer as f32));
                }
                let patch = 0.5 + 0.5 * self.fbm(uv, 4, 4, 90);
                let dry = vec3(0.35, 0.3, 0.09);
                t.color = base.lerp(dry, 0.35 * patch * (0.4 + wear)) * (0.22 + 1.7 * top);
                t.height = 0.02 * top;
                t.rough = 0.85;
            }
            "snow" => {
                let drift = self.fbm(uv, 3, 3, 44);
                t.color = base * (0.97 + 0.03 * drift);
                t.height = 0.018 * drift + 0.0008 * fine;
                t.rough = 0.62;
            }
            _ => {
                // Overlapping rounded scales.
                let rows = 20.;
                let mut best = (f32::MIN, 0f32, 0f32);
                for up in 0..2 {
                    let row = (uv.y * rows).floor() - up as f32;
                    let x = uv.x * 14. + 0.5 * row.rem_euclid(2.);
                    let f = vec2(x.fract() - 0.5, uv.y * rows - row - 0.6);
                    let r = (f * vec2(1.75, 1.05)).length();
                    let lift = if r < 1. {
                        1. - r * r + f.y * 0.9
                    } else {
                        f32::MIN
                    };
                    if lift > best.0 {
                        best = (
                            lift,
                            r,
                            hash(ivec2(x.floor() as i32 % 14, row.rem_euclid(rows) as i32), s),
                        );
                    }
                }
                let rim = smooth(0.65, 1., best.1);
                t.color *= (0.7 + 0.5 * best.2) * (1. - 0.6 * rim);
                t.height = 0.0016 * best.0.clamp(-1., 2.);
                t.rough = 0.42 + 0.35 * rim;
            }
        }
        t.color = t.color.clamp(Vec3::ZERO, Vec3::ONE);
        t.rough = t.rough.clamp(0.04, 1.);
        t.metal = t.metal.clamp(0., 1.);
        t
    }
}
fn luma(c: Vec3) -> f32 {
    crate::media::luma(c)
}

/// How a style treats generated surfaces.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Finish {
    /// Every map at full contrast.
    Full,
    /// Broad shapes and cleaner, more saturated color.
    Painted(f32),
    /// Few texels and few colors, no light response of their own.
    Texels {
        per_metre: f32,
        colors: usize,
        dither: bool,
    },
    Flat,
}

type Maps = [Option<Arc<Texture>>; 4];
#[derive(Clone)]
struct Skin {
    /// Color, roughness, metalness, normal.
    maps: Maps,
    color: Vec3,
    rough: f32,
    metal: f32,
}
struct Recipe<'a> {
    kind: &'a str,
    brush: Brush,
    size: u32,
    relief: f32,
    finish: Finish,
}
impl Recipe<'_> {
    fn paint(&self) -> Skin {
        let n = self.size as usize;
        // Large texels average what they cover, so thin joints stay even.
        let fine = if matches!(self.finish, Finish::Texels { .. }) {
            4
        } else {
            1
        };
        let mut px: Vec<Texel> = (0..n * n)
            .into_par_iter()
            .map(|i| {
                let corner = vec2((i % n) as f32, (i / n) as f32);
                let at = |k: usize| {
                    let q = vec2((k % fine) as f32 + 0.5, (k / fine) as f32 + 0.5) / fine as f32;
                    self.brush.texel(self.kind, (corner + q) / n as f32)
                };
                let mut t = at(0);
                for k in 1..fine * fine {
                    t.color += at(k).color;
                }
                t.color /= (fine * fine) as f32;
                t
            })
            .collect();
        let mean = |f: fn(&Texel) -> f32| px.iter().map(f).sum::<f32>() / px.len() as f32;
        let (rough, metal) = (mean(|t| t.rough), mean(|t| t.metal));
        let color = px.iter().map(|t| t.color).sum::<Vec3>() / px.len() as f32;
        let blank = |maps| Skin {
            maps,
            color,
            rough,
            metal,
        };
        let mut relief = self.relief;
        match self.finish {
            Finish::Flat => return blank(Maps::default()),
            Finish::Texels { colors, dither, .. } => {
                // Averaging softens joints. Pixel art draws them firmly.
                px.par_iter_mut().for_each(|t| {
                    t.color = (color + (t.color - color) * 1.45).clamp(Vec3::ZERO, Vec3::ONE);
                });
                let art = pixel_art(&px, n, colors, dither);
                return Skin {
                    color: Vec3::ONE,
                    ..blank([Some(Arc::new(art)), None, None, None])
                };
            }
            Finish::Painted(keep) => {
                relief *= keep;
                let gray = luma(color);
                px.par_iter_mut().for_each(|t| {
                    let c = color + (t.color - color) * (0.45 + 0.55 * keep);
                    let rich = Vec3::splat(luma(c)).lerp(c, 1.25 - 0.25 * keep);
                    t.color = (rich * (1. + 0.12 * (1. - keep) * (1. - gray)))
                        .clamp(Vec3::ZERO, Vec3::ONE);
                    t.rough = rough + (t.rough - rough) * keep;
                });
            }
            Finish::Full => {}
        }
        let texture = |channels: usize, f: &(dyn Fn(usize) -> [u8; 3] + Sync)| {
            let mut rgb = vec![0; n * n * channels];
            rgb.par_chunks_exact_mut(channels)
                .enumerate()
                .for_each(|(i, out)| out.copy_from_slice(&f(i)[..channels]));
            Arc::new(Texture {
                width: self.size,
                height: self.size,
                rgb,
            })
        };
        let byte = |x: f32| (x.clamp(0., 1.) * 255. + 0.5) as u8;
        let varies =
            |f: fn(&Texel) -> f32, mean: f32| px.iter().any(|t| (f(t) - mean).abs() > 0.012);
        let step = self.brush.tile / n as f32;
        let normal = |i: usize| {
            let (x, y) = (i % n, i / n);
            let h = |x: usize, y: usize| px[y % n * n + x % n].height;
            let dx = h(x + 1, y) - h(x + n - 1, y);
            let dy = h(x, y + 1) - h(x, y + n - 1);
            // Rows run downward while tangent-space Y points up.
            let v = vec3(-dx, dy, 2. * step / relief.max(1e-3)).normalize();
            (v * 0.5 + 0.5).to_array().map(byte)
        };
        Skin {
            maps: [
                Some(texture(3, &|i| {
                    px[i].color.to_array().map(crate::media::linear_to_srgb_u8)
                })),
                varies(|t| t.rough, rough).then(|| texture(1, &|i| [byte(px[i].rough); 3])),
                varies(|t| t.metal, metal).then(|| texture(1, &|i| [byte(px[i].metal); 3])),
                (relief > 0.).then(|| texture(3, &normal)),
            ],
            color: Vec3::ONE,
            rough,
            metal,
        }
    }
}
/// Reduce to a small palette, then enlarge whole texels so every renderer and
/// engine shows crisp squares without a special sampler.
fn pixel_art(px: &[Texel], n: usize, colors: usize, dither: bool) -> Texture {
    const BAYER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    let mut order: Vec<Vec3> = px.iter().map(|t| t.color.map(f32::sqrt)).collect();
    order.sort_by(|a, b| luma(*a).total_cmp(&luma(*b)));
    let (lo, hi) = (order.len() / 50, order.len() - 1 - order.len() / 50);
    let (dark, light) = (luma(order[lo]), luma(order[hi]).max(luma(order[lo]) + 1e-3));
    // Even steps of brightness, each with the mean color found at that level.
    let mut palette = vec![(Vec3::ZERO, 0f32); colors];
    let level = |c: Vec3| (luma(c) - dark) / (light - dark) * colors as f32;
    let slot = |x: f32| (x.floor() as i32).clamp(0, colors as i32 - 1) as usize;
    for &c in &order {
        let p = &mut palette[slot(level(c))];
        *p = (p.0 + c, p.1 + 1.);
    }
    let zoom = (512 / n).max(1);
    let side = n * zoom;
    let small: Vec<[u8; 3]> = (0..n * n)
        .map(|i| {
            let c = px[i].color.map(f32::sqrt);
            let shift = if dither {
                (BAYER[i / n % 4 * 4 + i % n % 4] as f32 + 0.5) / 16. - 0.5
            } else {
                0.
            };
            let mut k = slot(level(c) + shift);
            while palette[k].1 == 0. && k > 0 {
                k -= 1;
            }
            let (sum, count) = palette[k];
            let c = if count > 0. { sum / count } else { c };
            (c * c).to_array().map(crate::media::linear_to_srgb_u8)
        })
        .collect();
    let mut rgb = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            rgb.extend(small[y / zoom * n + x / zoom]);
        }
    }
    Texture {
        width: side as u32,
        height: side as u32,
        rgb,
    }
}

/// How a part receives a recipe.
struct Wrap {
    scale: Vec3,
    /// World down in the part's own axes.
    down: Vec3,
    tile: f32,
    grain: Option<bool>,
    directional: bool,
    shift: Vec2,
}
/// Two in-plane directions for a texture, chosen once per facing.
struct Chart {
    u: Vec3,
    v: Vec3,
}
/// Give every face metric UVs. Flat faces are laid out in their own plane and
/// curved ones along the closest axis. Courses run level and hang downward.
/// Grain follows the longer side.
fn project(mesh: &Mesh, w: &Wrap) -> Mesh {
    let at = |i: u32| Vec3::from(mesh.positions[i as usize]) * w.scale;
    let mut out = Mesh {
        indices: Vec::with_capacity(mesh.indices.len()),
        ..Default::default()
    };
    let mut seen: HashMap<(u32, u32), u32> = HashMap::with_capacity(mesh.positions.len());
    let mut charts: Vec<Chart> = Vec::new();
    let mut known: HashMap<glam::IVec3, u32> = HashMap::new();
    let (lo, hi) = mesh
        .positions
        .iter()
        .map(|&p| Vec3::from(p) * w.scale)
        .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)));
    let size = hi - lo;
    let mirror = if w.scale.x * w.scale.y * w.scale.z < 0. {
        -1.
    } else {
        1.
    };
    for face in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = face.map(at);
        let n = ((b - a).cross(c - a) * mirror).normalize_or(Vec3::Z);
        let smooth = face.iter().any(|&i| {
            let v = Vec3::from(mesh.normals[i as usize]) / w.scale;
            v.normalize_or_zero().dot(n) < 0.999
        });
        let facing = if smooth {
            let m = n.abs();
            let axis = if m.z >= m.x.max(m.y) {
                Vec3::Z
            } else if m.x >= m.y {
                Vec3::X
            } else {
                Vec3::Y
            };
            axis * n.dot(axis).signum()
        } else {
            n
        };
        let chart = *known
            .entry((facing * 200.).round().as_ivec3())
            .or_insert_with(|| {
                charts.push(chart(facing, size, w));
                charts.len() as u32 - 1
            });
        for &i in face {
            let index = *seen.entry((i, chart)).or_insert_with(|| {
                let (p, k) = (at(i), &charts[chart as usize]);
                out.positions.push(mesh.positions[i as usize]);
                out.normals.push(mesh.normals[i as usize]);
                out.uvs
                    .push((vec2(p.dot(k.u), p.dot(k.v)) / w.tile + w.shift).to_array());
                out.positions.len() as u32 - 1
            });
            out.indices.push(index);
        }
    }
    out
}
fn chart(facing: Vec3, size: Vec3, w: &Wrap) -> Chart {
    // The part axis nearest to world down keeps a turned crate's boards square.
    let level = facing.dot(w.down).abs() > 0.97;
    let hang = if level {
        let flat = if facing.z.abs() < 0.9 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        -flat
    } else {
        w.down
    };
    let mut v = (hang - facing * hang.dot(facing)).normalize();
    if facing.abs().max_element() > 0.999 {
        let m = v.abs();
        let axis = if m.x >= m.y.max(m.z) {
            Vec3::X
        } else if m.y >= m.z {
            Vec3::Y
        } else {
            Vec3::Z
        };
        v = axis * v.dot(axis).signum();
    }
    let u = facing.cross(v);
    let along = |d: Vec3| d.abs().dot(size);
    if w.grain
        .unwrap_or(w.directional && along(v) > along(u) * 1.05)
    {
        Chart { u: -v, v: u }
    } else {
        Chart { u, v }
    }
}

type Shelf = HashMap<String, ([Option<Weak<Texture>>; 4], Skin)>;
/// Recipes are pure functions of their settings. Documents share live results.
fn cached(key: &str, make: impl FnOnce() -> Skin) -> Skin {
    static SHELF: Mutex<Option<Shelf>> = Mutex::new(None);
    let found = |shelf: &Shelf| -> Option<Skin> {
        let (maps, skin) = shelf.get(key)?;
        let mut skin = skin.clone();
        for (slot, map) in skin.maps.iter_mut().zip(maps) {
            if let Some(weak) = map {
                *slot = Some(weak.upgrade()?);
            }
        }
        Some(skin)
    };
    let lock = || SHELF.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(skin) = lock().as_ref().and_then(found) {
        return skin;
    }
    let skin = make();
    let mut shelf = lock();
    let shelf = shelf.get_or_insert_default();
    shelf.retain(|_, (maps, _)| maps.iter().flatten().all(|m| m.strong_count() > 0));
    let weak = skin.maps.each_ref().map(|m| m.as_ref().map(Arc::downgrade));
    let mut bare = skin.clone();
    bare.maps = Maps::default();
    shelf.insert(key.to_owned(), (weak, bare));
    skin
}

pub(super) fn query(_: &Scene, fields: &[&str]) -> Res<Option<String>> {
    Ok(match fields {
        ["dress", "recipes"] => Some(
            RECIPES
                .iter()
                .map(|(name, tile, color, _)| format!("{name} {tile}m {color:06X}"))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        _ => None,
    })
}
pub(super) fn edit(s: &mut Scene, fields: &[&str], _: &Path) -> Res<bool> {
    let ["dress", target, kind, opts @ ..] = fields else {
        return if fields.first() == Some(&"dress") {
            Err(HELP.lines().next().unwrap().into())
        } else {
            Ok(false)
        };
    };
    let &(kind, width, color, directional) =
        RECIPES.iter().find(|r| r.0 == *kind).ok_or_else(|| {
            let names: Vec<_> = RECIPES.iter().map(|r| r.0).collect();
            format!("dress recipe is {}", names.join(" "))
        })?;
    let mut o = crate::parse::Options::parse(
        opts,
        &[
            "tint", "scale", "wear", "relief", "seed", "size", "texels", "grain", "name",
        ],
    )?;
    let style = s.style.map_or(Finish::Full, |k| k.surface());
    let base = match o.take("tint") {
        Some(hex) => crate::parse::hex_linear(hex)?,
        None => crate::parse::hex_linear(&format!("{color:06X}"))?,
    };
    let scale = o.number("scale", 0.01, 100.)?.unwrap_or(1.);
    let wear = o.number("wear", 0., 1.)?.unwrap_or(match style {
        Finish::Full => 0.35,
        _ => 0.15,
    });
    let relief = o.number("relief", 0., 10.)?.unwrap_or(1.);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let texels = o.number("texels", 1., 1024.)?;
    let size = o.count("size", 16, 2048)?;
    let grain = match o.take("grain") {
        None | Some("auto") => None,
        Some("u") => Some(false),
        Some("v") => Some(true),
        _ => return Err("grain is auto, u or v".into()),
    };
    let name = o.take("name");
    o.finish()?;
    let finish = match (style, texels) {
        (Finish::Texels { colors, dither, .. }, Some(per_metre)) => Finish::Texels {
            per_metre,
            colors,
            dither,
        },
        (_, Some(per_metre)) => Finish::Texels {
            per_metre,
            colors: 16,
            dither: false,
        },
        (style, None) => style,
    };
    // Broad shapes read better in a painted or pixel style.
    let stretch = match finish {
        Finish::Painted(keep) => 1.6 - 0.6 * keep,
        Finish::Texels { per_metre, .. } => (48. / per_metre).clamp(1., 3.),
        _ => 1.,
    };
    let mut tile = width * scale * stretch;
    let pixels = match finish {
        Finish::Texels { per_metre, .. } => {
            tile = tile.max(16. / per_metre);
            let n = (tile * per_metre).round().clamp(8., 256.);
            tile = n / per_metre;
            n as u32
        }
        Finish::Flat => 64,
        Finish::Painted(_) => size.unwrap_or(512) as u32,
        // Keep room for more recipes once a scene holds several.
        Finish::Full => size.unwrap_or_else(|| {
            let used = s.texture_bytes() as f32 / crate::resources::texture_limit() as f32;
            [1024, 512, 256][usize::from(used > 0.55) + usize::from(used > 0.85)]
        }) as u32,
    };
    let recipe = Recipe {
        kind,
        brush: Brush {
            base: base.into(),
            wear,
            seed,
            tile: width * scale,
            octaves: match finish {
                Finish::Full => 5,
                _ => 3,
            },
        },
        size: pixels,
        relief,
        finish,
    };
    let key = format!("{kind} {base:?} {scale} {wear} {relief} {seed} {pixels} {finish:?}");
    let ids = s.select(target)?;
    let skin = cached(&key, || recipe.paint());
    let material = Material {
        name: None,
        finish: (kind == "fabric" && matches!(finish, Finish::Full | Finish::Painted(_))).then(
            || {
                Arc::new(crate::Finish {
                    sheen: (Vec3::from(base) * 0.5 + 0.1).to_array(),
                    sheen_rough: 0.5,
                    ..Default::default()
                })
            },
        ),
        color: skin.color.to_array(),
        metallic: skin.metal,
        roughness: skin.rough,
        texture: skin.maps[0].clone(),
        maps: crate::SurfaceMaps {
            fixed_uv: false,
            roughness: skin.maps[1].clone(),
            metallic: skin.maps[2].clone(),
            normal: skin.maps[3].clone(),
        },
        subsurface: Default::default(),
    };
    // Equal settings share a material, so repeated calls stay cheap.
    let digest = key
        .bytes()
        .fold(0u32, |h, b| crate::parse::mix32(h ^ b as u32));
    let name = match name {
        Some(name) => name.to_string(),
        None => format!("{kind}_{:04x}", digest & 0xffff),
    };
    id(&name)?;
    Arc::make_mut(&mut s.materials).insert(name.clone(), material);
    for part in &ids {
        if let Some(source) = s.linked.get(part) {
            if !ids.contains(source) {
                return Err(format!(
                    "{part} follows {source}, dress {source} too or unlink {part} first"
                ));
            }
        } else if finish != Finish::Flat {
            let o = s.get(part)?;
            // Matching boards on neighboring parts look stamped.
            let shift = if directional {
                let h = part
                    .bytes()
                    .fold(seed, |h, b| crate::parse::mix32(h ^ b as u32));
                vec2((h & 0xffff) as f32, (h >> 16) as f32) / 65536.
            } else {
                Vec2::ZERO
            };
            let wrap = Wrap {
                scale: o.scale,
                down: o.rotation.inverse() * -Vec3::Z,
                tile,
                grain,
                directional,
                shift,
            };
            let mesh = project(&o.mesh, &wrap);
            s.replace(part, Arc::new(mesh))?;
        }
        Arc::make_mut(&mut s.objects).get_mut(part).unwrap().mat = name.clone();
    }
    s.prune_generated()?;
    Ok(true)
}
