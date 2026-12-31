//! Low poly color. Every flat face gets a shade of its own out of a tiny
//! palette, warmer on top and darker toward the ground.
use super::*;
use crate::parse::mix32;
use glam::{IVec3, Vec2, vec2, vec3};

/// Shades in a row, from dark to light, and rows, from cool to warm.
const SIDE: usize = 8;
const CELL: usize = 4;

fn root(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}
/// Neighbors in one plane count as one face. Gives its first triangle.
fn faces(m: &Mesh, normals: &[Vec3]) -> Vec<u32> {
    let (lo, hi) = m.bounds(None).unwrap_or_default();
    let grain = (hi - lo).max_element().max(1e-6) * 1e-5;
    let key = |i: u32| {
        (Vec3::from(m.positions[i as usize]) / grain)
            .round()
            .as_ivec3()
    };
    let mut up: Vec<u32> = (0..normals.len() as u32).collect();
    let mut edges: HashMap<[IVec3; 2], u32> = HashMap::new();
    for (f, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
            let edge = if a.to_array() < b.to_array() {
                [a, b]
            } else {
                [b, a]
            };
            let other = *edges.entry(edge).or_insert(f as u32);
            if normals[f].dot(normals[other as usize]) > 0.9998 {
                let (x, y) = (root(&mut up, f as u32), root(&mut up, other));
                up[x.max(y) as usize] = x.min(y);
            }
        }
    }
    (0..up.len() as u32).map(|i| root(&mut up, i)).collect()
}

pub(super) fn run(s: &mut Scene, selector: &str, rest: &[&str]) -> Res<String> {
    let mut o = crate::parse::Options::parse(rest, &["vary", "hue", "ground", "seed"])?;
    let vary = o.number("vary", 0., 1.)?.unwrap_or(0.35);
    let hue = o.number("hue", 0., 1.)?.unwrap_or(0.35);
    let ground = o.number("ground", 0., 1.)?.unwrap_or(0.25);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let ids = s.masters(selector)?;
    let mut made: HashMap<String, String> = HashMap::new();
    let (mut parts, mut count, mut skipped) = (0, 0, 0);
    for (n, id) in ids.into_iter().enumerate() {
        crate::operation::checkpoint()?;
        let part = s.get(&id)?.clone();
        let d = part.draw(s);
        let plain = d.mat.texture.is_none()
            && !d.mat.maps.active()
            && d.mat
                .finish
                .as_ref()
                .is_none_or(|f| f.strength <= 0. && !f.transparent() && f.emitter.is_none());
        if !plain {
            skipped += 1;
            continue;
        }
        let m = &d.mesh;
        let (lo, hi) = m.bounds(None).unwrap_or_default();
        let (low, high) = d.world_bounds().unwrap_or_default();
        let local: Vec<Vec3> = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]));
                (b - a).cross(c - a).normalize_or_zero()
            })
            .collect();
        let first = faces(m, &local);
        let turn = d.normal_matrix();
        let mut out = Mesh::default();
        for (f, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let p = t.map(|i| Vec3::from(m.positions[i as usize]));
            // The place decides, so equal parts beside each other differ and
            // the same command always gives the same picture.
            let h = mix32(first[f] ^ mix32(seed ^ (n as u32).wrapping_mul(0x9e37_79b9)));
            let (a, b) = ((h & 0xffff) as f32 / 65535., (h >> 16) as f32 / 65535.);
            let up = (turn * local[f]).normalize_or_zero().z;
            let head = m.indices[3 * first[f] as usize] as usize;
            let z = d.matrix.transform_point3(m.positions[head].into()).z;
            let t01 = ((z - low.z) / (high.z - low.z).max(1e-6)).clamp(0., 1.);
            let light = vary * (a - 0.5) + 0.2 * vary * up - ground * 0.5 * (1. - t01);
            let warm = hue * (b - 0.5) + 0.35 * hue * up;
            let cell = |v: f32| {
                ((v + 0.5) * SIDE as f32)
                    .clamp(0., SIDE as f32 - 1.)
                    .floor()
            };
            let mid = (vec2(cell(light), cell(warm)) + 0.5) / SIDE as f32;
            let spread = 0.5 / (SIDE * CELL) as f32;
            for (k, q) in p.into_iter().enumerate() {
                let corner = [vec2(-1., -1.), vec2(1., -1.), vec2(0., 1.)][k];
                out.indices.push(out.positions.len() as u32);
                out.positions.push(q.into());
                out.normals.push(local[f].into());
                let uv: Vec2 = mid + corner * spread;
                out.uvs.push(uv.into());
            }
        }
        debug_assert!(lo.is_finite() && hi.is_finite());
        count += first
            .iter()
            .enumerate()
            .filter(|(i, r)| *i == **r as usize)
            .count();
        s.replace(&id, Arc::new(out))?;
        let key = match made.get(&part.mat) {
            Some(key) => key.clone(),
            None => {
                let base = Vec3::from(d.mat.color);
                let side = SIDE * CELL;
                let mut rgb = Vec::with_capacity(side * side * 3);
                for i in 0..side * side {
                    let at = vec2((i % side / CELL) as f32, (i / side / CELL) as f32);
                    let k = (at + 0.5) / SIDE as f32 - 0.5;
                    let c = base
                        * (1. + 1.3 * k.x)
                        * vec3(1. + 0.7 * k.y, 1. + 0.12 * k.y, 1. - 0.7 * k.y);
                    rgb.extend(crate::atlas::srgb(c.clamp(Vec3::ZERO, Vec3::ONE)));
                }
                let mat = Material {
                    color: [1.; 3],
                    texture: Some(Arc::new(Texture {
                        width: side as u32,
                        height: side as u32,
                        rgb,
                    })),
                    ..Material::clone(&d.mat)
                };
                let key = s.alloc_generated("facets", mat)?;
                made.insert(part.mat.clone(), key.clone());
                key
            }
        };
        Arc::make_mut(&mut s.objects).get_mut(&id).unwrap().mat = key.clone();
        let copies: Vec<String> = s.instances(&id).map(str::to_owned).collect();
        for copy in copies {
            let same = s.objects[&copy].mat == part.mat;
            if same {
                Arc::make_mut(&mut s.objects).get_mut(&copy).unwrap().mat = key.clone();
            }
        }
        parts += 1;
    }
    if parts == 0 {
        return Err("facets shades plain colored parts, these have a texture or glow".into());
    }
    s.audit.take();
    let left = if skipped > 0 {
        format!(", {skipped} with a texture, glass or glow left alone")
    } else {
        String::new()
    };
    Ok(format!("facets: {count} faces on {parts} parts{left}"))
}
