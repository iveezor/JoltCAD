//! Land as one carved solid: ledges step out of its walls, soil shows under
//! the turf, and everything flat enough keeps its ground cover.
use super::*;
use crate::scene::coat::{
    self,
    canvas::Canvas,
    noise::{cells, fbm},
};
use crate::scene::intake::carve;

/// What covers a flat place and how much rock shows there.
pub(super) struct Cover {
    pub color: Vec3,
    pub height: f32,
    pub rough: f32,
    pub stone: f32,
}
pub(super) struct Land<'a> {
    pub size: Vec2,
    /// Height of the ground at a place, before it is carved.
    pub top: &'a (dyn Fn(Vec2) -> f32 + Sync),
    /// Cover at a place with its height, slope and the color of the rock.
    pub cover: &'a (dyn Fn(Vec2, f32, f32, Vec3) -> Cover + Sync),
    /// Of one layer of rock, and how far ledges stand out.
    pub layer: f32,
    pub depth: f32,
    /// How much of that the outer walls take.
    pub outside: f32,
    pub look: &'static str,
    pub rock: Vec3,
    pub soil: base::Soil,
    /// Soil below the turf, in meters.
    pub earth: f32,
    /// Whether the block stays, or only the ground.
    pub block: bool,
    pub tris: usize,
    pub res: usize,
    pub seed: u32,
    pub key: u64,
}
/// The lowest ground near a place. Below it lies only the block.
struct Floor {
    low: Vec<f32>,
    size: Vec2,
}
impl Floor {
    const N: usize = 160;
    fn new(size: Vec2, reach: f32, top: &(dyn Fn(Vec2) -> f32 + Sync)) -> Self {
        let n = Self::N;
        let cell = size / (n - 1) as f32;
        let at = |i: usize, j: usize| (vec2(i as f32, j as f32) / (n - 1) as f32 - 0.5) * size;
        let all: Vec<f32> = (0..n * n)
            .into_par_iter()
            .map(|k| top(at(k % n, k / n)))
            .collect();
        let [rx, ry] = (Vec2::splat(reach) / cell)
            .to_array()
            .map(|r| r.ceil().clamp(1., 24.) as usize);
        // One way after the other, a window is a row of columns.
        let across: Vec<f32> = (0..n * n)
            .into_par_iter()
            .map(|k| {
                let (i, j) = (k % n, k / n);
                (i.saturating_sub(rx)..=(i + rx).min(n - 1))
                    .map(|i| all[j * n + i])
                    .fold(f32::MAX, f32::min)
            })
            .collect();
        let low = (0..n * n)
            .into_par_iter()
            .map(|k| {
                let (i, j) = (k % n, k / n);
                (j.saturating_sub(ry)..=(j + ry).min(n - 1))
                    .map(|j| across[j * n + i])
                    .fold(f32::MAX, f32::min)
            })
            .collect();
        Self { low, size }
    }
    fn at(&self, p: Vec2) -> f32 {
        let last = (Self::N - 1) as f32;
        let q = ((p / self.size + 0.5) * last).clamp(Vec2::ZERO, Vec2::splat(last - 1e-3));
        let (i, f) = (q.floor(), q - q.floor());
        let k = i.y as usize * Self::N + i.x as usize;
        let row = |k: usize| self.low[k] + (self.low[k + 1] - self.low[k]) * f.x;
        row(k) + (row(k + Self::N) - row(k)) * f.y
    }
}

/// One closed skin of ground and block, without doubled points.
fn welded(parts: &[&Mesh]) -> Res<Arc<Mesh>> {
    let mut slot: HashMap<[u32; 3], u32> = HashMap::new();
    let mut b = Build::default();
    for m in parts {
        let ids: Vec<u32> = (m.positions.iter().zip(&m.normals))
            .map(|(p, n)| {
                let key = p.map(|v| (v + 0.).to_bits());
                *slot
                    .entry(key)
                    .or_insert_with(|| b.point((*p).into(), (*n).into(), vec2(p[0], p[1])))
            })
            .collect();
        for t in m.indices.as_chunks::<3>().0 {
            let [x, y, z] = t.map(|i| ids[i as usize]);
            if x != y && y != z && z != x {
                b.face(x, y, z);
            }
        }
    }
    b.finish()
}

pub(super) fn build(
    s: &mut Scene,
    name: &str,
    top: &Mesh,
    below: &Mesh,
    land: &Land,
) -> Res<usize> {
    let floor = Arc::new(Floor::new(land.size, 1.2 * land.depth, land.top));
    let rock = Material {
        color: land.rock.into(),
        roughness: 0.9,
        ..Default::default()
    };
    let mat = s.alloc_generated("land", rock)?;
    place(s, name, welded(&[top, below])?, mat, Vec3::ZERO)?;
    let (low, outside, soft) = (floor.clone(), land.outside, 0.3 * land.depth);
    let weight = move |p: Vec3, _: Vec3| {
        let down = low.at(p.truncate()) - p.z;
        1. + (outside - 1.) * smooth(0., soft, down)
    };
    let plan = carve::Land {
        size: land.layer,
        depth: land.depth,
        seed: land.seed % 9973,
        tris: land.tris,
        res: land.res,
        weight: carve::Weight(Arc::new(weight), land.key),
    };
    carve::land(s, name, plan)?;
    let [r, g, b] = crate::atlas::srgb(land.rock);
    let own = [
        format!("tint={r:02x}{g:02x}{b:02x}"),
        format!("scale={}", 6.92 * land.layer),
        format!("seed={}", land.seed % 9973),
        format!("res={}", land.res),
    ];
    let args: Vec<&str> = own.iter().map(String::as_str).collect();
    coat::dress_up(s, name, land.look, &args)?;
    cover(s, name, land, &floor)?;
    // The land keeps the middle it was described from.
    let o = Arc::make_mut(&mut s.objects)
        .get_mut(name)
        .ok_or("land is gone")?;
    let shift = std::mem::take(&mut o.position);
    let mesh = Arc::make_mut(&mut o.mesh);
    for p in &mut mesh.positions {
        *p = (Vec3::from(*p) + shift).into();
    }
    if !land.block {
        // Only the ground was wanted.
        let gone = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| Vec3::from(mesh.positions[i as usize]));
            let n = (b - a).cross(c - a).normalize_or(Vec3::Z);
            let p = (a + b + c) / 3.;
            floor.at(p.truncate()) - p.z > 0.02 * land.depth && n.z < 0.35
        };
        let kept: Vec<u32> = (mesh.indices.as_chunks::<3>().0.iter())
            .filter(|t| !gone(t))
            .flatten()
            .copied()
            .collect();
        mesh.indices = kept;
    }
    let count = mesh.indices.len() / 3;
    let mesh = o.mesh.clone();
    intake::grown(s, name, &mesh);
    Ok(count)
}

/// Ground over the rock wherever it can lie.
fn cover(s: &mut Scene, name: &str, land: &Land, floor: &Floor) -> Res<()> {
    let mut canvas = Canvas::open(s, name, Some(land.res))?;
    crate::operation::stage("ground");
    let soil = &land.soil;
    let unit = (0.25 * land.earth).max(0.35 * land.layer);
    let stone = |k: f32| soil.rock[1].lerp(soil.rock[0], k);
    let fringe = 0.12 * land.earth.max(0.4 * land.layer);
    let seed = land.seed;
    let done: Vec<(Vec3, f32, f32, f32)> = canvas
        .spots
        .par_iter()
        .map(|t| {
            let n = (t.n + t.bump).normalize_or(t.n);
            let slope = if n.z > 1e-3 {
                n.truncate().length() / n.z
            } else {
                1e3
            };
            let xy = t.p.truncate();
            let down = floor.at(xy) - t.p.z;
            let c = (land.cover)(xy, t.p.z, slope.min(20.), t.color);
            let own = (c.color, c.height, c.rough, 1. - c.stone);
            if down < 0.02 * land.layer {
                return own;
            }
            // The cut side: turf hangs over the edge, then soil with stones.
            let q = t.p / unit;
            let broad = fbm(q * 0.8, 3, seed ^ 5);
            let fine = fbm(q * 5., 3, seed ^ 23);
            let deep = smooth(
                0.8,
                1.25,
                (down + 0.35 * land.earth * broad) / land.earth.max(1e-6),
            );
            let k = cells(q * 2.6, seed ^ 12);
            let pebble = smooth(0.06, 0.2, k.edge) * f32::from(k.id > 0.72);
            let mut c = soil.dirt * (0.85 + 0.35 * broad + 0.35 * fine);
            c = c.lerp(stone(0.4 + 0.8 * (k.id - 0.7)) * (1. + 0.2 * fine), pebble);
            let mut h = (0.05 * fine + 0.09 * pebble) * unit;
            let hang = fringe * (1. + 1.6 * broad + 1.4 * fine).max(0.25);
            let turf = 1. - smooth(0.75 * hang, 1.15 * hang, down);
            c *= 1. - 0.35 * (1. - turf) * (1. - smooth(1.2 * hang, 3. * hang, down));
            c = c.lerp(soil.turf * (1. + 0.3 * fine), turf);
            h += 0.08 * unit * turf;
            let deep = if land.earth > 0. {
                deep * (1. - turf)
            } else {
                1. - turf
            };
            let near = smooth(0.02 * land.layer, 0.1 * land.layer, down);
            let side = (
                c.lerp(t.color, deep),
                h,
                0.95 + (t.rough - 0.95) * deep,
                1. - deep,
            );
            (
                own.0.lerp(side.0, near),
                own.1 + (side.1 - own.1) * near,
                own.2 + (side.2 - own.2) * near,
                own.3 + (side.3 - own.3) * near,
            )
        })
        .collect();
    crate::operation::checkpoint()?;
    let slope = canvas.slope(&done.iter().map(|d| d.1 * d.3).collect::<Vec<_>>());
    canvas.paint(|k, t| {
        let (color, _, rough, soft) = done[k];
        t.color = color.max(Vec3::ZERO);
        t.rough = rough;
        t.metal *= 1. - soft;
        let g = slope[k].unwrap_or_default().clamp_length_max(1.);
        t.bump = (t.bump.lerp(t.n, 0.75 * soft) - g * soft).normalize_or(t.n);
    })?;
    canvas.store(s, "land").map(|_| ())
}
