//! Studio preview lighting. Directions stay in world space as the camera moves.
use super::{Frame, srgb_to_linear};
use crate::effects::{Effect, Effects, Mode};
use glam::{Vec2, Vec3, vec2, vec3};

pub(super) fn linear(color: [u8; 3]) -> Vec3 {
    Vec3::from(color.map(srgb_to_linear))
}

struct Point {
    relative: Vec3,
    energy: Vec3,
    inv_range_sq: f32,
}

pub(super) struct Lights {
    pub key: Vec3,
    ambient: Vec3,
    pub(super) sun: Vec3,
    fill: Vec3,
    below: Vec3,
    day: f32,
    sky: Vec3,
    horizon: Vec3,
    points: Vec<Point>,
}

// At the shared latitude (41.733333°) Studio's sun and moon orbit
// in parallel planes. Their depth component stays positive in Studio
// coordinates, even at night. Convert Studio +Z to JoltCAD -Y.
fn key_direction(clock: f32) -> Vec3 {
    let (x, down) = (clock * std::f32::consts::PI / 12.).sin_cos();
    let side = if (6.0..18.0).contains(&clock) {
        1.
    } else {
        -1.
    };
    vec3(x * side * 0.94979, -0.31291, -down * side * 0.94979).normalize()
}

impl Lights {
    pub fn new(f: &Frame, mode: Mode, effects: Option<&Effects>) -> Self {
        let mut points = Vec::new();
        let (clock, intensity, ambient) = match effects {
            Some(e) => {
                if mode != Mode::Solid {
                    for item in e.items.values() {
                        if let Effect::Light {
                            position,
                            color,
                            range,
                            brightness,
                        } = item
                        {
                            points.push(Point {
                                relative: *position - f.center,
                                energy: linear(*color) * *brightness,
                                inv_range_sq: 1. / (range * range),
                            });
                        }
                    }
                }
                (e.clock, e.brightness, linear(e.ambient))
            }
            None => (14., 2., linear([100, 105, 120])),
        };
        let phase = (clock - 6.) * std::f32::consts::PI / 12.;
        let s = phase.sin();
        // Studio's default sky changes rapidly near 06:00 and 18:00.
        // Daylight, twilight and night are fit separately to reference views.
        let day = (s * 4.5).clamp(0., 1.);
        let dusk = (1. - s.abs() * 3.5).max(0.);
        let sunlight = (s * 1.8).clamp(0., 1.);
        let sun = vec3(0.40, 0.57, 0.94).lerp(
            vec3(1.16, 0.55, 0.26).lerp(vec3(1., 0.97, 0.91), sunlight),
            day,
        ) * intensity
            * (0.048 + day * 0.53);
        let afterglow = (1. - (s + 0.015).abs() * 12.).max(0.) * dusk;
        let horizon = linear([8, 16, 18])
            .lerp(linear([41, 38, 26]), afterglow)
            .lerp(linear([158, 201, 207]), day);
        let sky = linear([3, 9, 17]).lerp(linear([82, 184, 209]), day);
        let below = linear([5, 12, 19])
            .lerp(linear([21, 32, 34]), afterglow)
            .lerp(linear([101, 189, 217]), day);
        let fill =
            vec3(0.003, 0.005, 0.011).lerp(vec3(0.12, 0.41, 0.68), day) * (0.62 + 0.38 * sunlight);
        let key = key_direction(clock);
        Self {
            key,
            ambient,
            sun,
            fill,
            below,
            day,
            sky,
            horizon,
            points,
        }
    }

    pub fn background(&self, direction: Vec3) -> Vec3 {
        // The horizon follows the camera pitch. Sky extends below the stage
        // as in an empty Studio place, without an artificial receiving floor.
        let z = direction.z;
        let mut color = if z < 0. {
            self.horizon.lerp(self.below, (-z * 1.6).min(1.).sqrt())
        } else {
            self.horizon.lerp(self.sky, (z * 3.2).min(1.).sqrt())
        };
        // Direction-space detail stays in place while orbiting. Use a
        // softened plane projection, avoiding singularities at the horizon.
        let coord = direction.truncate() / (0.45 + z.abs());
        if self.day > 0.0 && z > 0. {
            let q = coord * 12.;
            let density =
                value_noise(q) * 0.55 + value_noise(q * 2.3) * 0.30 + value_noise(q * 5.1) * 0.15;
            let cover = ((density - 0.51) * 0.63).clamp(0., 0.21);
            color = color.lerp(vec3(0.9, 0.78, 0.73), self.day * cover * (z * 8.).min(1.));
        } else if self.day < 1. {
            let grid = coord * 32.;
            let cell = grid.floor();
            let star = hash(cell);
            if star > 0.962 {
                let delta = grid - cell - vec2(hash(cell + 18.), hash(cell + 35.));
                color += vec3(0.31, 0.38, 0.55)
                    * (1. - self.day)
                    * ((star - 0.962) * 8.)
                    * (1. - delta.length_squared() * 280.).max(0.);
            }
        }
        color
    }

    pub(super) fn for_each_light(
        &self,
        p: Vec3,
        studio: bool,
        mut apply: impl FnMut(Vec3, Vec3, f32),
    ) {
        for light in &self.points {
            let delta = light.relative - p;
            let d2 = delta.length_squared();
            let q = d2 * light.inv_range_sq;
            if q < 1. && d2 > 1e-12 {
                let gain = if studio {
                    1.78 * (1. - q.powi(4)) / (1. + 2.4 * q)
                } else {
                    (1. - q).powi(2) / (1. + 4. * q)
                };
                let length = d2.sqrt();
                apply(delta / length, light.energy * gain, length)
            }
        }
    }
    // Distance falls to zero at each light's range, without a singularity at the emitter.
    pub fn local(&self, p: Vec3, n: Vec3, studio: bool) -> Vec3 {
        let mut sum = Vec3::ZERO;
        for light in &self.points {
            let delta = light.relative - p;
            let d2 = delta.length_squared();
            let q = d2 * light.inv_range_sq;
            if q < 1. {
                let cosine = n.dot(delta).max(0.) / d2.max(1e-10).sqrt();
                let attenuation = if studio {
                    1.78 * (1. - q.powi(4)) / (1. + 2.4 * q)
                } else {
                    (1. - q).powi(2) / (1. + 4. * q)
                };
                sum += light.energy * (cosine * attenuation);
            }
        }
        sum
    }

    pub fn studio(
        &self,
        eye: Vec3,
        n: Vec3,
        albedo: Vec3,
        metal: f32,
        rough: f32,
        vis: f32,
    ) -> Vec3 {
        let fresnel = (1. - n.dot(eye).clamp(0., 1.)).powi(5);
        let diffuse = self.ambient * 1.12
            + self.fill * (1. + n.z * 0.26)
            + self.sun * (n.dot(self.key).max(0.) * vis);
        let reflect = 2. * n.dot(eye) * n - eye;
        let env = self.horizon.lerp(self.sky, reflect.z.max(0.)) * (0.55 - 0.26 * rough)
            + self.ambient * 0.70;
        let half = (eye + self.key).normalize_or_zero();
        let alpha = 0.04 + 0.35 * rough * rough;
        let sheen = (alpha * 0.26) / (1. + alpha - n.dot(half).max(0.).powi(2)).powi(2);
        let spec = Vec3::splat(0.005)
            .lerp(albedo, metal)
            .lerp(Vec3::ONE, fresnel * (1. - 0.81 * rough));
        albedo * diffuse * (1. - metal) + (env + self.sun * (sheen * vis)) * spec
    }
}

fn hash(p: Vec2) -> f32 {
    let mut v =
        (p.x as i32 as u32).wrapping_mul(0x9e3779b1) ^ (p.y as i32 as u32).wrapping_mul(0x85ebca77);
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb352d);
    (v >> 8) as f32 / 16777216.
}

fn value_noise(p: Vec2) -> f32 {
    let a = p.floor();
    let t = p - a;
    let w = t * t * (3. - 2. * t);
    let row = |p| hash(p) * (1. - w.x) + hash(p + Vec2::X) * w.x;
    row(a) * (1. - w.y) + row(a + Vec2::Y) * w.y
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_tracks_reference_sun_and_moon_at_shared_latitude() {
        for (clock, expected) in [
            (0., vec3(0., -0.31289, 0.94979)),
            (6., vec3(0.94979, -0.31289, 0.)),
            (14., vec3(-0.47489, -0.31291, 0.82254)),
            (22., vec3(0.47489, -0.31294, 0.82253)),
        ] {
            assert!(key_direction(clock).distance(expected) < 0.0001);
        }
        assert!(key_direction(0.).distance(key_direction(24.)) < 0.00001);
    }
}
