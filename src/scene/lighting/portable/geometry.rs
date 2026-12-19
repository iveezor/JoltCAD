//! Small non-indexed primitives for the explicitly requested portable fallback.
//! Ribbons use two crossing strips and transported section axes. The crest
//! remains visible from the side without a camera-dependent glTF extension.
use super::*;
use crate::view::inspection::linear;
use glam::{Vec2, vec2};
use std::f32::consts::TAU;

#[derive(Default)]
pub(super) struct Geometry {
    xyz: Vec<Vec3>,
    colors: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
}
impl Geometry {
    pub fn card(corners: [Vec3; 4], uv: [[f32; 2]; 4]) -> Self {
        let mut g = Self::default();
        for i in [0, 1, 2, 0, 2, 3] {
            g.xyz.push(corners[i]);
            g.uv.push(uv[i]);
        }
        g
    }

    fn strip(
        &mut self,
        points: &[motion::Knot],
        color: impl Fn(motion::Knot) -> [f32; 4],
        center: Option<Vec3>,
    ) {
        let [first, second, ..] = points else {
            return;
        };
        let mut tangent = (second.point - first.point).normalize_or(Vec3::Z);
        let mut axis = tangent.any_orthonormal_vector();
        let mut previous = None;
        for (i, &k) in points.iter().enumerate() {
            let a = points[i.saturating_sub(1)];
            let b = points[(i + 1).min(points.len() - 1)];
            tangent = (b.point - a.point).normalize_or(tangent);
            let half = 0.5 * k.width;
            axis = if let Some(c) = center {
                (k.point - c).normalize_or(axis)
            } else {
                (axis - tangent * tangent.dot(axis)).normalize_or(tangent.any_orthonormal_vector())
            };
            let v = axis * half;
            let u = tangent.cross(v);
            let (inner, outer) = if let Some(c) = center {
                let r = (k.point - c).length();
                (c + axis * (r - half).max(0.), c + axis * (r + half))
            } else {
                (k.point - v, k.point + v)
            };
            let corners = [inner, outer, k.point - u, k.point + u];
            let rgba = color(k);
            if let Some((prev, c)) = previous {
                let prev: [Vec3; 4] = prev;
                for j in (0..if center.is_some() { 2 } else { 4 }).step_by(2) {
                    let ps = [prev[j], prev[j + 1], corners[j + 1], corners[j]];
                    let col = [c, c, rgba, rgba];
                    for tri in [[0, 1, 2], [0, 2, 3]] {
                        let [p, q, r] = tri.map(|i| ps[i]);
                        if (q - p).cross(r - p).length_squared() > 0. {
                            for i in tri {
                                self.xyz.push(ps[i]);
                                self.colors.push(col[i]);
                            }
                        }
                    }
                }
            }
            previous = Some((corners, rgba));
        }
    }

    pub fn ribbon(fx: &Effect, style: Style, time: f32, lens: Lens) -> Res<Self> {
        let mut g = Self::default();
        let gain = style.gain(time) * style.glow.map_or(1., |g| g.core) * lens.ev.exp2();
        let color = |v: Vec3, a: f32| {
            let knee = style.glow.map_or(1., |glow| glow.knee);
            let rgb = v * gain;
            let hot = (rgb - knee).max(Vec3::ZERO);
            let smooth = rgb.min(Vec3::splat(knee)) + hot / (1. + hot / (1. - knee).max(1e-6));
            smooth
                .min(Vec3::ONE)
                .extend((a * gain.min(1.)).clamp(0., 1.))
                .to_array()
        };
        match *fx {
            Effect::Beam {
                color: start,
                end_color: end,
                speed,
                opacity,
                ..
            } => {
                let from = linear(start);
                let to = linear(end);
                let phase = (time as f64 * speed as f64).fract() as f32;
                for points in motion::paths(fx, style, time, 16) {
                    g.strip(
                        &points,
                        |k| {
                            let pulse = if speed == 0. {
                                1.
                            } else {
                                (0.5 + 0.5 * ((k.t - phase) * TAU).cos()).powi(8)
                            };
                            color(from.lerp(to, k.t), opacity * (0.62 + 0.38 * pulse))
                        },
                        None,
                    );
                }
            }
            Effect::Wave {
                position,
                color: tint,
                ..
            } => {
                if let Some((knots, alpha)) = motion::ring(fx, style, time) {
                    let rgba = color(linear(tint), alpha);
                    g.strip(&knots, |_| rgba, Some(position));
                }
            }
            _ => return Err("ribbons require a beam or wave".into()),
        }
        Ok(g)
    }

    pub fn emit(
        self,
        binary: &mut Binary,
        name: &str,
        material: usize,
        inverse: Mat4,
    ) -> Res<Option<usize>> {
        if self.xyz.is_empty() {
            return Ok(None);
        }
        let pos = self.xyz.iter().map(|v| y_up(inverse.transform_point3(*v)));
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        let index = binary.floats(
            "VEC3",
            true,
            pos.inspect(|p| {
                let p = Vec3::from(*p);
                min = min.min(p);
                max = max.max(p);
            }),
        )?;
        binary.root["accessors"][index]["min"] = json!(min.to_array());
        binary.root["accessors"][index]["max"] = json!(max.to_array());
        let mut attributes = json!({"POSITION":index});
        if !self.colors.is_empty() {
            let colors = binary.floats("VEC4", true, self.colors.into_iter())?;
            attributes["COLOR_0"] = json!(colors);
        }
        if !self.uv.is_empty() {
            let uv = binary.floats("VEC2", true, self.uv.into_iter())?;
            attributes["TEXCOORD_0"] = json!(uv);
        }
        let primitive = json!({"attributes":attributes,"material":material});
        push(
            &mut binary.root["meshes"],
            json!({"name":name,"primitives":[primitive]}),
        )
        .map(Some)
    }
}

pub(super) const UV: [[f32; 2]; 4] = [[0., 1.], [1., 1.], [1., 0.], [0., 0.]];

/// Inset atlas samples by half a texel, including one-pixel cells. The
/// no-mipmap sampler prevents neighboring animation frames bleeding in.
pub(super) fn cell_uv(sheet: &effects::Sheet, frame: u32) -> [[f32; 2]; 4] {
    let size = vec2(sheet.image.width as f32, sheet.image.height as f32);
    let extent = size / vec2(sheet.cols as f32, sheet.rows as f32);
    let cell = vec2((frame % sheet.cols) as f32, (frame / sheet.cols) as f32);
    UV.map(|uv| ((cell * extent + 0.5 + Vec2::from(uv) * (extent - 1.)) / size).to_array())
}

pub(super) fn sheet_corners(
    s: &Scene,
    fx: &Effect,
    style: Style,
    time: f32,
    layer: usize,
) -> Res<[Vec3; 4]> {
    let (center, u, v) = match fx {
        Effect::Panel { target, face, .. } => {
            let (center, normal, u, v) = face.frame(&s.get(target)?.draw(s));
            (
                center + normal * (0.004 * 0.28 + layer as f32 * 0.0001),
                u,
                v,
            )
        }
        Effect::Hologram {
            position,
            width,
            height,
            ..
        } => {
            let phase = (time as f64 * 0.55).fract() * std::f64::consts::TAU;
            let center = *position + style.axes.z_axis * (height * 0.055 * phase.sin() as f32);
            (
                center,
                style.axes.x_axis.normalize_or(Vec3::X) * *width,
                style.axes.z_axis.normalize_or(Vec3::Z) * *height,
            )
        }
        _ => return Err("missing FX sheet".into()),
    };
    Ok([-u - v, u - v, u + v, -u + v].map(|corner| center + corner * 0.5))
}
