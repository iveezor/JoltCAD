//! Inspection lighting in linear RGB. A rectangle contributes finite-area
//! diffuse illumination AND a geometrically projected reflection. Black
//! cards can subtract a highlight without becoming lights or scene meshes.
use super::*;
use crate::effects::{Effect, Effects};
use crate::view::optics::Surface as FinishSample;
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};

/// The same GGX slope axes drive sampled scene reflections and the filtered
/// footprint of a strip. A brushed surface has distinct widths along and
/// across its UV tangent. Plain surfaces and clearcoat are isotropic.
#[derive(Clone, Copy)]
struct Lobe {
    normal: Vec3,
    rough: f32,
    axes: Option<[Vec3; 2]>,
}
impl Lobe {
    fn projected_width(self, derivative: Vec3) -> f32 {
        if let Some([u, v]) = self.axes {
            vec2(derivative.dot(u), derivative.dot(v)).length()
        } else {
            let tangent = derivative - self.normal * self.normal.dot(derivative);
            self.rough * self.rough * tangent.length()
        }
    }
    fn half_vector(self, rng: &mut Random, trace: bool) -> Vec3 {
        let n = self.normal;
        if !trace || rng.samples == 1 {
            return n;
        }
        let u = rng.pair();
        let (s, c) = (u.x * TAU).sin_cos();
        let slope = (u.y / (1. - u.y).max(1e-6)).sqrt();
        let offset = if let Some([x, y]) = self.axes {
            (x * c + y * s) * slope
        } else {
            let x = n.any_orthonormal_vector();
            (x * c + n.cross(x) * s) * (self.rough * self.rough * slope)
        };
        (n + offset).normalize_or(n)
    }
}

#[derive(Clone, Copy)]
struct Rectangle {
    center: Vec3,
    front: Vec3,
    right: Vec3,
    up: Vec3,
    half: Vec2,
    radiance: Vec3,
    card: bool,
}
fn direction(az: f32, el: f32) -> Vec3 {
    let (s, c) = az.to_radians().sin_cos();
    let (z, h) = el.to_radians().sin_cos();
    vec3(s * h, -c * h, z)
}
impl Rectangle {
    fn new(panel: &Panel, target: Vec3, rotate: f32) -> Self {
        let az = panel.az + rotate;
        let outward = direction(az, panel.el);
        let right = direction(az + 90., 0.);
        Self {
            center: target + outward * panel.distance,
            front: -outward,
            right,
            up: outward.cross(right),
            half: vec2(panel.width, panel.height) * 0.5,
            radiance: view::linear(panel.color) * panel.radiance,
            card: panel.card,
        }
    }
    fn hit(&self, o: Vec3, d: Vec3) -> Option<f32> {
        let denom = d.dot(self.front);
        if denom >= -1e-6 {
            return None;
        }
        let t = (self.center - o).dot(self.front) / denom;
        if t <= 0. {
            return None;
        }
        let hit = o + d * t - self.center;
        (hit.dot(self.right).abs() <= self.half.x && hit.dot(self.up).abs() <= self.half.y)
            .then_some(t)
    }

    /// Integrate the GGX slope distribution over a rectangular reflection.
    /// Linearize the projection at the mirror direction. This avoids the
    /// noisy hit-or-miss estimator for thin, high-energy inspection strips.
    /// At grazing incidence approximate the sheared footprint by its axes.
    fn coverage(&self, o: Vec3, ray: Vec3, mirror: Vec3, lobe: Lobe) -> Option<(f32, f32)> {
        let denom = mirror.dot(self.front);
        if denom >= -1e-5 {
            return None;
        }
        let distance = (self.center - o).dot(self.front) / denom;
        if distance <= 0. {
            return None;
        }
        let p = o + mirror * distance - self.center;
        let center = vec2(p.dot(self.right), p.dot(self.up));
        let width = |axis: Vec3| {
            // Derivative of the reflected ray at a slope of zero, followed
            // by the derivative of intersection with the panel plane.
            let g = axis - self.front * (mirror.dot(axis) / denom);
            let derivative = ray * g.dot(lobe.normal) + g * ray.dot(lobe.normal);
            (2. * distance * lobe.projected_width(derivative)).max(1e-7)
        };
        let scale = vec2(width(self.right), width(self.up));
        let lo = (-self.half - center) / scale;
        let hi = (self.half - center) / scale;
        if lo.max_element() > 64. || hi.min_element() < -64. {
            return None;
        }
        // The divergence of r/(2π(1+r²)) is 1/(π(1+r²)²).
        // Integrate the outward flux over the four panel edges.
        let side = |x: f32, a: f32, b: f32| {
            let h = (1. + x * x).sqrt().recip();
            x * h * ((b * h).atan() - (a * h).atan())
        };
        let fraction = (side(hi.x, lo.y, hi.y) - side(lo.x, lo.y, hi.y) + side(hi.y, lo.x, hi.x)
            - side(lo.y, lo.x, hi.x))
            / TAU;
        (fraction > 0.).then_some((distance, fraction.min(1.)))
    }
}

struct Rig {
    base: String,
    sky: view::Sky,
    ambient: Vec3,
    key: Vec3,
    sun: Vec3,
    inverse: Mat3,
    panels: Vec<Rectangle>,
    points: Vec<(Vec3, Vec3, f32)>,
}
impl Rig {
    fn new(lock: &Lock, p: Projection, effects: &Effects) -> Self {
        let look = &lock.look;
        let sky = p.sky(effects);
        let angle = look.rotate.to_radians();
        let rotate = Mat3::from_rotation_z(angle);
        let mut panels = Vec::new();
        // Dimensions of a preset scale with the full film gate. Cropping
        // never moves a card, changes a shadow, or changes its radiance.
        let span = p.extent();
        let mut panel = |az, el, distance: f32, w: f32, h: f32, radiance, color, card| {
            panels.push(Rectangle::new(
                &Panel {
                    az,
                    el,
                    distance: distance * span,
                    width: w * span,
                    height: h * span,
                    radiance,
                    color,
                    card,
                },
                p.center(),
                look.rotate,
            ));
        };
        let white = [255; 3];
        let (ambient, key, sun) = match look.base.as_str() {
            "studio" => {
                panel(-38., 30., 1., 0.95, 1.3, 3.1, white, false);
                panel(56., 18., 1.15, 0.48, 1.2, 1.8, [227, 238, 255], false);
                panel(148., 52., 0.95, 1.4, 0.65, 3.4, white, false);
                panel(87., 0., 0.9, 0.13, 1.55, 0., white, true);
                (Vec3::splat(0.155), Vec3::Z, Vec3::ZERO)
            }
            "daylight" => {
                panel(-54., 52., 1.4, 2.4, 1.8, 1.5, white, false);
                (
                    Vec3::splat(0.42),
                    rotate * direction(-32., 55.),
                    Vec3::splat(0.55),
                )
            }
            "strip" => {
                panel(-40., 9., 0.88, 0.075, 1.9, 10., white, false);
                panel(58., 20., 1.05, 0.12, 1.7, 5.8, white, false);
                panel(165., 52., 0.93, 1.7, 0.095, 6., white, false);
                panel(20., -15., 0.96, 0.38, 1.9, 0., white, true);
                (Vec3::splat(0.038), Vec3::Z, Vec3::ZERO)
            }
            _ => (
                view::linear(effects.ambient) + Vec3::splat(0.09),
                rotate * sky.key(),
                sky.sun(),
            ),
        };
        for v in &look.panels {
            panels.push(Rectangle::new(v, p.center(), look.rotate));
        }
        let points = effects
            .items
            .values()
            .filter_map(|e| match e {
                Effect::Light {
                    position,
                    color,
                    range,
                    brightness,
                } => Some((*position, view::linear(*color) * (*brightness), *range)),
                _ => None,
            })
            .collect();
        Self {
            base: look.base.clone(),
            sky,
            ambient,
            key,
            sun,
            inverse: rotate.transpose(),
            panels,
            points,
        }
    }
    fn background(&self, d: Vec3, reflected: bool) -> Vec3 {
        let d = self.inverse * d;
        let t = (d.z * 0.5 + 0.5).clamp(0., 1.);
        let v = match self.base.as_str() {
            "daylight" => {
                if reflected {
                    0.22 + 0.76 * t
                } else {
                    0.51 + 0.2 * t
                }
            }
            "strip" => {
                if reflected {
                    0.012 + 0.055 * t
                } else {
                    0.025 + 0.043 * t
                }
            }
            "studio" => {
                if reflected {
                    0.052 + 0.39 * t
                } else {
                    0.13 + 0.17 * t
                }
            }
            _ => return self.sky.background(d),
        };
        Vec3::splat(v)
    }
    fn environment(&self, origin: Vec3, ray: Vec3, r: Vec3, lobe: Lobe) -> Vec3 {
        let mut color = self.background(r, true);
        if self.panels.is_empty() {
            return color;
        }
        let mirror = ray.reflect(lobe.normal);
        // Four preset and up to eight authored rectangles. Compute the
        // painter's order per pixel so a nearer black card blocks a strip.
        let mut layers = [(0., 0usize, 0.); 12];
        let mut used = 0;
        for (i, panel) in self.panels.iter().enumerate() {
            if let Some((distance, weight)) = panel.coverage(origin, ray, mirror, lobe) {
                layers[used] = (distance, i, weight);
                used += 1;
            }
        }
        layers[..used].sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for &(_, i, weight) in &layers[..used] {
            color = color.lerp(self.panels[i].radiance, weight);
        }
        color
    }
}

struct Random {
    state: u32,
    sample: usize,
    samples: usize,
    dimension: u32,
}
impl Random {
    fn pair(&mut self) -> Vec2 {
        if self.samples == 1 {
            return Vec2::splat(0.5);
        }
        let scramble = |x: u32| (crate::parse::mix32(x) >> 8) as f32 / 16_777_216.;
        self.dimension += 1;
        let base = self.state ^ self.dimension.wrapping_mul(0x9e3779b9);
        let x = (self.sample as f32 + 0.5) / self.samples as f32;
        let y = (self.sample as u32).reverse_bits() as f32 / 4_294_967_296.;
        vec2(
            (x + scramble(base)).fract(),
            (y + scramble(base ^ 0x3d20adea)).fract(),
        )
    }
    fn disk(&mut self, n: Vec3) -> Vec3 {
        if self.samples == 1 {
            return Vec3::ZERO;
        }
        let pair = self.pair();
        let (s, c) = (TAU * pair.x).sin_cos();
        let x = n.any_orthonormal_vector();
        (x * c + n.cross(x) * s) * pair.y.sqrt()
    }
}

struct Surface<'a> {
    finish: Option<FinishSample<'a>>,
    p: Vec3,
    n: Vec3,
    g: Vec3,
    eye: Vec3,
    diffuse: Vec3,
    reflectance: Vec3,
    rough: f32,
    metal: f32,
    emission: Vec3,
    coverage: f32,
    transmission: f32,
    tint: Vec3,
}

pub(super) fn opacity(f: &crate::Finish) -> f32 {
    match f.alpha {
        crate::Alpha::Opaque => 1.,
        crate::Alpha::Blend => f.opacity,
        crate::Alpha::Mask => f32::from(f.opacity >= f.cutoff),
    }
}

impl<'a> Surface<'a> {
    fn new(world: &'a World, hit: Sample, eye: Vec3) -> Self {
        let slot = hit.slot as usize;
        let draw = &world.items[slot];
        let mat = &draw.mat;
        let p = hit.pos(draw);
        let uv = hit.uv(draw);
        let mut g = world.face_normal(slot, hit.face as usize);
        if g.dot(eye) < 0. {
            g = -g;
        }
        let mut n = world.normal(hit);
        if n.dot(g) < 0. {
            n = -n;
        }
        if mat.finish.is_some() {
            let mut f = FinishSample::sample(draw, hit.face as usize, uv, p, n);
            if f.n.dot(eye) <= 0. {
                f.n = g;
                f.t = (f.t - g * g.dot(f.t)).normalize_or(g.any_orthonormal_vector());
                f.b = g.cross(f.t);
            }
            if f.coat_n.dot(eye) <= 0. {
                f.coat_n = g;
            }
            let transmission = f.through();
            return Self {
                p,
                n: f.n,
                g,
                eye,
                rough: f.rough.clamp(0.02, 1.),
                metal: f.metal,
                coverage: f.opacity,
                emission: f.emission,
                transmission,
                tint: if f.thickness > 0. {
                    f.absorb(f.thickness)
                } else {
                    f.base
                },
                diffuse: f.base * (1. - f.metal) * (1. - transmission),
                reflectance: f.f0(),
                finish: Some(f),
            };
        }
        n = view::mapped_normal(draw, hit.face as usize, n, uv);
        if n.dot(eye) <= 0. {
            n = g;
        }
        let channel = |image: &Option<Arc<Texture>>, value: f32| {
            image
                .as_ref()
                .map_or(value, |im| crate::view::sample_map(im, uv, false).x)
        };
        let rough = channel(&mat.maps.roughness, mat.roughness).clamp(0.02, 1.);
        let metal = channel(&mat.maps.metallic, mat.metallic).clamp(0., 1.);
        let base = Vec3::from(mat.color)
            * mat
                .texture
                .as_ref()
                .map_or(Vec3::ONE, |im| crate::view::texture(im, uv));
        Self {
            p,
            n,
            g,
            eye,
            rough,
            metal,
            coverage: 1.,
            emission: Vec3::ZERO,
            transmission: 0.,
            tint: Vec3::ONE,
            diffuse: base * (1. - metal),
            reflectance: Vec3::splat(0.04).lerp(base, metal),
            finish: None,
        }
    }
    fn lobe(&self) -> Lobe {
        Lobe {
            normal: self.n,
            rough: self.rough,
            axes: self.finish.as_ref().and_then(|f| {
                (f.alpha.x != f.alpha.y).then_some([f.t * f.alpha.x, f.b * f.alpha.y])
            }),
        }
    }
    fn fresnel(&self, cos: f32) -> Vec3 {
        let value = self
            .reflectance
            .lerp(Vec3::ONE, (1. - cos.clamp(0., 1.)).powi(5));
        self.finish.as_ref().map_or(value, |f| value * f.film(cos))
    }
    /// GGX distribution and Smith masking for point and sun sources.
    fn direct(&self, light: Vec3) -> Vec3 {
        if let Some(f) = &self.finish {
            return f.direct(self.eye, light) * PI;
        }
        let nl = self.n.dot(light).max(0.);
        if nl == 0. {
            return Vec3::ZERO;
        }
        let nv = self.n.dot(self.eye).max(0.001);
        let h = (light + self.eye).normalize_or(self.n);
        let nh = self.n.dot(h).max(0.);
        let a2 = self.rough.max(0.07).powi(4);
        let d = a2 / (nh * nh * (a2 - 1.) + 1.).powi(2).max(1e-10);
        let mask = |x: f32| 2. * x / (x + (a2 + (1. - a2) * x * x).sqrt());
        let f = self.fresnel(h.dot(self.eye));
        self.diffuse * (Vec3::ONE - f) * nl + f * (d * mask(nl) * mask(nv) / (4. * nv))
    }
}

struct Shader<'a> {
    world: &'a World,
    rig: Rig,
    trace: bool,
}
impl Shader<'_> {
    fn visibility(&self, mut origin: Vec3, d: Vec3, mut limit: f32) -> f32 {
        let mut energy = 1.;
        let mut last = None;
        for _ in 0..8 {
            let Some(hit) = self.world.cast(origin, d, limit) else {
                return energy;
            };
            let slot = hit.slot as usize;
            let draw = &self.world.items[slot];
            let point = hit.pos(draw);
            let bias = epsilon(point);
            if last == Some((hit.slot, hit.face)) {
                origin = point + d * (bias * 8.);
                limit -= hit.distance + bias * 8.;
                if limit <= 0. {
                    return energy;
                }
                continue;
            }
            last = Some((hit.slot, hit.face));
            let Some(f) = &draw.mat.finish else {
                return 0.;
            };
            let g = self.world.face_normal(slot, hit.face as usize);
            let metal = draw
                .mat
                .maps
                .metallic
                .as_ref()
                .map_or(draw.mat.metallic, |m| {
                    if f.triplanar > 0. {
                        crate::view::optics::triplanar(m, point * f.triplanar, g, false).x
                    } else {
                        crate::view::sample_map(m, hit.uv(draw), false).x
                    }
                });
            let through = f.transmission + (1. - f.transmission) * f.membrane;
            energy *= 1. - opacity(f) * (1. - through * (1. - metal));
            if energy < 0.001 {
                return 0.;
            }
            let step = if g.length_squared() > 0. {
                if d.dot(g) >= 0. { g } else { -g }
            } else {
                d
            };
            origin = point + step * bias;
            limit -= hit.distance + bias * d.dot(step).max(0.);
            if limit <= 0. {
                return energy;
            }
        }
        0.
    }
    fn reflection(
        &self,
        surface: &Surface<'_>,
        origin: Vec3,
        lobe: Lobe,
        rng: &mut Random,
        bounce: bool,
        layers: usize,
    ) -> (Vec3, f32) {
        let d = -surface.eye;
        let h = lobe.half_vector(rng, self.trace);
        let mut r = d.reflect(h);
        if r.dot(surface.g) <= 0. {
            r = d.reflect(surface.g);
        }
        let rig = &self.rig;
        let mut source = rig.environment(origin, d, r, lobe);
        if !bounce {
            let limit = rig
                .panels
                .iter()
                .filter_map(|panel| panel.hit(origin, r))
                .fold(f32::INFINITY, f32::min);
            if let Some(next) = self.world.cast(origin, r, limit) {
                if self.trace {
                    source = self.shade(next, r, rng, true, layers);
                } else {
                    let secondary = Surface::new(self.world, next, -r);
                    let reflected = secondary.diffuse
                        * (rig.ambient + rig.sun * secondary.n.dot(rig.key).max(0.))
                        + secondary.reflectance * rig.background(r.reflect(secondary.n), true)
                        + secondary.emission;
                    source = source.lerp(reflected, secondary.coverage);
                }
            }
        }
        (source, h.dot(surface.eye).clamp(0., 1.))
    }
    fn shade(&self, hit: Sample, d: Vec3, rng: &mut Random, bounce: bool, layers: usize) -> Vec3 {
        if !hit.present() {
            return self.rig.background(d, bounce);
        }
        let slot = hit.slot as usize;
        let draw = &self.world.items[slot];
        if draw.mat.finish.as_ref().is_some_and(|f| opacity(f) == 0.) {
            if layers < 8 {
                let p = hit.pos(draw);
                let bias = epsilon(p).max(self.world.projection.extent() * 5e-7);
                let g = self.world.face_normal(slot, hit.face as usize);
                let step = if g.length_squared() > 0. {
                    if d.dot(g) >= 0. { g } else { -g }
                } else {
                    d
                };
                let next = self
                    .world
                    .cast(p + step * bias, d, f32::INFINITY)
                    .unwrap_or(Sample::MISS);
                return self.shade(next, d, rng, bounce, layers + 1);
            }
            return self.rig.background(d, bounce);
        }
        let surface = Surface::new(self.world, hit, -d);
        let Surface {
            p,
            n,
            g,
            eye,
            rough,
            ..
        } = surface;
        let bias = epsilon(p).max(self.world.projection.extent() * 5e-7);
        let origin = p + g * bias;
        let visible = |dir: Vec3, limit: f32| {
            if g.dot(dir) <= 0. {
                0.
            } else {
                self.visibility(origin, dir, limit)
            }
        };
        let rig = &self.rig;
        let mut ambient = rig.ambient * (0.78 + 0.22 * n.z);
        if self.trace && !bounce {
            let disk = rng.disk(n);
            let sample = disk + n * (1. - disk.length_squared()).max(0.).sqrt();
            ambient *= 0.18 + 0.82 * visible(sample, self.world.projection.extent() * 0.2);
        }
        let mut color = ambient * surface.diffuse;
        let mut direct = Vec3::ZERO;
        if rig.sun.max_element() > 0. {
            let dir = if self.trace {
                (rig.key + rng.disk(rig.key) * 0.012).normalize()
            } else {
                rig.key
            };
            direct += rig.sun * surface.direct(dir) * visible(dir, f32::INFINITY);
        }
        for &(point, energy, range) in &rig.points {
            let delta = point - p;
            let len = delta.length();
            if len <= bias || len >= range {
                continue;
            }
            let dir = delta / len;
            let q = (len / range).powi(2);
            direct += surface.direct(dir)
                * energy
                * ((1. - q).powi(2) / (1. + 4. * q))
                * visible(dir, len - bias);
            let subsurface = draw.mat.subsurface;
            if subsurface.weight > 0.
                && surface.metal < 1.
                && g.dot(dir) < 0.
                && let Some(exit) =
                    self.world
                        .cast(p - g * bias, dir, len.min(12. * subsurface.radius))
                && self.world.ranges[exit.slot as usize].0 == self.world.ranges[slot].0
                && exit.distance < len
            {
                let exit_p = p - g * bias + dir * exit.distance;
                let exit_g = self
                    .world
                    .face_normal(exit.slot as usize, exit.face as usize);
                let exit_step = if exit_g.length_squared() > 0. {
                    if dir.dot(exit_g) >= 0. {
                        exit_g
                    } else {
                        -exit_g
                    }
                } else {
                    dir
                };
                let after = exit_p + exit_step * bias;
                let rem = (point - after).dot(dir);
                if rem <= 0. || self.world.cast(after, dir, rem).is_none() {
                    let backlighting = if let Some(f) = &surface.finish {
                        f.base * f.scatter(exit.distance)
                    } else {
                        surface.diffuse
                            * Vec3::from(subsurface.tint)
                            * (subsurface.weight * (-exit.distance / subsurface.radius).exp())
                    };
                    direct += backlighting * energy * (-g.dot(dir) * (1. - q).powi(2));
                }
            }
        }
        for panel in &rig.panels {
            if panel.card || surface.metal >= 1. {
                continue;
            }
            let coord = if self.trace {
                (rng.pair() * 2. - 1.) * panel.half
            } else {
                Vec2::ZERO
            };
            let light = panel.center + panel.right * coord.x + panel.up * coord.y;
            let delta = light - p;
            let len = delta.length();
            if len <= bias {
                continue;
            }
            let dir = delta / len;
            let weight = n.dot(dir).max(0.) * (-panel.front.dot(dir)).max(0.);
            if weight <= 0. {
                continue;
            }
            let (rx, ry) = (
                f64::from(panel.half.x) / f64::from(len),
                f64::from(panel.half.y) / f64::from(len),
            );
            let solid_angle = (4. * (rx * ry / (1. + rx * rx + ry * ry).sqrt()).atan()) as f32;
            let mut diffuse = surface.diffuse;
            if let Some(f) = &surface.finish {
                let vh = eye.dot((eye + dir).normalize_or(n)).clamp(0., 1.);
                diffuse +=
                    PI * Vec3::from(f.f.sheen) * (1. - vh).powf(1. + 4. * (1. - f.f.sheen_rough));
            }
            color +=
                diffuse * panel.radiance * (weight * solid_angle / PI) * visible(dir, len - bias);
        }

        // A separate dielectric coat can reflect a sharp uninterrupted
        // stripe even when the underlying brushed metal blurs it.
        let (source, cosine) =
            self.reflection(&surface, origin, surface.lobe(), rng, bounce, layers);
        let f = surface.fresnel(cosine);
        color += source * f * (1. - 0.55 * rough * rough);
        if let Some(finish) = &surface.finish
            && finish.coat > 0.
        {
            let coat = Lobe {
                normal: finish.coat_n,
                rough: finish.f.coat_rough.max(0.035),
                axes: None,
            };
            let (layer, cosine) = self.reflection(&surface, origin, coat, rng, bounce, layers);
            let weight = finish.coat * (0.04 + 0.96 * (1. - cosine).powi(5));
            color = color.lerp(layer * (1. - 0.55 * coat.rough * coat.rough), weight);
        }
        color += direct + surface.emission;
        if surface.coverage < 1. || surface.transmission > 0. {
            // Straight-through thin-sheet estimate. The reference renderer
            // handles full volumetric refraction. Bound stacked transparencies.
            let behind = if layers < 8 {
                let next_origin = if g.length_squared() > 0. {
                    p - g * bias
                } else {
                    p + d * bias
                };
                let next = self
                    .world
                    .cast(next_origin, d, f32::INFINITY)
                    .unwrap_or(Sample::MISS);
                self.shade(next, d, rng, bounce, layers + 1)
            } else {
                rig.background(d, bounce)
            };
            color += behind * (Vec3::ONE - f) * surface.transmission * surface.tint;
            color = behind.lerp(color, surface.coverage);
        }
        color
    }
}

pub(super) fn display(c: Vec3, transform: Transform) -> Vec3 {
    let c = c.max(Vec3::ZERO);
    match transform {
        Transform::Srgb => c,
        Transform::Neutral => {
            // Preserve neutral grays and hue through a soft shoulder.
            let peak = c.max_element();
            if peak <= 0.76 {
                c
            } else {
                c * ((1. - 0.24 / (1. + (peak - 0.76) / 0.24)) / peak)
            }
        }
        Transform::Filmic => (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14),
    }
}

pub(super) fn shade(
    s: &Scene,
    lock: &Lock,
    w: &World,
    hits: &[Sample],
    trace: bool,
) -> Res<Vec<Vec3>> {
    let lights = s.fx_lights();
    let shader = Shader {
        world: w,
        rig: Rig::new(lock, w.projection, &lights),
        trace,
    };
    let samples = if trace { lock.samples } else { 1 };
    let p = w.projection;
    let stop = crate::operation::token();
    let mut output = vec![Vec3::ZERO; hits.len()];
    output
        .par_chunks_mut(128)
        .enumerate()
        .try_for_each(|(chunk, row)| -> Res<()> {
            stop.check()?;
            for (j, pixel) in row.iter_mut().enumerate() {
                let i = chunk * 128 + j;
                let film = (i / p.size.0 + p.offset.1) * lock.film.0 + i % p.size.0 + p.offset.0;
                let mut rng = Random {
                    state: lock.seed ^ (film as u32).wrapping_mul(0x9e3779b9),
                    sample: 0,
                    samples,
                    dimension: 0,
                };
                for sample in 0..samples {
                    rng.sample = sample;
                    rng.dimension = 0;
                    let jitter = rng.pair() - 0.5;
                    let (o, d) = p.film_ray(p.pixel(i), jitter);
                    let hit = if samples == 1 {
                        hits[i]
                    } else {
                        w.cast(o, d, f32::INFINITY).unwrap_or(Sample::MISS)
                    };
                    *pixel += shader.shade(hit, d, &mut rng, false, 0);
                }
                *pixel *= lock.look.ev.exp2() / samples as f32;
                if !pixel.is_finite() {
                    return Err("nonfinite inspection radiance".into());
                }
            }
            Ok(())
        })?;
    Ok(output)
}

pub(super) fn encode(colors: &[Vec3], look: &Look) -> Vec<u32> {
    colors
        .par_iter()
        .map(|&c| view::encode(display(c, look.transform)))
        .collect()
}

/// The detector reports candidates. A thin dark inlay can intentionally
/// interrupt a reflected stripe, so never change an artist's surface here.
pub(super) fn highlights(
    w: &World,
    hits: &[Sample],
    colors: &[Vec3],
    look: &Look,
    mask: bool,
) -> (Option<Vec<u32>>, Value) {
    let (width, height) = w.projection.size;
    let mut pixels = mask.then(|| vec![0x11151e; hits.len()]);
    let (mut clipped, mut chrome, mut gaps, mut above, mut visible) = (0, 0, 0, 0, 0);
    let mut peak = 0f32;
    let mut first_gap = None;
    let mut first_clip = None;
    let y = |i: usize| crate::media::luma(colors[i]);
    for (i, &hit) in hits.iter().enumerate() {
        if !hit.present() {
            continue;
        }
        let (x, row) = (i % width, i / width);
        visible += 1;
        peak = peak.max(colors[i].max_element());
        above += usize::from(colors[i].max_element() > 1.);
        let saturated = display(colors[i], look.transform).max_element() >= 0.99555;
        let draw = &w.items[hit.slot as usize];
        let mut color = 0x31465b;
        if saturated {
            clipped += 1;
            first_clip.get_or_insert([x, row]);
            let mat = &draw.mat;
            let coverage = mat.finish.as_ref().map_or(1., |f| opacity(f));
            let sample = |tex: &Texture| {
                if let Some(f) = &mat.finish
                    && f.triplanar > 0.
                {
                    let n = w.normal(hit);
                    crate::view::optics::triplanar(tex, hit.pos(draw) * f.triplanar, n, false).x
                } else {
                    crate::view::sample_map(tex, hit.uv(draw), false).x
                }
            };
            let metal = mat
                .maps
                .metallic
                .as_ref()
                .map_or(mat.metallic, |t| sample(t));
            let mut rough = mat
                .maps
                .roughness
                .as_ref()
                .map_or(mat.roughness, |t| sample(t));
            if let Some(polish) = mat.finish.as_ref().and_then(|f| f.polish.as_ref()) {
                rough *= 1. - 0.90 * sample(polish);
            }
            if metal >= 0.75 && rough.clamp(0.02, 1.) <= 0.35 && coverage > 0. {
                chrome += 1;
                color = 0xff2554;
            } else {
                color = 0xf8b143;
            }
        }
        // Look both along and across a strip for a one- to three-pixel
        // notch. Require two bright flanks on the very same surface.
        let gap = (1..=2).any(|r| {
            [
                (x >= r && x + r < width, r, true),
                (row >= r && row + r < height, r * width, false),
            ]
            .into_iter()
            .any(|(ok, k, horiz)| {
                if !ok || hits[i - k].slot != hit.slot || hits[i + k].slot != hit.slot {
                    return false;
                }
                let (a, b) = (y(i - k), y(i + k));
                let flank = a.min(b);
                if flank < 0.55 || y(i) > flank * 0.35 || a.max(b) > flank * 1.45 {
                    return false;
                }
                // A corner between two separate light boxes also has a
                // dark center. Look one more pixel along the stripe for
                // continued illumination on both sides of the same notch.
                let outer = k + k / r;
                if i < outer
                    || i + outer >= hits.len()
                    || (horiz && (x <= r || x + r + 1 >= width))
                    || hits[i - outer].slot != hit.slot
                    || hits[i + outer].slot != hit.slot
                    || y(i - outer).min(y(i + outer)) < 0.65 * flank
                {
                    return false;
                }
                let left = w.normal(hits[i - k]);
                let right = w.normal(hits[i + k]);
                left.dot(right) > 0.96
            })
        });
        if gap {
            gaps += 1;
            first_gap.get_or_insert([x, row]);
            color = 0xbf66ff;
        }
        if let Some(ref mut pixels) = pixels {
            pixels[i] = color;
        }
    }
    (
        pixels,
        json!({"visible_pixels":visible,"linear_peak":peak,"above_white_pixels":above,
        "clipped_pixels":clipped,"clipped_chrome_pixels":chrome,"broken_highlight_candidates":gaps,
        "first_clip":first_clip,"first_gap":first_gap}),
    )
}

/// Exposure reference patches use declared linear RGB values instead of
/// sampling colors from a photograph. They are not part of a beauty render.
pub(super) fn chart(look: &Look) -> Res<(Vec<u8>, Value)> {
    let patches = [
        Vec3::splat(0.02),
        Vec3::splat(0.09),
        Vec3::splat(0.18),
        Vec3::splat(0.36),
        Vec3::splat(0.72),
        Vec3::ONE,
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        vec3(0., 1., 1.),
        vec3(1., 0., 1.),
        vec3(1., 1., 0.),
        vec3(0.34, 0.12, 0.06),
        vec3(0.65, 0.4, 0.26),
        vec3(0.06, 0.21, 0.45),
        vec3(0.12, 0.29, 0.06),
        vec3(0.28, 0.13, 0.34),
        vec3(0.06, 0.41, 0.32),
        Vec3::splat(0.5),
        Vec3::splat(1.),
        Vec3::splat(2.),
        Vec3::splat(4.),
        Vec3::splat(8.),
        Vec3::splat(16.),
    ];
    let size = (384, 256);
    let mut pixels = vec![0x191919; size.0 * size.1];
    let mut values = Vec::new();
    for (i, linear) in patches.into_iter().enumerate() {
        let rgb = view::encode(display(linear * look.ev.exp2(), look.transform));
        let (x, y) = (i % 6 * 64, i / 6 * 64);
        for row in y + 4..y + 60 {
            pixels[row * size.0 + x + 4..row * size.0 + x + 60].fill(rgb);
        }
        values.push(
            json!({"linear":linear.to_array(),"rgb8":format!("{rgb:06X}"),"center":[x+32,y+32]}),
        );
    }
    Ok((
        view::png(pixels, size)?,
        json!({"ev":look.ev,"transform":look.transform.name(),"patches":values}),
    ))
}
