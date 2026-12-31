//! PNG and window share the same cameras and shaders. Interactive motion can
//! offload visibility and shadows to the GPU. Stills default to CPU rendering.
#[cfg(any(feature = "gpu", feature = "reference"))]
pub(crate) mod auger;
#[cfg(not(any(feature = "gpu", feature = "reference")))]
#[path = "view/auger/absent.rs"]
pub(crate) mod auger;
#[cfg(test)]
mod bench;
mod camera;
pub(crate) mod compute;
mod contact;
mod framing;
pub(crate) mod inspection;
pub(crate) mod marks;
pub use camera::render_camera;
#[cfg(target_os = "linux")]
mod desktop;
mod fx;
#[cfg(feature = "gpu")]
pub(crate) mod gpu;
#[cfg(not(feature = "gpu"))]
mod gpu {
    use super::*;
    pub(super) fn sample(
        _: &[Draw],
        _: &Frame,
        _: (usize, usize),
        _: &KeyShadow,
        _: bool,
    ) -> Option<(Vec<Hit>, Vec<f32>)> {
        None
    }
    pub(super) fn probe() -> Result<String, String> {
        Err("CPU build. Rebuild with --features gpu for hardware acceleration".into())
    }
}
pub fn gpu_info() -> Result<String, String> {
    gpu::probe()
}
mod lighting;
pub(crate) mod optics;
#[cfg(feature = "reference")]
pub(crate) mod reference;
mod review;
mod saved;
pub(crate) mod trace;
pub(crate) use review::{fx_check, material_sheet, model_sheet};
pub use saved::render_saved;
pub(crate) use saved::{Saved, comparison};
mod overlay;
mod track;
pub(crate) use track::Track;
pub fn identify(window: &mut Window) {
    #[cfg(target_os = "linux")]
    desktop::identify(window);
    #[cfg(not(target_os = "linux"))]
    let _ = window;
}
use std::path::Path;

use crate::{
    Draw, Scene, Texture,
    effects::{Effects, Mode},
};
use fx::Backdrop;
use glam::{Mat3, Vec2, Vec3, vec2, vec3};
use lighting::Lights;
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use rayon::prelude::*;
use std::time::{Duration, Instant};

const MAX_AREA: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy)]
struct Camera {
    saved: Option<Saved>,
    azimuth: f32,
    elevation: f32,
    pan: Vec2,
    zoom: f32,
    // None preserves the historical preview and Studio export cameras.
    perspective: Option<bool>,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            saved: None,
            azimuth: 32.,
            elevation: 25.,
            pan: Vec2::ZERO,
            zoom: 1.,
            perspective: None,
        }
    }
}

impl Camera {
    fn viewport() -> Self {
        Self {
            azimuth: 66.16963,
            elevation: 26.47318,
            perspective: Some(true),
            ..Self::default()
        }
    }
    fn key(&mut self, key: Key, ctrl: bool) -> bool {
        match key {
            Key::NumPad1 | Key::NumPad3 | Key::NumPad7 => {
                let (az, el) = match key {
                    Key::NumPad1 => (if ctrl { 180. } else { 0. }, 0.),
                    Key::NumPad3 => (if ctrl { -90. } else { 90. }, 0.),
                    _ => (0., if ctrl { -90. } else { 90. }),
                };
                self.azimuth = az;
                self.elevation = el;
                self.perspective = Some(false)
            }
            Key::NumPad5 | Key::P => self.perspective = Some(!self.perspective.unwrap_or(true)),
            Key::NumPadDot | Key::F => {
                self.pan = Vec2::ZERO;
                self.zoom = 1.;
            }
            Key::Home => *self = Self::viewport(),
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    center: Vec3,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    origin: Vec2,
    // Pixels per meter at the orbit target. Depth is linear in these same
    // units, even when the image plane uses perspective.
    scale: f32,
    inv_distance: f32, // zero for orthographic views
    near: f32,         // minimum accepted perspective divisor for a placed camera
    extent: f32,
    floor: f32,
}

// Shared by Studio export and local preview. Keep this box in world axes so
// neither the orbit target nor the framing changes as effects animate.
pub(crate) fn studio_bounds(items: &[Draw], effects: Option<&Effects>) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for obj in items {
        if let Some((a, b)) = obj.world_bounds() {
            lo = lo.min(a);
            hi = hi.max(b);
        }
    }
    if let Some(fx) = effects {
        fx::envelopes(fx, |position, half| {
            let span = vec3(half.x, half.x, half.y);
            lo = lo.min(position - span);
            hi = hi.max(position + span);
        });
    }
    if lo.is_finite() {
        (lo, hi)
    } else {
        (Vec3::NEG_ONE, Vec3::ONE)
    }
}

impl Frame {
    fn fit(
        items: &[Draw],
        w: usize,
        h: usize,
        camera: Camera,
        effects: Option<&Effects>,
        mode: Mode,
    ) -> Self {
        if let Some(saved) = camera.saved {
            return saved.frame(w, h);
        }
        // Avoid tiny shears in orthographic front, side and top views.
        fn sin_cos(deg: f32) -> (f32, f32) {
            let d = deg.rem_euclid(360.);
            match d {
                0. | 360. => (0., 1.),
                90. => (1., 0.),
                180. => (0., -1.),
                270. => (-1., 0.),
                _ => d.to_radians().sin_cos(),
            }
        }
        let (sa, ca) = sin_cos(camera.azimuth);
        let (se, ce) = sin_cos(camera.elevation);
        let eye = vec3(ce * sa, -ce * ca, se);
        let right = vec3(ca, sa, 0.);
        let up = eye.cross(right);
        let viewport = vec2(w as f32, h as f32);
        let origin = viewport * (camera.pan + 0.5) - 0.5;
        if let Some(perspective) = camera.perspective {
            let (lo, hi) = studio_bounds(items, effects);
            let center = lo + (hi - lo) * 0.5;
            let extent = (hi - lo).length().max(1e-6);
            // Fit the bounding sphere once in world space. Recomputing a
            // projected box at each orbit angle makes the model breathe.
            let radius = extent * 0.5;
            let fit = viewport.min_element() * 0.42;
            // Blender 50 mm User Perspective has a long-axis matrix entry of
            // 50 / 36. Keep Studio's original vertical field of view.
            let focal = if mode == Mode::Studio {
                viewport.y / (2. * 25f32.to_radians().tan())
            } else {
                viewport.max_element() * 50. / 72.
            };
            let distance = radius * (1. + (focal / fit).powi(2)).sqrt();
            let scale = if perspective {
                focal / distance
            } else {
                fit / radius
            };
            return Self {
                center,
                eye,
                right,
                up,
                origin,
                scale: scale * camera.zoom,
                inv_distance: if perspective { distance.recip() } else { 0. },
                extent,
                near: 0.,
                floor: lo.z,
            };
        }
        if mode == Mode::Studio {
            let (lo, hi) = studio_bounds(items, effects);
            let center = (lo + hi) * 0.5;
            let aspect = viewport.x / viewport.y;
            let tangent = 25f32.to_radians().tan(); // 50° vertical FOV
            // Each corner needs enough distance both for its projected size
            // and to keep the near face in front of Studio's clipping plane.
            let mut distance: f32 = 0.;
            for x in [lo.x, hi.x] {
                for y in [lo.y, hi.y] {
                    for z in [lo.z, hi.z] {
                        let p = vec3(x, y, z) - center;
                        let span = (p.dot(right).abs() / aspect).max(p.dot(up).abs());
                        distance = distance.max(p.dot(eye) + (span / (0.81 * tangent)).max(0.1));
                    }
                }
            }
            return Self {
                center,
                eye,
                right,
                up,
                origin,
                scale: viewport.y * camera.zoom / (2. * tangent * distance),
                inv_distance: distance.recip(),
                extent: (hi - lo).length().max(1e-7),
                near: 0.,
                floor: lo.z,
            };
        }
        // Fit the projected geometry, not the corners of a loose world AABB.
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let mut floor = f32::INFINITY;
        for obj in items {
            for pos in &obj.mesh.positions {
                let p = obj.matrix.transform_point3(Vec3::from(*pos));
                let q = vec3(p.dot(right), p.dot(up), p.dot(eye));
                floor = floor.min(p.z);
                lo = lo.min(q);
                hi = hi.max(q);
            }
        }
        // Fit preview-only effects without reducing the resolution of the
        // shadow map, which is always sized for the opaque geometry.
        let empty = !floor.is_finite();
        let (geom_lo, geom_hi) = (lo, hi);
        if let Some(effects) = effects {
            fx::envelopes(effects, |p, extent| {
                let v = vec3(p.dot(right), p.dot(up), p.dot(eye));
                lo = lo.min(v - extent.extend(0.));
                hi = hi.max(v + extent.extend(0.));
            });
        }
        if empty {
            floor = -1.;
            if !lo.is_finite() {
                lo = Vec3::NEG_ONE;
                hi = Vec3::ONE;
            }
        }
        let size = (hi - lo).max(Vec3::splat(1e-7));
        let midpoint = (lo + hi) * 0.5;
        let c = if empty {
            midpoint
        } else {
            (geom_lo + geom_hi) * 0.5
        };
        let extent = if empty {
            size.length()
        } else {
            (geom_hi - geom_lo).max(Vec3::splat(1e-7)).length()
        };
        let scale = camera.zoom * 0.81 * (viewport / size.truncate()).min_element();
        let offset = vec2(c.x - midpoint.x, midpoint.y - c.y) * scale;
        Self {
            center: right * c.x + up * c.y + eye * c.z,
            eye,
            right,
            up,
            floor,
            origin: origin + offset,
            scale,
            inv_distance: 0.,
            near: 0.,
            extent,
        }
    }

    fn inv_focal(&self) -> f32 {
        self.inv_distance / self.scale
    }

    fn project(&self, p: Vec3) -> Vec3 {
        let d = (p - self.center) * self.scale;
        let depth = d.dot(self.eye);
        let q = vec2(d.dot(self.right), -d.dot(self.up));
        (self.origin + q / (1. - depth * self.inv_focal())).extend(depth)
    }

    fn image_plane(&self, pixel: Vec2) -> Vec3 {
        let delta = pixel - self.origin;
        self.right * delta.x - self.up * delta.y
    }

    fn relative(&self, plane: Vec3, depth: f32) -> Vec3 {
        (plane * (1. - depth * self.inv_focal()) + self.eye * depth) / self.scale
    }

    fn toward_eye(&self, plane: Vec3) -> Vec3 {
        if self.inv_distance == 0. {
            self.eye
        } else {
            (self.eye - plane * self.inv_focal()).normalize()
        }
    }
}

// Triangle packet at a visible sample. Saving barycentrics instead of material
// and normal buffers lets shading proceed in parallel after visibility is known.
#[repr(C)]
#[derive(Clone, Copy)]
struct Hit {
    z: f32,
    id: u32,
    first: u32,
    b: u16,
    c: u16,
}
unsafe impl bytemuck::Zeroable for Hit {}
unsafe impl bytemuck::Pod for Hit {}
const EMPTY: Hit = Hit {
    z: f32::NEG_INFINITY,
    id: 0,
    first: 0,
    b: 0,
    c: 0,
};

// Project each vertex once. Assign disjoint row bands to workers so even
// coplanar ties use the original scene order without locks or per-core images.
fn raster<T: Send>(
    items: &[Draw],
    w: usize,
    target: &mut [T],
    inv_focal: f32,
    project: impl Fn(Vec3) -> Vec3 + Sync,
    emit: impl Fn(&mut T, usize, usize, f32, f32, f32) + Sync,
) {
    let h = target.len() / w;
    let rows = h
        .div_ceil((rayon::current_num_threads() * 6).min(64))
        .max(12);
    let projected: Vec<_> = items
        .par_iter()
        .map(|obj| {
            let verts: Vec<_> = obj
                .mesh
                .positions
                .iter()
                .map(|p| project(obj.matrix.transform_point3(Vec3::from(*p))))
                .collect();
            // Bound small batches as well as objects, so a single large mesh
            // doesn't force every band to scan its full triangle list.
            let spans: Vec<_> = obj
                .mesh
                .indices
                .chunks(3 * 128)
                .map(|indices| {
                    let mut lo = f32::INFINITY;
                    let mut hi = f32::NEG_INFINITY;
                    for &i in indices {
                        let y = verts[i as usize].y;
                        lo = lo.min(y);
                        hi = hi.max(y);
                    }
                    (lo as usize, hi as usize, indices)
                })
                .collect();
            (verts, spans)
        })
        .collect();
    target
        .par_chunks_mut(rows * w)
        .enumerate()
        .for_each(|(band, dst)| {
            let start = band * rows;
            let end = start + dst.len() / w;
            for (id, (verts, spans)) in projected.iter().enumerate() {
                for (block, &(lo, hi, indices)) in spans.iter().enumerate() {
                    if hi < start || lo >= end {
                        continue;
                    }
                    for (t, idx) in indices.as_chunks::<3>().0.iter().enumerate() {
                        let a = verts[idx[0] as usize];
                        let b = verts[idx[1] as usize];
                        let c = verts[idx[2] as usize];
                        let min = a.min(b).min(c).ceil();
                        let max = a.max(b).max(c).floor();
                        let x0 = min.x as usize;
                        let x1 = ((max.x + 1.) as usize).min(w);
                        let y0 = (min.y as usize).max(start);
                        let y1 = ((max.y + 1.) as usize).min(end);
                        if x0 >= x1 || y0 >= y1 {
                            continue;
                        }
                        let u = b - a;
                        let v = c - a;
                        let det = u.x * v.y - u.y * v.x;
                        if det.abs() < 1e-8 {
                            continue;
                        }
                        // Screen-space triangle weights are affine in reciprocal depth.
                        // Convert back to mesh-space weights before interpolating depth,
                        // normals or texture coordinates. Orthographic shadow maps skip it.
                        let inverse_w = if inv_focal == 0. {
                            Vec3::ONE
                        } else {
                            let depths = Vec3::ONE - vec3(a.z, b.z, c.z) * inv_focal;
                            if depths.min_element() <= 0. {
                                continue;
                            }
                            depths.recip()
                        };
                        let dx = vec2(v.y, -u.y) / det;
                        let dy = vec2(-v.x, u.x) / det;
                        for y in y0..y1 {
                            let row = dy * (y as f32 - a.y);
                            let (mut left, mut right) = (x0, x1);
                            // Avoid traversing a near-empty bounding box for long diagonal
                            // slivers, such as caps from triangulated curved profiles.
                            if x1 - x0 > 32 {
                                for (offset, gradient) in [
                                    (row.x, dx.x),
                                    (row.y, dx.y),
                                    (1. - row.x - row.y, -dx.x - dx.y),
                                ] {
                                    let at = a.x - (offset + 1.0e-6) / gradient;
                                    if gradient > 0. {
                                        left = left.max((at - 1.) as usize);
                                    }
                                    if gradient < 0. {
                                        right = right.min((at + 2.) as usize);
                                    }
                                }
                            }
                            for x in left..right {
                                let bc = row + dx * (x as f32 - a.x);
                                if bc.x >= -1e-6 && bc.y >= -1e-6 && bc.x + bc.y <= 1.000001 {
                                    let bc = if inv_focal == 0. {
                                        bc
                                    } else {
                                        let w = vec3(1. - bc.x - bc.y, bc.x, bc.y) * inverse_w;
                                        vec2(w.y, w.z) / w.element_sum()
                                    };
                                    let z = a.z + u.z * bc.x + v.z * bc.y;
                                    emit(
                                        &mut dst[(y - start) * w + x],
                                        id,
                                        3 * (block * 128 + t),
                                        z,
                                        bc.x,
                                        bc.y,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        });
}

// Orthographic shadow catcher. Render the nearest surface above the floor,
// then blur two height-weighted masks for broad shade and contact detail.
const SIDE: usize = 384;
fn blur(mask: &mut [f32], radius: usize) {
    let mut temp = vec![0.; mask.len()];
    fn pass(input: &[f32], out: &mut [f32], r: usize) {
        for y in 0..SIDE {
            let row = &input[y * SIDE..(y + 1) * SIDE];
            let mut acc: f32 = row[..r].iter().sum();
            for x in 0..SIDE {
                if x + r < SIDE {
                    acc += row[x + r];
                }
                if x > r {
                    acc -= row[x - r - 1];
                }
                out[x * SIDE + y] = (acc / (2 * r + 1) as f32).max(0.);
            }
        }
    }
    for _ in 0..3 {
        pass(mask, &mut temp, radius);
        pass(&temp, mask, radius);
    }
}
struct Shade {
    mask: Vec<f32>,
    origin: Vec2,
    scale: f32,
}
impl Shade {
    fn new(items: &[Draw], f: &Frame) -> Self {
        let scale = SIDE as f32 * 0.74 / f.extent;
        let origin = Vec2::splat(SIDE as f32 * 0.5) - f.center.truncate() * scale;
        let mut heights = vec![f32::INFINITY; SIDE * SIDE];
        raster(
            items,
            SIDE,
            &mut heights,
            0.,
            |p| (p.truncate() * scale + origin).extend((p.z - f.floor) / f.extent),
            |d, _, _, z, _, _| *d = d.min(z),
        );
        let mut contact = heights
            .iter()
            .map(|h| (-h.max(0.) * 70.).exp())
            .collect::<Vec<_>>();
        for x in &mut heights {
            *x = (-x.max(0.) * 6.).exp();
        }
        blur(&mut contact, 3);
        blur(&mut heights, 16);
        for (a, b) in heights.iter_mut().zip(contact) {
            *a = *a * 0.28 + b * 0.46;
        }
        Self {
            mask: heights,
            origin,
            scale,
        }
    }
    fn sample(&self, ground: Vec2) -> f32 {
        let p = ground * self.scale + self.origin;
        if p.min_element() < 0. || p.max_element() >= (SIDE - 1) as f32 {
            return 0.;
        }
        let i = p.y as usize * SIDE + p.x as usize;
        let tx = p.x.fract();
        let ty = p.y.fract();
        let a = &self.mask[i..];
        (a[0] * (1. - tx) + a[1] * tx) * (1. - ty) + (a[SIDE] * (1. - tx) + a[SIDE + 1] * tx) * ty
    }
}

// Match the normal map, atlas bake and exported glTF handedness.
pub(crate) fn tangent_frame(mesh: &crate::Mesh, face: usize, n: Vec3, transform: Mat3) -> Mat3 {
    crate::atlas::tangent::frame(mesh, face, n, transform)
}
pub(crate) fn texture(tex: &Texture, uv: Vec2) -> Vec3 {
    sample_map(tex, uv, true)
}
pub(crate) fn sample_map(tex: &Texture, uv: Vec2, srgb: bool) -> Vec3 {
    let a = tex.width as usize;
    let b = tex.height as usize;
    if a == 0 || b == 0 || !uv.is_finite() {
        return Vec3::ZERO;
    }
    let p = (uv - uv.floor()) * vec2(a as f32, b as f32) - 0.5;
    let px = p.floor();
    let d = p - px;
    let x = (px.x as isize).rem_euclid(a as isize) as usize;
    let y = (px.y as isize).rem_euclid(b as isize) as usize;
    let nx = if x + 1 == a { 0 } else { x + 1 };
    let ny = if y + 1 == b { 0 } else { y + 1 };
    let bilerp = |fetch: &dyn Fn(usize, usize) -> Vec3| {
        fetch(x, y)
            .lerp(fetch(nx, y), d.x)
            .lerp(fetch(x, ny).lerp(fetch(nx, ny), d.x), d.y)
    };
    if tex.is_grayscale() {
        if srgb {
            bilerp(&|u, v| Vec3::splat(crate::media::srgb_to_linear_u8(tex.rgb[v * a + u])))
        } else {
            bilerp(&|u, v| Vec3::splat(tex.rgb[v * a + u] as f32 / 255.))
        }
    } else if srgb {
        bilerp(&|u, v| {
            let i = (v * a + u) * 3;
            vec3(
                crate::media::srgb_to_linear_u8(tex.rgb[i]),
                crate::media::srgb_to_linear_u8(tex.rgb[i + 1]),
                crate::media::srgb_to_linear_u8(tex.rgb[i + 2]),
            )
        })
    } else {
        bilerp(&|u, v| {
            let i = (v * a + u) * 3;
            vec3(
                tex.rgb[i] as f32,
                tex.rgb[i + 1] as f32,
                tex.rgb[i + 2] as f32,
            ) / 255.
        })
    }
}

fn linear_data(t: &Texture, uv: Vec2) -> Vec3 {
    sample_map(t, uv, false)
}

// Low-discrepancy spiral. Neighbors outside the local sphere or below the
// tangent plane do not occlude this sample. Screen space distances are in pixels.
fn occlusion(
    hits: &[Hit],
    (w, h): (usize, usize),
    (x, y): (usize, usize),
    n: Vec3,
    f: &Frame,
    taps: &[Vec2],
    radius: f32,
) -> f32 {
    let mut sum = 0.;
    let z = hits[y * w + x].z;
    let inv_focal = f.inv_focal();
    let radial = (vec2(x as f32, y as f32) - f.origin) * inv_focal;
    for t in taps {
        let xx = x as i32 + t.x as i32;
        let yy = y as i32 + t.y as i32;
        if xx < 0 || xx >= w as i32 || yy < 0 || yy >= h as i32 {
            continue;
        }
        let neighbor = hits[yy as usize * w + xx as usize].z;
        let dz = neighbor - z;
        if dz.abs() > radius {
            continue;
        }
        // Reconstruct the offset in camera axes at the neighbor's depth.
        let v = (*t * (1. - neighbor * inv_focal) - radial * dz).extend(dz);
        let d2 = v.length_squared();
        let cosine = n.dot(v) / d2.max(1.).sqrt();
        sum += (cosine - 0.04).max(0.) * (1. - d2 / (radius * radius)).max(0.);
    }
    (1. - sum * 2.8 / taps.len() as f32).max(0.33)
}

// Soft shadows from a broad key. Estimate the penumbra from local blocker
// depths. Compare against the receiver plane, so sloped faces don't shadow
// themselves when sampling a large disk.
struct KeyShadow {
    depth: Vec<f32>,
    basis: Mat3,
    scale: f32,
    side: usize,
    offsets: Vec<Vec<Vec2>>,
}

impl KeyShadow {
    fn setup(f: &Frame, key: Vec3, fast: bool) -> Self {
        let side = if fast { 384 } else { 1024 };
        let x = key.cross(Vec3::Z).normalize();
        let basis = Mat3::from_cols(x, key.cross(x), key).transpose();
        let scale = 0.995 * (side as f32) / f.extent;
        let depth = Vec::new();
        let count = if fast { 4 } else { 20 };
        let offsets = (0..16)
            .map(|r| {
                (0..count)
                    .map(|i| {
                        let theta = (i as f32) * 2.399963 + (r as f32) * 0.393;
                        let radius = ((i as f32 + 0.5) / count as f32).sqrt();
                        Vec2::from_angle(theta) * radius
                    })
                    .collect()
            })
            .collect();
        Self {
            depth,
            basis,
            scale,
            side,
            offsets,
        }
    }
    fn visibility(&self, p: Vec3, n: Vec3, phase: usize) -> f32 {
        let normal = self.basis * n;
        if normal.z < 0.025 {
            return 1.;
        }
        let pos = self.basis * (p * self.scale) + normal * 0.8;
        let center = pos.truncate() + 0.5 * self.side as f32;
        let slope = -normal.truncate() / normal.z;
        let blocker = |delta: Vec2| -> f32 {
            let uv = (center + delta).round();
            if uv.min_element() < 0. || uv.max_element() >= self.side as f32 {
                return 0.;
            }
            let z = self.depth[uv.y as usize * self.side + uv.x as usize];
            (z - pos.z - slope.dot(uv - center) - 0.5).max(0.)
        };
        let offsets = &self.offsets[phase];
        let mut max_h = blocker(Vec2::ZERO);
        let mut occupied = 0;
        for &d in offsets.iter().take(5) {
            let q = blocker(d * (self.side as f32 * 0.03));
            if q > 0. {
                occupied += 1;
            }
            max_h = max_h.max(q);
        }
        if max_h == 0. {
            return 1.;
        }
        let radius = 1.5 + (max_h * 0.19).min(self.side as f32 * 0.053);
        let mut amt = 0.;
        for &d in offsets {
            amt += blocker(d * radius).min(1.);
        }
        let shadow = amt / (offsets.len() as f32);
        let confidence = (occupied as f32 * 0.35 + 0.1).min(1.);
        1. - shadow * (0.87 + confidence * 0.13)
    }
}

struct Lighting {
    key: Vec3,
    half_key: Vec3,
    rim: Vec3,
    half_rim: Vec3,
}
impl Lighting {
    fn new(f: &Frame) -> Self {
        let key = (-0.8 * f.right + 0.4 * f.eye + Vec3::Z).normalize();
        let rim = (0.6 * f.right - 0.9 * f.eye + 0.8 * Vec3::Z).normalize();
        Self {
            key,
            half_key: (key + f.eye).normalize(),
            rim,
            half_rim: (rim + f.eye).normalize(),
        }
    }
    fn shade(
        &self,
        eye: Vec3,
        n: Vec3,
        base: Vec3,
        metal: f32,
        rough: f32,
        visibility: f32,
    ) -> Vec3 {
        let sky = (0.5 + n.z * 0.5).clamp(0., 1.);
        let key = n.dot(self.key).max(0.);
        let rim = n.dot(self.rim).max(0.);
        let warm = vec3(1.0, 0.94, 0.85);
        let cool = vec3(0.77, 0.88, 1.);
        let light = Vec3::splat(0.103)
            + cool * (0.295 * sky)
            + warm * (0.95 * key * visibility)
            + cool * (0.49 * rim);
        let facing = n.dot(eye).abs().clamp(0., 1.);
        let refl_z = 2. * n.z * facing - eye.z;
        let sky_refl = (0.5 + refl_z / (rough + 0.08)).clamp(0., 1.);
        let env = 0.09 + 0.49 * sky_refl + 0.34 * refl_z.abs();
        let fresnel = (1. - facing).powi(5) * (1. - rough * 0.82);
        let f0 = Vec3::splat(0.04).lerp(base, metal);
        let spec = f0.lerp(Vec3::ONE, fresnel);
        let width = 0.018 + 0.36 * rough * rough;
        let lobe = |half: Vec3| {
            let x = n.dot(half).max(0.);
            width * 0.23 / (width + 1. - x * x).powi(2)
        };
        let glints = warm * lobe(self.half_key) * visibility + cool * lobe(self.half_rim);
        base * light * (1. - metal) + spec * (env + glints)
    }
}

// Resolve high-contrast stair steps in motion without blurring the whole
// frame. Two perpendicular differences indicate a corner. Opposing pairs
// alone indicate a straight edge or a one-pixel line, which we keep sharp.
// The UI, particle sprites and text on image panels are drawn afterwards.
fn smooth_steps(pixels: &[u32], width: usize) -> Vec<u32> {
    let mut result = pixels.to_vec();
    if width < 3 || pixels.len() < width * 3 {
        return result;
    }
    let luma = |p: u32| ((p >> 16 & 255) + (p >> 8 & 255) * 2 + (p & 255)) as i32;
    result[width..pixels.len() - width]
        .par_chunks_mut(width)
        .enumerate()
        .for_each(|(row, dst)| {
            let start = (row + 1) * width;
            for (x, slot) in dst.iter_mut().enumerate().take(width - 1).skip(1) {
                let i = start + x;
                let c = pixels[i];
                let v = luma(c);
                let (left, right) = (pixels[i - 1], pixels[i + 1]);
                let gx = luma(left) - luma(right);
                if gx.abs() < 88 {
                    continue;
                }
                let (up, down) = (pixels[i - width], pixels[i + width]);
                let gy = luma(up) - luma(down);
                if gy.abs() < 88 {
                    continue;
                }
                let far = |a, b| {
                    if (luma(a) - v).abs() > (luma(b) - v).abs() {
                        a
                    } else {
                        b
                    }
                };
                let a = far(left, right);
                let b = far(up, down);
                if (luma(a) - v).signum() != (luma(b) - v).signum() {
                    continue;
                }
                // One eighth from each neighbor. Integer lanes stay independent.
                let mix = |mask| (((c & mask) * 6 + (a & mask) + (b & mask)) >> 3) & mask;
                *slot = mix(0xff00ff) | mix(0xff00);
            }
        });
    result
}

// Only Studio has an opaque sky independent of moving geometry. Save it
// after two matching views. Orbiting never precomputes a throwaway sky.
#[derive(Default)]
struct SkyCache {
    key: Option<((usize, usize), Frame, f32)>,
    pixels: Vec<u32>,
}
impl SkyCache {
    fn get(
        &mut self,
        size: (usize, usize),
        f: &Frame,
        lights: &Lights,
        clock: f32,
    ) -> Option<&[u32]> {
        let key = Some((size, *f, clock));
        if self.key != key {
            self.key = key;
            self.pixels.clear();
            return None;
        }
        if self.pixels.is_empty() {
            let (w, h) = size;
            self.pixels.resize(w * h, 0);
            self.pixels
                .par_chunks_mut(w)
                .enumerate()
                .for_each(|(y, row)| {
                    for (x, pixel) in row.iter_mut().enumerate() {
                        let plane = f.image_plane(vec2(x as f32, y as f32));
                        *pixel = fx::encode(lights.background(-f.toward_eye(plane)));
                    }
                });
        }
        Some(&self.pixels)
    }
}

fn cpu_samples(
    items: &[Draw],
    f: &Frame,
    (w, h): (usize, usize),
    shadows: &KeyShadow,
) -> (Vec<Hit>, Vec<f32>) {
    let depth = shadow_depth(items, f.center, shadows);
    (visibility(items, f, (w, h)), depth)
}

fn shadow_depth(items: &[Draw], center: Vec3, shadows: &KeyShadow) -> Vec<f32> {
    let KeyShadow {
        side, basis, scale, ..
    } = *shadows;
    let mut depth = vec![f32::NEG_INFINITY; side * side];
    let holed: Vec<_> = items.iter().map(Draw::holed).collect();
    raster(
        items,
        side,
        &mut depth,
        0.,
        |p| basis * (p - center) * scale + vec3(0.5, 0.5, 0.) * (side as f32),
        |d, id, first, z, b, c| {
            if !holed[id] || items[id].there(first / 3, 1. - b - c, b, c) {
                *d = d.max(z)
            }
        },
    );

    depth
}

fn visibility(items: &[Draw], f: &Frame, (w, h): (usize, usize)) -> Vec<Hit> {
    let mut hits: Vec<_> = (0..w * h).into_par_iter().map(|_| EMPTY).collect();
    let holed: Vec<_> = items.iter().map(Draw::holed).collect();
    raster(
        items,
        w,
        &mut hits,
        f.inv_focal(),
        |p| f.project(p),
        |hit, id, first, z, b, c| {
            if z > hit.z && (!holed[id] || items[id].there(first / 3, 1. - b - c, b, c)) {
                *hit = Hit {
                    z,
                    id: id as u32,
                    first: first as u32,
                    b: (b * 65535.).round() as u16,
                    c: (c * 65535.).round() as u16,
                };
            }
        },
    );
    hits
}

enum Pass<'a> {
    Orbit {
        interactive: bool,
        saved: Option<Saved>,
        overlays: bool,
    },
    Interior {
        clipped: &'a [Draw],
        shadow_center: Vec3,
    },
}

fn frame(
    items: &[Draw],
    (width, height): (usize, usize),
    camera: Camera,
    motion: Option<&mut SkyCache>,
    reference: &[Draw],
    scene: Option<&Scene>,
    mode: Mode,
) -> Backdrop {
    // A sampled motion box already includes moving emitters over the
    // whole clip. Fitting them a second time would move the camera per tick.
    let bounds = scene.filter(|s| {
        !matches!(reference, [sample] if sample.mesh.indices.is_empty() && s.fx_moving_anchors())
    });
    frame_with_bounds(
        items,
        (width, height),
        camera,
        motion,
        (reference, bounds.map(|s| &s.effects)),
        scene,
        mode,
    )
}

fn frame_with_bounds(
    items: &[Draw],
    (width, height): (usize, usize),
    camera: Camera,
    motion: Option<&mut SkyCache>,
    (reference, bounds): (&[Draw], Option<&Effects>),
    scene: Option<&Scene>,
    mode: Mode,
) -> Backdrop {
    let ss = if motion.is_none() && width * height <= MAX_AREA / 4 {
        2
    } else {
        1
    };
    let (w, h) = (width * ss, height * ss);
    let f = Frame::fit(
        if reference.is_empty() {
            items
        } else {
            reference
        },
        w,
        h,
        camera,
        bounds.filter(|_| mode != Mode::Solid),
        mode,
    );
    shade_frame(
        items,
        (width, height, ss),
        f,
        motion,
        Pass::Orbit {
            interactive: !reference.is_empty(),
            saved: camera.saved,
            overlays: true,
        },
        scene,
        mode,
    )
}

fn shade_frame(
    original: &[Draw],
    (width, height, ss): (usize, usize, usize),
    f: Frame,
    motion: Option<&mut SkyCache>,
    pass: Pass<'_>,
    scene: Option<&Scene>,
    mode: Mode,
) -> Backdrop {
    let fast = motion.is_some();
    let overlays = match &pass {
        Pass::Orbit { overlays, .. } => *overlays,
        Pass::Interior { .. } => true,
    };
    let visible = scene.filter(|_| mode != Mode::Solid && overlays);
    let (w, h) = (width * ss, height * ss);
    let lights = Lights::new(&f, mode, scene.map(Scene::fx_lights).as_deref());
    let sky = motion
        .filter(|_| mode == Mode::Studio)
        .and_then(|cache| cache.get((w, h), &f, &lights, scene.map_or(14., |s| s.effects.clock)));
    let ground = (mode != Mode::Studio && f.near == 0.).then(|| Shade::new(original, &f));
    let lighting = Lighting::new(&f);
    let key = if mode == Mode::Studio {
        lights.key
    } else {
        lighting.key
    };
    let mut shadows = KeyShadow::setup(&f, key, fast);
    let exposure = match &pass {
        Pass::Orbit { saved: Some(c), .. } => c.ev.exp2(),
        _ => 1.,
    };
    let (items, hits, depth, offset) = match pass {
        Pass::Orbit {
            interactive, saved, ..
        } => {
            let items = original;
            let (mut hits, depth) = gpu::sample(items, &f, (w, h), &shadows, fast || interactive)
                .unwrap_or_else(|| cpu_samples(items, &f, (w, h), &shadows));
            // An interior camera can straddle large triangles (e.g. the floor).
            // The fast rasterizer assumes positive W. Resolve primary hits with rays
            // in this case, keeping shadow geometry and original triangle indices.
            if saved.is_some()
                && items.iter().any(|o| {
                    o.mesh.positions.iter().any(|p| {
                        (o.matrix.transform_point3((*p).into()) - f.center).dot(f.eye)
                            * f.inv_distance
                            >= 0.9999
                    })
                })
                && let Ok(tree) = crate::rays::Tree::new(items)
            {
                let eye = f.center + f.eye / f.inv_distance;
                hits.par_iter_mut().enumerate().for_each(|(i, h)| {
                    let d = -f.toward_eye(f.image_plane(vec2((i % w) as f32, (i / w) as f32)));
                    *h = tree
                        .cast(items, eye, d, f32::INFINITY)
                        .map_or(EMPTY, |hit| Hit {
                            z: (eye + d * hit.distance - f.center).dot(f.eye) * f.scale,
                            id: hit.object as u32,
                            first: (3 * hit.face) as u32,
                            b: (hit.weights.y * 65535.).round() as u16,
                            c: (hit.weights.z * 65535.).round() as u16,
                        })
                });
            }

            (original, hits, depth, Vec3::ZERO)
        }
        // Shadows must include off-camera casters. Panel anchors likewise use
        // the original geometry, even when a wall crosses the near plane.
        Pass::Interior {
            clipped,
            shadow_center,
        } => (
            clipped,
            visibility(clipped, &f, (w, h)),
            shadow_depth(original, shadow_center, &shadows),
            f.center - shadow_center,
        ),
    };
    shadows.depth = depth;
    let contacts = if mode == Mode::Studio && f.near > 0. {
        contact::Contact::new(original, &f, &hits, w, h, f.center - offset)
    } else {
        None
    };
    let nm = items.iter().map(Draw::normal_matrix).collect::<Vec<_>>();
    let radius = (f.extent * f.scale * 0.08).clamp(3., w.max(h) as f32 + 3.);
    let count = if fast { 6 } else { 24 };
    let taps = (0..16)
        .map(|phase| {
            (0..count)
                .map(|i| {
                    let r = (i as f32 + 1.) / count as f32;
                    (Vec2::from_angle(i as f32 * 2.399963 + phase as f32 * 0.393)
                        * ((radius - 2.) * r * r + 2.))
                        .round()
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let advanced = optics::Preview::new(original, &lights, f.center, key, mode);
    let sample = |x: usize, y: usize| {
        let hit = hits[y * w + x];
        let plane = f.image_plane(vec2(x as f32, y as f32));
        let eye = f.toward_eye(plane);
        if !hit.z.is_finite() {
            let uv = vec2(x as f32 / w as f32, y as f32 / h as f32);
            let glow = (1. - (uv - vec2(0.36, 0.52)).length_squared() * 1.42).max(0.);
            let back = match mode {
                Mode::Studio => return lights.background(-eye),
                Mode::Solid => Vec3::splat(0.052 + glow * 0.058),
                Mode::Classic => {
                    vec3(0.015, 0.019, 0.029)
                        + vec3(0.086, 0.094, 0.12) * glow
                        + Vec3::splat(0.018 * uv.y)
                }
            };
            if f.eye.z < 0.001 || ground.is_none() {
                return back;
            }
            let p = f.center + plane / f.scale;
            let on_plane = p + f.eye * ((f.floor - p.z) / f.eye.z);
            return back
                * (1.
                    - ground.as_ref().unwrap().sample(on_plane.truncate())
                        * (f.eye.z * 8.).min(1.));
        }
        let id = hit.id as usize;
        let obj = &items[id];
        let mesh = &obj.mesh;
        let mat = &obj.mat;
        let index = hit.first as usize;
        let idx = &mesh.indices[index..index + 3];
        let a = idx[0] as usize;
        let b = idx[1] as usize;
        let c = idx[2] as usize;
        let wb = hit.b as f32 / 65535.;
        let wc = hit.c as f32 / 65535.;
        let wa = 1. - wb - wc;
        let norm = |j: usize| Vec3::from(mesh.normals[j]);
        let mut n = (nm[id] * (norm(a) * wa + norm(b) * wb + norm(c) * wc)).normalize_or_zero();
        if n.dot(eye) < 0. {
            n = -n;
        }
        if mat.finish.as_ref().is_some_and(|f| !f.only_glows()) && mode != Mode::Solid {
            let relative = f.relative(plane, hit.z);
            let p = relative + f.center;
            let uv = optics::coords(obj, index / 3, vec3(wa, wb, wc));
            let surf = optics::Surface::sample(obj, index / 3, uv, p, n);
            let local = vec3(n.dot(f.right), -n.dot(f.up), n.dot(f.eye));
            let phase = (x * 3 + y * 5 + x * y * 4) % 16;
            let ao = occlusion(&hits, (w, h), (x, y), local, &f, &taps[phase], radius);
            let visibility = shadows.visibility(relative + offset, n, phase);
            let c = advanced.shade(id, surf, p, eye, visibility, 0.16 + 0.84 * ao);
            return if mode == Mode::Studio {
                c * (c * 1.65 + 0.22) / (c * (c * 1.62 + 0.60) + 0.26)
            } else {
                c.min(Vec3::splat(0.65))
                    + (c - 0.65).max(Vec3::ZERO) / (1. + (c - 0.65).max(Vec3::ZERO) / 0.35)
            };
        }
        let mut base = Vec3::from(mat.color);
        let (mut metal, mut rough) = (mat.metallic, mat.roughness);
        let mut glow = Vec3::ZERO;
        if let Some(f) = mat.finish.as_deref().filter(|_| mode != Mode::Solid) {
            glow = Vec3::from(f.emission) * f.strength;
            if let Some(tex) = &f.emitter {
                let uv = optics::coords(obj, index / 3, vec3(wa, wb, wc));
                glow *= texture(tex, uv);
            }
        }
        if mode != Mode::Solid && (mat.texture.is_some() || mat.maps.active()) {
            let at = |j: usize| Vec2::from(mesh.uvs[j]);
            let uv = at(a) * wa + at(b) * wb + at(c) * wc;
            if let Some(tex) = &mat.texture {
                base *= texture(tex, uv);
            }
            if let Some(tex) = &mat.maps.roughness {
                rough = linear_data(tex, uv).x;
            }
            if let Some(tex) = &mat.maps.metallic {
                metal = linear_data(tex, uv).x;
            }
            if mat.maps.normal.is_some() {
                n = inspection::mapped_normal(obj, index / 3, n, uv);
            }
        }
        let local = vec3(n.dot(f.right), -n.dot(f.up), n.dot(f.eye));
        let phase = (x * 3 + y * 5 + x * y * 4) % 16;
        let ao = occlusion(&hits, (w, h), (x, y), local, &f, &taps[phase], radius);
        let relative = f.relative(plane, hit.z);
        let visibility = shadows.visibility(relative + offset, n, phase);
        let visibility = if mode == Mode::Solid || visibility >= 0.99 {
            visibility
        } else {
            crate::media::luma(advanced.shadow(f.center + relative, n, visibility))
        };
        let shaded = match mode {
            Mode::Studio => lights.studio(eye, n, base, metal, rough, visibility),
            Mode::Classic => lighting.shade(f.eye, n, base, metal, rough, visibility),
            Mode::Solid => Vec3::splat(
                0.51 * (0.34
                    + 0.13 * n.z
                    + 0.72 * n.dot(key).max(0.) * visibility
                    + 0.10 * (1. - n.dot(f.eye)).powi(3)),
            ),
        };
        let mut direct = lights.local(relative, n, mode == Mode::Studio);
        // Fast wrap preview. The offline tracer measures actual thickness.
        let s = mat.subsurface;
        if s.weight > 0. && metal < 1. && mode != Mode::Solid {
            let back = lights.local(relative, -n, mode == Mode::Studio)
                + lights.sun * (-n.dot(key)).max(0.);
            direct += Vec3::from(s.tint)
                * back
                * (s.weight * (1. - metal) * s.radius / (s.radius + 0.02));
        }
        if mode == Mode::Studio {
            // Inside rooms the ceiling often blocks the sun. Local light
            // should still reveal seams, contact and the weight of props.
            let c = if f.near > 0. {
                let v = contacts
                    .as_ref()
                    .map_or(1., |c| c.visibility(relative + f.center, n.z));
                (shaded + base * direct) * ((0.12 + 0.88 * ao) * v) + glow
            } else {
                shaded * (0.76 + 0.24 * ao) + base * direct + glow
            };
            return c * (c * 1.65 + 0.22) / (c * (c * 1.62 + 0.60) + 0.26);
        }
        let color = (shaded + base * direct) * ao + glow;
        // Shoulder on bright reflections only. Keep diffuse midtones stable.
        color.min(Vec3::splat(0.65))
            + (color - 0.65).max(Vec3::ZERO) / (1. + (color - 0.65).max(Vec3::ZERO) / 0.35)
    };

    let mut pixels = vec![0; width * height];
    pixels
        .par_chunks_mut(width)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, pixel) in row.iter_mut().enumerate() {
                if let Some(bg) = sky
                    && !hits[y * w + x].z.is_finite()
                {
                    *pixel = bg[y * w + x];
                    continue;
                }
                let mut color = Vec3::ZERO;
                for j in 0..ss {
                    for i in 0..ss {
                        color += sample(ss * x + i, ss * y + j);
                    }
                }
                let rgb = color / (ss * ss) as f32 * exposure;
                if fast {
                    *pixel = fx::encode(rgb);
                    continue;
                }
                *pixel = crate::media::pack_rgb(
                    crate::media::linear_to_srgb_u8(rgb.x),
                    crate::media::linear_to_srgb_u8(rgb.y),
                    crate::media::linear_to_srgb_u8(rgb.z),
                );
            }
        });
    if fast {
        pixels = smooth_steps(&pixels, width);
    }
    Backdrop::new(visible, original, f, pixels, hits, (width, height), ss)
}

/// Small framing draft using interactive shading.
pub(crate) fn quick(scene: &Scene) -> Result<Vec<u8>, String> {
    let timed = scene.fx_frame(0., None)?;
    let scene = timed.as_ref();
    let base = frame(
        &scene.display(0.)?,
        (320, 256),
        Camera {
            elevation: 22.,
            ..Camera::default()
        },
        Some(&mut SkyCache::default()),
        &[],
        Some(scene),
        scene.effects.mode,
    );
    encode_png(base.flatten(0.), 320, 256)
}

/// Snapshot of the live viewport, including timed layers. Time is in seconds.
pub fn render_scene(
    scene: &Scene,
    time: f32,
    width: u32,
    height: u32,
    az: f32,
    el: f32,
) -> Result<Vec<u8>, String> {
    if !time.is_finite() || time < 0. {
        return Err("preview time must be finite and nonnegative".into());
    }
    let items = scene.display(time)?;
    render_pose(scene, &items, time, (width, height), (az, el), &[])
}

/// Four evenly spaced samples, left-to-right then top-to-bottom. Cache the opaque
/// pass while only effects move. Bound rigged motion once for a stable camera.
pub(crate) fn timing_sheet(
    scene: &Scene,
    start: f32,
    end: f32,
    azimuth: f32,
    elevation: f32,
) -> Result<Vec<u8>, String> {
    if !start.is_finite() || start < 0. || !end.is_finite() || end <= start {
        return Err("timing sheet needs 0 <= start < end in seconds".into());
    }
    if !azimuth.is_finite() || !(-90.0..=90.0).contains(&elevation) {
        return Err("finite azimuth and elevation -90..90 required".into());
    }
    let (w, h) = (320, 256);
    let mut sheet = vec![0; 4 * w * h];
    let mut pixels = Vec::new();
    let step = (end - start) / 3.;
    let times = [start, start + step, end - step, end];
    let bounds = scene
        .playing_clip()
        .map(|id| sampled_bounds(scene, id, times))
        .transpose()?
        .unwrap_or_default();
    let mut cached = None;
    for (i, t) in times.into_iter().enumerate() {
        if cached.is_none() || scene.playing_clip().is_some() || scene.fx_needs_shading() {
            let timed = scene.fx_frame(t, None)?;
            cached = Some(frame(
                &scene.display(t)?,
                (w, h),
                Camera {
                    azimuth,
                    elevation,
                    ..Camera::default()
                },
                None,
                &bounds,
                Some(timed.as_ref()),
                scene.effects.mode,
            ));
        }
        cached.as_ref().unwrap().compose(t, &mut pixels);
        for (y, row) in pixels.chunks_exact(w).enumerate() {
            let offset = (i / 2 * h + y) * 2 * w + i % 2 * w;
            sheet[offset..offset + w].copy_from_slice(row);
        }
    }
    encode_png(sheet, (w * 2) as u32, (h * 2) as u32)
}

pub(crate) fn render_pose(
    scene: &Scene,
    items: &[Draw],
    time: f32,
    size: (u32, u32),
    angles: (f32, f32),
    reference: &[Draw],
) -> Result<Vec<u8>, String> {
    let timed = scene.fx_frame(time, None)?;
    preview(items, size, angles, reference, Some(timed.as_ref()), time)
}

pub fn render(
    items: &[Draw],
    width: u32,
    height: u32,
    azimuth: f32,
    elevation: f32,
) -> Result<Vec<u8>, String> {
    render_with_bounds(items, width, height, azimuth, elevation, &[])
}

// Sample the animation extent once so the camera stays still during movement.
pub(crate) fn motion_bounds(scene: &crate::Scene, clip: &str) -> Result<Vec<Draw>, String> {
    let duration = scene.rig().duration(clip)?;
    sampled_bounds(scene, clip, (0..=16).map(|i| duration * (i as f32 / 16.)))
}
fn sampled_bounds(
    scene: &Scene,
    clip: &str,
    times: impl IntoIterator<Item = f32>,
) -> Result<Vec<Draw>, String> {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let mut reference = scene.items();
    reference.truncate(1);
    if reference.is_empty() {
        return Ok(reference);
    }
    let attached = scene.effects.mode != Mode::Solid && scene.fx_moving_anchors();
    for time in times {
        if attached {
            let timed = scene.fx_frame(time, Some(clip))?;
            fx::motion_envelopes(timed.as_ref(), &mut lo, &mut hi);
        }
        for item in scene.pose(clip, time)? {
            if let Some((a, b)) = item.world_bounds() {
                lo = lo.min(a);
                hi = hi.max(b);
            }
        }
    }
    let mut bounds = crate::Mesh::default();
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            for z in [lo.z, hi.z] {
                bounds.positions.push([x, y, z])
            }
        }
    }
    reference[0].matrix = glam::Mat4::IDENTITY;
    reference[0].mesh = std::sync::Arc::new(bounds);
    Ok(reference)
}

pub(crate) fn render_with_bounds(
    items: &[Draw],
    width: u32,
    height: u32,
    azimuth: f32,
    elevation: f32,
    reference: &[Draw],
) -> Result<Vec<u8>, String> {
    preview(
        items,
        (width, height),
        (azimuth, elevation),
        reference,
        None,
        0.,
    )
}

fn check_size(width: u32, height: u32) -> Result<(), String> {
    if !(1..=4096).contains(&width)
        || !(1..=4096).contains(&height)
        || width * height > MAX_AREA as u32
    {
        return Err("PNG requires 1..4096 per side, at most 8388608 pixels".into());
    }
    Ok(())
}

fn preview(
    items: &[Draw],
    (width, height): (u32, u32),
    (azimuth, elevation): (f32, f32),
    reference: &[Draw],
    scene: Option<&Scene>,
    time: f32,
) -> Result<Vec<u8>, String> {
    check_size(width, height)?;
    if !azimuth.is_finite() || !elevation.is_finite() || !(-90.0..=90.0).contains(&elevation) {
        return Err("finite azimuth and elevation -90..90 required".into());
    }
    let backdrop = frame(
        items,
        (width as usize, height as usize),
        Camera {
            azimuth,
            elevation,
            ..Camera::default()
        },
        None,
        reference,
        scene,
        scene.map(|s| s.effects.mode).unwrap_or_default(),
    );
    let pixels = backdrop.flatten(time);
    encode_png(pixels, width, height)
}

/// Start the renderer early when the commands ahead include a picture. Hold
/// the result until they have run.
pub fn prepare_renderer(code: &str) -> impl Sized + use<> {
    auger::warm(code)
}
fn encode_png(pixels: Vec<u32>, width: u32, height: u32) -> Result<Vec<u8>, String> {
    crate::media::encode_u32_png(width, height, &pixels, true)
}

pub fn window(mut load: impl FnMut() -> Option<Vec<Draw>>) -> Result<(), String> {
    open_window(None, move |_| {
        Ok(load().map(|items| (items, None, Vec::new())))
    })
}
pub fn live_window(mut load: impl FnMut() -> Option<crate::Scene>) -> Result<(), String> {
    open_window(None, move |_| load().map(prepare).transpose())
}
pub fn project_window(
    path: &Path,
    mut load: impl FnMut(&Path) -> Result<Option<Scene>, String>,
) -> Result<(), String> {
    open_window(Some(overlay::Overlay::new(path)), move |path| {
        load(path)?.map(prepare).transpose()
    })
}
type WindowScene = (Vec<Draw>, Option<crate::Scene>, Vec<Draw>);
fn prepare(scene: Scene) -> Result<WindowScene, String> {
    let items = scene.display(0.)?;
    let bounds = match scene.playing_clip() {
        Some(id) => motion_bounds(&scene, id)?,
        None => vec![],
    };
    Ok((items, Some(scene), bounds))
}
// Only very large displays exceed the renderer’s working-set limit.
// Movement changes sampling quality, never the viewport dimensions.
fn viewport_size(w: usize, h: usize) -> (usize, usize) {
    let scale = (MAX_AREA as f64 / (w as f64 * h as f64)).sqrt().min(1.);
    let x = ((w as f64 * scale) as usize).clamp(1, MAX_AREA);
    let y = ((h as f64 * scale) as usize).clamp(1, MAX_AREA / x);
    (x, y)
}

fn open_window(
    mut ui: Option<overlay::Overlay>,
    mut load: impl FnMut(&Path) -> Result<Option<WindowScene>, String>,
) -> Result<(), String> {
    let title = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let caption = ui
        .as_ref()
        .map_or_else(|| "JoltCAD".into(), |u| title(&u.path));
    #[cfg(target_os = "linux")]
    if ui.is_some()
        && let Err(e) = desktop::register()
    {
        eprintln!("Desktop entry: {e}")
    }
    let mut window = Window::new(
        &caption,
        1120,
        800,
        WindowOptions {
            resize: true,
            ..WindowOptions::default()
        },
    )
    .map_err(|e| {
        #[cfg(target_os = "linux")]
        {
            if matches!(&e, minifb::Error::WindowCreate(msg) if msg.contains("XOpenIM")) {
                return "X11 input method unavailable. Retry with XMODIFIERS=@im=none or use the headless PNG preview.".to_owned();
            }
            format!("could not open a viewport ({e:?}). Check DISPLAY, or use the headless PNG preview.")
        }
        #[cfg(not(target_os = "linux"))]
        format!("could not open a viewport ({e:?}). Check the graphics device or use the headless PNG preview.")
    })?;
    identify(&mut window);
    window.set_target_fps(60);
    let mut camera = Camera::viewport();
    let initial = ui
        .as_ref()
        .map(|u| u.path.as_path())
        .unwrap_or(Path::new(""));
    let mut last_error = None;
    let mut load_start = Some(Instant::now());
    let (mut items, mut active, mut reference) = load(initial)
        .unwrap_or_else(|e| {
            eprintln!("{e}");
            last_error = Some(e);
            if let Some(u) = ui.as_mut() {
                u.note("Scene unavailable · Open a .forge file")
            }
            None
        })
        .unwrap_or_default();
    let mut viewpoint = active.as_ref().and_then(|s| s.viewpoint);
    let mut composed = Vec::new();
    let mut start = Instant::now();
    let mut paused = None;
    let mut playing = active.as_ref().is_some_and(|s| s.playing(0.));
    let mut last_mouse = None;
    let mut poll = Instant::now();
    let mut settled = Instant::now();
    let mut last_size = (0, 0);
    let mut redraw = true;
    let mut draft = false;
    let mut sky = SkyCache::default();
    let mut presented = (vec![0u32], 1usize, 1usize);
    let mut cache: Option<Backdrop> = None;
    let mut override_mode: Option<Mode> = None;
    let mut inspector = inspection::Inspector::default();
    let mut shown = None;
    let (finished, pictures) = std::sync::mpsc::channel::<String>();
    while window.is_open() {
        let (w, h) = window.get_size();
        let (w, h) = (w.max(1), h.max(1));
        let request = ui
            .as_mut()
            .and_then(|u| u.input(&mut window, w, h, inspector.enabled));
        if ui
            .as_ref()
            .map_or_else(|| window.is_key_down(Key::Escape), |u| u.close)
        {
            break;
        }
        let captured = ui.as_ref().is_some_and(|u| u.capture);
        if request.is_some() || poll.elapsed() >= Duration::from_millis(150) {
            poll = Instant::now();
            let path = request
                .as_deref()
                .or_else(|| ui.as_ref().map(|u| u.path.as_path()))
                .unwrap_or(Path::new(""));
            let fetching = Instant::now();
            let scene = match load(path) {
                Ok(s) => {
                    last_error = None;
                    s
                }
                Err(e) => {
                    if last_error.as_ref() != Some(&e) {
                        eprintln!("{e}");
                        last_error = Some(e)
                    }
                    if request.is_some()
                        && let Some(u) = ui.as_mut()
                    {
                        u.note("Could not open scene · Check the .forge file")
                    }
                    None
                }
            };
            if let Some(scene) = scene {
                load_start = Some(fetching);
                // Ordinary model edits must not drag an orbiting user back
                // into an unchanged saved camera.
                let saved = scene.1.as_ref().and_then(|s| s.viewpoint);
                if request.is_some() || saved != active.as_ref().and_then(|s| s.viewpoint) {
                    viewpoint = saved;
                    camera = Camera::viewport();
                }
                if let (Some(next), Some(u)) = (request, ui.as_mut()) {
                    inspector = inspection::Inspector::default();
                    window.set_title(&title(&next));
                    u.opened(next);
                    override_mode = None;
                    last_mouse = None;
                }
                if active.as_ref().map(|s| s.effects.mode)
                    != scene.1.as_ref().map(|s| s.effects.mode)
                {
                    override_mode = None;
                }
                (items, active, reference) = scene;
                inspector.reload(active.as_ref());
                start = Instant::now();
                paused = None;
                playing = active.as_ref().is_some_and(|s| s.playing(0.));
                redraw = true;
            }
        }
        let ctrl = window.is_key_down(Key::LeftCtrl) || window.is_key_down(Key::RightCtrl);
        let shift = window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift);
        if let (Some(u), Some(scene)) = (ui.as_mut(), active.as_ref()) {
            redraw |= inspector.input(&window, u, scene, ctrl, shift);
        }
        if let (Some(u), Ok(note)) = (ui.as_mut(), pictures.try_recv()) {
            u.note(&note);
        }
        // F12 finishes the picture on screen, Shift F12 without a background.
        if !captured
            && window.is_key_pressed(Key::F12, KeyRepeat::No)
            && let (Some(u), Some(scene), Some((frame, size))) = (ui.as_mut(), &active, shown)
        {
            let time = paused.unwrap_or_else(|| start.elapsed()).as_secs_f32();
            let (scene, path, finished) = (scene.clone(), u.path.clone(), finished.clone());
            u.note("Rendering…");
            std::thread::spawn(move || {
                let view = Saved::held(frame, size);
                let done = auger::snapshot(&scene, &path, view, time, shift);
                let _ = finished.send(match done {
                    Ok(name) => format!("Saved {name}"),
                    Err(e) => format!("Could not render · {e}"),
                });
            });
        }
        if !captured {
            for key in window.get_keys_pressed(KeyRepeat::No) {
                if key == Key::V
                    && let Some(saved) = active.as_ref().and_then(|s| s.viewpoint)
                {
                    viewpoint = Some(saved);
                    redraw = true;
                } else if camera.key(key, ctrl) {
                    viewpoint = None;
                    redraw = true;
                }
            }
            for (key, mode) in [
                (Key::Key1, Some(Mode::Solid)),
                (Key::Key2, Some(Mode::Studio)),
                (Key::Key3, Some(Mode::Classic)),
                (Key::Key0, None),
            ] {
                if window.is_key_pressed(key, KeyRepeat::No) {
                    override_mode = mode;
                    redraw = true;
                }
            }
        }
        let mode = override_mode
            .unwrap_or_else(|| active.as_ref().map(|s| s.effects.mode).unwrap_or_default());
        let effects = mode != Mode::Solid && active.as_ref().is_some_and(|s| s.fx_animated());
        if !captured
            && (playing || effects || paused.is_some())
            && window.is_key_pressed(Key::Space, KeyRepeat::No)
        {
            if let Some(elapsed) = paused.take() {
                start = Instant::now() - elapsed;
            } else {
                paused = Some(start.elapsed());
                draft = false;
            }
            redraw = true;
        }
        // Sample bones and sprites at one time even on a slow frame.
        let time = paused.unwrap_or_else(|| start.elapsed()).as_secs_f32();
        let animated = effects && paused.is_none();
        let resized = (w, h) != last_size && last_size != (0, 0);
        let mut moving = false;
        last_size = (w, h);
        let mouse = window
            .get_unscaled_mouse_pos(MouseMode::Pass)
            .filter(|_| !captured)
            .map(|(x, y)| vec2(x, y));
        if let (Some(now), Some(prev)) = (mouse, last_mouse) {
            let delta: Vec2 = now - prev;
            if delta != Vec2::ZERO {
                let middle = window.get_mouse_down(MouseButton::Middle);
                if middle && ctrl {
                    camera.zoom = (camera.zoom * (-delta.y * 0.01).exp()).clamp(0.05, 40.);
                    moving = true;
                } else if (!inspector.enabled && window.get_mouse_down(MouseButton::Left))
                    || (middle && !shift)
                {
                    camera.azimuth -= delta.x * 0.36;
                    camera.elevation = (camera.elevation + delta.y * 0.36).clamp(-90., 90.);
                    moving = true;
                } else if window.get_mouse_down(MouseButton::Right)
                    || window.get_mouse_down(MouseButton::Middle)
                {
                    camera.pan += delta / vec2(w as f32, h as f32);
                    moving = true;
                }
            }
        }
        last_mouse = mouse;
        if !captured
            && let Some((_, dy)) = window.get_scroll_wheel()
            && dy != 0.
        {
            camera.zoom = (camera.zoom * 1.12f32.powf(dy)).clamp(0.05, 40.);
            moving = true;
        }
        if moving {
            viewpoint = None;
        }
        moving |= resized;
        if playing
            && (paused.is_none() || redraw)
            && let Some(scene) = active.as_ref()
        {
            items = scene.display(time)?;
            playing = scene.playing(time);
            moving |= playing && paused.is_none();
            redraw = true;
        }
        if moving {
            settled = Instant::now();
            draft = true;
            redraw = true;
        }
        if draft && settled.elapsed() > Duration::from_millis(120) {
            draft = false;
            redraw = true;
        }
        redraw |= animated && active.as_ref().is_some_and(|s| s.fx_needs_shading());
        let content_changed = redraw || animated;
        if redraw {
            let timed = active
                .as_ref()
                .map(|s| s.fx_frame(time, None))
                .transpose()?;
            let (x, y) = viewport_size(w, h);
            cache = None;
            let base = if let (Some(saved), Some(scene)) = (viewpoint, timed.as_deref()) {
                camera::interior(
                    scene,
                    &items,
                    &reference,
                    (x, y),
                    saved,
                    draft.then_some(&mut sky),
                    mode,
                )?
            } else {
                frame(
                    &items,
                    (x, y),
                    camera,
                    draft.then_some(&mut sky),
                    &reference,
                    timed.as_deref(),
                    mode,
                )
            };
            if inspector.enabled {
                inspector.camera(base.frame, (x, y));
            }
            shown = Some((base.frame, (x, y)));
            if animated && !playing {
                cache = Some(base);
                presented.1 = x;
                presented.2 = y;
            } else {
                presented = (base.flatten(time), x, y);
            }
            redraw = false;
        }
        // With a stationary camera, animated layers reuse the shaded image
        // and depth. Rebuild only on camera, mesh, lighting or scene changes.
        if let Some(backdrop) = &cache {
            backdrop.compose(time, &mut presented.0);
        }
        if inspector.enabled
            && content_changed
            && let (Some(scene), Some(u)) = (active.as_ref(), ui.as_mut())
        {
            inspector.draw(scene, &items, u, &mut presented.0, draft);
        }
        // Keep the cached frame available for expose events without rasterizing it again.
        let interacting = animated
            || draft
            || window.get_mouse_down(MouseButton::Left)
            || window.get_mouse_down(MouseButton::Right)
            || window.get_mouse_down(MouseButton::Middle);
        window.set_target_fps(if interacting {
            60
        } else if ui.as_ref().is_some_and(overlay::Overlay::animating) {
            30
        } else {
            16
        });
        let image = if let Some(u) = ui.as_mut() {
            u.compose(
                &mut composed,
                &presented.0,
                presented.1,
                presented.2,
                content_changed,
            );
            &composed
        } else {
            &presented.0
        };
        window
            .update_with_buffer(image, presented.1, presented.2)
            .map_err(|e| e.to_string())?;
        if let Some(start) = load_start.take()
            && let Some(ui) = ui.as_ref()
        {
            crate::operation::viewer_ready(
                start,
                ui.path.metadata().and_then(|m| m.modified()).ok(),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Material;
    use glam::Mat4;
    use std::sync::Arc;

    #[test]
    fn viewport_keeps_native_motion_pixels_through_4k() {
        for size in [(1, 1), (1120, 800), (1920, 1080), (3840, 2160)] {
            assert_eq!(viewport_size(size.0, size.1), size);
        }
        let (w, h) = viewport_size(5120, 2880);
        assert!(w * h <= MAX_AREA && (w as f32 / h as f32 - 16. / 9.).abs() < 0.01);
        let line = vec![0, 0xffffff, 0, 0, 0xffffff, 0, 0, 0xffffff, 0];
        assert_eq!(smooth_steps(&line, 3), line);
        let corner = vec![0, 0, 0, 0, 0xffffff, 0xffffff, 0, 0xffffff, 0xffffff];
        assert_eq!(smooth_steps(&corner, 3)[4], 0xbfbfbf);
    }

    #[test]
    fn bands_and_sky_cache_match_a_cold_frame_after_camera_and_light_changes() {
        let scene=Scene::default().batch("lighting studio 14;box a 1 2 1;box b 1 2 1;torus c 2 .4 48 16;particles ember fire 0 -2 .4 25",Path::new(".")).unwrap().0.unwrap();
        let items = scene.items();
        let mut sky = SkyCache::default();
        let pool = |n| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .build()
                .unwrap()
        };
        let one = pool(1);
        let many = pool(4);
        for (clock, azimuth) in [(14., 21.), (14., 21.), (14., 90.), (21., 90.), (21., 90.)] {
            let mut scene = scene.clone();
            scene.effects.clock = clock;
            let sample = |cache: &mut SkyCache| {
                frame(
                    &items,
                    (231, 177),
                    Camera {
                        azimuth,
                        ..Camera::viewport()
                    },
                    Some(cache),
                    &[],
                    Some(&scene),
                    Mode::Studio,
                )
                .flatten(0.7)
            };
            let cold = one.install(|| sample(&mut SkyCache::default()));
            let hot = many.install(|| sample(&mut sky));
            assert!(cold == hot);
        }
        assert_eq!(sky.pixels.len(), 231 * 177);
    }

    #[test]
    fn cached_effect_playback_matches_direct_seek_without_ghosting() {
        let scene = Scene::default()
            .batch(
                "lighting studio;box base 2 2 .3;particles flame fire 0 0 .2 80 1 1 .4",
                std::path::Path::new("."),
            )
            .unwrap()
            .0
            .unwrap();
        let items = scene.items();
        let setup = || {
            frame(
                &items,
                (160, 128),
                Camera::default(),
                None,
                &[],
                Some(&scene),
                Mode::Studio,
            )
        };
        let cached = setup();
        let mut pixels = Vec::new();
        cached.compose(3., &mut pixels);
        let a = pixels.clone();
        cached.compose(0.4, &mut pixels);
        assert!(a != pixels);
        assert!(pixels == setup().flatten(0.4));
        cached.compose(3., &mut pixels);
        assert!(a == pixels);
    }

    #[test]
    fn camera_axes() {
        let view = |azimuth, elevation| {
            Frame::fit(
                &[],
                100,
                100,
                Camera {
                    azimuth,
                    elevation,
                    ..Camera::default()
                },
                None,
                Mode::Classic,
            )
        };
        let front = view(0., 0.);
        assert_eq!(front.eye, Vec3::NEG_Y);
        assert_eq!(front.right, Vec3::X);
        assert_eq!(front.up, Vec3::Z);
        assert_eq!(view(450., 0.).eye, Vec3::X);
        assert_eq!(view(-90., 0.).eye, Vec3::NEG_X);
        assert_eq!(view(0., 90.).up, Vec3::Y);
        assert_eq!(view(0., -90.).eye, Vec3::NEG_Z);
    }

    #[test]
    fn studio_camera_has_vertical_fov_and_survives_orbit_pan_and_zoom() {
        let sample = |mode, camera: Camera| Frame::fit(&[], 1280, 720, camera, None, mode);
        let front = Camera {
            azimuth: 0.,
            elevation: 0.,
            ..Camera::default()
        };
        let f = sample(Mode::Studio, front);
        let focal = 360. / 25f32.to_radians().tan();
        let distance = 1. + 1. / (0.81 * 25f32.to_radians().tan());
        let near = vec3(1., -1., 1.);
        let far = vec3(1., 1., 1.);
        assert!((f.inv_distance.recip() - distance).abs() < 1e-5);
        assert!((f.project(near).x - (639.5 + 360. * 0.81)).abs() < 1e-3);
        assert!((f.project(far).x - (639.5 + focal / (distance + 1.))).abs() < 1e-3);
        for mode in [Mode::Classic, Mode::Solid] {
            let f = sample(mode, front);
            assert_eq!(f.project(near).truncate(), f.project(far).truncate());
        }
        for elevation in [-90., -35., 0., 41., 90.] {
            let pan = vec2(0.1, -0.25);
            let camera = Camera {
                saved: None,
                azimuth: 77.,
                elevation,
                pan,
                zoom: 2.,
                perspective: None,
            };
            let f = sample(Mode::Studio, camera);
            assert_eq!(f.project(Vec3::ZERO).truncate(), vec2(767.5, 179.5));
            for p in [near, far, vec3(-0.24, 0.4, 0.15)] {
                let pixel = f.project(p);
                let plane = f.image_plane(pixel.truncate());
                assert!(f.relative(plane, pixel.z).abs_diff_eq(p, 1e-5));
                let ray = (f.eye / f.inv_distance - p).normalize();
                assert!(f.toward_eye(plane).abs_diff_eq(ray, 1e-5));
            }
        }
    }

    #[test]
    fn perspective_weights_reconstruct_world_points_at_the_sample_center() {
        let scene = Scene::default()
            .batch("box sign 4 .2 3 @1,2,3 ^0,0,30", std::path::Path::new("."))
            .unwrap()
            .0
            .unwrap();
        let items = scene.items();
        let f = Frame::fit(&items, 240, 320, Camera::default(), None, Mode::Studio);
        let mut samples: Vec<_> = (0..240 * 320).map(|i| (i, 0)).collect();
        raster(
            &items,
            240,
            &mut samples,
            f.inv_focal(),
            |p| f.project(p),
            |sample, id, first, depth, b, c| {
                let i = sample.0;
                let item = &items[id];
                let vertex = |n: usize| {
                    Vec3::from(item.mesh.positions[item.mesh.indices[first + n] as usize])
                };
                let p = item
                    .matrix
                    .transform_point3(vertex(0) * (1. - b - c) + vertex(1) * b + vertex(2) * c);
                let pixel = vec2((i % 240) as f32, (i / 240) as f32);
                let recovered = f.relative(f.image_plane(pixel), depth) + f.center;
                assert!(recovered.abs_diff_eq(p, 1e-4));
                sample.1 += 1;
            },
        );
        assert!(samples.iter().map(|v| v.1).sum::<usize>() > 1_000);
    }

    #[test]
    fn reject_invalid_png_requests() {
        for (w, h, a, e) in [
            (0, 1, 0., 0.),
            (1, 4097, 0., 0.),
            (4096, 4096, 0., 0.),
            (100, 80, 0., 91.),
            (10, 10, f32::NAN, 0.),
        ] {
            assert!(render(&[], w, h, a, e).is_err());
        }
    }

    #[test]
    fn texture_origin_wrap_and_filter() {
        let tex = Texture {
            width: 2,
            height: 2,
            rgb: vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255],
        };
        assert_eq!(texture(&tex, vec2(0.25, 0.25)), Vec3::X);
        assert_eq!(texture(&tex, vec2(0.25, -0.25)), Vec3::Z);
        assert_eq!(texture(&tex, vec2(1.75, 0.25)), Vec3::Y);
        assert_eq!(texture(&tex, Vec2::ZERO), Vec3::splat(0.5));
    }

    #[test]
    fn offscreen_uses_depth_and_writes_rgb_png() {
        let mesh = Arc::new(crate::geometry::build("box", &["1", "1", "1"]).unwrap());
        let obj = |y, color| Draw {
            mesh: mesh.clone(),
            matrix: Mat4::from_translation(vec3(0., y, 0.)),
            mat: Material {
                name: None,
                finish: None,
                color,
                metallic: 0.,
                roughness: 0.45,
                texture: None,
                maps: Default::default(),
                subsurface: Default::default(),
            },
        };
        let objects = [obj(-2., [1., 0., 0.]), obj(2., [0., 1., 0.])];
        let png = render(&objects, 96, 64, 0., 0.).unwrap();
        let mut reader = png::Decoder::new(png.as_slice()).read_info().unwrap();
        let mut rgb = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut rgb).unwrap();
        assert_eq!(
            (info.width, info.height, info.color_type),
            (96, 64, png::ColorType::Rgb)
        );
        let i = (32 * 96 + 48) * 3;
        assert!(rgb[i] > rgb[i + 1] + 60);
    }

    #[test]
    fn shade_below_floor_stays_finite_without_nan_poisoning() {
        let scene = Scene::default()
            .batch("box deep 1 1 1 @0,0,-5", Path::new("."))
            .unwrap()
            .0
            .unwrap();
        let items = scene.items();
        let mut f = Frame::fit(&items, 128, 128, Camera::default(), None, Mode::Classic);
        f.floor = 0.;
        let shade = Shade::new(&items, &f);
        assert!(
            shade
                .mask
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        );
    }
}

#[cfg(test)]
mod desktop_camera_tests {
    use super::*;
    #[test]
    fn factory_view_and_numpad() {
        let mut c = Camera::viewport();
        let sample = |c| Frame::fit(&[], 2100, 1264, c, None, Mode::Classic);
        let f = sample(c);
        assert!(f.eye.abs_diff_eq(vec3(0.8188, -0.3617, 0.4458), 0.0001));
        assert!((f.inv_focal().recip() * 2. / 2100. - 1.388889).abs() < 1e-4);
        c.key(Key::NumPad1, false);
        assert_eq!(sample(c).eye, Vec3::NEG_Y);
        assert_eq!(sample(c).inv_distance, 0.);
        c.key(Key::NumPad3, true);
        assert_eq!(sample(c).eye, Vec3::NEG_X);
        c.key(Key::NumPad7, false);
        assert_eq!(sample(c).eye, Vec3::Z);
        c.key(Key::NumPad5, false);
        assert!(sample(c).inv_distance > 0.);
        c.key(Key::Home, false);
        assert_eq!(sample(c).eye, f.eye);
    }
}
