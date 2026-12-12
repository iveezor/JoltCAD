//! Studio preview lighting. Directions stay in world space as the camera moves.
use super::{Frame, srgb_to_linear};
use crate::effects::{Effect, Effects, Mode};
use glam::{Vec2, Vec3, vec3};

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
    sun: Vec3,
    sky: Vec3,
    horizon: Vec3,
    points: Vec<Point>,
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
        let (s, c) = phase.sin_cos();
        let day = ((s + 0.12) * 3.8).clamp(0., 1.);
        let dusk = (1. - s.abs() * 2.8).max(0.);
        let noon = (s * 1.75).clamp(0., 1.);
        let sun = vec3(0.40, 0.57, 0.94)
            .lerp(vec3(1.2, 0.51, 0.21).lerp(vec3(1., 0.97, 0.91), noon), day)
            * intensity
            * (0.045 + day * 0.53);
        let horizon = vec3(0.031, 0.050, 0.105)
            .lerp(vec3(0.77, 0.92, 1.), day)
            .lerp(vec3(0.99, 0.48, 0.23), dusk * 0.73);
        let sky = vec3(0.006, 0.011, 0.040).lerp(vec3(0.130, 0.423, 0.93), day);
        // Keep a slight tilt at noon. At night the moon lights the opposite side.
        let key = vec3(c, -0.57 * s, s).normalize() * if s < 0. { -1. } else { 1. };
        Self {
            key,
            ambient,
            sun,
            sky,
            horizon,
            points,
        }
    }

    pub fn background(&self, uv: Vec2, elevation: f32) -> Vec3 {
        let h = (0.68 - elevation * 0.42).clamp(0.18, 0.92);
        if uv.y < h {
            self.horizon
                .lerp(self.sky, ((h - uv.y) * 1.46).min(1.).sqrt())
        } else {
            let floor = self.horizon * 0.29 + self.ambient * 0.6 + self.sky * 0.23;
            self.horizon.lerp(floor, ((uv.y - h) * 6.).min(1.).sqrt())
        }
    }

    // Distance falls to zero at each light's range, without a singularity at the emitter.
    pub fn local(&self, p: Vec3, n: Vec3) -> Vec3 {
        let mut sum = Vec3::ZERO;
        for light in &self.points {
            let delta = light.relative - p;
            let d2 = delta.length_squared();
            let q = d2 * light.inv_range_sq;
            if q < 1. {
                let cosine = n.dot(delta).max(0.) / d2.max(1e-10).sqrt();
                sum += light.energy * (cosine * (1. - q).powi(2) / (1. + 4. * q));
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
        let diffuse = self.ambient
            + self.sky * (0.14 + 0.11 * n.z)
            + self.sun * (n.dot(self.key).max(0.) * vis);
        let reflect = 2. * n.dot(eye) * n - eye;
        let env =
            self.horizon.lerp(self.sky, reflect.z.max(0.)) * (0.55 - 0.26 * rough) + self.ambient;
        let half = (eye + self.key).normalize_or_zero();
        let alpha = 0.04 + 0.35 * rough * rough;
        let sheen = (alpha * 0.26) / (1. + alpha - n.dot(half).max(0.).powi(2)).powi(2);
        let spec = Vec3::splat(0.04)
            .lerp(albedo, metal)
            .lerp(Vec3::ONE, fresnel * (1. - 0.81 * rough));
        albedo * diffuse * (1. - metal) + (env + self.sun * (sheen * vis)) * spec
    }
}
