//! The offline integrator owns no project state. Each sample has a separate
//! random stream indexed in the original film, even when rendering a crop.
use super::*;
use crate::{
    effects::Effect,
    rays::{Contact, Tree},
};
use optics::{Media, Surface, coords, fresnel, offset, refract, shadow};
use std::f32::consts::{PI, TAU};

struct Random(u32);
impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(747796405).wrapping_add(2891336453);
        let x = ((self.0 >> ((self.0 >> 28) + 4)) ^ self.0).wrapping_mul(277803737);
        // Open interval. Sampling the pole of the GGX inverse CDF is invalid.
        ((((x >> 22) ^ x) >> 9) as f32 + 0.5) * (1. / 8388608.)
    }
    fn disk(&mut self, n: Vec3) -> Vec3 {
        let (s, c) = (self.next() * TAU).sin_cos();
        let t = n.any_orthonormal_vector();
        (t * c + n.cross(t) * s) * self.next().sqrt()
    }
    fn hemisphere(&mut self, n: Vec3) -> Vec3 {
        let r = self.disk(n);
        r + n * (1. - r.length_squared()).max(0.).sqrt()
    }
    fn half(&mut self, x: Vec3, y: Vec3, n: Vec3, a: Vec2) -> Vec3 {
        let u = self.next();
        let (s, c) = (TAU * self.next()).sin_cos();
        (n + (x * c * a.x + y * s * a.y) * (u / (1. - u)).sqrt()).normalize_or(n)
    }
}
fn mis(a: f32, b: f32) -> f32 {
    if a <= 0. {
        0.
    } else {
        1. / (1. + (b / a).powi(2))
    }
}
fn brightness(d: &Draw) -> f32 {
    d.mat
        .finish
        .as_ref()
        .map_or(0., |f| crate::media::luma(f.emission.into()) * f.strength)
}

struct Luminaire {
    object: usize,
    face: usize,
    cumulative: f64,
}
pub(super) struct World<'a> {
    items: &'a [Draw],
    tree: Tree,
    sky: inspection::Sky,
    light: Option<&'a auger::sky::Light>,
    lights: Vec<(Vec3, Vec3, f32)>,
    emitters: Vec<Luminaire>,
    total: f64,
    cfg: Settings,
    projection: Projection,
    /// Leave out the sky behind the scene.
    pub(super) clear: bool,
}
struct Vertex<'a> {
    object: usize,
    position: Vec3,
    normal: Vec3,
    incoming: Vec3,
    s: Surface<'a>,
    // Mixture probabilities for GGX, diffuse, clearcoat, and separate
    // transmission and subsurface events. The PDF includes event selection.
    probs: Vec3,
    transmit: f32,
    volume: f32,
    through: Option<Vec3>,
    fresnel: Vec3,
}
impl Vertex<'_> {
    fn pdf(&self, l: Vec3) -> f32 {
        let v = -self.incoming;
        let h = (v + l).normalize_or(self.normal);
        let vh = v.dot(h).max(1e-7);
        let s = &self.s;
        let nh = s.coat_n.dot(h).max(0.);
        let a2 = s.f.coat_rough.max(0.035).powi(4);
        let coat = a2 * nh / (PI * (1. + (a2 - 1.) * nh * nh).powi(2)).max(1e-12);
        let density = s.distribution(h) * s.n.dot(h).max(0.);
        let terms = vec3(
            density / (4. * vh),
            s.n.dot(l).max(0.) / PI,
            coat / (4. * vh),
        );
        terms.dot(self.probs)
    }
    fn response(&self, l: Vec3) -> Vec3 {
        let direct = self.s.direct(-self.incoming, l);
        // Divert only the diffuse portion of the response to the random walk.
        if self.volume == 0. {
            return direct;
        }
        let h = (l - self.incoming).normalize_or(self.s.n);
        let vh = (-self.incoming).dot(h).max(0.);
        let coverage = self.s.coat * (0.04 + 0.96 * (1. - vh).powi(5));
        let diffuse = self.s.base
            * (1. - self.s.metal)
            * (1. - self.s.through())
            * (1. - coverage)
            * (1. - fresnel(self.s.f0(), vh) * self.s.film(vh))
            * self.s.n.dot(l).max(0.)
            / PI;
        (direct - diffuse * self.s.sss.weight).max(Vec3::ZERO)
    }
}
impl<'a> World<'a> {
    pub(super) fn new(
        scene: &Scene,
        items: &'a [Draw],
        projection: Projection,
        cfg: Settings,
        light: Option<&'a auger::sky::Light>,
    ) -> Res<Self> {
        let effects = scene.fx_lights();
        let mut lights = Vec::new();
        for fx in effects.items.values() {
            if let Effect::Light {
                position,
                color,
                brightness,
                range,
            } = fx
            {
                lights.push((*position, lighting::linear(*color) * *brightness, *range));
            }
        }
        let mut emitters = Vec::new();
        let mut total = 0.;
        for (object, d) in items.iter().enumerate() {
            let power = brightness(d);
            if power <= 0. {
                continue;
            }
            for face in 0..d.mesh.indices.len() / 3 {
                let [a, b, c] = d.tri_world(face);
                let area = (b - a).cross(c - a).length() * 0.5;
                if area > 1e-15 {
                    total += area as f64 * power as f64;
                    emitters.push(Luminaire {
                        object,
                        face,
                        cumulative: total,
                    });
                }
            }
        }
        let tree = Tree::new(items)?;
        Ok(Self {
            items,
            tree,
            sky: projection.sky(&effects),
            light,
            lights,
            emitters,
            total,
            cfg,
            projection,
            clear: false,
        })
    }
    /// Where a ray ends, on the face itself. Going there along the ray lands
    /// below it on a wide map, and the face would shade itself.
    fn place(&self, hit: &Contact) -> Vec3 {
        let [a, b, c] = self.items[hit.object].tri_world(hit.face);
        let w = hit.weights;
        a * w.x + b * w.y + c * w.z
    }
    fn vertex(&self, hit: &Contact, p: Vec3, d: Vec3, path: &Media) -> Vertex<'a> {
        let item = &self.items[hit.object];
        let facing = d.dot(hit.normal) < 0.;
        let n = if facing { hit.normal } else { -hit.normal };
        let uv = coords(item, hit.face, hit.weights);
        let mut s = Surface::sample(item, hit.face, uv, p, n);
        s.ior = path.ratio(hit.object, &s, facing);
        if s.n.dot(d) > -1e-5 {
            s.n = n;
            s.t = (s.t - n * s.t.dot(n)).normalize_or(n.any_orthonormal_vector());
            s.b = n.cross(s.t);
        }
        if s.coat_n.dot(d) > -1e-5 {
            s.coat_n = n;
        }
        let through = if s.thickness > 0. && s.f.transmission > 0. {
            refract(d, s.n, if facing { s.ior.recip() } else { s.ior })
        } else {
            Some(d)
        };
        let cos = (-s.n.dot(d)).clamp(0., 1.);
        let fresnel = fresnel(s.f0(), cos) * s.film(cos);
        let luma_f = crate::media::luma(fresnel);
        let transmit = (s.through() * (1. - luma_f)).clamp(0., 0.98);
        let base = (1. - s.metal) * (1. - s.through());
        let volume = if self.cfg.walk {
            (base * s.sss.weight * (1. - luma_f)).min(0.94 * (1. - transmit))
        } else {
            0.
        };
        let mut probs = vec3(
            luma_f.max(0.05),
            base * if volume > 0. { 1. - s.sss.weight } else { 1. }
                + 0.1 * crate::media::luma(s.f.sheen.into()),
            s.coat * 0.14,
        );
        probs *= (1. - transmit - volume) / probs.element_sum();
        Vertex {
            object: hit.object,
            position: p,
            normal: n,
            incoming: d,
            s,
            probs,
            transmit,
            volume,
            through,
            fresnel,
        }
    }
    fn lighting(&self, b: &Vertex, l: Vec3, distance: f32, energy: Vec3) -> Vec3 {
        let eps = offset(b.position);
        let origin = b.position + b.normal * eps;
        let end = distance - 3. * eps;
        if b.normal.dot(l) > 0. {
            let brdf = b.response(l);
            if brdf.max_element() <= 0. {
                return Vec3::ZERO;
            }
            return energy * brdf * shadow(&self.tree, self.items, origin, l, end);
        }
        let s = &b.s;
        if (s.sss.weight <= 0. || b.volume > 0.) && s.f.membrane <= 0. {
            return Vec3::ZERO;
        }
        let inside = b.position - b.normal * eps;
        let path = self
            .tree
            .cast(self.items, inside, l, end)
            .filter(|e| e.object == b.object);
        let length = path
            .as_ref()
            .map_or(s.thickness, |h| h.distance * s.thickness_scale);
        let step = path.as_ref().map_or(0., |h| h.distance + eps);
        if step >= end {
            return Vec3::ZERO;
        }
        let visibility = shadow(&self.tree, self.items, inside + l * step, l, end - step);
        let scatter = if b.volume > 0. {
            Vec3::ZERO
        } else {
            s.scatter(length)
        };
        let back = scatter + Vec3::splat(s.f.membrane * (1. - s.metal));
        visibility * energy * s.base * back * (-s.n.dot(l)).max(0.) / PI
    }
    fn sample_light(&self, b: &Vertex, rng: &mut Random) -> Vec3 {
        let select = self.total * rng.next() as f64;
        let i = self.emitters.partition_point(|e| e.cumulative <= select);
        let Some(em) = self.emitters.get(i) else {
            return Vec3::ZERO;
        };
        let item = &self.items[em.object];
        let [a, x, y] = item.tri_world(em.face);
        let u = rng.next().sqrt();
        let v = rng.next() * u;
        let w = vec3(1. - u, u - v, v);
        let normal = (x - a).cross(y - a).normalize_or_zero();
        let pos = a * w.x + x * w.y + y * w.z;
        let diff = pos - b.position;
        let l = diff.normalize_or_zero();
        let nl = normal.dot(l).abs();
        if nl < 1e-6 || diff.length_squared() < 1e-12 {
            return Vec3::ZERO;
        }
        let s = Surface::sample(item, em.face, coords(item, em.face, w), pos, normal);
        let pdf = brightness(item) * diff.length_squared() / (self.total as f32 * nl);
        let energy = s.emission * s.opacity * (mis(pdf, b.pdf(l)) / pdf.max(1e-20));
        self.lighting(b, l, diff.length(), energy)
    }
    // Alternate sampling the light surface and the sharpest reflection
    // lobe. MIS preserves the mean when a tiny highlight falls inside a
    // broad softbox. The area PDF includes the disk -> solid angle Jacobian.
    fn disk_light(
        &self,
        b: &Vertex,
        axis: Vec3,
        distance: f32,
        slope: f32,
        energy: Vec3,
        rng: &mut Random,
    ) -> Vec3 {
        let light_dir = (axis + slope * rng.disk(axis)).normalize_or(axis);
        let s = &b.s;
        let coat = s.coat > 0. && s.f.coat_rough < s.rough;
        let alpha = if coat {
            Vec2::splat(s.f.coat_rough.max(0.035).powi(2))
        } else {
            s.alpha
        };
        if alpha.min_element() >= slope * 0.6 || axis.dot(b.normal) < -slope {
            return self.lighting(b, light_dir, distance / axis.dot(light_dir), energy);
        }
        let (x, y, n) = if coat {
            let t = s.coat_n.any_orthonormal_vector();
            (t, s.coat_n.cross(t), s.coat_n)
        } else {
            (s.t, s.b, s.n)
        };
        let v = -b.incoming;
        let densities = |l: Vec3| {
            let cos = l.dot(axis).max(1e-9);
            let light = 1. / (PI * slope * slope * cos.powi(3));
            let h = (l + v).normalize_or(n);
            let nh = n.dot(h).max(0.);
            let xy = vec2(x.dot(h), y.dot(h)) / alpha;
            let d = xy.length_squared() + nh * nh;
            let surface = nh / (4. * PI * alpha.x * alpha.y * d * d * h.dot(v).max(0.)).max(1e-18);
            (light, surface)
        };
        let (p, q) = densities(light_dir);
        let mut c = self.lighting(
            b,
            light_dir,
            distance / axis.dot(light_dir),
            energy * mis(p, q),
        );
        let h = rng.half(x, y, n, alpha);
        let l = b.incoming.reflect(h);
        let cos = axis.dot(l);
        if v.dot(h) > 0. && cos > 0. && cos * cos * (1. + slope * slope) >= 1. {
            let (p, q) = densities(l);
            if q > 0. {
                let w = mis(q, p) * (p / q);
                if w.is_finite() {
                    c += self.lighting(b, l, distance / cos, energy * w);
                }
            }
        }
        c
    }
    fn sun(&self) -> auger::sky::Sun {
        self.light.map_or(
            auger::sky::Sun {
                direction: self.sky.key(),
                energy: self.sky.sun(),
                slope: 0.015,
            },
            |l| l.sun,
        )
    }
    fn background(&self, d: Vec3) -> Vec3 {
        match self.light.and_then(|l| l.dome.as_ref()) {
            Some(dome) => dome.at(d),
            None => self.sky.background(d),
        }
    }
    fn direct(&self, b: &Vertex, rng: &mut Random) -> Vec3 {
        let sun = self.sun();
        let mut light =
            self.disk_light(b, sun.direction, f32::INFINITY, sun.slope, sun.energy, rng);
        if !self.emitters.is_empty() {
            light += self.sample_light(b, rng);
        }
        for &(pos, color, range) in &self.lights {
            let diff = pos - b.position;
            let len = diff.length();
            if len < range && len > 1e-6 {
                let q = (len / range).powi(2);
                light += self.disk_light(
                    b,
                    diff / len,
                    len,
                    self.cfg.radius / len,
                    color * (1. - q).powi(2) / (1. + 4. * q),
                    rng,
                );
            }
        }
        light
    }
    // A bounded homogeneous random walk. Sample one RGB channel per path so
    // that its exponential free-flight distribution follows its own radius.
    fn walk(&self, b: &Vertex, rng: &mut Random) -> Option<(Vec3, Vec3, Vec3)> {
        let s = &b.s;
        let mut p = b.position - b.normal * offset(b.position);
        let mut d = rng.hemisphere(-b.normal);
        let channel = (3. * rng.next()) as usize;
        let radius = if s.f.scatter[0] > 0. {
            s.f.scatter[channel]
        } else {
            s.sss.radius
        };
        let radius = radius.max(1e-6) / s.thickness_scale.max(0.001);
        let mut weight = Vec3::ZERO;
        weight[channel] = 3.
            * s.base[channel]
            * s.sss.tint[channel]
            * (1. - b.fresnel[channel])
            * s.sss.weight
            * (1. - s.metal)
            * (1. - s.through())
            / b.volume;
        for _ in 0..16 {
            let free = -radius * rng.next().ln();
            if let Some(hit) = self.tree.cast(self.items, p, d, free) {
                if hit.object != b.object {
                    return None;
                }
                p += d * hit.distance;
                return Some((p + offset(p) * d, d, weight));
            }
            p += d * free;
            let z = rng.next() * 2. - 1.;
            let (sin, cos) = (TAU * rng.next()).sin_cos();
            let r = (1. - z * z).sqrt();
            d = vec3(sin * r, cos * r, z);
            weight *= s.sss.tint[channel];
        }
        None
    }
    fn radiance(&self, mut origin: Vec3, mut d: Vec3, rng: &mut Random) -> Vec3 {
        let mut radiance = Vec3::ZERO;
        let mut weight = Vec3::ONE;
        let mut last_pdf = 0.;
        let mut bounce = 0;
        let mut path = Media::default();
        for _ in 0..self.cfg.bounces + 16 {
            if bounce >= self.cfg.bounces {
                break;
            }
            let Some(hit) = self.tree.cast(self.items, origin, d, f32::INFINITY) else {
                if self.clear && bounce == 0 {
                    break;
                }
                radiance += weight * path.attenuation(f32::INFINITY) * self.background(d);
                break;
            };
            let p = self.place(&hit);
            let b = self.vertex(&hit, p, d, &path);
            let s = &b.s;
            let eps = offset(p);
            let entering = hit.normal.dot(d) < 0.;
            weight *= path.attenuation(hit.distance);
            if s.opacity < 1. && rng.next() >= s.opacity {
                origin = p + d * eps;
                continue;
            }
            if s.emission.max_element() > 0. {
                let w = if last_pdf > 0. && self.total > 0. {
                    let obj = &self.items[hit.object];
                    let [a, x, y] = obj.tri_world(hit.face);
                    let facing = (x - a)
                        .cross(y - a)
                        .normalize_or_zero()
                        .dot(d)
                        .abs()
                        .max(1e-7);
                    mis(
                        last_pdf,
                        brightness(obj) * hit.distance.powi(2) / (self.total as f32 * facing),
                    )
                } else {
                    1.
                };
                radiance += weight * s.emission * w;
            }
            radiance += weight * self.direct(&b, rng);
            bounce += 1;
            last_pdf = 0.;
            let branch = rng.next();
            if branch < b.transmit {
                if let Some(out) = b.through {
                    weight *= (1. - b.fresnel) * s.through() / b.transmit;
                    if entering || s.thickness == 0. {
                        weight *= s.base;
                    }
                    path.through(hit.object, s, entering);
                    d = out;
                } else {
                    // Total internal reflection redirects the transmitted lobe.
                    d = d.reflect(s.n);
                    weight *= (1. - b.fresnel) * s.through() / b.transmit;
                }
                origin = p + d * eps;
            } else if branch < b.transmit + b.volume {
                let Some((o, l, w)) = self.walk(&b, rng) else {
                    break;
                };
                origin = o;
                d = l;
                weight *= w;
            } else {
                let pick = branch - b.transmit - b.volume;
                d = if pick < b.probs.x {
                    let h = rng.half(s.t, s.b, s.n, s.alpha);
                    if d.dot(h) >= 0. {
                        break;
                    }
                    d.reflect(h)
                } else if pick < b.probs.x + b.probs.y {
                    rng.hemisphere(s.n)
                } else {
                    let t = s.coat_n.any_orthonormal_vector();
                    let h = rng.half(
                        t,
                        s.coat_n.cross(t),
                        s.coat_n,
                        Vec2::splat(s.f.coat_rough.max(0.035).powi(2)),
                    );
                    if d.dot(h) >= 0. {
                        break;
                    }
                    d.reflect(h)
                };
                if d.dot(b.normal) <= 0. {
                    break;
                }
                origin = p + b.normal * eps;
                last_pdf = b.pdf(d);
                if last_pdf <= 0. {
                    break;
                }
                weight *= b.response(d) / last_pdf;
            }
            if !weight.is_finite() || weight.max_element() < 1e-8 {
                break;
            }
            if bounce >= 4 {
                let probability = weight.max_element().clamp(0.10, 0.95);
                if rng.next() >= probability {
                    break;
                }
                weight /= probability;
            }
        }
        radiance
    }
    /// Share of a pixel that is not open sky, from 0 to 255.
    pub(super) fn cover(&self, i: usize, samples: u32) -> u8 {
        let solid = (0..samples)
            .filter(|&k| {
                let (mut rng, mut o, d) = self.start(i, k);
                for _ in 0..self.cfg.bounces + 16 {
                    let Some(hit) = self.tree.cast(self.items, o, d, f32::INFINITY) else {
                        return false;
                    };
                    let p = o + d * hit.distance;
                    let opacity = self.vertex(&hit, p, d, &Media::default()).s.opacity;
                    if opacity >= 1. || rng.next() < opacity {
                        return true;
                    }
                    o = p + d * offset(p);
                }
                true
            })
            .count();
        (solid as f32 / samples as f32 * 255. + 0.5) as u8
    }
    pub(super) fn sample(&self, i: usize, index: u32) -> Vec3 {
        let (mut rng, o, d) = self.start(i, index);
        self.radiance(o, d, &mut rng)
    }
    fn start(&self, i: usize, index: u32) -> (Random, Vec3, Vec3) {
        let point = self.projection.pixel(i);
        let x = point.x as u32 + self.projection.offset.0 as u32;
        let y = point.y as u32 + self.projection.offset.1 as u32;
        let key = x.wrapping_mul(0x9e3779b9)
            ^ y.wrapping_mul(0x85ebca6b)
            ^ index.wrapping_mul(0xc2b2ae35)
            ^ self.cfg.seed;
        let mut rng = Random(key);
        let jitter = vec2(rng.next(), rng.next()) - 0.5;
        let (o, d) = self.projection.film_ray(point, jitter);
        (rng, o, d)
    }
    pub(super) fn guide(&self, i: usize) -> Guide {
        let (mut o, d) = self.projection.ray(self.projection.pixel(i));
        for _ in 0..16 {
            let Some(hit) = self.tree.cast(self.items, o, d, f32::INFINITY) else {
                break;
            };
            let p = self.place(&hit);
            let b = self.vertex(&hit, p, d, &Media::default());
            if b.s.opacity == 0. {
                o = p + d * offset(p);
                continue;
            }
            return Guide {
                id: hit.object as u32,
                depth: self.projection.depth(p),
                n: b.s.n,
                albedo: b.s.base,
            };
        }
        Guide {
            id: u32::MAX,
            depth: 0.,
            n: Vec3::ZERO,
            albedo: Vec3::ZERO,
        }
    }
}
