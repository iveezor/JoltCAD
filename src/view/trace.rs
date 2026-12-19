//! Optional CPU path tracing for material review. No changes to interactive rendering.
use super::*;
use crate::{effects::Effect, rays::Tree};

struct Noise(u32);
impl Noise {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(747796405).wrapping_add(2891336453);
        let v = ((self.0 >> ((self.0 >> 28) + 4)) ^ self.0).wrapping_mul(277803737);
        ((v >> 22) ^ v) as f32 / 4294967296.
    }
    fn disk(&mut self, n: Vec3) -> Vec3 {
        let (s, c) = (self.unit() * std::f32::consts::TAU).sin_cos();
        let x = n.any_orthonormal_vector();
        (x * c + n.cross(x) * s) * self.unit().sqrt()
    }
}

struct World<'a> {
    tree: Tree,
    items: &'a [Draw],
    sky: Lights,
    sources: Vec<(Vec3, Vec3, f32)>,
    radius: f32,
}
impl World<'_> {
    fn radiance(&self, mut o: Vec3, mut d: Vec3, random: &mut Noise) -> Vec3 {
        let mut weight = Vec3::ONE;
        let mut light = Vec3::ZERO;
        for _ in 0..3 {
            let Some(hit) = self.tree.cast(self.items, o, d, f32::INFINITY) else {
                light += weight * self.sky.background(d);
                break;
            };
            let obj = &self.items[hit.object];
            let mat = &obj.mat;
            let m = &obj.mesh;
            let [u, v, w] =
                m.indices.as_chunks::<3>().0[hit.face].map(|i| Vec2::from(m.uvs[i as usize]));
            let b = hit.weights;
            let uv = u * b.x + v * b.y + w * b.z;
            let base =
                Vec3::from(mat.color) * mat.texture.as_ref().map_or(Vec3::ONE, |t| texture(t, uv));
            let rough = mat
                .maps
                .roughness
                .as_ref()
                .map_or(mat.roughness, |t| linear_data(t, uv).x);
            let metal = mat
                .maps
                .metallic
                .as_ref()
                .map_or(mat.metallic, |t| linear_data(t, uv).x);
            let geometric = if hit.normal.dot(d) > 0. {
                -hit.normal
            } else {
                hit.normal
            };
            let mut n = geometric;
            if let Some(t) = &mat.maps.normal {
                let frame = tangent_frame(m, hit.face, n, Mat3::from_mat4(obj.matrix));
                n = (frame * (sample_map(t, uv, false) * 2. - 1.)).normalize_or(n);
            }
            o += d * hit.distance + geometric * 0.00005;
            let spec = Vec3::splat(0.04).lerp(base, metal);
            let diffuse = base * (1. - metal);
            let direct = |dir: Vec3, distance: f32, energy: Vec3| {
                let cosine = n.dot(dir);
                // Single-scattering approximation. Walk from just inside the
                // shell to the far surface, then check for external blockers.
                let s = mat.subsurface;
                if cosine < 0. && geometric.dot(dir) < 0. && s.weight > 0. && metal < 1. {
                    let inside = o - geometric * 0.0001;
                    let Some(exit) =
                        self.tree
                            .cast(self.items, inside, dir, distance.min(12. * s.radius))
                    else {
                        return Vec3::ZERO;
                    };
                    let travel = exit.distance + 0.0001;
                    if exit.object != hit.object
                        || travel >= distance
                        || self
                            .tree
                            .cast(self.items, inside + dir * travel, dir, distance - travel)
                            .is_some()
                    {
                        return Vec3::ZERO;
                    }
                    return energy
                        * diffuse
                        * Vec3::from(s.tint)
                        * ((-cosine) * s.weight * (-exit.distance / s.radius).exp());
                }
                if cosine <= 0. || self.tree.cast(self.items, o, dir, distance).is_some() {
                    return Vec3::ZERO;
                }
                let half = (dir - d).normalize_or(n);
                let power = (2. / rough.max(0.05).powi(4) - 2.).min(4096.);
                let gloss = (power + 2.) * 0.125 * n.dot(half).max(0.).powf(power);
                energy * (diffuse + spec * gloss) * cosine
            };
            let sun = (self.sky.key + random.disk(self.sky.key) * 0.015).normalize();
            light += weight * direct(sun, f32::INFINITY, self.sky.sun);
            for &(pos, color, range) in &self.sources {
                let delta = pos - o;
                let len = delta.length();
                if len < range && len > 1e-5 {
                    let area = delta + self.radius * random.disk(delta / len);
                    let q = (len / range).powi(2);
                    light += weight
                        * direct(
                            area.normalize(),
                            area.length(),
                            color * (1. - q).powi(2) / (1. + 4. * q),
                        );
                }
            }
            let disk = random.disk(n);
            let cosine = disk + n * (1. - disk.length_squared()).max(0.).sqrt();
            let prob = (0.15 + 0.7 * metal).clamp(0.1, 0.9);
            if random.unit() < prob {
                d = d.reflect(n).lerp(cosine, rough * rough).normalize_or(n);
                weight *= spec / prob;
            } else {
                d = cosine;
                weight *= diffuse / (1. - prob);
            }
            if d.dot(geometric) <= 0. || weight.max_element() < 0.0001 {
                break;
            }
        }
        light
    }
}

pub(crate) fn render(
    scene: &Scene,
    name: &str,
    samples: u32,
    seed: u32,
    radius: f32,
) -> Result<Vec<u8>, String> {
    let timed = scene.fx_frame(0., None)?;
    let scene = timed.as_ref();
    let camera = scene.cameras.get(name).ok_or("unknown saved camera")?;
    let (w, h) = camera.size();
    if !(1..=256).contains(&samples)
        || w * h * samples as usize > 64 * 1024 * 1024
        || !(0.0..=10.).contains(&radius)
    {
        return Err("trace needs 1..256 samples, <=64M total samples and radius 0..10 m".into());
    }
    let f = camera.frame(w, h);
    let eye = f.center + f.eye / f.inv_distance;
    let items = scene.display(0.)?;
    let mut sources = Vec::new();
    for effect in scene.effects.items.values() {
        if let Effect::Light {
            position,
            color,
            brightness,
            range,
        } = effect
        {
            sources.push((*position, lighting::linear(*color) * *brightness, *range));
        } else {
            return Err(
                "trace supports mesh geometry and lights only, use render for panels and FX".into(),
            );
        }
    }
    #[cfg(feature = "reference")]
    if items.iter().any(|item| item.mat.finish.is_some()) {
        return reference::trace(scene, *camera, &items, samples, seed, radius);
    }
    let world = World {
        tree: Tree::new(&items)?,
        items: &items,
        sky: Lights::new(&f, Mode::Studio, Some(&scene.effects)),
        sources,
        radius,
    };
    let gain = camera.ev.exp2() / samples as f32;
    let stop = crate::operation::token();
    let pixels = (0..w * h)
        .into_par_iter()
        .map(|i| {
            if i % 32 == 0 {
                stop.check()?;
            }
            let mut rng = Noise(seed ^ (i as u32).wrapping_mul(0x9e3779b9));
            let mut sum = Vec3::ZERO;
            for _ in 0..samples {
                let pixel = vec2(
                    (i % w) as f32 + rng.unit() - 0.5,
                    (i / w) as f32 + rng.unit() - 0.5,
                );
                sum += world.radiance(eye, -f.toward_eye(f.image_plane(pixel)), &mut rng);
            }
            let c = sum * gain;
            Ok(fx::encode(c / (1. + c)))
        })
        .collect::<Result<Vec<_>, String>>()?;
    encode_png(pixels, w as u32, h as u32)
}
