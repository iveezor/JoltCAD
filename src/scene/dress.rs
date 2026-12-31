//! Finished surfaces from one command. A recipe writes color, roughness,
//! metalness and relief from the same height field, and metric UVs keep every
//! part at the same real-world scale. The document style decides how much
//! detail survives: full PBR, painterly, a small palette or a flat color.
use super::*;
use glam::{IVec2, Vec2, Vec4, ivec2, vec2, vec3, vec4};
use rayon::prelude::*;
use std::sync::{LazyLock, Mutex, Weak};

pub(super) const HELP: &str = "dress S recipe [tint=RRGGBB] [scale=1] [wear=.35] [relief=1] [seed=1] [size=1024] [texels=per_metre] [grain=auto|u|v] [name=material] | glass|water|velvet|wax|chrome.. [tint=RRGGBB] [rough=] [name=] | feather|foliage [tint= tip=RRGGBB] (along each part)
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
    ("rock", 1.6, 0x8b857b, false),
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

/// Surfaces made by light alone: name, color, metalness, roughness and the
/// finish on top. They need no picture.
type Clear = (&'static str, u32, f32, f32, fn(Vec3) -> crate::Finish);
const CLEAR: &[Clear] = &[
    ("glass", 0xf3faf8, 0., 0.03, |c| solid(c, 1., 1.5, 0.004)),
    ("frosted", 0xeef4f3, 0., 0.42, |c| solid(c, 1., 1.5, 0.004)),
    ("liquid", 0x3fae6a, 0., 0.05, |c| crate::Finish {
        emission: c.to_array(),
        strength: 0.06,
        distance: 0.06,
        ..solid(c, 0.55, 1.34, 0.04)
    }),
    ("water", 0xa9dcd6, 0., 0.03, |c| crate::Finish {
        attenuation: (c * c).to_array(),
        distance: 0.6,
        ..solid(c, 0.88, 1.33, 0.2)
    }),
    ("ice", 0xd3ecf5, 0., 0.16, |c| solid(c, 0.75, 1.31, 0.05)),
    ("gem", 0xc01f3c, 0., 0.02, |c| crate::Finish {
        emission: c.to_array(),
        strength: 0.08,
        ..solid(c, 0.8, 1.9, 0.01)
    }),
    ("lens", 0x0b0f1c, 0., 0.02, |_| crate::Finish {
        coat: 1.,
        coat_rough: 0.02,
        iridescence: 0.85,
        film_nm: 420.,
        ..Default::default()
    }),
    ("velvet", 0x6d1022, 0., 0.92, |c| crate::Finish {
        sheen: (c * 2.2 + 0.2).min(Vec3::ONE).to_array(),
        sheen_rough: 0.3,
        ..Default::default()
    }),
    ("satin", 0xb48a9e, 0., 0.34, |c| crate::Finish {
        sheen: (c * 0.8 + 0.15).min(Vec3::ONE).to_array(),
        sheen_rough: 0.25,
        anisotropy: 0.6,
        ..Default::default()
    }),
    ("wax", 0xefdcb4, 0., 0.42, |c| crate::Finish {
        scatter: [0.01, 0.004, 0.002],
        emission: (c * vec3(1., 0.72, 0.4)).to_array(),
        strength: 0.1,
        coat: 0.25,
        coat_rough: 0.3,
        ..Default::default()
    }),
    ("porcelain", 0xf0ece4, 0., 0.3, |_| coated(0.04, 0.)),
    ("lacquer", 0x8c1518, 0., 0.32, |_| coated(0.05, 0.)),
    ("car-paint", 0xa81e22, 0., 0.36, |_| coated(0.04, 0.3)),
    ("chrome", 0xdcdee0, 1., 0.06, |_| Default::default()),
    ("silver", 0xd9d5cc, 1., 0.2, |_| Default::default()),
    ("gold", 0xe8b04a, 1., 0.2, |_| Default::default()),
    ("brass", 0xc79a4b, 1., 0.27, |_| Default::default()),
    ("foil", 0xd8dadc, 1., 0.3, |_| crate::Finish {
        anisotropy: 0.5,
        ..Default::default()
    }),
];
fn solid(color: Vec3, clear: f32, ior: f32, thickness: f32) -> crate::Finish {
    crate::Finish {
        transmission: clear,
        ior,
        thickness,
        attenuation: color.to_array(),
        distance: thickness.max(0.01) * 4.,
        ..Default::default()
    }
}
fn coated(coat_rough: f32, flakes: f32) -> crate::Finish {
    crate::Finish {
        coat: 1.,
        coat_rough,
        flakes,
        ..Default::default()
    }
}
/// A look of light alone on every part of the selection.
fn clear(s: &mut Scene, target: &str, kind: &Clear, opts: &[&str]) -> Res<()> {
    let &(kind, color, metallic, roughness, finish) = kind;
    let mut o = crate::parse::Options::parse(opts, &["tint", "name", "rough"])?;
    let tint = o.take("tint").map(str::to_owned);
    let base = tint.unwrap_or_else(|| format!("{color:06X}"));
    let color = crate::parse::hex_linear(&base)?;
    let roughness = o.number("rough", 0., 1.)?.unwrap_or(roughness);
    let name = match o.take("name") {
        Some(name) => name.to_owned(),
        None if roughness == kind_rough(kind) => format!("{kind}_{}", base.to_lowercase()),
        None => format!("{kind}_{}_{:.0}", base.to_lowercase(), roughness * 100.),
    };
    o.finish()?;
    id(&name)?;
    let ids = s.select(target)?;
    let finish = finish(color.into());
    let material = Material {
        name: None,
        finish: (metallic == 0. || finish.anisotropy > 0.).then(|| Arc::new(finish)),
        color,
        metallic,
        roughness,
        texture: None,
        maps: Default::default(),
        subsurface: Default::default(),
    };
    Arc::make_mut(&mut s.materials).insert(name.clone(), material);
    for part in &ids {
        Arc::make_mut(&mut s.objects).get_mut(part).unwrap().mat = name.clone();
    }
    s.prune_generated()
}
fn kind_rough(kind: &str) -> f32 {
    CLEAR.iter().find(|r| r.0 == kind).map_or(0., |r| r.3)
}

pub(super) fn names() -> String {
    let words = |all: Vec<&str>| all.join(" ");
    format!(
        "{} feather foliage | light alone, no picture: {}",
        words(RECIPES.iter().map(|r| r.0).collect()),
        words(CLEAR.iter().map(|r| r.0).collect())
    )
}
/// Recipes with a grain that a formula can ask for, also by an everyday name.
pub(super) fn grain(name: &str) -> Option<&'static str> {
    let name = match name {
        "wood" => "oak",
        "cloth" => "fabric",
        "metal_grain" | "brushed" => "steel",
        "stone" => "rock",
        n => n,
    };
    RECIPES.iter().map(|r| r.0).find(|r| *r == name)
}
pub(super) fn known(kind: &str) -> bool {
    RECIPES.iter().any(|r| r.0 == kind) || CLEAR.iter().any(|r| r.0 == kind)
}
/// Laid along each part instead of over it.
const BLADES: [&str; 2] = ["feather", "foliage"];
#[derive(Clone, Copy, Default)]
pub(super) struct Texel {
    pub color: Vec3,
    /// Metres above the mean surface.
    pub height: f32,
    pub rough: f32,
    pub metal: f32,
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
/// Lattice values around a point, kept because the next texel usually falls
/// between the same corners.
#[derive(Clone, Copy)]
struct Corners {
    cells: IVec2,
    seed: u32,
    at: IVec2,
    x: Vec4,
    y: Vec4,
}
#[derive(Clone, Copy)]
struct Points {
    cells: IVec2,
    seed: u32,
    at: IVec2,
    x: [f32; 9],
    y: [f32; 9],
}
/// A recipe looks things up in the same order for every texel, so its n-th
/// lookup starts from what the n-th lookup of the last texel found.
struct Memo {
    turn: usize,
    corners: [Corners; 64],
    points: [Points; 4],
    point: usize,
}
impl Memo {
    fn new() -> Self {
        let none = IVec2::ZERO;
        Self {
            turn: 0,
            corners: [Corners {
                cells: none,
                seed: 0,
                at: none,
                x: Vec4::ZERO,
                y: Vec4::ZERO,
            }; 64],
            points: [Points {
                cells: none,
                seed: 0,
                at: none,
                x: [0.; 9],
                y: [0.; 9],
            }; 4],
            point: 0,
        }
    }
    fn restart(&mut self) {
        (self.turn, self.point) = (0, 0);
    }
    /// Gradient noise that repeats after `cells` steps, about -1..1.
    fn noise(&mut self, uv: Vec2, cells: IVec2, seed: u32) -> f32 {
        let p = uv * cells.as_vec2();
        let i = p.floor();
        let f = p - i;
        let at = i.as_ivec2();
        let w = f * f * f * (f * (f * 6. - 15.) + 10.);
        let c = &mut self.corners[self.turn & 63];
        self.turn += 1;
        if c.at != at || c.seed != seed || c.cells != cells {
            let turns = &*TURNS;
            let g = [ivec2(0, 0), ivec2(1, 0), ivec2(0, 1), ivec2(1, 1)]
                .map(|d| turns[(mixed(wrap(at + d, cells), seed) >> 24) as usize]);
            *c = Corners {
                cells,
                seed,
                at,
                x: Vec4::from_array(g.map(|g| g.x)),
                y: Vec4::from_array(g.map(|g| g.y)),
            };
        }
        let v = c.x * (Vec4::splat(f.x) - vec4(0., 1., 0., 1.))
            + c.y * (Vec4::splat(f.y) - vec4(0., 0., 1., 1.));
        let a = v.x + (v.y - v.x) * w.x;
        let b = v.z + (v.w - v.z) * w.x;
        (a + (b - a) * w.y) * 1.5
    }
    fn cells(&mut self, uv: Vec2, cells: IVec2, seed: u32) -> Cell {
        let p = uv * cells.as_vec2();
        let i = p.floor().as_ivec2();
        let c = &mut self.points[self.point & 3];
        self.point += 1;
        if c.at != i || c.seed != seed || c.cells != cells {
            (c.cells, c.seed, c.at) = (cells, seed, i);
            for k in 0..9 {
                let at = i + ivec2(k % 3 - 1, k / 3 - 1);
                let h = wrap(at, cells);
                let q = at.as_vec2() + 0.15 + 0.7 * vec2(hash(h, seed), hash(h, seed ^ 0x55aa));
                (c.x[k as usize], c.y[k as usize]) = (q.x, q.y);
            }
        }
        let mut far = [0f32; 9];
        for (k, d) in far.iter_mut().enumerate() {
            let (x, y) = (p.x - c.x[k], p.y - c.y[k]);
            *d = (x * x + y * y).sqrt();
        }
        let (mut a, mut b, mut home) = (f32::MAX, f32::MAX, 4);
        for (k, d) in far.into_iter().enumerate() {
            if d < a {
                (b, a, home) = (a, d, k as i32);
            } else {
                b = b.min(d);
            }
        }
        let home = i + ivec2(home % 3 - 1, home / 3 - 1);
        Cell {
            near: a,
            edge: (b - a) * 0.5,
            id: hash(home.rem_euclid(cells), seed ^ 0x1234),
        }
    }
}
struct Cell {
    near: f32,
    /// Distance to the border with the next cell.
    edge: f32,
    id: f32,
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
    fn fbm(&self, m: &mut Memo, uv: Vec2, x: i32, y: i32, salt: u32) -> f32 {
        let (mut sum, mut gain, mut total) = (0., 1., 0.);
        for o in 0..self.octaves {
            sum += gain
                * m.noise(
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
    fn streaks(&self, m: &mut Memo, uv: Vec2, x: i32, y: i32, salt: u32) -> f32 {
        m.noise(uv, ivec2(x, y), self.seed ^ salt) * 0.6
            + m.noise(uv, ivec2(x * 2, y * 3), self.seed ^ salt ^ 7) * 0.4
    }
    /// Growth rings cut lengthwise: narrow dark late wood after a slow fade,
    /// bunched and spread by the shape of the log, with fine open pores.
    fn timber(&self, m: &mut Memo, uv: Vec2, board: u32, across: i32) -> (f32, f32) {
        let s = self.seed ^ board;
        let bow = m.noise(uv, ivec2(1, 2), s) * 1.6 + m.noise(uv, ivec2(3, 5), s ^ 3) * 0.35;
        let wobble = m.noise(uv, ivec2(5, 40), s ^ 11) * 0.22;
        let ring = (uv.y * across as f32 + bow * 1.8 + wobble).rem_euclid(1.);
        let line = ring.powi(3) * (1. - smooth(0.9, 1., ring));
        let strong = 0.55 + 0.45 * m.noise(uv, ivec2(2, across), s ^ 29);
        let pore = self.streaks(m, uv, 9, 260, s ^ 17).max(0.);
        (line * strong * 1.3, pore)
    }
    fn texel(&self, m: &mut Memo, kind: &str, uv: Vec2) -> Texel {
        let (base, wear, tile, s) = (self.base, self.wear, self.tile, self.seed);
        let macro_tone = 1. + 0.12 * self.fbm(m, uv, 2, 2, 3);
        // Recipes that show no fine grain skip its cost.
        let fine = match kind {
            "marble" | "granite" | "steel" | "asphalt" | "grass" | "scales" => 0.,
            _ => self.fbm(m, uv, 24, 24, 5),
        };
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
                let (ring, pore) = self.timber(m, uv, board, if boards == 1 { 22 } else { 40 });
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
                let scuff = smooth(0.35, 0.8, self.fbm(m, uv, 4, 9, 40)) * wear;
                t.color = t.color.lerp(Vec3::splat(luma(t.color)) * 1.25, 0.5 * scuff);
                t.rough += 0.2 * scuff;
            }
            "bark" => {
                let warped = uv + vec2(0.04 * m.noise(uv, ivec2(4, 8), s), 0.02 * fine);
                let c = m.cells(warped, ivec2(4, 16), s);
                let ridge = smooth(0.02, 0.3, c.edge);
                t.color *= 0.35 + 0.75 * ridge * (0.75 + 0.4 * c.id) + 0.18 * fine;
                t.height = 0.018 * ridge + 0.004 * fine;
                t.rough = 0.92;
            }
            "brick" | "blocks" => {
                let brick = kind == "brick";
                let grid = if brick { ivec2(4, 12) } else { ivec2(2, 4) };
                let b = bond(uv, tile, grid, 0.5, s);
                let chip = self.fbm(m, uv, 14, 14, 9);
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
                let soot = smooth(0.1, 0.8, self.fbm(m, uv, 3, 2, 77)) * wear;
                t.color *= 1. - 0.45 * soot;
            }
            "cobble" => {
                let c = m.cells(uv + 0.006 * fine, ivec2(8, 8), s);
                let dome = smooth(0.03, 0.4, c.edge);
                let stone = base * (0.6 + 0.7 * c.id) * (1. + 0.25 * fine);
                let soil = vec3(0.09, 0.075, 0.055) * (1. + 0.4 * fine);
                t.color = soil.lerp(stone, smooth(0.03, 0.1, c.edge));
                t.height = 0.028 * dome.sqrt() + 0.0015 * fine;
                t.rough = 0.92 - 0.25 * dome;
            }
            "concrete" | "plaster" => {
                let rough = kind == "concrete";
                let blot = self.fbm(m, uv, 3, 3, 21);
                let pit = m.cells(uv, ivec2(46, 46), s);
                let wide = 0.05 + 0.3 * (pit.id - 0.8).max(0.);
                let hole = (1. - smooth(wide, wide * 1.9, pit.near + 0.04 * fine))
                    * f32::from(rough && pit.id > 0.8);
                let stain = smooth(0.05, 0.9, self.fbm(m, uv, 5, 2, 33)) * wear;
                t.color *=
                    (1. + 0.13 * blot + 0.06 * fine) * (1. - 0.55 * hole) * (1. - 0.4 * stain);
                t.height = 0.0012 * fine + 0.002 * blot - 0.004 * hole;
                t.rough = 0.86 - 0.1 * blot;
                let crack = 1.
                    - smooth(
                        0.,
                        0.012,
                        (self.fbm(m, uv, 2, 2, 60)).abs() + 0.02 * (1. - wear),
                    );
                t.color *= 1. - 0.6 * crack * wear;
                t.height -= 0.002 * crack * wear;
            }
            "tiles" => {
                let b = bond(uv, tile, ivec2(4, 4), 0., s);
                let face = smooth(0.0012, 0.0034, b.edge);
                let grout = Vec3::splat(0.42 - 0.25 * wear) * (1. + 0.2 * fine);
                t.color = grout.lerp(base * (0.92 + 0.12 * b.id), face);
                t.height = 0.0022 * face + 0.0002 * self.fbm(m, uv, 6, 6, 8);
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
                let warp = vec2(self.fbm(m, uv, 3, 3, 4), self.fbm(m, uv, 3, 3, 14)) * 0.16;
                let vein = 1. - smooth(0., 0.16, self.fbm(m, uv + warp, 2, 3, 24).abs());
                let hair = 1. - smooth(0., 0.05, self.fbm(m, uv + warp, 5, 4, 34).abs());
                t.color = base * (1. - 0.05 * macro_tone);
                t.color = t.color.lerp(
                    base * vec3(0.3, 0.31, 0.34),
                    0.75 * vein.powi(2) + 0.3 * hair,
                );
                t.rough = 0.13 + 0.2 * wear * macro_tone;
            }
            "granite" => {
                let a = m.cells(uv, ivec2(60, 60), s);
                let b = m.cells(uv, ivec2(110, 110), s ^ 5);
                let fleck = 0.35 + 1.1 * a.id * (0.5 + 0.5 * b.id);
                t.color *= fleck;
                t.rough = 0.22 + 0.25 * wear + 0.1 * b.id;
                t.height = 0.0001 * a.id;
            }
            "rock" => {
                let patch = self.fbm(m, uv, 5, 5, 61);
                let grit = self.fbm(m, uv, 90, 90, 67);
                let pit = smooth(0.25, 0.7, self.fbm(m, uv, 38, 38, 71));
                // Warm and cool stone side by side, darker in the pores.
                t.color *= vec3(1.05, 1., 0.93).lerp(vec3(0.93, 0.98, 1.06), 0.5 + 0.7 * patch);
                t.color *= (1. + 0.28 * patch + 0.16 * fine + 0.16 * grit) * (1. - 0.4 * pit);
                let pale = smooth(0.3, 0.75, self.fbm(m, uv, 7, 7, 83)) * wear;
                t.color = t.color.lerp(Vec3::splat(luma(t.color) * 1.5), 0.6 * pale);
                t.rough = 0.86 + 0.06 * fine;
                t.height = 0.0022 * fine + 0.0007 * grit - 0.0018 * pit;
            }
            "steel" => {
                let line = self.streaks(m, uv, 3, 340, 2);
                let smudge = self.fbm(m, uv, 3, 3, 12);
                t.metal = 1.;
                t.color = base * (1. + 0.05 * line);
                t.rough = 0.3 + 0.07 * line + 0.16 * wear * (0.5 + smudge);
                t.height = 0.000025 * line;
                let scratch = 1. - smooth(0., 0.02, (m.noise(uv, ivec2(3, 5), s ^ 81)).abs());
                t.rough += 0.12 * scratch * wear;
            }
            "iron" => {
                t.metal = 0.92;
                t.color *= 1. + 0.15 * fine;
                t.rough = 0.56 + 0.14 * fine + 0.1 * wear;
                t.height = 0.0006 * fine + 0.0004 * self.fbm(m, uv, 60, 60, 6);
            }
            "rust" | "paint" | "copper" => {
                let field = match kind {
                    // Chips cluster where a broad field says the part gets hit.
                    "paint" => 0.6 * self.fbm(m, uv, 3, 3, 50) + 0.75 * self.fbm(m, uv, 13, 13, 51),
                    // Verdigris runs down and gathers in soft patches.
                    "copper" => 0.8 * self.fbm(m, uv, 7, 3, 50) + 0.4 * fine,
                    _ => self.fbm(m, uv, 5, 5, 50) + 0.35 * fine,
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
                let c = m.cells(uv + 0.004 * fine, ivec2(56, 56), s);
                let pad = smooth(0.0, 0.22, c.edge);
                let rub = smooth(0.1, 0.8, self.fbm(m, uv, 3, 3, 70)) * wear;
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
                t.height = 0.00003 * self.fbm(m, uv, 60, 60, 6);
                let scratch = 1. - smooth(0., 0.012, m.noise(uv, ivec2(7, 3), s ^ 31).abs());
                t.rough = if soft { 0.8 } else { 0.32 } + 0.05 * fine + 0.2 * scratch * wear;
                t.color *= 1. + 0.5 * wear * scratch * luma(Vec3::splat(0.1));
            }
            "asphalt" => {
                let a = m.cells(uv, ivec2(70, 70), s);
                let stone = smooth(0.0, 0.25, a.edge);
                t.color = base * (0.5 + 0.9 * a.id * stone) * macro_tone;
                t.height = 0.003 * stone * (0.5 + a.id);
                t.rough = 0.93 - 0.1 * stone;
            }
            "dirt" => {
                let clod = self.fbm(m, uv, 9, 9, 15);
                let p = m.cells(uv, ivec2(30, 30), s);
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
                let bend = 0.05 * m.noise(uv, ivec2(3, 3), s) + 0.012 * fine;
                let wave = ((uv.y + bend) * 18. * std::f32::consts::TAU).sin();
                let grit = hash((uv * 1024.).as_ivec2(), s);
                t.color *= 1. + 0.07 * wave + 0.22 * (grit - 0.5);
                t.height = 0.007 * (0.5 + 0.5 * wave).powf(1.4) + 0.001 * fine;
                t.rough = 0.95;
            }
            "grass" => {
                let mut top = 0f32;
                for layer in 0..5u32 {
                    let bent = uv + vec2(0.02 * m.noise(uv, ivec2(9, 9), s ^ layer), 0.);
                    let lean = [0, 1, -1, 2, -2][layer as usize] as f32;
                    let q = vec2((bent.x + lean * bent.y).rem_euclid(1.), bent.y);
                    let blade = m.noise(q, ivec2(110, 12), s ^ (layer * 71 + 5)).max(0.);
                    top = top.max(blade * (0.7 + 0.08 * layer as f32));
                }
                let patch = 0.5 + 0.5 * self.fbm(m, uv, 4, 4, 90);
                let dry = vec3(0.35, 0.3, 0.09);
                t.color = base.lerp(dry, 0.35 * patch * (0.4 + wear)) * (0.22 + 1.7 * top);
                t.height = 0.02 * top;
                t.rough = 0.85;
            }
            "snow" => {
                let drift = self.fbm(m, uv, 3, 3, 44);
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
/// A recipe seen as a solid: drawn on three planes and mixed where a surface
/// turns, for models that carry their own texture layout.
pub(super) struct Solid {
    kind: String,
    brush: Brush,
    directional: bool,
    pub color: Vec3,
    /// How much of the finest grain is left.
    weave: f32,
    texel: f32,
}
impl Solid {
    /// `texel` is the size of a picture point: grain never gets finer than the
    /// picture can hold.
    pub fn new(
        kind: &str,
        color: Option<Vec3>,
        scale: f32,
        seed: u32,
        wear: f32,
        texel: f32,
    ) -> Self {
        let r = RECIPES.iter().find(|r| r.0 == kind).unwrap_or(&RECIPES[0]);
        let rgb = [r.2 >> 16, r.2 >> 8, r.2].map(|c| c as u8);
        let base = color.unwrap_or(Vec3::from(rgb.map(crate::media::srgb_to_linear_u8)));
        let grains = match r.0 {
            "granite" | "leather" => 60.,
            "asphalt" => 70.,
            "fabric" => 36.,
            _ => 0.,
        };
        // Pores of 3 mm, larger ones on a jacket or a bag look like scales.
        let fine = if r.0 == "leather" { 0.42 } else { 1. };
        let wanted = r.1 * scale * fine;
        // Threads and pores fade away where a picture has no room for them.
        let (room, fades) = match r.0 {
            "fabric" => (3.5, 2),
            "leather" => (4., 1),
            _ => (6., 0),
        };
        let least = room * grains * texel;
        let weave = (wanted / least.max(1e-9)).min(1.).powi(fades);
        Self {
            weave,
            texel,
            kind: r.0.into(),
            brush: Brush {
                base,
                wear,
                seed,
                tile: wanted.max(least),
                octaves: 4,
            },
            directional: r.3,
            color: base,
        }
    }
    /// Cut from a real log: rings around a heart beside the part, wide where a
    /// face touches them, arcs on the ends, and short open pores.
    fn log(&self, p: Vec3, long: usize) -> Texel {
        use super::coat::noise::{fbm, noise, unit};
        let (base, s) = (self.color, self.brush.seed);
        let (texel, tile) = (self.texel, self.brush.tile);
        let ring = (0.0085 * tile).max(5. * texel);
        let along = p[long];
        let (x, y) = (p[(long + 1) % 3], p[(long + 2) % 3]);
        // Everything in a trunk is far longer than it is wide.
        let q = vec3(x, y, along * 0.07) / ring;
        let bend = 5. * noise(q * 0.045, s) + 1.6 * noise(q * 0.16, s ^ 3) + 0.22 * noise(q, s ^ 5);
        let heart = vec2(x / ring - 12.7, y / ring + 7.3);
        let far = heart.length() + bend + 200.;
        let year = far.floor();
        let f = far - year;
        let kind = unit(crate::parse::mix32(year as u32 ^ s.wrapping_mul(0x9e37)));
        // Pale spring wood darkens slowly and ends at once.
        let late = f.powi(3) * (1. - smooth(0.86, 1., f)) * (0.35 + 0.95 * kind);
        let room = |wide: f32| smooth(1.2, 2.6, wide / texel.max(1e-9));
        let thin = (0.0011 * tile).max(2. * texel);
        let hole = noise(vec3(x, y, along * 0.045) / thin, s ^ 17);
        let pore = smooth(0.36, 0.6, hole) * (1. - 0.6 * f) * room(thin);
        let fiber = noise(vec3(x, y, along * 0.02) / (2.2 * thin), s ^ 19);
        let broad = fbm(q * 0.09, 2, s ^ 23);
        let mut t = Texel {
            color: base * (1.06 + 0.16 * broad + 0.07 * fiber),
            height: -0.00005 * late - 0.0002 * pore,
            rough: 0.46 + 0.1 * late + 0.25 * pore + 0.04 * fiber,
            metal: 0.,
        };
        t.color *= Vec3::ONE.lerp(vec3(0.56, 0.47, 0.4), (0.85 * late).min(1.));
        t.color *= 1. - 0.5 * pore;
        t.color = t.color.clamp(Vec3::ZERO, Vec3::ONE);
        t
    }
    /// `p` in meters and `n` in the frame of the part, `long` its longest axis.
    pub fn at(&self, p: Vec3, n: Vec3, long: usize) -> Texel {
        if self.kind == "oak" {
            return self.log(p, long);
        }
        thread_local! {
            static MEMO: std::cell::RefCell<Memo> = std::cell::RefCell::new(Memo::new());
        }
        // Threads of one direction run on over a bend and only the others
        // change, so cloth turns sharply and its planes are in step.
        let cloth = self.kind == "fabric";
        let mut w = n.abs().powf(if cloth { 48. } else { 12. });
        w /= w.element_sum().max(1e-20);
        MEMO.with_borrow_mut(|memo| {
            let mut out = Texel::default();
            let mut sum = 0.;
            for k in 0..3 {
                if w[k] < 0.04 {
                    continue;
                }
                let (a, b) = [(1, 2), (0, 2), (0, 1)][k];
                // Grain runs along the part, courses run level.
                let (a, b) = if self.directional && long == b {
                    (b, a)
                } else {
                    (a, b)
                };
                let shift = if cloth { 0. } else { 0.37 * k as f32 };
                let uv = vec2(p[a], -p[b]) / self.brush.tile + shift;
                let uv = uv - uv.floor();
                memo.restart();
                let t = self.brush.texel(memo, &self.kind, uv);
                out.color += t.color * w[k];
                out.height += t.height * w[k];
                out.rough += t.rough * w[k];
                out.metal += t.metal * w[k];
                sum += w[k];
            }
            out.color /= sum;
            out.height /= sum;
            out.rough /= sum;
            out.metal /= sum;
            out.color = self.color.lerp(out.color, 0.15 + 0.85 * self.weave);
            out.height *= self.weave;
            out
        })
    }
}
fn luma(c: Vec3) -> f32 {
    crate::media::luma(c)
}

/// One tiling recipe, looked up point by point for pictures of many tiles.
pub(super) struct Tile {
    kind: &'static str,
    brush: Brush,
    mean: Vec3,
    /// How much fine contrast a painted style keeps, 1 is all of it.
    keep: f32,
}
pub(super) struct TileMemo(Memo);
impl TileMemo {
    pub fn new() -> Self {
        Self(Memo::new())
    }
    /// Noise that repeats with the tile, about -1..1.
    pub fn noise(&mut self, uv: Vec2, seed: u32) -> f32 {
        self.0.restart();
        [(3, 0.5), (7, 0.32), (19, 0.18)]
            .iter()
            .map(|&(n, k)| k * self.0.noise(uv, ivec2(n, n), seed ^ n as u32))
            .sum::<f32>()
            * 1.5
    }
}
impl Tile {
    pub fn new(kind: &'static str, base: Vec3, seed: u32, tile: f32, keep: f32) -> Self {
        let brush = Brush {
            base,
            wear: 0.35,
            seed,
            tile,
            octaves: 4,
        };
        let mut memo = Memo::new();
        let n = 24;
        let mean = (0..n * n)
            .map(|i| {
                memo.restart();
                let uv = (vec2((i % n) as f32, (i / n) as f32) + 0.5) / n as f32;
                brush.texel(&mut memo, kind, uv).color
            })
            .sum::<Vec3>()
            / (n * n) as f32;
        Self {
            kind,
            brush,
            mean,
            keep,
        }
    }
    pub fn at(&self, memo: &mut TileMemo, uv: Vec2) -> Texel {
        memo.0.restart();
        let mut t = self.brush.texel(&mut memo.0, self.kind, uv);
        // The recipe may be darker than its color, the ground should not be.
        let lift = luma(self.brush.base) / luma(self.mean).max(1e-4);
        let c = (self.mean + (t.color - self.mean) * (0.45 + 0.55 * self.keep)) * lift;
        t.color = Vec3::splat(luma(c)).lerp(c, 1.25 - 0.25 * self.keep);
        t.height *= self.keep;
        t
    }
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
            .map_init(Memo::new, |memo, i| {
                let corner = vec2((i % n) as f32, (i / n) as f32);
                let mut at = |k: usize| {
                    memo.restart();
                    let q = vec2((k % fine) as f32 + 0.5, (k / fine) as f32 + 0.5) / fine as f32;
                    self.brush.texel(memo, self.kind, (corner + q) / n as f32)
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
                // Painters drop fine grain but draw that of wood on purpose.
                let contrast = match self.kind {
                    "oak" | "planks" | "bark" => 1.5,
                    _ => 0.45 + 0.55 * keep,
                };
                px.par_iter_mut().for_each(|t| {
                    let c = (color + (t.color - color) * contrast).max(Vec3::ZERO);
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
            // The texture repeats, so the last column meets the first.
            let (x, all) = (i % n, n * n);
            let right = if x + 1 == n { i + 1 - n } else { i + 1 };
            let left = if x == 0 { i + n - 1 } else { i - 1 };
            let below = if i + n >= all { i + n - all } else { i + n };
            let above = if i < n { i + all - n } else { i - n };
            let dx = px[right].height - px[left].height;
            let dy = px[below].height - px[above].height;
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
        // A sliver far from the origin can round to a line there. Lay it out
        // from its own corner.
        let last = out.indices.len() - 3;
        let [u, v, q] = [0, 1, 2].map(|k| Vec2::from(out.uvs[out.indices[last + k] as usize]));
        if (v - u).perp_dot(q - u) == 0. && (b - a).cross(c - a) != Vec3::ZERO {
            for (k, p) in [a, b, c].into_iter().enumerate() {
                out.indices[last + k] = out.positions.len() as u32;
                out.positions.push(mesh.positions[face[k] as usize]);
                out.normals.push(mesh.normals[face[k] as usize]);
                out.uvs
                    .push((crate::surface::along(n, p - a) / w.tile).to_array());
            }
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
    if BLADES.contains(kind) {
        super::nature::blade::run(s, target, kind, opts)?;
        return Ok(true);
    }
    if let Some(look) = CLEAR.iter().find(|r| r.0 == *kind) {
        clear(s, target, look, opts)?;
        return Ok(true);
    }
    let &(kind, width, color, directional) = RECIPES
        .iter()
        .find(|r| r.0 == *kind)
        .ok_or_else(|| format!("dress recipe is {}", names()))?;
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
            // Counted against the first limit there was, so old files look alike.
            let used = s.texture_bytes() as f32 / (96 << 20) as f32;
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
        // Finer patterns are shallower too, or they turn into spikes.
        relief: relief * scale.min(1.),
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
