//! An opt-in surface path for coated, brushed, translucent and luminous
//! materials. Plain scenes keep the existing raster shader and memory use.
mod media;
use super::*;
use crate::{Alpha, Finish, rays::Tree};
pub(super) use media::Media;
use std::f32::consts::PI;

pub(crate) struct Surface<'a> {
    pub f: &'a Finish,
    pub base: Vec3,
    pub emission: Vec3,
    pub n: Vec3,
    pub t: Vec3,
    pub b: Vec3,
    pub coat_n: Vec3,
    pub coat: f32,
    pub opacity: f32,
    pub metal: f32,
    pub rough: f32,
    pub ior: f32,
    pub alpha: Vec2,
    pub thickness: f32,
    pub thickness_scale: f32,
    pub sss: crate::Subsurface,
}
pub(super) fn defaults() -> &'static Finish {
    static PLAIN: std::sync::OnceLock<Finish> = std::sync::OnceLock::new();
    PLAIN.get_or_init(Finish::default)
}
pub(super) fn coords(obj: &Draw, face: usize, weights: Vec3) -> Vec2 {
    let [a, b, c] = obj.tri_uvs(face);
    a * weights.x + b * weights.y + c * weights.z
}
pub(super) fn offset(p: Vec3) -> f32 {
    (p.abs().max_element() * 4. * f32::EPSILON).max(2e-6)
}
pub(super) fn fresnel(f0: Vec3, cosine: f32) -> Vec3 {
    f0 + (1. - f0) * (1. - cosine.clamp(0., 1.)).powi(5)
}
pub(super) fn refract(d: Vec3, n: Vec3, eta: f32) -> Option<Vec3> {
    let c = (-d.dot(n)).clamp(0., 1.);
    let k = 1. - eta * eta * (1. - c * c);
    (k >= 0.).then(|| (eta * d + (eta * c - k.sqrt()) * n).normalize_or(d))
}
pub(crate) fn triplanar(tex: &Texture, p: Vec3, n: Vec3, srgb: bool) -> Vec3 {
    let w = n * n;
    let w = w * w;
    let w = w / w.element_sum().max(1e-12);
    sample_map(tex, vec2(p.y, p.z), srgb) * w.x
        + sample_map(tex, vec2(p.x, p.z), srgb) * w.y
        + sample_map(tex, p.truncate(), srgb) * w.z
}
fn hash(v: Vec3) -> f32 {
    let [x, y, z] = v.floor().to_array().map(|f| f as i32 as u32);
    let a = x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663) ^ z.wrapping_mul(83492791);
    crate::parse::mix32(a) as f32 / u32::MAX as f32
}
impl<'a> Surface<'a> {
    pub fn sample(obj: &'a Draw, face: usize, uv: Vec2, p: Vec3, geometric: Vec3) -> Self {
        let mat = &obj.mat;
        let f = mat.finish.as_deref().unwrap_or(defaults());
        let sample = |tex: &Texture, srgb: bool| {
            if f.triplanar > 0. {
                triplanar(tex, p * f.triplanar, geometric, srgb)
            } else {
                sample_map(tex, uv, srgb)
            }
        };
        let base = Vec3::from(mat.color)
            * mat
                .texture
                .as_ref()
                .map_or(Vec3::ONE, |tex| sample(tex, true));
        let emission = Vec3::from(f.emission)
            * f.strength
            * f.emitter
                .as_ref()
                .map_or(Vec3::ONE, |tex| sample(tex, true));
        let metal = mat
            .maps
            .metallic
            .as_ref()
            .map_or(mat.metallic, |tex| sample(tex, false).x);
        let mut rough = mat
            .maps
            .roughness
            .as_ref()
            .map_or(mat.roughness, |tex| sample(tex, false).x);
        if let Some(polish) = &f.polish {
            rough *= 1. - 0.90 * sample(polish, false).x
        }
        let frame = tangent_frame(&obj.mesh, face, geometric, Mat3::from_mat4(obj.matrix));
        let mapped =
            |tex: &Texture| (frame * (sample(tex, false) * 2. - 1.)).normalize_or(geometric);
        let mut n = mat.maps.normal.as_ref().map_or(geometric, |m| mapped(m));
        let coat_n = f.coat_normal.as_ref().map_or(geometric, |m| mapped(m));
        let coat = f.coat * f.coat_map.as_ref().map_or(1., |m| sample(m, false).x);
        if f.flakes > 0. {
            // The cells follow the surface UVs, not the screen or camera.
            let cell = vec3(uv.x, uv.y, 0.) * f.grain;
            if hash(cell) < f.flakes {
                n = (n
                    + frame.x_axis * (hash(cell + Vec3::Z) - 0.5) * 0.8
                    + frame.y_axis * (hash(cell + 2. * Vec3::Z) - 0.5) * 0.8)
                    .normalize_or(n);
                rough *= 0.34;
            }
        }
        let brush = f.brush.as_ref().map_or(vec3(1., 0., 1.), |map| {
            let v = sample(map, false);
            (v.truncate() * 2. - 1.).normalize_or(Vec2::X).extend(v.z)
        });
        let (s, c) = f.angle.sin_cos();
        let r = vec2(c * brush.x - s * brush.y, c * brush.y + s * brush.x);
        let t = frame.x_axis * r.x + frame.y_axis * r.y;
        let t = (t - n * t.dot(n)).normalize_or(n.any_orthonormal_vector());
        let b = n.cross(t);
        let strength = f.anisotropy * brush.z;
        let a = (rough * rough).max(0.001);
        let alpha = vec2(a + (1. - a) * strength * strength, a);
        let thickness_scale = f.thickness_map.as_ref().map_or(1., |m| sample(m, false).y);
        let opacity = match f.alpha {
            Alpha::Opaque => 1.,
            Alpha::Blend => f.opacity,
            Alpha::Mask => {
                if f.opacity >= f.cutoff {
                    1.
                } else {
                    0.
                }
            }
        };
        Self {
            f,
            base,
            emission,
            n,
            t,
            b,
            coat_n,
            coat,
            opacity,
            metal,
            rough,
            ior: f.ior,
            alpha,
            thickness_scale,
            thickness: f.thickness * thickness_scale,
            sss: mat.subsurface,
        }
    }
    pub fn f0(&self) -> Vec3 {
        Vec3::splat(((self.ior - 1.) / (self.ior + 1.)).powi(2)).lerp(self.base, self.metal)
    }
    pub fn film(&self, cos: f32) -> Vec3 {
        if self.f.iridescence <= 0. {
            return Vec3::ONE;
        }
        // Two-interface, three-wavelength preview of optical path difference.
        let angle = (1. - (1. - cos * cos) / 1.69).max(0.).sqrt();
        let phase = 4. * PI * 1.3 * self.f.film_nm * angle / vec3(650., 510., 475.);
        Vec3::ONE.lerp(0.68 - 0.32 * phase.map(f32::cos), self.f.iridescence)
    }
    pub fn absorb(&self, length: f32) -> Vec3 {
        media::absorb(self.f, length)
    }
    pub fn scatter(&self, length: f32) -> Vec3 {
        let lengths = if self.f.scatter.iter().any(|&v| v > 0.) {
            Vec3::from(self.f.scatter).max(Vec3::splat(1e-6))
        } else {
            Vec3::splat(self.sss.radius.max(1e-6))
        };
        let optical = length / lengths;
        Vec3::from(self.sss.tint) * (-optical).exp() * (1. - self.metal) * self.sss.weight
    }
    pub fn through(&self) -> f32 {
        (1. - self.metal) * (self.f.transmission + (1. - self.f.transmission) * self.f.membrane)
    }
    pub fn distribution(&self, h: Vec3) -> f32 {
        let q = vec2(h.dot(self.t), h.dot(self.b)) / self.alpha;
        let d = q.length_squared() + h.dot(self.n).powi(2);
        1. / (PI * self.alpha.x * self.alpha.y * d * d).max(1e-12)
    }
    fn lambda(&self, d: Vec3) -> f32 {
        let xy = vec2(d.dot(self.t), d.dot(self.b)) * self.alpha;
        0.5 * ((1. + xy.length_squared() / self.n.dot(d).powi(2).max(1e-9)).sqrt() - 1.)
    }
    /// Light that bounces between microfacets before it leaves a rough surface.
    fn echo(&self, nv: f32) -> Vec3 {
        let lost = ggx_loss(nv, self.alpha.element_product().sqrt().sqrt());
        Vec3::ONE + self.f0() * (lost / (1. - lost))
    }
    pub fn direct(&self, v: Vec3, l: Vec3) -> Vec3 {
        let h = (v + l).normalize_or(self.n);
        let nv = self.n.dot(v).max(1e-5);
        let nl = self.n.dot(l).max(0.);
        let vh = v.dot(h).clamp(0., 1.);
        let f = fresnel(self.f0(), vh) * self.film(vh);
        let diffuse = self.base * (1. - self.metal) * (1. - self.through()) * (1. - f) / PI;
        let spec = if nl <= 0. {
            Vec3::ZERO
        } else {
            f * self.echo(nv.min(1.)) * self.distribution(h)
                / (4. * nv * (1. + self.lambda(v) + self.lambda(l)))
        };
        let sheen = if self.f.sheen == [0.; 3] {
            Vec3::ZERO
        } else {
            Vec3::from(self.f.sheen) * (1. - vh).powf(1. + 4. * (1. - self.f.sheen_rough))
        };
        let response = (diffuse + sheen) * nl + spec;
        if self.coat <= 0. {
            return response;
        }
        let nv = self.coat_n.dot(v).max(1e-5);
        let nl = self.coat_n.dot(l).max(0.);
        let a2 = self.f.coat_rough.max(0.035).powi(4);
        let nh = self.coat_n.dot(h).max(0.);
        let d = a2 / (PI * (1. + (a2 - 1.) * nh * nh).powi(2)).max(1e-12);
        let smith = |x: f32| 2. * x / (x + (a2 + (1. - a2) * x * x).sqrt());
        let coverage = self.coat * (0.04 + 0.96 * (1. - vh).powi(5));
        response * (1. - coverage) + Vec3::splat(coverage * d * smith(nl) * smith(nv) / (4. * nv))
    }
}

/// Share of light one bounce on GGX microfacets loses, fitted to 0.012 rms.
fn ggx_loss(c: f32, r: f32) -> f32 {
    let a = 1.9585 - 2.6841 * c - 5.7762 * r + 25.9217 * c * r - 6.524 * c * c + 5.1186 * r * r;
    let b = 1. + 5.1819 * c - 8.0644 * r + 4.2834 * c * r + 1.6171 * c * c + 21.9596 * r * r;
    (r * r * a / (b.abs() + 1e-4)).clamp(0., 0.8)
}

/// Colored shadow transmittance, integrating actual distances inside solids.
/// The ray never treats the back side of a pane as a second opaque blocker.
pub(super) fn shadow(tree: &Tree, items: &[Draw], mut p: Vec3, d: Vec3, mut max: f32) -> Vec3 {
    let mut transmission = Vec3::ONE;
    let mut path = Media::default();
    for _ in 0..16 {
        let Some(hit) = tree.cast(items, p, d, max) else {
            return transmission * path.attenuation(max);
        };
        transmission *= path.attenuation(hit.distance);
        let obj = &items[hit.object];
        let Some(f) = obj.mat.finish.as_deref().filter(|f| f.transparent()) else {
            return Vec3::ZERO;
        };
        let hit_p = p + d * hit.distance;
        let eps = offset(hit_p);
        p = hit_p + d * eps;
        max -= hit.distance + eps;
        let uv = coords(obj, hit.face, hit.weights);
        let facing = hit.normal.dot(d);
        let surf = Surface::sample(obj, hit.face, uv, hit_p, hit.normal);
        if facing <= 0. {
            let tint = if f.thickness == 0. {
                surf.base
            } else {
                Vec3::ONE
            };
            transmission *= (1. - surf.opacity) + tint * (surf.opacity * surf.through());
        }
        path.through(hit.object, &surf, facing <= 0.);
        if transmission.max_element() < 1e-4 {
            return Vec3::ZERO;
        }
        if max <= 0. {
            return transmission;
        }
    }
    Vec3::ZERO
}

pub(super) struct Preview<'a> {
    tree: Option<Tree>,
    items: &'a [Draw],
    lights: &'a Lights,
    center: Vec3,
    key: Vec3,
    studio: bool,
}
impl<'a> Preview<'a> {
    pub fn new(items: &'a [Draw], lights: &'a Lights, center: Vec3, key: Vec3, mode: Mode) -> Self {
        let needs = mode != Mode::Solid
            && items
                .iter()
                .any(|o| o.mat.finish.as_ref().is_some_and(|f| f.transparent()));
        let tree = if needs { Tree::new(items).ok() } else { None };
        Self {
            tree,
            items,
            lights,
            center,
            key,
            studio: mode == Mode::Studio,
        }
    }
    pub fn shadow(&self, p: Vec3, n: Vec3, visibility: f32) -> Vec3 {
        if visibility < 0.99
            && n.dot(self.key) > 0.
            && let Some(tree) = &self.tree
        {
            return shadow(tree, self.items, p + n * offset(p), self.key, f32::INFINITY)
                .max(Vec3::splat(visibility));
        }
        Vec3::splat(visibility)
    }
    fn lit(&self, s: &Surface<'_>, p: Vec3, v: Vec3, visibility: Vec3, ao: f32) -> Vec3 {
        let l = self.lights;
        let nv = s.n.dot(v).max(0.);
        let fr = fresnel(s.f0(), nv) * s.film(nv);
        let reflection = (-v).reflect(s.n);
        let env = l.background(reflection);
        let reflected = env.lerp(Vec3::splat(0.26), s.rough * s.rough) * fr;
        let fill = if self.studio {
            l.studio(v, s.n, s.base, 0., 1., 0.)
        } else {
            s.base * (0.27 + 0.11 * s.n.z)
        };
        let diffuse = (1. - s.through()) * (1. - s.metal) * (1. - fr) * fill;
        let sun = if self.studio {
            l.sun
        } else {
            Vec3::splat(0.93)
        };
        let mut light = (diffuse + reflected) * ao
            + visibility * sun * PI * s.direct(v, self.key).min(Vec3::splat(16.));
        let coat = s.coat * (0.04 + 0.96 * (1. - v.dot(s.coat_n).max(0.)).powi(5));
        if coat > 0. {
            let sky = l.background((-v).reflect(s.coat_n));
            light = light.lerp(sky.lerp(Vec3::splat(0.4), s.f.coat_rough), coat)
        }
        let scatter = s.sss.weight > 0. || s.f.membrane > 0.;
        let back = |d: Vec3| {
            if scatter {
                let thickness = if s.thickness > 0. {
                    s.thickness
                } else {
                    0.02 * s.thickness_scale
                };
                let tint = s.scatter(thickness) + s.base * s.f.membrane;
                tint * (-d.dot(s.n)).max(0.)
            } else {
                Vec3::ZERO
            }
        };
        light += back(self.key) * sun;
        l.for_each_light(p - self.center, self.studio, |dir, energy, distance| {
            let color = self.tree.as_ref().map_or(Vec3::ONE, |t| {
                shadow(t, self.items, p + s.n * offset(p), dir, distance)
            });
            light += energy * (s.direct(v, dir).min(Vec3::splat(16.)) * PI * color + back(dir));
        });
        (light + s.emission) * s.opacity
    }
    pub fn shade(
        &self,
        mut id: usize,
        s: Surface<'_>,
        p: Vec3,
        v: Vec3,
        visibility: f32,
        ao: f32,
    ) -> Vec3 {
        let mut light = self.lit(&s, p, v, self.shadow(p, s.n, visibility), ao);
        let Some(tree) = &self.tree else { return light };
        if !s.f.transparent() {
            return light;
        }
        let mut d = -v;
        let mut p = p;
        let mut weight = Vec3::ONE;
        let mut medium = s;
        let mut path = Media::default();
        let mut entering = true;
        for _ in 0..12 {
            let n = medium.n;
            let t = medium.through() * medium.opacity;
            let eta = if entering {
                medium.ior.recip()
            } else {
                medium.ior
            };
            let smooth = t > 0. && medium.thickness > 0.;
            let next = if smooth { refract(d, n, eta) } else { Some(d) };
            if let Some(out) = next {
                let reflect = fresnel(medium.f0(), -d.dot(n));
                let tint = if entering { medium.base } else { Vec3::ONE };
                weight *= (1. - medium.opacity) + (1. - reflect) * t * tint;
                path.through(id, &medium, entering);
                d = out;
            } else {
                d = d.reflect(n);
            }
            if weight.max_element() < 0.001 {
                break;
            }
            p += d * offset(p);
            let Some(hit) = tree.cast(self.items, p, d, f32::INFINITY) else {
                light += weight * path.attenuation(f32::INFINITY) * self.lights.background(d);
                break;
            };
            weight *= path.attenuation(hit.distance);
            p += hit.distance * d;
            id = hit.object;
            let obj = &self.items[id];
            entering = d.dot(hit.normal) < 0.;
            let normal = if entering { hit.normal } else { -hit.normal };
            medium = Surface::sample(obj, hit.face, coords(obj, hit.face, hit.weights), p, normal);
            medium.ior = path.ratio(id, &medium, entering);
            if entering || !medium.f.transparent() {
                let visible = shadow(
                    tree,
                    self.items,
                    p + normal * offset(p),
                    self.key,
                    f32::INFINITY,
                );
                light += weight * self.lit(&medium, p, -d, visible, 1.);
                if !medium.f.transparent() {
                    break;
                }
            }
        }
        light
    }
}

#[cfg(test)]
mod tests;
