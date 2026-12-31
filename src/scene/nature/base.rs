//! What a piece of land stands on: a cut block of soil and stone, or the
//! hanging rock of a floating island.
use super::*;
use crate::scene::coat::noise::{cells, fbm};

pub(super) struct Base {
    /// Below the lowest place on the terrain.
    pub depth: f32,
    /// Narrows to a tip of rock.
    pub hanging: bool,
}
impl Base {
    pub fn read(v: &str) -> Res<Self> {
        let (depth, form) = v.split_once(':').unwrap_or((v, "block"));
        let depth = crate::parse::number(depth, "base")?;
        let hanging = match form {
            "block" => false,
            "rock" => true,
            _ => return Err("base=METRES or base=METRES:rock for a floating island".into()),
        };
        if !(1e-3..=1e4).contains(&depth) {
            return Err("base is 0.001..10000 m deep".into());
        }
        Ok(Self { depth, hanging })
    }
}
/// Where the layers of a cut block of land lie, from its top to its foot.
const LAYERS: [f32; 6] = [0., 0.16, 0.36, 0.56, 0.78, 1.];

#[derive(Clone, Copy)]
pub(super) struct Soil {
    pub turf: Vec3,
    pub dirt: Vec3,
    pub rock: [Vec3; 2],
}

/// The rim runs counterclockwise seen from above, without its first point again.
pub(super) fn build(
    base: &Base,
    rim: &[Vec3],
    low_poly: bool,
    natural: bool,
    seed: u32,
    low: f32,
) -> Res<Arc<Mesh>> {
    let n = rim.len();
    let middle = rim.iter().map(|p| p.truncate()).sum::<Vec2>() / n as f32;
    let around: Vec<f32> = std::iter::once(0.)
        .chain((0..n).scan(0., |sum, i| {
            *sum += rim[i].distance(rim[(i + 1) % n]);
            Some(*sum)
        }))
        .collect();
    let rows = match (base.hanging, low_poly || natural) {
        (true, _) => 9,
        // Turf, two of soil, two of rock.
        (_, true) => LAYERS.len() - 1,
        _ => 1,
    };
    let mut dice = Dice::new(seed, 71);
    let tip = vec2(dice.span(-0.12, 0.12), dice.span(-0.12, 0.12));
    let wide = rim
        .iter()
        .map(|p| p.truncate().distance(middle))
        .fold(0., f32::max);
    let spot = |r: usize, j: usize| {
        let top = rim[j % n];
        let t = r as f32 / rows as f32;
        if r == 0 {
            return top;
        }
        if !base.hanging {
            let foot = low - base.depth;
            if rows == 1 || r == rows && !natural {
                return top.truncate().extend(foot);
            }
            // Layers step in and out a little and the foot is narrower.
            let out = top.truncate() - middle;
            let way = out.normalize_or(Vec2::X);
            let at = way.extend(LAYERS[r]);
            let deep = if natural { 1. } else { 0.3 } * base.depth.min(0.3 * wide);
            let ledge = [0., -0.1, 0.02, -0.12, 0.03, -0.3][r];
            let wave = 0.3 * fbm(at * vec3(2.2, 2.2, 5.), 2, seed ^ 41);
            let t = LAYERS[r]
                + if r < rows {
                    0.1 * fbm(at * 3.1, 2, seed ^ 77)
                } else {
                    0.
                };
            let z = top.z + (foot - top.z) * t.clamp(0.05, 1.);
            return (top.truncate() + way * deep * (ledge + wave * LAYERS[r].sqrt())).extend(z);
        }
        // Fewer points below, where the rock is thin.
        let step = 1 << (r / 2).min(3);
        let j = j % n / step * step;
        let top = rim[j];
        let out = top.truncate() - middle;
        let way = out.normalize_or(Vec2::X).extend(t * 1.4);
        let rough = fbm(way * 1.7, 3, seed ^ 41);
        // Broad shoulders first, then a quick taper with ledges.
        let ledge = 0.05 * (t * rows as f32 * 2.1 + 3. * rough).sin();
        let share = (1. - t.powf(1.35)).max(0.) * (1. + 0.42 * rough * t.sqrt() + ledge * t.sqrt());
        let at = middle + tip * wide * t + out * share.clamp(0., 1.04);
        let deep = base.depth * t * (1. + 0.22 * rough * (1. - t));
        at.extend(top.z + (low - top.z) * t.min(0.5) * 2. - deep)
    };
    let mut b = Build::default();
    for r in 0..=rows {
        for (j, along) in around.iter().enumerate() {
            let v = match LAYERS.get(r) {
                Some(v) if rows == LAYERS.len() - 1 => *v,
                _ => r as f32 / rows as f32,
            };
            let uv = vec2(along / around[n], 0.006 + 0.979 * v);
            b.point(spot(r, j), Vec3::Z, uv);
        }
    }
    let row = n as u32 + 1;
    for r in 0..rows as u32 {
        for j in 0..n as u32 {
            let k = r * row + j;
            b.face(k, k + row, k + row + 1);
            b.face(k, k + row + 1, k + 1);
        }
    }
    if !base.hanging {
        let last: Vec<Vec3> = (0..n).map(|j| spot(rows, j)).collect();
        let first = b.0.positions.len() as u32;
        for (p, along) in last.iter().zip(&around) {
            b.point(*p, -Vec3::Z, vec2(along / around[n], 0.985));
        }
        for j in 0..n as u32 {
            let u = (around[j as usize] + around[j as usize + 1]) * 0.5 / around[n];
            let c = b.point(middle.extend(low - base.depth), -Vec3::Z, vec2(u, 1.));
            b.face(first + (j + 1) % n as u32, first + j, c);
        }
    }
    if low_poly {
        b.flat(1.);
        return b.finish();
    }
    // Smooth around, but the seam and the bottom edge stay as they are.
    let walls = rows * (n + 1) + n + 1;
    let key = |i: u32| b.0.positions[i as usize].map(f32::to_bits);
    let mut sum: HashMap<[u32; 3], Vec3> = HashMap::new();
    let faces = b.0.indices.as_chunks::<3>().0;
    for t in faces
        .iter()
        .filter(|t| t.iter().all(|i| (*i as usize) < walls))
    {
        let p = t.map(|i| Vec3::from(b.0.positions[i as usize]));
        let normal = (p[1] - p[0]).cross(p[2] - p[0]);
        for i in t {
            *sum.entry(key(*i)).or_default() += normal;
        }
    }
    let keys: Vec<_> = (0..walls as u32).map(key).collect();
    for (n, k) in b.0.normals.iter_mut().zip(keys) {
        if let Some(v) = sum.get(&k) {
            *n = v.normalize_or(Vec3::Z).into();
        }
    }
    b.finish()
}

/// Turf at the rim, soil with stones below it, layers of rock under that.
pub(super) fn paint(
    base: &Base,
    rim: &[Vec3],
    soil: &Soil,
    side: usize,
    seed: u32,
    flat: bool,
) -> Material {
    let n = rim.len();
    let long: f32 = (0..n).map(|i| rim[i].distance(rim[(i + 1) % n])).sum();
    if flat && !base.hanging {
        // Each facet of each layer has its own shade.
        let mut ends: Vec<f32> = vec![];
        for i in 0..n {
            ends.push(ends.last().unwrap_or(&0.) + rim[i].distance(rim[(i + 1) % n]) / long);
        }
        let rock = |k: f32| soil.rock[1].lerp(soil.rock[0], k);
        let tones = [
            soil.turf * 0.9,
            soil.dirt * 1.25,
            soil.dirt * 0.8,
            rock(0.55).lerp(soil.dirt, 0.35),
            rock(0.15).lerp(soil.dirt, 0.25),
        ];
        return picture(side, long, |x, y| {
            let u = (x as f32 + 0.5) / side as f32;
            let v = ((y as f32 + 0.5) / side as f32 - 0.006) / 0.979;
            let j = ends.partition_point(|e| *e < u).min(n - 1);
            let layer = (LAYERS.partition_point(|l| *l < v).max(1) - 1).min(tones.len() - 1);
            let start = if j > 0 { ends[j - 1] } else { 0. };
            let across = (u - start) / (ends[j] - start).max(1e-6);
            let down = (v - LAYERS[layer]) / (LAYERS[layer + 1] - LAYERS[layer]);
            let half = u32::from(across + down > 1.);
            let h = crate::parse::mix32(seed ^ (j as u32 * 12 + layer as u32 * 2 + half) ^ 0x5a17);
            let shade = 0.86 + 0.28 * (h & 0xffff) as f32 / 65535.;
            (tones[layer] * shade, 0., 0.95)
        });
    }
    let mut places = vec![];
    let mut j = 0;
    let mut done = 0.;
    for x in 0..side {
        let want = (x as f32 + 0.5) / side as f32 * long;
        while j < n - 1 && done + rim[j].distance(rim[j + 1]) < want {
            done += rim[j].distance(rim[j + 1]);
            j += 1;
        }
        let (a, b) = (rim[j], rim[(j + 1) % n]);
        places.push(a.lerp(b, ((want - done) / a.distance(b).max(1e-9)).min(1.)));
    }
    let unit = (0.35 * base.depth).clamp(0.02 * long / TAU, 0.2 * long / TAU);
    let earth = if base.hanging { 0.16 } else { 0.62 } * base.depth;
    picture(side, long, |x, y| {
        let down = (y as f32 + 0.5) / side as f32 * base.depth;
        let p = places[x].truncate().extend(-down);
        let q = p / unit;
        let broad = fbm(q * 0.8, 3, seed ^ 5);
        let fine = fbm(q * 5., 3, seed ^ 23);
        let mut c = soil.dirt * (0.85 + 0.35 * broad + 0.3 * fine);
        let mut h = 0.05 * unit * fine;
        let mut rough = 0.96;
        // Stones in the soil.
        let k = cells(q * 2.6, seed ^ 12);
        let pebble = smooth(0.06, 0.2, k.edge) * f32::from(k.id > 0.72);
        let stone = |shade: f32| soil.rock[1].lerp(soil.rock[0], shade);
        c = c.lerp(stone(0.4 + 0.8 * (k.id - 0.7)) * (1. + 0.2 * fine), pebble);
        h += 0.09 * unit * pebble;
        // Layers of rock.
        let deep = smooth(0.88 * earth, 1.12 * earth, down + 0.25 * earth * broad);
        if deep > 0. {
            let band = fbm(vec3(0.3 * q.x, 0.3 * q.y, 3.4 * q.z + broad), 3, seed ^ 31);
            let block = cells(
                vec3(0.8 * q.x, 0.8 * q.y, 1.8 * q.z) + 0.15 * fine,
                seed ^ 44,
            );
            let crack = smooth(0., 0.1, block.edge);
            let r = stone(0.5 + 0.8 * band + 0.35 * (block.id - 0.5));
            c = c.lerp(r * (0.55 + 0.45 * crack) * (1. + 0.22 * fine), deep);
            h += (0.14 * unit * crack + 0.05 * unit * band - h) * deep;
            rough -= 0.1 * deep;
        }
        // Turf hangs over the edge in uneven tufts.
        let fringe = 0.1 * base.depth.min(2. * unit) * (1. + 1.6 * broad + 1.4 * fine).max(0.25);
        let turf = 1. - smooth(0.75 * fringe, 1.15 * fringe, down);
        c = c.lerp(soil.turf * (1. + 0.3 * fine), turf);
        h += 0.08 * unit * turf;
        let shade = 1.
            - 0.35
                * smooth(fringe, 1.2 * fringe, down)
                * (1. - smooth(1.2 * fringe, 3. * fringe, down));
        (c.max(Vec3::ZERO) * shade, h, rough)
    })
}

/// Water in a cut block: its surface, and its sides where the ground is lower.
pub(super) fn water(rim: &[Vec3], level: f32, sides: bool) -> Res<Arc<Mesh>> {
    let n = rim.len() as u32;
    let (lo, hi) = rim
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
    let uv = |p: Vec3| vec2((p.x - lo.x) / (hi.x - lo.x), (hi.y - p.y) / (hi.y - lo.y));
    let mut b = Build::default();
    let c = b.point(
        ((lo + hi) * 0.5).truncate().extend(level),
        Vec3::Z,
        vec2(0.5, 0.5),
    );
    for p in rim {
        let p = p.truncate().extend(level);
        b.point(p, Vec3::Z, uv(p));
    }
    for j in 0..n {
        b.face(c, c + 1 + j, c + 1 + (j + 1) % n);
    }
    for j in (0..n as usize).filter(|_| sides) {
        let (p, q) = (rim[j], rim[(j + 1) % n as usize]);
        if p.z >= level && q.z >= level {
            continue;
        }
        let out = (q - p).truncate();
        let out = vec3(out.y, -out.x, 0.);
        let top = |p: Vec3| p.truncate().extend(level);
        let low = |p: Vec3| p.truncate().extend(p.z.min(level));
        let step = vec2(0., 0.02);
        let ids = [
            (low(p), uv(p)),
            (low(q), uv(q)),
            (top(q), uv(q) + step),
            (top(p), uv(p) + step),
        ]
        .map(|(p, uv)| b.point(p, out, uv));
        b.face(ids[0], ids[1], ids[2]);
        b.face(ids[0], ids[2], ids[3]);
    }
    b.finish()
}
