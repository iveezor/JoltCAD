//! Connection feedback is a desktop overlay. Its time and color never enter
//! the scene, the camera or the exported frames.
use super::{
    Rect,
    paint::{DIM, HOVER, LIME, Paint, WHITE, width},
};
use crate::presence::{Channel, Status};
use glam::{Vec2, Vec3, vec2, vec3};
use std::{
    f32::consts::{FRAC_PI_2, PI, TAU},
    path::Path,
    sync::LazyLock,
    time::{Duration, Instant},
};

// Fast calls are common. Keep the indicator legible between consecutive batches.
const HOLD: Duration = Duration::from_millis(1500);
const BREATH_SECONDS: f32 = 3.;
pub(super) struct Connection {
    channel: Channel,
    status: Status,
    poll: Instant,
    frame: Instant,
    pulse_until: Instant,
    reveal: f32,
    energy: f32,
    phase: f32,
    breath: f32,
}

impl Connection {
    pub fn new(path: &Path) -> Self {
        let now = Instant::now();
        Self {
            channel: Channel::new(path),
            status: Status::default(),
            poll: now,
            frame: now,
            pulse_until: now,
            reveal: 0.,
            energy: 0.,
            phase: 0.,
            breath: 0.,
        }
    }
    pub fn connected(&self) -> bool {
        self.status.connected
    }

    pub fn animating(&self) -> bool {
        self.status.connected || self.reveal > 0.
    }

    pub fn jolting(&self) -> bool {
        self.energy >= 0.5
    }

    pub fn glowing(&self) -> bool {
        self.energy > 0.
    }

    pub fn tick(&mut self, now: Instant) -> bool {
        if now >= self.poll {
            self.poll = now + Duration::from_millis(125);
            self.observe(now, self.channel.status());
        }
        self.advance(now)
    }

    fn observe(&mut self, now: Instant, next: Status) {
        if !next.connected {
            self.pulse_until = now;
        } else if next.busy || (self.status.connected && next.last_edit != self.status.last_edit) {
            self.pulse_until = now + HOLD;
        } else if next.last_call != self.status.last_call {
            // Ignore old cache files. A client can initialize and finish its
            // first command before the viewer even observes the handshake.
            if let Some(age) = next.last_call.and_then(|t| t.elapsed().ok())
                && age < HOLD
            {
                self.pulse_until = now + (HOLD - age);
            }
        }
        // Reconnecting immediately must not replay an already seen pulse.
        self.status = Status {
            last_call: next.last_call.or(self.status.last_call),
            ..next
        };
    }

    fn advance(&mut self, now: Instant) -> bool {
        let visible = self.reveal > 0.;
        let glowing = self.glowing();
        let dt = now.duration_since(self.frame).as_secs_f32().min(0.1);
        self.frame = now;
        self.reveal = (self.reveal
            + if self.connected() {
                dt / 0.32
            } else {
                -dt / 0.28
            })
        .clamp(0., 1.);
        let active = self.connected() && (self.status.busy || now < self.pulse_until);
        self.energy = (self.energy + if active { dt / 0.23 } else { -dt / 0.5 })
            .clamp(0., 1.)
            .min(self.reveal);
        if self.glowing() {
            self.breath = (self.breath + dt / BREATH_SECONDS).fract();
        } else {
            self.breath = 0.;
        }
        if self.animating() {
            self.phase = (self.phase + dt * (0.115 + 0.15 * self.energy)).fract();
        } else {
            self.phase = 0.;
        }
        // Recompose once when a fade finishes, to clear all prior edge pixels.
        visible != (self.reveal > 0.) || glowing != self.glowing()
    }

    pub fn paint_frame(&self, p: &mut Paint<'_>, base: &[u32]) {
        let strength = smooth(self.energy) * (0.74 + 0.26 * (TAU * self.breath).sin());
        frame_glow(p, base, strength);
    }

    pub fn paint(&self, p: &mut Paint<'_>, pill: Rect, hover: bool) {
        let alpha = smooth(self.reveal);
        let y = pill.1 + pill.3 * 0.5;
        let radius = 15. + 7. * alpha;
        p.panel(pill, radius);
        if hover {
            p.rect(pill.inset(1.), radius - 1., HOVER)
        }
        if alpha > 0. {
            p.opacity = alpha;
            if !hover {
                p.rect(
                    pill.inset(0.5),
                    radius - 0.5,
                    rgb(vec3(17., 20., 30.).lerp(vec3(8., 18., 12.), smooth(self.energy))),
                )
            }
            rim(
                p,
                pill.inset(1.),
                radius - 1.,
                self.phase,
                smooth(self.energy),
            );
        }
        if alpha < 0.5 {
            p.opacity = 1. - alpha * 2.;
            let y = y - alpha * 6.;
            p.icon("link", pill.0 + 26., y, LIME);
            p.text("Connect your AI", pill.0 + 46., y, 18., WHITE);
            p.icon("arrow", pill.0 + 182., y, DIM);
        } else {
            p.opacity = 2. * alpha - 1.;
            let y = y + (1. - alpha) * 6.;
            let (label, icon, tint, halo) = if self.jolting() {
                ("Jolting...", "bolt", 0xe7ffdf, 0x89ff56)
            } else {
                ("Connected", "connected", 0xe4f7ff, 0x238aff)
            };
            let shift = smooth(((self.energy - 0.5).abs() * 5.).min(1.));
            p.opacity *= shift;
            let y = y + if self.jolting() { 3. } else { -3. } * (1. - shift);
            let size = 20.;
            let left = pill.0 + (pill.2 - width(label, size) - 32.) * 0.5;
            let center = vec2(left + 9., y);
            p.shape(Rect(center.x - 15., y - 15., 30., 30.), 0., halo, |q| {
                0.55 * (1. - (q - center).length_squared() / 180.).max(0.).powi(3)
            });
            p.icon(icon, center.x, y, tint);
            p.text(label, left + 32., y, size, WHITE);
        }
        p.opacity = 1.;
    }
}

fn smooth(x: f32) -> f32 {
    x * x * (3. - 2. * x)
}

// Distances follow the rounded rectangle at constant speed. A polar angle
// about the center would race along the straight sections and stall at the ends.
fn perimeter(q: Vec2, half: Vec2, r: f32) -> f32 {
    let a = half.x - r;
    let b = half.y - r;
    let straight = 2. * a;
    let end = PI * r + 2. * b;
    let t = if q.x.abs() <= a {
        if q.y < 0. {
            q.x + a
        } else {
            straight + end + a - q.x
        }
    } else {
        // Fold the left end over the right with a half turn.
        let v = if q.x < 0. { -q } else { q };
        let arc = if v.y.abs() <= b {
            FRAC_PI_2 * r + v.y + b
        } else {
            let angle = (v.y.abs() - b).atan2(v.x - a);
            if v.y < 0. {
                (FRAC_PI_2 - angle) * r
            } else {
                (FRAC_PI_2 + angle) * r + 2. * b
            }
        };
        straight + arc + if q.x < 0. { straight + end } else { 0. }
    };
    t / (2. * (straight + end))
}

static COLORS: LazyLock<[Vec3; 512]> = LazyLock::new(|| {
    palette(&[
        (0., vec3(44., 164., 255.)),
        (0.13, vec3(64., 116., 255.)),
        (0.29, vec3(153., 106., 255.)),
        (0.355, vec3(246., 124., 255.)),
        (0.383, vec3(255., 224., 251.)),
        (0.405, vec3(255., 89., 182.)),
        (0.48, vec3(255., 150., 68.)),
        (0.55, vec3(255., 205., 151.)),
        (0.64, vec3(150., 162., 255.)),
        (0.75, vec3(91., 217., 255.)),
        (0.87, vec3(56., 255., 222.)),
        (1., vec3(44., 164., 255.)),
    ])
});

static GREENS: LazyLock<[Vec3; 512]> = LazyLock::new(|| {
    palette(&[
        (0., vec3(16., 128., 40.)),
        (0.19, vec3(38., 205., 50.)),
        (0.383, vec3(164., 255., 59.)),
        (0.53, vec3(91., 239., 20.)),
        (0.72, vec3(8., 141., 37.)),
        (0.84, vec3(3., 92., 26.)),
        (1., vec3(16., 128., 40.)),
    ])
});

fn palette(stops: &[(f32, Vec3)]) -> [Vec3; 512] {
    std::array::from_fn(|i| {
        let u = i as f32 / 512.;
        let k = stops.partition_point(|&(t, _)| t <= u);
        let (a, from) = stops[k - 1];
        let (b, to) = stops[k];
        from.lerp(to, smooth((u - a) / (b - a)))
    })
}

fn rgb(color: Vec3) -> u32 {
    let [r, g, b] = color.min(Vec3::splat(255.)).to_array().map(|v| v as u32);
    (r << 16) | (g << 8) | b
}

fn rim(p: &mut Paint<'_>, shape: Rect, radius: f32, phase: f32, energy: f32) {
    let half = vec2(shape.2, shape.3) * 0.5;
    let center = vec2(shape.0, shape.1) + half;
    let s = p.scale;
    let (xs, ys) = p.bounds(shape, 21.);
    for y in ys {
        for x in xs.clone() {
            let point = (vec2(x as f32, y as f32) + 0.5) / s;
            let d = shape.distance(point, radius);
            if !(-12. ..=21.).contains(&d) {
                continue;
            }
            let u = (perimeter(point - center, half, radius) - phase).rem_euclid(1.);
            let index = ((u * 512.) as usize).min(511);
            let color = COLORS[index].lerp(GREENS[index], energy);
            let spark = (1. - (u - 0.383).abs() / 0.056).max(0.).powi(2);
            let falloff = (1. - d.abs() / if d < 0. { 12. } else { 17. + 4. * energy }).max(0.);
            let glow = (0.4 + 0.4 * spark + 0.24 * energy) * falloff.powi(3);
            p.blend(x, y, rgb(color), glow);
            let edge = 0.5 + ((0.82 + 0.22 * energy + 0.2 * spark) * s).max(0.62) - d.abs() * s;
            if edge > 0. {
                p.blend(
                    x,
                    y,
                    rgb(color + Vec3::splat(17. * (1. - energy) + spark * 46.)),
                    edge.min(1.),
                );
            }
        }
    }
}

// Paint the four narrow strips straight from the unmodified viewport.
// Handle each corner exactly once, including on very small windows.
fn frame_glow(p: &mut Paint<'_>, base: &[u32], strength: f32) {
    let (w, h) = (p.w, p.h);
    let spread = (32. * p.scale).max(1.);
    let depth = spread.ceil() as usize;
    let stroke = (1.55 * p.scale).max(1.);
    let dx = 2. / w.max(1) as f32;
    let dy = 2. / h.max(1) as f32;
    for y in 0..h {
        let vertical = y.min(h - 1 - y);
        let v = (y as f32 + 0.5) * dy - 1.;
        let mut strip = |xs: std::ops::Range<usize>| {
            for x in xs {
                let horizontal = x.min(w - 1 - x);
                let d = horizontal.min(vertical) as f32;
                let u = (x as f32 + 0.5) * dx - 1.;
                // Two lime highlights at opposite corners, joined by deeper greens.
                let light = (u * v).max(0.);
                let color = vec3(12., 145., 60.).lerp(vec3(147., 250., 46.), light.powi(2));
                let corner = (1. - horizontal.max(vertical) as f32 / spread).max(0.);
                let halo = (1. - d / spread).powi(3) * (0.21 + 0.18 * light + 0.23 * corner);
                let alpha = strength * (halo + (stroke - d).clamp(0., 1.) * 0.39);
                let i = y * w + x;
                p.pixels[i] = base[i];
                p.blend(x as i32, y as i32, rgb(color), alpha);
            }
        };
        if vertical < depth || w <= 2 * depth {
            strip(0..w);
        } else {
            strip(0..depth);
            strip(w - depth..w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn light_travels_clockwise_at_uniform_speed_around_the_edge() {
        let half = vec2(103., 23.);
        let radius = 21.;
        let perimeter_length = 4. * (half.x + half.y - 2. * radius) + 2. * PI * radius;
        let coords = [
            vec2(-82., -23.),
            vec2(0., -23.),
            vec2(82., -23.),
            vec2(103., 0.),
            vec2(82., 23.),
            vec2(-82., 23.),
            vec2(-103., 0.),
        ];
        let distance = coords.map(|p| perimeter(p, half, radius) * perimeter_length);
        assert!(distance.windows(2).all(|d| d[1] > d[0]));
        assert_eq!(distance[0], 0.);
        assert!((distance[2] - 164.).abs() < 0.001);
        assert!((distance[5] - distance[4] - 164.).abs() < 0.001);
        assert!((distance[6] - distance[3] - perimeter_length * 0.5).abs() < 0.001);
    }

    #[test]
    fn working_switches_the_icon_text_and_entire_outline() {
        let mut pill = Connection::new(Path::new("example.forge"));
        pill.reveal = 1.;
        let render = |state: &Connection| {
            let mut px = vec![0x565967; 264 * 100];
            let mut p = Paint {
                pixels: &mut px,
                w: 264,
                h: 100,
                scale: 1.,
                opacity: 1.,
            };
            state.paint(&mut p, Rect(28., 26., 208., 48.), false);
            px
        };
        let idle = render(&pill);
        pill.energy = 1.;
        let active = render(&pill);
        let green = |v: u32| (v >> 8) & 255;
        let rim = |px: &[u32]| (56..206).map(|x| px[27 * 264 + x]).collect::<Vec<_>>();
        assert!(rim(&idle).iter().any(|&v| (v & 255) > green(v)));
        assert!(
            rim(&active)
                .iter()
                .all(|&v| green(v) > (v & 255) && green(v) > (v >> 16))
        );
        assert!(active.contains(&0xe7ffdf));
        assert!(!active.contains(&0xe4f7ff));
        assert!(active.contains(&WHITE));
        let label = 51 * 264 + 105..51 * 264 + 181;
        assert_ne!(idle[label.clone()], active[label]);
    }

    #[test]
    fn frame_breathes_without_accumulation_or_center_tint() {
        let mut state = Connection::new(Path::new("example.forge"));
        state.energy = 1.;
        for (w, h, scale) in [(240, 150, 1.), (360, 260, 1.65), (23, 19, 0.4), (1, 1, 0.4)] {
            let base = vec![0x45485a; w * h];
            let mut frame = base.clone();
            let draw = |state: &Connection, pixels: &mut [u32]| {
                let mut p = Paint {
                    pixels,
                    w,
                    h,
                    scale,
                    opacity: 1.,
                };
                state.paint_frame(&mut p, &base);
            };
            state.breath = 0.25;
            draw(&state, &mut frame);
            let peak = frame.clone();
            draw(&state, &mut frame);
            assert_eq!(frame, peak);
            state.breath = 0.75;
            draw(&state, &mut frame);
            let green = |v: u32| (v >> 8) & 255;
            for i in [w / 2, (h - 1) * w + w / 2, (h / 2) * w, (h / 2) * w + w - 1] {
                assert!(green(peak[i]) > green(frame[i]));
                assert!(green(frame[i]) > green(base[i]));
            }
            if w > 200 {
                assert_eq!(peak[(h / 2) * w + w / 2], base[0]);
                assert_ne!(peak[0], peak[w - 1]);
            }
        }
    }

    #[test]
    fn a_short_call_is_visible_and_a_long_call_survives_the_hold() {
        let mut c = Connection::new(Path::new("example.forge"));
        let start = c.frame;
        let at = |ms| start + Duration::from_millis(ms);
        let idle = Status {
            connected: true,
            last_call: Some(std::time::UNIX_EPOCH),
            ..Status::default()
        };
        c.observe(start, idle);
        c.advance(at(100));
        assert!(!c.glowing());
        let recent = Status {
            last_call: Some(std::time::SystemTime::now()),
            ..idle
        };
        c.observe(at(110), recent);
        for ms in (200..=1200).step_by(100) {
            c.advance(at(ms));
            assert!(c.jolting() || ms == 200);
        }
        for ms in (1300..=2300).step_by(100) {
            c.advance(at(ms));
        }
        assert!(c.connected() && !c.glowing());
        let busy = Status {
            busy: true,
            ..recent
        };
        c.observe(at(2400), busy);
        for ms in (2400..=5400).step_by(100) {
            c.advance(at(ms));
        }
        assert!(c.jolting());
        c.observe(at(5400), Status::default());
        for ms in (5500..=5900).step_by(100) {
            c.advance(at(ms));
        }
        assert!(!c.animating() && !c.glowing());
        c.observe(at(6000), recent);
        c.advance(at(6100));
        assert!(c.connected() && !c.glowing());
    }
}
