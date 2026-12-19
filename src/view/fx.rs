//! Depth-tested animation over cached opaque pixels. No simulation history is
//! required: playing, seeking or exporting at the same time gives the same frame.
use super::{Draw, Frame, Hit, Scene, lighting::linear, srgb_to_linear};
use crate::effects::{Effect, Effects, Face, Image, Kind, Sheet};
use glam::{Mat2, Vec2, Vec3, Vec4, vec2, vec3};
use rayon::prelude::*;
use std::{collections::HashMap, f32::consts::TAU, sync::LazyLock};

mod energy;

pub(super) fn envelopes(effects: &Effects, mut include: impl FnMut(Vec3, Vec2)) {
    for item in effects.items.values() {
        match *item {
            Effect::Hologram {
                position,
                width,
                height,
                ..
            } => include(position, vec2(width * 0.5, height * 0.555)),
            Effect::Beam {
                from,
                to,
                width,
                end_width,
                bend,
                ..
            } => {
                // Bound both halves of the quadratic by their control hulls.
                // The shared midpoint lies between the two interior controls.
                for t in [0., 0.25, 0.75, 1.] {
                    let lift = if t == 0. || t == 1. { 0. } else { bend };
                    let radius = (width + (end_width - width) * t) * 0.5;
                    include(
                        from.lerp(to, t) + Vec3::Z * lift,
                        Vec2::splat(radius * energy::HALO),
                    );
                }
            }
            Effect::Wave {
                position,
                radius,
                width,
                ..
            } => {
                // World XY corners cover every orbit angle, including a top
                // view, without adding fictitious height to Studio's bounds.
                let span = radius + 0.5 * width;
                for x in [-span, span] {
                    for y in [-span, span] {
                        include(position + vec3(x, y, 0.), Vec2::ZERO);
                    }
                }
            }
            Effect::Particles {
                position,
                size,
                lifetime,
                speed,
                kind,
                ..
            } => {
                // Use a stable representative envelope, so a new spark can't
                // change the camera zoom. Extreme trajectories may exit the view.
                let t = if kind == Kind::Sparks {
                    lifetime.min(speed / 3.)
                } else {
                    lifetime
                };
                let peak = t * (speed - if kind == Kind::Sparks { 1.5 * t } else { 0. });
                include(position, Vec2::splat(size * 0.5));
                include(
                    position + Vec3::Z * peak,
                    Vec2::splat(size * 0.6 + t * speed * 0.14),
                );
            }
            _ => (),
        }
    }
}

// A projected quad with UV origin at the upper left.
#[derive(Clone, Copy)]
struct Quad {
    center: Vec3,
    right: Vec3,
    down: Vec3,
    slope: Vec2,
    pivot: Vec2,
}
impl Quad {
    fn billboard(f: &Frame, position: Vec3, size: Vec2, angle: f32) -> Option<Self> {
        let center = f.project(position);
        let w = 1. - center.z * f.inv_focal();
        if w <= f.near || !center.is_finite() {
            return None;
        }
        let size = size * (f.scale / w);
        let axis = Vec2::from_angle(angle);
        Some(Self {
            center,
            right: (axis * size.x).extend(0.),
            down: (axis.perp() * size.y).extend(0.),
            slope: Vec2::ZERO,
            pivot: Vec2::splat(0.5),
        })
    }

    fn panel(f: &Frame, target: &Draw, face: Face) -> Option<Self> {
        let (mut position, normal, u, v) = face.frame(target);
        if normal.dot(f.eye - (position - f.center) * f.inv_distance) <= 0. {
            return None;
        }
        // The exported SurfaceGui sits on a transparent proxy .004 studs
        // above the selected face. Its corners can extend past a curved host.
        if f.inv_distance != 0. {
            position += normal * (0.004 * 0.28);
        }
        // A side wall can straddle the eye. Anchor its mapping at the
        // farthest corner if the center is behind the clipping plane.
        let mut pivot = Vec2::splat(0.5);
        if f.near > 0. && 1. - (position - f.center).dot(f.eye) * f.inv_distance <= f.near {
            let side = |axis: Vec3| if axis.dot(f.eye) < 0. { 1. } else { 0. };
            pivot = vec2(side(u), side(-v));
            position += u * (pivot.x - 0.5) - v * (pivot.y - 0.5);
        }
        let center = f.project(position);
        let w = 1. - center.z * f.inv_focal();
        if w <= f.near || !center.is_finite() {
            return None;
        }
        // A tilted sign is a homography. Store its center derivative and
        // depth slopes to project corners and invert the mapping per pixel.
        let basis = |axis: Vec3| {
            let delta = vec2(axis.dot(f.right), -axis.dot(f.up)) * f.scale;
            let dz = axis.dot(f.eye) * f.scale;
            ((delta + (center.truncate() - f.origin) * (dz * f.inv_focal())) / w).extend(dz)
        };
        // Reflections reverse the winding. Restore a readable outward panel.
        let right = basis(u);
        let down = basis(-v);
        Some(Self {
            center,
            right,
            down,
            slope: vec2(right.z, down.z) * (f.inv_focal() / w),
            pivot,
        })
    }

    fn bounds(&self) -> (Vec2, Vec2) {
        if self.slope == Vec2::ZERO {
            let half = (self.right.abs() + self.down.abs()).truncate() * 0.5;
            return (self.center.truncate() - half, self.center.truncate() + half);
        }
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = -lo;
        for x in [-self.pivot.x, 1. - self.pivot.x] {
            for y in [-self.pivot.y, 1. - self.pivot.y] {
                let w = 1. - self.slope.dot(vec2(x, y));
                if w <= 0. {
                    // A loose panel on a rotated object can cross the eye.
                    return (Vec2::ZERO, Vec2::splat(f32::INFINITY));
                }
                let p = self.center.truncate() + (self.right * x + self.down * y).truncate() / w;
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        (lo, hi)
    }

    fn uv(&self, inverse: Mat2, pixel: Vec2) -> Option<Vec2> {
        let delta = inverse * (pixel - self.center.truncate());
        let w = 1. + self.slope.dot(delta);
        let uv = delta / w + self.pivot;
        (w > 0. && uv.min_element() >= 0. && uv.max_element() <= 1.).then_some(uv)
    }
}

struct Panel {
    id: u32,
    quad: Quad,
    sheet: Sheet,
    opacity: f32,
}

enum Layer<'a> {
    Sprite(Sprite<'a>),
    Beam(energy::Beam),
    Wave(energy::Wave),
}

impl Layer<'_> {
    fn depth(&self) -> f32 {
        match self {
            Self::Sprite(s) => s.quad.center.z,
            Self::Beam(b) => b.depth,
            Self::Wave(w) => w.depth,
        }
    }
}

pub(super) struct Backdrop {
    frame: Frame,
    size: (usize, usize),
    pixels: Vec<u32>,
    depth: Vec<Hit>,
    panels: Vec<Panel>,
    emitters: Vec<(u32, Effect)>,
}

impl Backdrop {
    pub(super) fn new(
        scene: Option<&Scene>,
        items: &[Draw],
        mut frame: Frame,
        pixels: Vec<u32>,
        hits: Vec<Hit>,
        size: (usize, usize),
        ss: usize,
    ) -> Self {
        let mut panels = Vec::new();
        let mut emitters = Vec::new();
        frame.origin = (frame.origin + 0.5) / (ss as f32) - 0.5;
        frame.scale /= ss as f32;
        if let Some(scene) = scene {
            let mut indices: Option<HashMap<&str, usize>> = None;
            for (name, fx) in &scene.effects.items {
                match fx {
                    Effect::Panel {
                        target,
                        face,
                        sheet,
                        opacity,
                    } => {
                        let indices =
                            indices.get_or_insert_with(|| scene.object_indices().collect());
                        if let Some(&id) = indices.get(target.as_str())
                            && let Some(item) = items.get(id)
                            && let Some(quad) = Quad::panel(&frame, item, *face)
                        {
                            panels.push(Panel {
                                id: id as u32,
                                quad,
                                sheet: sheet.clone(),
                                opacity: *opacity,
                            });
                        }
                    }
                    Effect::Light { .. } => (),
                    _ => {
                        let seed = name.bytes().fold(0x811c9dc5u32, |v, b| {
                            (v ^ u32::from(b)).wrapping_mul(0x01000193)
                        });
                        emitters.push((seed, fx.clone()));
                    }
                }
            }
        }
        // Motion frames are already at display resolution. Keep their hit
        // buffer for depth testing instead of copying every pixel again.
        let depth = if emitters.is_empty() && panels.is_empty() {
            vec![]
        } else if ss == 1 {
            hits
        } else {
            let mut depth = vec![super::EMPTY; pixels.len()];
            depth
                .par_chunks_mut(size.0)
                .zip(hits.par_chunks(size.0 * ss * ss))
                .for_each(|(dst, src)| {
                    for (slot, row) in dst.iter_mut().zip(src.chunks_exact(ss)) {
                        *slot = row[0];
                        slot.z /= ss as f32;
                    }
                });
            depth
        };
        let mut base = Self {
            frame,
            size,
            pixels: Vec::new(),
            depth,
            panels: Vec::new(),
            emitters,
        };
        let mut pixels = pixels;
        for panel in panels {
            // Only composite moving sheets (and layers drawn on top of
            // those sheets) again when animation time advances.
            if panel.sheet.fps > 0. || base.panels.iter().any(|p| p.id == panel.id) {
                base.panels.push(panel);
            } else {
                base.panel(&panel, 0., &mut pixels);
            }
        }
        base.pixels = pixels;
        base
    }

    pub(super) fn flatten(mut self, time: f32) -> Vec<u32> {
        let mut buf = std::mem::take(&mut self.pixels);
        self.paint(time, &mut buf);
        buf
    }
    pub(super) fn compose(&self, time: f32, buf: &mut Vec<u32>) {
        buf.clone_from(&self.pixels);
        self.paint(time, buf);
    }

    fn panel(&self, panel: &Panel, time: f32, pixels: &mut [u32]) {
        if let Some(tile) = Tile::sheet(&panel.sheet, time) {
            let q = panel.quad;
            let axes = Mat2::from_cols(q.right.truncate(), q.down.truncate());
            if axes.determinant().abs() < 1e-6 {
                return;
            }
            let inv = axes.inverse();
            let texels = vec2(tile.size.0 as f32, tile.size.1 as f32);
            let minified = (inv.x_axis * texels)
                .length_squared()
                .max((inv.y_axis * texels).length_squared())
                > 2.;
            self.draw((0, pixels), q, Some(panel.id), 0., |uv| {
                // Area sample receding artwork in premultiplied linear space.
                // Reproject each subpixel and clamp within this animation cell.
                let mut pixel = if minified {
                    let rel = uv - q.pivot;
                    let w = 1. - rel.dot(q.slope);
                    let tap = |offset| {
                        let delta = rel + (inv * offset) * w;
                        let coord = delta / (w + q.slope.dot(delta)) + q.pivot;
                        tile.sample(coord.clamp(Vec2::ZERO, Vec2::ONE))
                    };
                    (tap(vec2(-0.25, -0.25))
                        + tap(vec2(0.25, -0.25))
                        + tap(vec2(-0.25, 0.25))
                        + tap(vec2(0.25, 0.25)))
                        * 0.25
                } else {
                    tile.sample(uv)
                };
                if self.frame.inv_distance != 0. && pixel.w > 0. {
                    // Unpremultiply before applying the Studio display curve
                    // and leave coverage independent of color.
                    let c = pixel.truncate() / pixel.w;
                    let mapped = c * (c * 1.90 + 0.12) / (c * (c * 1.90 + 0.435) + 0.32);
                    pixel = mapped.extend(1.) * pixel.w;
                }
                pixel * panel.opacity
            });
        }
    }
    fn paint(&self, time: f32, pixels: &mut [u32]) {
        for panel in &self.panels {
            self.panel(panel, time, pixels);
        }
        let mut layers = Vec::new();
        for (seed, fx) in &self.emitters {
            match fx {
                Effect::Particles { .. } => self.particles(fx, *seed, time, &mut layers),
                Effect::Beam { .. } => {
                    if let Some(b) = energy::Beam::new(&self.frame, fx, time) {
                        layers.push(Layer::Beam(b));
                    }
                }
                Effect::Wave { .. } => {
                    if let Some(w) = energy::Wave::new(&self.frame, fx, time) {
                        layers.push(Layer::Wave(w));
                    }
                }
                Effect::Hologram {
                    position,
                    width,
                    height,
                    color,
                    sheet,
                } => {
                    let Some(tile) = Tile::sheet(sheet, time) else {
                        continue;
                    };
                    let phase = (f64::from(time) * 0.55).fract() * std::f64::consts::TAU;
                    let bob = 0.055 * height * phase.sin() as f32;
                    let center = *position + Vec3::Z * bob;
                    let Some(quad) =
                        Quad::billboard(&self.frame, center, vec2(*width, *height), 0.)
                    else {
                        continue;
                    };
                    layers.push(Layer::Sprite(Sprite {
                        quad,
                        tile: Some(tile),
                        tint: linear(*color),
                        kind: None,
                        age: time,
                    }));
                }
                _ => (),
            }
        }
        layers.sort_by(|a, b| a.depth().total_cmp(&b.depth()));
        // Each band blends in the same back-to-front order as the serial
        // path. Partition large sprites across cores, never across time.
        if layers.is_empty() {
            return;
        }
        let w = self.size.0;
        let rows = self
            .size
            .1
            .div_ceil((rayon::current_num_threads() * 4).min(48))
            .max(24);
        pixels
            .par_chunks_mut(w * rows)
            .enumerate()
            .for_each(|(i, dst)| {
                let mut scratch = Vec::new();
                for layer in &layers {
                    let sprite = match layer {
                        Layer::Beam(beam) => {
                            beam.paint(self, i * rows, dst, &mut scratch);
                            continue;
                        }
                        Layer::Wave(wave) => {
                            wave.paint(self, i * rows, dst);
                            continue;
                        }
                        Layer::Sprite(sprite) => sprite,
                    };
                    let additive = match sprite.kind {
                        Some(Kind::Smoke) => 0.,
                        Some(Kind::Sparks) => 0.45,
                        Some(Kind::Fire) if sprite.tile.is_none() => 0.78,
                        Some(Kind::Fire) => 0.4,
                        None => 0.,
                    };
                    self.draw((i * rows, dst), sprite.quad, None, additive, |uv| {
                        sprite.sample(uv)
                    });
                }
            });
    }

    fn draw(
        &self,
        (start, pixels): (usize, &mut [u32]),
        q: Quad,
        wall: Option<u32>,
        emission: f32,
        sample: impl Fn(Vec2) -> Vec4,
    ) {
        let w = self.size.0;
        let end = start + pixels.len() / w;
        let (lo, hi) = q.bounds();
        if hi.y < start as f32 || lo.y >= end as f32 {
            return;
        }
        let min = lo.ceil();
        let max = hi.floor() + 1.;
        let matrix = Mat2::from_cols(q.right.truncate(), q.down.truncate());
        if matrix.determinant().abs() < 1e-6 {
            return;
        }
        let inverse = matrix.inverse();
        for y in (min.y as usize).max(start)..(max.y as usize).min(end) {
            for x in min.x as usize..(max.x as usize).min(w) {
                let Some(uv) = q.uv(inverse, vec2(x as f32, y as f32)) else {
                    continue;
                };
                let i = (y - start) * w + x;
                let Hit { z, id, .. } = self.depth[y * w + x];
                if let Some(wall) = wall {
                    let depth = q.center.z + vec2(q.right.z, q.down.z).dot(uv - q.pivot);
                    if self.frame.inv_distance == 0. && (!z.is_finite() || id != wall)
                        || id != wall && z > depth
                        || 1. - depth * self.frame.inv_focal() <= self.frame.near
                    {
                        continue;
                    }
                } else if z > q.center.z {
                    continue;
                }
                let color = sample(uv);
                if color.w < 1. / 1024. {
                    continue;
                }
                let [_, r, g, b] = pixels[i].to_be_bytes();
                let out = color.truncate() + linear([r, g, b]) * (1. - color.w * (1. - emission));
                pixels[i] = encode(out);
            }
        }
    }

    fn particles<'a>(&self, fx: &'a Effect, seed: u32, time: f32, out: &mut Vec<Layer<'a>>) {
        let &Effect::Particles {
            position,
            kind,
            rate,
            lifetime,
            speed,
            size,
            color,
            ref sprite,
        } = fx
        else {
            return;
        };
        let center = self.frame.project(position);
        let tile = sprite.as_deref().and_then(Tile::whole);
        let count = (rate * lifetime).ceil().min(2048.) as u32;
        let cone = match kind {
            Kind::Fire => 10_f32,
            Kind::Smoke => 15.,
            Kind::Sparks => 25.,
        }
        .to_radians();
        let span = size * self.frame.scale / (1. - center.z * self.frame.inv_focal());
        // Limit pathological overdraw when the camera is inside an emitter.
        let coverage = (span * span / (self.size.0 * self.size.1) as f32).min(1.);
        let stride = ((coverage * count as f32 / 24.).ceil() as usize).max(1);
        let ticks = (time as f64) * (rate as f64) + f64::from(noise(seed));
        let head = ticks.floor() as u64;
        // Select by birth index so a retained particle stays in view for
        // its whole lifetime even when a dense emitter is undersampled.
        let first = (head % stride as u64) as u32;
        for i in (first..count).step_by(stride) {
            let seconds = (ticks.fract() as f32 + i as f32) / rate;
            let age = seconds / lifetime;
            if !(0.0..1.).contains(&age) {
                continue;
            }
            let index = head.wrapping_sub(i as u64);
            let id = seed.wrapping_add((index as u32).wrapping_mul(4));
            let theta = noise(id) * TAU;
            let angle = noise(id.wrapping_add(1)).sqrt() * cone;
            let drift = Vec2::from_angle(theta) * angle.sin();
            let velocity =
                drift.extend(angle.cos()) * speed * (0.8 + 0.4 * noise(id.wrapping_add(2)));
            let gravity = if kind == Kind::Sparks { 3. } else { 0. };
            let offset = velocity * seconds - Vec3::Z * (0.5 * gravity * seconds * seconds);
            let diameter = size
                * match kind {
                    Kind::Fire if age < 0.22 => 0.65 + 0.35 * age / 0.22,
                    Kind::Fire => (1. - age) / 0.78,
                    Kind::Smoke => 0.55 + 0.85 * age,
                    Kind::Sparks => 1. - age,
                };
            let twist = noise(id.wrapping_add(3)) - 0.5;
            let rotation = match kind {
                Kind::Fire => twist * 52f32.to_radians() * seconds,
                Kind::Smoke => {
                    twist * TAU + (noise(id.wrapping_add(71)) - 0.5) * 38f32.to_radians() * seconds
                }
                Kind::Sparks => 0.,
            };
            let Some(quad) = Quad::billboard(
                &self.frame,
                position + offset,
                Vec2::splat(diameter),
                rotation,
            ) else {
                continue;
            };
            out.push(Layer::Sprite(Sprite {
                quad,
                kind: Some(kind),
                age,
                tint: linear(color),
                tile,
            }));
        }
    }
}

fn noise(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    ((x ^ (x >> 16)) >> 8) as f32 / 16_777_216.
}

// Cache sRGB encoding for the translucent layers. Most affected pixels
// receive several samples per frame near a fire or smoke emitter.
pub(super) fn encode(v: Vec3) -> u32 {
    static TABLE: LazyLock<[u8; 4096]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let a = i as f32 / 4095.;
            let b = if a <= 0.0031308 {
                a * 12.92
            } else {
                1.055 * a.powf(1. / 2.4) - 0.055
            };
            (b * 255. + 0.5) as u8
        })
    });
    let [r, g, b] = v
        .to_array()
        .map(|c| TABLE[(c.clamp(0., 1.) * 4095. + 0.5) as usize]);
    u32::from_be_bytes([0, r, g, b])
}

struct Sprite<'a> {
    quad: Quad,
    tile: Option<Tile<'a>>,
    tint: Vec3,
    kind: Option<Kind>,
    age: f32,
}

impl Sprite<'_> {
    // All fragment values are premultiplied linear RGBA.
    fn sample(&self, uv: Vec2) -> Vec4 {
        let t = self.age;
        let Some(kind) = self.kind else {
            // Take the remainder at Luau's precision. Single-precision
            // multiplication can wrap the scan a frame early.
            let y = uv.y - (0.982 * (f64::from(t) * 0.6).fract()) as f32;
            let image = self.tile.unwrap().sample(uv) * self.tint.extend(1.) * 0.7;
            // A moving scan line overlays the full BillboardGui, including
            // transparent texels, at the same nominal rate as the Studio script.
            return if (0.0..0.018).contains(&y) {
                self.tint.extend(1.) * 0.56 + image * 0.44
            } else {
                image
            };
        };
        let d = uv * 2. - 1.;
        let radial = (1. - d.length_squared()).max(0.);
        let sample = if let Some(tile) = self.tile {
            tile.sample(uv)
        } else {
            let a = match kind {
                Kind::Smoke => radial * radial,
                Kind::Sparks => radial.sqrt(),
                Kind::Fire => {
                    // Broad, turbulent edges like a fire sprite. Vary
                    // the turbulence in the sprite's own rotating frame.
                    let billow =
                        (d.x * 13. + d.y * 4. + t * 7.).sin() * (d.y * 19. - d.x * 6.).sin();
                    radial * (0.36 + 0.21 * billow) * (1. - t)
                }
            }
            .min(1.);
            Vec4::splat(a)
        };
        let ramp = |a: f32, peak: f32| {
            if t < 0.22 {
                a + (peak - a) * (t / 0.22)
            } else {
                peak * (1. - t) / 0.78
            }
        };
        let (color, alpha) = match kind {
            Kind::Fire => {
                let light = self.tint.lerp(vec3(1., 1., 0.60), 0.65);
                let soot = self.tint.lerp(vec3(0.007, 0.0015, 0.), 0.78);
                let tint = if t < 0.4 {
                    light.lerp(self.tint, t / 0.4)
                } else {
                    self.tint.lerp(soot, (t - 0.4) / 0.6)
                };
                (tint, ramp(0.8, 0.85))
            }
            Kind::Smoke => (self.tint, ramp(0., 0.42)),
            Kind::Sparks => (self.tint, ramp(1., 0.95)),
        };
        sample * color.extend(1.) * (alpha * (t * 24.).min(1.))
    }
}

#[derive(Clone, Copy)]
struct Tile<'a> {
    image: &'a Image,
    origin: (u32, u32),
    size: (u32, u32),
}
impl<'a> Tile<'a> {
    fn whole(image: &'a Image) -> Option<Self> {
        let (w, h) = (image.width, image.height);
        if w == 0 || h == 0 || w > 4096 || h > 4096 || image.rgba.len() != (w * h * 4) as usize {
            return None;
        }
        Some(Self {
            image,
            origin: (0, 0),
            size: (w, h),
        })
    }
    fn sheet(sheet: &'a Sheet, time: f32) -> Option<Self> {
        let mut tile = Self::whole(&sheet.image)?;
        if sheet.cols == 0
            || sheet.rows == 0
            || sheet.cols > tile.size.0
            || sheet.rows > tile.size.1
        {
            return None;
        }
        let frame = sheet.frame(time);
        tile.size = (tile.size.0 / sheet.cols, tile.size.1 / sheet.rows);
        tile.origin = (
            frame % sheet.cols * tile.size.0,
            frame / sheet.cols * tile.size.1,
        );
        Some(tile)
    }
    // Clamp taps within one cell. Transparent texels never bleed into a
    // neighboring frame, even when the neighboring RGB is fully saturated.
    fn sample(&self, uv: Vec2) -> Vec4 {
        let (w, h) = self.size;
        let p = (uv * vec2(w as f32, h as f32) - 0.5).max(Vec2::ZERO);
        let [x, y] = [p.x as u32, p.y as u32];
        let (nx, ny) = ((x + 1).min(w - 1), (y + 1).min(h - 1));
        let at = |x: u32, y: u32| {
            let i = (((y + self.origin.1) * self.image.width + x + self.origin.0) * 4) as usize;
            let a = &self.image.rgba[i..];
            vec3(
                srgb_to_linear(a[0]),
                srgb_to_linear(a[1]),
                srgb_to_linear(a[2]),
            )
            .extend(1.)
                * (a[3] as f32 / 255.)
        };
        let d = p.fract();
        at(x, y)
            .lerp(at(nx, y), d.x)
            .lerp(at(x, ny).lerp(at(nx, ny), d.x), d.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{effects::Mode, view::Camera};

    #[test]
    fn studio_panel_uv_and_billboard_size_follow_the_viewing_ray() {
        let items = Scene::default()
            .batch("box screen 4 .2 2", std::path::Path::new("."))
            .unwrap()
            .0
            .unwrap()
            .items();
        let camera = Camera {
            saved: None,
            azimuth: 58.,
            elevation: 24.,
            pan: vec2(-0.2, 0.05),
            zoom: 1.6,
            perspective: None,
        };
        let f = Frame::fit(&items, 900, 600, camera, None, Mode::Studio);
        let q = Quad::panel(&f, &items[0], Face::Front).unwrap();
        assert!(Quad::panel(&f, &items[0], Face::Back).is_none());
        let inv = Mat2::from_cols(q.right.truncate(), q.down.truncate()).inverse();
        let (lo, hi) = q.bounds();
        for uv in [vec2(0.02, 0.13), vec2(0.92, 0.87), vec2(0.5, 0.3)] {
            let point = vec3(4. * uv.x - 2., -0.1 - 0.004 * 0.28, 1. - 2. * uv.y);
            let pixel = f.project(point).truncate();
            assert!(pixel.cmpge(lo).all() && pixel.cmple(hi).all());
            assert!(q.uv(inv, pixel).unwrap().abs_diff_eq(uv, 1e-5));
        }
        let sign = |distance| Quad::billboard(&f, f.eye * distance, Vec2::ONE, 0.);
        let d = f.inv_distance.recip();
        let near = sign(d * 0.5).unwrap();
        let far = sign(0.).unwrap();
        assert!((near.right.x / far.right.x - 2.).abs() < 1e-5);
        assert!(sign(d * 1.1).is_none());
    }
}
