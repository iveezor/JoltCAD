//! World-space ribbons and rings sampled directly at preview time. No geometry
//! is added to the scene or carried from frame to frame.
use super::{Backdrop, Effect, Frame, TAU, Vec2, Vec3, encode, linear, vec2};
use crate::effects::lighting::{self as motion, Knot, Style};

pub(super) const HALO: f32 = 2.5;

// Box-filter both edges. Even a subpixel strip crossing a pixel center must
// fade in proportion to its real width rather than blinking at full strength.
fn coverage(distance: f32, radius: f32, filter: f32) -> f32 {
    ((radius - distance) / filter + 0.5)
        .clamp(0., 1.)
        .min(2. * radius / filter)
}

fn background(pixel: u32) -> Vec3 {
    linear(crate::media::unpack_rgb(pixel))
}

#[derive(Clone, Copy)]
struct Point {
    xy: Vec2,
    depth: f32,
    inv_w: f32,
    radius: f32,
    t: f32,
}

pub(super) struct Beam {
    pub depth: f32,
    segments: Vec<[Point; 2]>,
    color: Vec3,
    end_color: Vec3,
    opacity: f32,
    phase: Option<f32>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Sample {
    t: f32,
    body: f32,
    core: f32,
    glow: f32,
}

impl Beam {
    pub fn new(f: &Frame, effect: &Effect, time: f32) -> Option<Self> {
        let Effect::Beam {
            from,
            to,
            width,
            end_width,
            color,
            end_color,
            opacity,
            bend,
            speed,
        } = *effect
        else {
            return None;
        };
        if opacity <= 0. {
            return None;
        }
        // Quadratic chord error = |bend| / steps². Fit to one sixth of a pixel
        // or 1.5% of the narrower width, whichever is larger. A very wide
        // glow would otherwise shade the same pixel dozens of times.
        let path = |t: f32| from.lerp(to, t) + Vec3::Z * (4. * t * (1. - t) * bend);
        let mid = f.project(path(0.5));
        let tolerance = (0.015 * width.min(end_width) * f.scale).max(1. / 6.);
        let steps = (bend.abs() * f.scale / tolerance)
            .sqrt()
            .ceil()
            .clamp(1., 128.) as usize;
        let project = |position, t| {
            let p = f.project(position);
            let w = 1. - p.z * f.inv_focal();
            (w > 0. && p.is_finite()).then(|| Point {
                xy: p.truncate(),
                depth: p.z,
                inv_w: w.recip(),
                radius: (width + (end_width - width) * t) * 0.5 * f.scale / w,
                t,
            })
        };
        let mut segments = Vec::with_capacity(steps);
        let mut a = (from, 0.);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let b = (path(t), t);
            let mut chord = [a, b];
            a = b;
            if f.inv_distance != 0. {
                // Cut each chord before projection. A curved beam can pass
                // behind the eye and re-enter without a connecting streak.
                let near = f.near.max(1e-5);
                let [u, v] =
                    chord.map(|(p, _)| 1. - (p - f.center).dot(f.eye) * f.inv_distance - near);
                if u < 0. && v < 0. {
                    continue;
                }
                if (u < 0.) != (v < 0.) {
                    let k = u / (u - v);
                    let [(x, tx), (y, ty)] = chord;
                    chord[usize::from(v < 0.)] = (x.lerp(y, k), tx + (ty - tx) * k);
                }
            }
            let [(x, tx), (y, ty)] = chord;
            if let (Some(p0), Some(p1)) = (project(x, tx), project(y, ty)) {
                segments.push([p0, p1]);
            }
        }
        if segments.is_empty() {
            return None;
        }
        let depth = if mid.is_finite() {
            mid.z
        } else {
            segments[0][0].depth
        };
        Some(Self {
            depth,
            segments,
            color: linear(color),
            end_color: linear(end_color),
            opacity,
            phase: (speed != 0.).then(|| (f64::from(time) * f64::from(speed)).fract() as f32),
        })
    }

    /// Pre-sampled strokes for moving attachments, forks and oriented rings.
    /// Keep each fork in the same coverage pass as its parent so a shared root
    /// is shaded exactly once.
    pub fn styled(f: &Frame, effect: &Effect, style: Style, time: f32) -> Option<Self> {
        let (branches, from, to, opacity, speed) = match *effect {
            Effect::Beam {
                color,
                end_color,
                opacity,
                speed,
                ..
            } => (
                motion::paths(effect, style, time, 16),
                color,
                end_color,
                opacity,
                speed,
            ),
            Effect::Wave { color, .. } => {
                let (knots, alpha) = motion::ring(effect, style, time)?;
                (vec![knots], color, color, alpha, 0.)
            }
            _ => return None,
        };
        let project = |k: Knot| {
            let p = f.project(k.point);
            let w = 1. - p.z * f.inv_focal();
            (w > 0. && p.is_finite()).then(|| Point {
                xy: p.truncate(),
                depth: p.z,
                inv_w: w.recip(),
                radius: k.width * 0.5 * f.scale / w,
                t: k.t,
            })
        };
        let mut segments = Vec::new();
        for points in branches {
            for pair in points.windows(2) {
                let mut chord = [pair[0], pair[1]];
                if f.inv_distance != 0. {
                    let [a, b] = chord.map(|k| {
                        1. - (k.point - f.center).dot(f.eye) * f.inv_distance - f.near.max(1e-5)
                    });
                    if a < 0. && b < 0. {
                        continue;
                    }
                    if (a < 0.) != (b < 0.) {
                        let k = a / (a - b);
                        let [x, y] = chord;
                        chord[usize::from(b < 0.)] = Knot {
                            point: x.point.lerp(y.point, k),
                            t: x.t + (y.t - x.t) * k,
                            width: x.width + (y.width - x.width) * k,
                        };
                    }
                }
                if let [Some(a), Some(b)] = chord.map(project) {
                    segments.push([a, b]);
                }
            }
        }
        Some(Self {
            depth: segments.first()?[0].depth,
            segments,
            color: linear(from),
            end_color: linear(to),
            opacity,
            phase: (speed != 0.).then(|| (time as f64 * speed as f64).fract() as f32),
        })
    }

    fn shade(&self, sample: Sample, halo: bool) -> (Vec3, f32) {
        let pulse = self.phase.map_or(1., |phase| {
            (0.5 + 0.5 * ((sample.t - phase) * TAU).cos()).powi(8)
        });
        let alpha = self.opacity * (0.62 + 0.38 * pulse);
        let color = self.color.lerp(self.end_color, sample.t);
        let body = color * sample.body + (Vec3::ONE - color) * sample.core * (0.3 + 0.3 * pulse);
        let glow = if halo { sample.glow } else { 0. };
        ((body + color * glow) * alpha, alpha * sample.body)
    }

    pub fn paint(
        &self,
        base: &Backdrop,
        start: usize,
        pixels: &mut [u32],
        scratch: &mut Vec<Sample>,
    ) {
        let rows = pixels.len() / base.size.0;
        self.visit(base, start, rows, scratch, true, |i, light, alpha| {
            pixels[i] = encode(background(pixels[i]) * (1. - alpha) + light);
        });
    }

    pub fn visit(
        &self,
        base: &Backdrop,
        start: usize,
        rows: usize,
        scratch: &mut Vec<Sample>,
        halo: bool,
        mut write: impl FnMut(usize, Vec3, f32),
    ) {
        let w = base.size.0;
        // One scratch row per parallel band. Resolve overlapping chord caps
        // once so the bend never has bright seams or changes with tessellation.
        scratch.resize(w, Sample::default());
        for row in 0..rows {
            let y = (start + row) as f32;
            let depth = &base.depth[(start + row) * w..];
            let (mut left, mut right) = (w, 0);
            for &[a, b] in &self.segments {
                let d = b.xy - a.xy;
                let pad = a.radius.max(b.radius) * HALO + 0.5;
                if y < a.xy.y.min(b.xy.y) - pad || y > a.xy.y.max(b.xy.y) + pad {
                    continue;
                }
                // Limit even a long diagonal beam to the narrow interval
                // where its glow can cross this row.
                let mut limits = vec2(a.xy.x, b.xy.x);
                if d.y.abs() > 1e-6 {
                    let s = ((Vec2::splat(y - a.xy.y) + vec2(-pad, pad)) / d.y)
                        .clamp(Vec2::ZERO, Vec2::ONE);
                    limits = a.xy.x + s * d.x;
                }
                let lo = (limits.min_element() - pad).ceil() as usize;
                let hi = ((limits.max_element() + pad + 1.) as usize).min(w);
                if lo >= hi {
                    continue;
                }
                left = left.min(lo);
                right = right.max(hi);
                let len2 = d.length_squared();
                let inv_len2 = len2.max(1e-8).recip();
                for x in lo..hi {
                    let v = vec2(x as f32, y) - a.xy;
                    let s = if len2 < 1e-8 {
                        if a.depth > b.depth { 0. } else { 1. }
                    } else {
                        (v.dot(d) * inv_len2).clamp(0., 1.)
                    };
                    let distance = (v - d * s).length();
                    let radius = a.radius + (b.radius - a.radius) * s;
                    if distance >= radius * HALO + 0.5 || radius <= 0. {
                        continue;
                    }
                    // Width in pixels is screen-linear. Depth and the path
                    // parameter use the perspective-correct world fraction.
                    let u = s * b.inv_w / ((1. - s) * a.inv_w + s * b.inv_w);
                    if depth[x].z > a.depth + (b.depth - a.depth) * u {
                        continue;
                    }
                    let body = coverage(distance, radius, (0.28 * radius).max(1.));
                    let core = coverage(distance, radius * 0.23, (0.45 * radius).max(1.));
                    let glow = coverage(distance, radius * HALO, 1.)
                        * (1. - distance / (radius * HALO + 0.5)).powi(2)
                        * 0.13;
                    let old = scratch[x];
                    if body + core + glow > old.body + old.core + old.glow {
                        scratch[x] = Sample {
                            t: a.t + (b.t - a.t) * u,
                            body,
                            core,
                            glow,
                        };
                    }
                }
            }
            for (x, entry) in scratch.iter_mut().enumerate().take(right).skip(left) {
                let s = std::mem::take(entry);
                if s.body + s.glow > 1. / 1024. {
                    let (light, alpha) = self.shade(s, halo);
                    write(row * w + x, light, alpha);
                }
            }
        }
    }
}

pub(super) struct Wave {
    pub depth: f32,
    center: Vec3,
    radius: f32,
    half: f32,
    color: Vec3,
    alpha: f32,
}

impl Wave {
    pub fn new(f: &Frame, effect: &Effect, time: f32) -> Option<Self> {
        let Effect::Wave { color, .. } = *effect else {
            return None;
        };
        let (position, radius, width, alpha) = motion::wave_sample(effect, time)?;
        let center = (position - f.center) * f.scale;
        Some(Self {
            depth: center.dot(f.eye),
            center,
            radius: radius * f.scale,
            half: width * 0.5 * f.scale,
            color: linear(color),
            alpha,
        })
    }

    pub fn paint(&self, base: &Backdrop, start: usize, pixels: &mut [u32]) {
        let f = &base.frame;
        let w = base.size.0;
        let inv = f.inv_focal();
        let along = f.right.cross(Vec3::Z);
        for (row, dst) in pixels.chunks_exact_mut(w).enumerate() {
            // Intersect the viewing ray with the world XY plane. The camera
            // has no roll, so depth is constant along one entire scanline.
            let y = (start + row) as f32;
            let plane = f.image_plane(vec2(f.origin.x, y));
            let ray = f.eye - plane * inv;
            if ray.z.abs() < 1e-6 {
                continue;
            }
            let z = (self.center.z - plane.z) / ray.z;
            let factor = 1. - z * inv;
            if factor <= f.near {
                continue;
            }
            let dy = (plane + ray * z - self.center).dot(along);
            let center_x = f.origin.x + self.center.dot(f.right) / factor;
            // Only visit the two arcs, skipping the empty interior. Include a
            // half-pixel margin in world space even for very oblique views.
            let tilt = f.up.z * inv;
            let edge = f.origin.x.abs().max((w as f32 - f.origin.x).abs());
            let pad = self.half + 0.5 * factor * (1. + (1. + edge * tilt.abs()) / ray.z.abs());
            if dy.abs() >= self.radius + pad {
                continue;
            }
            let chord = |r: f32| (r.max(0.).powi(2) - dy * dy).max(0.).sqrt() / factor;
            let inner = chord(self.radius - pad);
            let outer = chord(self.radius + pad);
            let depth = &base.depth[(start + row) * w..];
            for (lo, hi) in [
                (center_x - outer, center_x - inner),
                (center_x + inner, center_x + outer),
            ] {
                for x in lo.ceil() as usize..(hi.ceil() as usize).min(w) {
                    if depth[x].z > z {
                        continue;
                    }
                    let dx = (x as f32 - center_x) * factor;
                    let r = (dx * dx + dy * dy).sqrt();
                    // Screen-space gradient of radial distance. Antialiasing
                    // follows foreshortening without thickening the far arc.
                    let slope = (dy - dx * (x as f32 - f.origin.x) * tilt) / ray.z;
                    let filter = factor * (dx * dx + slope * slope).sqrt() / r.max(1e-6);
                    let a = self.alpha
                        * coverage(
                            (r - self.radius).abs(),
                            self.half,
                            filter.max(self.half * 0.35),
                        );
                    if a > 1. / 1024. {
                        dst[x] = encode(background(dst[x]).lerp(self.color, a));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Scene,
        effects::Mode,
        view::{Camera, EMPTY, studio_bounds},
    };
    use glam::vec3;
    use std::path::Path;

    const SIDE: usize = 201;

    fn preview(code: &str, elevation: f32, mode: Mode) -> Backdrop {
        let camera = Camera {
            azimuth: 0.,
            elevation,
            ..Camera::default()
        };
        backdrop(code, (SIDE, SIDE), camera, mode)
    }

    fn backdrop(code: &str, (w, h): (usize, usize), camera: Camera, mode: Mode) -> Backdrop {
        let scene = Scene::default()
            .batch(code, Path::new("."))
            .unwrap()
            .0
            .unwrap();
        let frame = Frame::fit(&[], w, h, camera, Some(&scene.effects), mode);
        Backdrop::new(
            Some(&scene),
            &[],
            frame,
            vec![0; w * h],
            vec![EMPTY; w * h],
            (w, h),
            1,
        )
    }

    #[test]
    #[ignore = "release-only timing of cached CPU layers without scene rendering or PNG encoding"]
    fn energy_benchmark() {
        use std::time::Instant;
        let camera = Camera {
            azimuth: 4.,
            elevation: 21.,
            ..Camera::default()
        };
        for code in [
            "fx g gate 0 0 0",
            "fx f fountain -4.3 0 0;fx g gate 0 0 0 1.1;fx h halo 4.3 0 0 1.1",
            "beam b -2 0 0 2 0 0 1 FF2277 1 00FFFF 2 2",
            "wave w 0 0 0 3 FF2277 .2 2",
        ] {
            let base = backdrop(code, (1920, 1080), camera, Mode::Studio);
            let mut pixels = Vec::new();
            base.compose(0., &mut pixels);
            let mut times = vec![];
            for frame in 1..=40 {
                let start = Instant::now();
                base.compose(frame as f32 / 48., &mut pixels);
                std::hint::black_box(&pixels);
                times.push(start.elapsed());
            }
            times.sort_unstable();
            println!("{code} median {:?} p95 {:?}", times[20], times[37]);
        }
    }

    fn index(base: &Backdrop, p: Vec3) -> usize {
        let xy = base.frame.project(p).round();
        xy.y as usize * SIDE + xy.x as usize
    }

    #[test]
    fn beam_tapers_along_signed_curve_without_joint_seams() {
        for bend in [-1., 1.] {
            let code = format!("beam b -2 0 0 2 0 0 .4 FF0000 .04 0000FF {bend}");
            let base = preview(&code, 0., Mode::Classic);
            let mut frame = Vec::new();
            base.compose(0., &mut frame);
            let path = |t: f32| vec3(4. * t - 2., 0., 4. * bend * t * (1. - t));
            for i in 0..=100 {
                let t = i as f32 / 100.;
                let [_, r, _, b] = frame[index(&base, path(t))].to_be_bytes();
                assert!(r.max(b) > 70, "gap at {t}");
                if t < 0.4 {
                    assert!(r > b);
                }
                if t > 0.6 {
                    assert!(b > r);
                }
            }
            assert_eq!(frame[index(&base, Vec3::ZERO)], 0);
            assert_ne!(frame[index(&base, path(0.) + Vec3::Z * 0.15)], 0);
            assert_eq!(frame[index(&base, path(1.) + Vec3::Z * 0.15)], 0);
            let mut later = Vec::new();
            base.compose(21., &mut later);
            assert_eq!(frame, later);
        }
    }

    #[test]
    fn beam_pulse_reverses_and_depth_interpolates_in_world_space() {
        for speed in [-1., 1.] {
            let code = format!("beam b -2 -1 0 2 1 0 .18 22FF66 .18 22FF66 0 {speed}");
            let mut base = preview(&code, 0., Mode::Studio);
            let near = index(&base, vec3(-1., -0.5, 0.));
            let far = index(&base, vec3(1., 0.5, 0.));
            let mut pixels = Vec::new();
            base.compose(0.25, &mut pixels);
            assert_eq!(pixels[near] > pixels[far], speed > 0.);
            // The origin is halfway along the world path, but offset from
            // its screen midpoint due to perspective.
            let origin = index(&base, Vec3::ZERO);
            for hit in &mut base.depth {
                hit.z = -0.1;
            }
            base.compose(0.25, &mut pixels);
            assert_ne!(pixels[near], 0);
            assert_ne!(pixels[origin], 0);
            assert_eq!(pixels[far], 0);
            base.depth[origin].z = 0.1;
            base.compose(0.25, &mut pixels);
            assert_eq!(pixels[origin], 0);
        }
    }

    #[test]
    fn wave_is_a_flat_annulus_with_eased_expansion_and_repeatable_delay() {
        let code = "wave pulse 0 0 0 2 47B3FF .2 1 .25 1.5";
        let mut base = preview(code, 35., Mode::Studio);
        let mut pixels = Vec::new();
        for t in [0., 0.25, 1.25, 1.5, 1.75] {
            base.compose(t, &mut pixels);
            assert!(pixels.iter().all(|&v| v == 0));
        }
        base.compose(0.75, &mut pixels);
        let near = index(&base, -1.5 * Vec3::Y);
        let far = index(&base, 1.5 * Vec3::Y);
        assert_ne!(pixels[near], 0);
        assert_ne!(pixels[far], 0);
        assert_ne!(pixels[index(&base, 1.5 * Vec3::X)], 0);
        assert_eq!(pixels[index(&base, Vec3::ZERO)], 0);
        let mut repeat = Vec::new();
        base.compose(2.25, &mut repeat);
        assert_eq!(repeat, pixels);
        for hit in &mut base.depth {
            hit.z = 0.;
        }
        base.compose(0.75, &mut pixels);
        assert_ne!(pixels[near], 0);
        assert_eq!(pixels[far], 0);
        let top = preview("wave pulse 0 0 0 2 47B3FF .2", 90., Mode::Classic);
        top.compose(0.5, &mut pixels);
        assert_ne!(pixels[index(&top, 1.5 * Vec3::Y)], 0);
        top.compose(1.5, &mut pixels);
        assert!(pixels.iter().all(|&v| v == 0));
    }

    #[test]
    fn stable_envelopes_cover_taper_and_flat_wave_in_world_space() {
        let code = "wave ring 0 0 2 3 FF6522 .5;beam b 0 0 2 1 0 2 .4 FF6622 0 FF7744 -8";
        let scene = Scene::default()
            .batch(code, Path::new("."))
            .unwrap()
            .0
            .unwrap();
        let (lo, hi) = studio_bounds(&[], Some(&scene.effects));
        assert_eq!(lo.truncate(), Vec2::splat(-3.25));
        assert_eq!(hi.truncate(), Vec2::splat(3.25));
        assert!(lo.z <= -6.25);
        assert_eq!(hi.z, 2.5);
        // Area is conserved while a subpixel stroke moves across a border.
        for d in [0., 0.2, 0.5, 0.98] {
            let sum = coverage(d, 0.125, 1.) + coverage(1. - d, 0.125, 1.);
            assert!((sum - 0.25).abs() < 1e-6);
        }
    }

    #[test]
    fn beam_clips_behind_eye_segment_even_when_frame_near_is_zero() {
        let scene = Scene::default()
            .batch("box a 1 1 1", Path::new("."))
            .unwrap()
            .0
            .unwrap();
        let f = Frame::fit(
            &scene.items(),
            160,
            120,
            Camera {
                azimuth: 0.,
                elevation: 0.,
                ..Camera::default()
            },
            None,
            Mode::Studio,
        );
        assert_eq!(f.near, 0.);
        assert!(f.inv_distance > 0.);
        let eye = f.center + f.eye / f.inv_distance;
        let fx = Effect::Beam {
            from: eye + f.eye * 2.,
            to: f.center,
            width: 0.2,
            end_width: 0.2,
            color: [255, 128, 64],
            end_color: [64, 128, 255],
            opacity: 1.,
            bend: 0.5,
            speed: 0.,
        };
        let beam = Beam::new(&f, &fx, 0.).expect("clipped beam should remain visible");
        assert!(!beam.segments.is_empty());
        assert!(beam.depth.is_finite());
    }
}
