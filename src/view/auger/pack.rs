//! Flatten a posed scene for the GPU. Work is split by object across the CPU
//! and written once in world space, so rigid, skinned and edited meshes share a
//! path. Nothing here depends on a device.
use super::{sky::Dome, *};
#[path = "tree.rs"]
mod tree;
use crate::{Alpha, Finish};
use bytemuck::{Pod, Zeroable};
use std::{collections::HashMap, sync::Arc};

pub(super) const NONE: u32 = u32::MAX;
/// Entries reserved for the pixel filter ahead of the image data.
pub(super) const FILTER: usize = 256;

macro_rules! plain {
    ($($name:ident),+) => {$(
        // All fields are f32 or u32 with no padding between them.
        unsafe impl Zeroable for $name {}
        unsafe impl Pod for $name {}
    )+};
}
plain!(Vertex, Surface, Image);

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Vertex {
    pub p: [f32; 3],
    pub n: u32,
    pub uv: [f32; 2],
    pub object: u32,
    /// Emitters carry their place among the lights.
    pub light: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Surface {
    color: [f32; 3],
    metal: f32,
    emission: [f32; 3],
    rough: f32,
    scatter: [f32; 3],
    transmission: f32,
    attenuation: [f32; 3],
    distance: f32,
    sheen: [f32; 3],
    sheen_rough: f32,
    sss_tint: [f32; 3],
    sss_weight: f32,
    sss_radius: f32,
    ior: f32,
    thickness: f32,
    opacity: f32,
    anisotropy: f32,
    angle: f32,
    coat: f32,
    coat_rough: f32,
    membrane: f32,
    iridescence: f32,
    film_nm: f32,
    flakes: f32,
    grain: f32,
    triplanar: f32,
    brightness: f32,
    flags: u32,
    maps: [u32; 4],
    more: [u32; 4],
    coats: [u32; 4],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Image {
    offset: u32,
    width: u32,
    height: u32,
    color: u32,
}
const TANGENTS: u32 = 1;
const BACKLIT: u32 = 2;
const TEXTURED: u32 = 4;
const COATED: u32 = 8;

/// Image storage survives between frames. Most animations never change it.
#[derive(Default)]
pub(super) struct Images {
    keys: HashMap<usize, u32>,
    held: Vec<Arc<Texture>>,
    pub table: Vec<Image>,
    /// The pixel filter, then images for shaders that filter their own.
    pub texels: Vec<u32>,
    /// New images for texture units, waiting for upload. None keeps `texels`.
    pub fresh: Option<Vec<Levels>>,
}
/// An image and its smaller copies, one or four bytes a texel.
pub(super) struct Levels {
    pub size: [u32; 2],
    pub gray: bool,
    pub data: Vec<Vec<u8>>,
}
/// Light that an sRGB byte stands for, scaled to 16 bits, and back.
fn curve() -> &'static ([u16; 256], Vec<u8>) {
    static CURVE: std::sync::OnceLock<([u16; 256], Vec<u8>)> = std::sync::OnceLock::new();
    CURVE.get_or_init(|| {
        let open = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let shut = |v: f32| {
            if v <= 0.0031308 {
                v * 12.92
            } else {
                1.055 * v.powf(1. / 2.4) - 0.055
            }
        };
        (
            std::array::from_fn(|i| (open(i as f32 / 255.) * 65535.).round() as u16),
            (0..=u16::MAX)
                .map(|i| (shut(i as f32 / 65535.) * 255.).round() as u8)
                .collect(),
        )
    })
}
fn levels(tex: &Texture, color: bool, limit: u32) -> Levels {
    let gray = tex.is_grayscale();
    let n = if gray { 1 } else { 4 };
    let mut size = [tex.width as usize, tex.height as usize];
    let base: Vec<u8> = if gray {
        tex.rgb.to_vec()
    } else {
        let mut out = vec![255; size[0] * size[1] * 4];
        out.par_chunks_mut(4 * 4096)
            .zip(tex.rgb.par_chunks(3 * 4096))
            .for_each(|(to, from)| {
                for (t, f) in to.as_chunks_mut::<4>().0.iter_mut().zip(from.as_chunks().0) {
                    let [r, g, b] = *f;
                    *t = [r, g, b, 255];
                }
            });
        out
    };
    let (open, shut) = curve();
    let mut data = vec![base];
    while size != [1, 1] {
        let next = size.map(|v| (v / 2).max(1));
        let from = data.last().unwrap();
        let mut to = vec![0; next[0] * next[1] * n];
        to.par_chunks_mut(next[0] * n)
            .enumerate()
            .for_each(|(y, row)| {
                // Odd sizes lose their last row or column, like most hardware.
                let ys = [y * 2, (y * 2 + 1).min(size[1] - 1)].map(|y| y.min(size[1] - 1));
                for x in 0..next[0] {
                    let xs = [x * 2, (x * 2 + 1).min(size[0] - 1)].map(|x| x.min(size[0] - 1));
                    for c in 0..n {
                        let at = |x: usize, y: usize| from[(y * size[0] + x) * n + c] as usize;
                        let four = [
                            at(xs[0], ys[0]),
                            at(xs[1], ys[0]),
                            at(xs[0], ys[1]),
                            at(xs[1], ys[1]),
                        ];
                        row[x * n + c] = if color {
                            let sum: u32 = four.iter().map(|&v| open[v] as u32).sum();
                            shut[(sum as usize + 2) / 4]
                        } else {
                            ((four.iter().sum::<usize>() + 2) / 4) as u8
                        };
                    }
                }
            });
        data.push(to);
        size = next;
    }
    let mut size = [tex.width, tex.height];
    // Oversized images start from the first level that fits.
    while size[0].max(size[1]) > limit {
        data.remove(0);
        size = size.map(|v| (v / 2).max(1));
    }
    Levels { size, gray, data }
}
impl Images {
    /// `units` prepares images for texture units instead of a buffer.
    pub fn new(units: bool) -> Self {
        Self {
            texels: filter_table(),
            fresh: units.then(Vec::new),
            ..Default::default()
        }
    }
    fn add(&mut self, tex: Option<&Arc<Texture>>, color: bool) -> u32 {
        let Some(tex) = tex.filter(|t| t.width > 0 && t.height > 0) else {
            return NONE;
        };
        if let Some(&id) = self.keys.get(&(Arc::as_ptr(tex) as usize)) {
            return id;
        }
        let id = self.table.len() as u32;
        if let Some(fresh) = &mut self.fresh {
            let made = levels(tex, color, 16384);
            self.table.push(Image {
                offset: 0,
                width: made.size[0],
                height: made.size[1],
                color: u32::from(!made.gray),
            });
            fresh.push(made);
            self.held.push(tex.clone());
            self.keys.insert(Arc::as_ptr(tex) as usize, id);
            return id;
        }
        self.table.push(Image {
            offset: self.texels.len() as u32,
            width: tex.width,
            height: tex.height,
            color: u32::from(!tex.is_grayscale()),
        });
        if tex.is_grayscale() {
            self.texels.extend(tex.rgb.chunks(4).map(|c| {
                c.iter()
                    .enumerate()
                    .fold(0, |v, (i, &b)| v | (b as u32) << (8 * i))
            }));
        } else {
            self.texels.par_extend(
                tex.rgb
                    .par_chunks_exact(3)
                    .map(|c| u32::from_le_bytes([c[0], c[1], c[2], 255])),
            );
        }
        // Holding the source keeps its address unique for the cache key.
        self.held.push(tex.clone());
        self.keys.insert(Arc::as_ptr(tex) as usize, id);
        id
    }
}
/// Inverse distribution of a Blackman-Harris filter across [-1/2, 1/2].
fn filter_table() -> Vec<u32> {
    const STEPS: usize = 4096;
    let window = |x: f64| {
        let t = std::f64::consts::TAU * (x + 0.5);
        0.35875 - 0.48829 * t.cos() + 0.14128 * (2. * t).cos() - 0.01168 * (3. * t).cos()
    };
    let mut sums = vec![0.; STEPS + 1];
    for i in 0..STEPS {
        sums[i + 1] = sums[i] + window((i as f64 + 0.5) / STEPS as f64 - 0.5);
    }
    let total = sums[STEPS];
    (0..FILTER)
        .map(|i| {
            let u = i as f64 / (FILTER - 1) as f64 * total;
            let k = sums.partition_point(|&s| s < u).clamp(1, STEPS);
            let t = (u - sums[k - 1]) / (sums[k] - sums[k - 1]).max(1e-300);
            (((k - 1) as f64 + t.clamp(0., 1.)) / STEPS as f64 - 0.5) as f32
        })
        .map(f32::to_bits)
        .collect()
}
fn octahedral(n: Vec3) -> u32 {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-20);
    let q = if n.z < 0. {
        (1. - vec2(n.y, n.x).abs()) * vec2(1f32.copysign(n.x), 1f32.copysign(n.y))
    } else {
        n.truncate()
    };
    let half = |x: f32| (x.clamp(-1., 1.) * 32767.).round() as i16 as u16 as u32;
    half(q.x) | half(q.y) << 16
}
pub(super) fn transparent(f: &Finish) -> bool {
    f.transparent() || f.holed() || (f.alpha == Alpha::Mask && f.opacity < f.cutoff)
}
fn surface(d: &Draw, images: &mut Images) -> Surface {
    let m = &d.mat;
    let f = m.finish.as_deref().unwrap_or(optics::defaults());
    let mut colored = [true, false, false, false].into_iter();
    let maps = m.channels().map(|t| images.add(t, colored.next().unwrap()));
    let mut colored = [true, false, false, false, false, false, false].into_iter();
    let [
        emitter,
        thickness,
        brush,
        polish,
        coat_normal,
        coat_map,
        cutout,
    ] = f.channels().map(|t| images.add(t, colored.next().unwrap()));
    let cut = cutout != NONE && f.alpha != Alpha::Opaque;
    let opacity = if cut { f.opacity } else { f.cover(None) };
    // Zero keeps a soft edge.
    let edge = if f.alpha == Alpha::Mask {
        f.cutoff.max(1e-3)
    } else {
        0.
    };
    let mut flags = 0;
    if m.needs_tangents() || f.flakes > 0. {
        flags |= TANGENTS;
    }
    if m.subsurface.weight > 0. || f.membrane > 0. {
        flags |= BACKLIT;
    }
    if m.textures().next().is_some() {
        flags |= TEXTURED;
    }
    if f.coat > 0. {
        flags |= COATED;
    }
    Surface {
        color: m.color,
        metal: m.metallic,
        emission: f.emission.map(|x| x * f.strength),
        rough: m.roughness,
        scatter: f.scatter,
        transmission: f.transmission,
        attenuation: f.attenuation,
        distance: f.distance,
        sheen: f.sheen,
        sheen_rough: f.sheen_rough,
        sss_tint: m.subsurface.tint,
        sss_weight: m.subsurface.weight,
        sss_radius: m.subsurface.radius,
        ior: f.ior,
        thickness: f.thickness,
        opacity,
        anisotropy: f.anisotropy,
        angle: f.angle,
        coat: f.coat,
        coat_rough: f.coat_rough,
        membrane: f.membrane,
        iridescence: f.iridescence,
        film_nm: f.film_nm,
        flakes: f.flakes,
        grain: f.grain,
        triplanar: f.triplanar,
        brightness: crate::media::luma(f.emission.into()) * f.strength,
        flags,
        maps,
        more: [emitter, thickness, brush, polish],
        coats: [
            coat_normal,
            coat_map,
            if cut { cutout } else { NONE },
            edge.to_bits(),
        ],
    }
}

/// Walker's alias method. Constant time selection from any discrete weights.
pub(super) fn alias(weights: &[f64]) -> (Vec<(u32, f32)>, f64) {
    let total: f64 = weights.iter().sum();
    let n = weights.len();
    let mut out: Vec<_> = (0..n as u32).map(|i| (i, 1f32)).collect();
    if total <= 0. {
        return (out, 0.);
    }
    let mut p: Vec<f64> = weights.iter().map(|w| w * n as f64 / total).collect();
    let (mut small, mut large): (Vec<_>, Vec<_>) = (0..n).partition(|&i| p[i] < 1.);
    while let (Some(&s), Some(&l)) = (small.last(), large.last()) {
        small.pop();
        out[s] = (l as u32, p[s] as f32);
        p[l] -= 1. - p[s];
        if p[l] < 1. {
            large.pop();
            small.push(l);
        }
    }
    (out, total)
}

/// Everything about one posed frame except the vertices themselves.
pub(super) struct Frame3 {
    pub materials: Vec<Surface>,
    pub objects: Vec<u32>,
    /// Lamps come first in the light tree.
    pub lamps: usize,
    pub lights: usize,
    pub tree: (Vec<[f32; 4]>, u32),
    /// First light of each glowing item.
    pub glowing: Vec<u32>,
    /// Draw order: each run is an item and its first triangle.
    pub runs: Vec<(usize, usize)>,
    /// First triangle of the opaque parts at rest, the opaque parts that move,
    /// then the same for see-through ones, and the end.
    pub groups: [usize; 5],
    pub opaque: usize,
    pub triangles: usize,
    /// Some material carries light through its body.
    pub deep: bool,
    pub nodes: Vec<crate::rays::Node>,
    order: Vec<(u32, u32)>,
}
impl Frame3 {
    pub fn new(
        items: &[Draw],
        effects: &crate::effects::Effects,
        images: &mut Images,
        radius: f32,
        software: bool,
        moving: &[bool],
    ) -> Res<Self> {
        let mut materials = Vec::new();
        let mut objects = Vec::with_capacity(items.len());
        let mut seen = HashMap::new();
        for d in items {
            // Instances share materials by name. Unnamed ones stay separate.
            let key = d.mat.name.as_ref().map(|n| {
                (
                    n.clone(),
                    d.mat.finish.as_ref().map(Arc::as_ptr),
                    d.mat.texture.as_ref().map(Arc::as_ptr),
                    d.mat.color.map(f32::to_bits),
                )
            });
            let id = match key.as_ref().and_then(|k| seen.get(k)) {
                Some(&id) => id,
                None => {
                    let id = materials.len() as u32;
                    materials.push(surface(d, images));
                    if let Some(k) = key {
                        seen.insert(k, id);
                    }
                    id
                }
            };
            objects.push(id);
        }
        let clear = |d: &Draw| d.mat.finish.as_deref().is_some_and(transparent);
        let mut runs = Vec::with_capacity(items.len());
        let mut triangles = 0;
        let mut groups = [0; 5];
        for (g, end) in groups[1..].iter_mut().enumerate() {
            for (i, d) in items.iter().enumerate() {
                if usize::from(clear(d)) * 2 + usize::from(moving[i]) == g {
                    runs.push((i, triangles));
                    triangles += d.mesh.indices.len() / 3;
                }
            }
            *end = triangles;
        }
        if triangles == 0 {
            return Err("render needs geometry".into());
        }
        let (nodes, order) = if software {
            crate::rays::Tree::new(items)?.into_parts()
        } else {
            (Vec::new(), Vec::new())
        };
        let mut lights = Vec::new();
        for fx in effects.items.values() {
            if let crate::effects::Effect::Light {
                position,
                color,
                brightness,
                range,
            } = fx
            {
                let color = lighting::linear(*color) * *brightness;
                if crate::media::luma(color) * *range > 0. {
                    lights.push(tree::Light::Lamp {
                        p: *position,
                        color,
                        range: *range,
                        radius,
                    });
                }
            }
        }
        let lamps = lights.len();
        // Compute rays reorder triangles, so find where each one went.
        let mut places = HashMap::new();
        for (tri, &at) in order.iter().enumerate() {
            if materials[objects[at.0 as usize] as usize].brightness > 0. {
                places.insert(at, tri as u32);
            }
        }
        let mut glowing = vec![NONE; items.len()];
        for &(object, first) in &runs {
            let m = &materials[objects[object] as usize];
            if m.brightness <= 0. {
                continue;
            }
            glowing[object] = lights.len() as u32;
            for face in 0..items[object].mesh.indices.len() / 3 {
                let at = (object as u32, face as u32);
                lights.push(tree::Light::Face {
                    corners: items[object].tri_world(face),
                    glow: Vec3::from(m.emission) * m.opacity,
                    tri: places.get(&at).copied().unwrap_or((first + face) as u32),
                    textured: m.more[0] != NONE,
                });
            }
        }
        Ok(Self {
            deep: materials.iter().any(|m| m.flags & BACKLIT != 0),
            materials,
            objects,
            lamps,
            tree: tree::grow(&lights),
            lights: lights.len(),
            glowing,
            runs,
            groups,
            opaque: groups[2],
            triangles,
            nodes,
            order,
        })
    }
    /// Write world-space corners from triangle `begin` on straight into mapped
    /// memory, one task per slice. `out` is write-only and may be uncached.
    pub fn corners(&self, items: &[Draw], begin: usize, out: &mut [Vertex]) {
        let posed: Vec<_> = items
            .par_iter()
            .enumerate()
            .map(|(i, d)| (d.normal_matrix(), self.glowing[i]))
            .collect();
        let corner = |object: usize, face: usize, k: usize| {
            let d = &items[object];
            let (normal, light) = posed[object];
            let v = d.mesh.indices[face * 3 + k] as usize;
            Vertex {
                p: d.matrix
                    .transform_point3(d.mesh.positions[v].into())
                    .to_array(),
                n: octahedral((normal * Vec3::from(d.mesh.normals[v])).normalize_or(Vec3::Z)),
                uv: d.mesh.uvs.get(v).copied().unwrap_or_default(),
                object: object as u32,
                light: if light == NONE {
                    NONE
                } else {
                    light + face as u32
                },
            }
        };
        const CHUNK: usize = 4096;
        out.par_chunks_mut(CHUNK * 3)
            .enumerate()
            .for_each(|(c, slots)| {
                let first = begin + c * CHUNK;
                if !self.order.is_empty() {
                    for (i, slot) in slots.iter_mut().enumerate() {
                        let (object, face) = self.order[first + i / 3];
                        *slot = corner(object as usize, face as usize, i % 3);
                    }
                    return;
                }
                let mut run = self.runs.partition_point(|&(_, start)| start <= first) - 1;
                for (i, tri) in slots.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let at = first + i;
                    while run + 1 < self.runs.len() && self.runs[run + 1].1 <= at {
                        run += 1;
                    }
                    let (object, start) = self.runs[run];
                    for (k, slot) in tri.iter_mut().enumerate() {
                        *slot = corner(object, at - start, k);
                    }
                }
            });
    }
}

/// Sky dome texels with solid-angle densities, plus their alias table.
pub(super) type Packed = (Vec<[f32; 4]>, Vec<[f32; 2]>);
pub(super) fn dome(d: &Dome) -> Packed {
    let (w, h) = d.size;
    let row = |y: usize| {
        let a = std::f64::consts::PI * y as f64 / h as f64;
        let b = std::f64::consts::PI * (y + 1) as f64 / h as f64;
        (a.cos() - b.cos()) * std::f64::consts::TAU / w as f64
    };
    let mean = d
        .texels
        .iter()
        .map(|c| crate::media::luma(*c) as f64)
        .sum::<f64>()
        / (w * h) as f64;
    // A small floor keeps dim texels reachable next to filtered neighbors.
    let weights: Vec<f64> = d
        .texels
        .par_iter()
        .enumerate()
        .map(|(i, c)| (crate::media::luma(*c) as f64 + 0.02 * mean + 1e-9) * row(i / w))
        .collect();
    let (table, total) = alias(&weights);
    let texels = d
        .texels
        .par_iter()
        .enumerate()
        .map(|(i, c)| {
            c.extend((weights[i] / total / row(i / w)) as f32)
                .to_array()
        })
        .collect();
    let table = table
        .into_iter()
        .map(|(other, keep)| [f32::from_bits(other), keep])
        .collect();
    (texels, table)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alias_table_reproduces_weights() {
        let weights = [0.5, 0., 3., 1.25, 0.25, 7.];
        let (table, total) = alias(&weights);
        let mut got = [0f64; 6];
        for (i, &(other, keep)) in table.iter().enumerate() {
            got[i] += keep as f64 / 6.;
            got[other as usize] += (1. - keep as f64) / 6.;
        }
        for (a, b) in got.iter().zip(weights) {
            assert!((a - b / total).abs() < 1e-6, "{got:?}");
        }
    }
    #[test]
    fn filter_is_symmetric_and_monotonic() {
        let t: Vec<f32> = filter_table().into_iter().map(f32::from_bits).collect();
        assert!(t.windows(2).all(|w| w[0] <= w[1]));
        for i in 0..FILTER {
            assert!((t[i] + t[FILTER - 1 - i]).abs() < 1e-3);
        }
        // Most of the weight stays within half the support.
        assert!(t[FILTER / 4].abs() < 0.1);
    }
    #[test]
    fn packed_normals_round_trip() {
        for n in [Vec3::X, -Vec3::Z, vec3(-0.3, 0.5, -0.8).normalize()] {
            let v = octahedral(n);
            let e = vec2(v as u16 as i16 as f32, (v >> 16) as u16 as i16 as f32) / 32767.;
            let mut q = e.extend(1. - e.x.abs() - e.y.abs());
            if q.z < 0. {
                let s = vec2(1f32.copysign(q.x), 1f32.copysign(q.y));
                q = ((1. - vec2(q.y, q.x).abs()) * s).extend(q.z);
            }
            assert!(q.normalize().distance(n) < 1e-3);
        }
    }
}
