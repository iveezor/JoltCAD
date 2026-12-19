//! Deterministic world-space FX sampling. No clocks, frame counters, mutable RNGs
//! or colors participate in the arc geometry. Exporters use the same samples.
use super::{Effect, Kind, Res, number};
use glam::{Mat3, Vec2, Vec3};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pulse {
    pub seed: u32,
    pub branches: u32,
    pub drift: f32,
    pub flicker: f32,
    pub impact: Option<f32>,
    pub period: f32,
    pub taper: f32,
}

impl Pulse {
    pub(crate) fn parse(args: &[&str]) -> Res<Self> {
        let [seed, opts @ ..] = args else {
            return Err(
                "expected fxpulse S seed [branches drift flicker impact period taper]".into(),
            );
        };
        if opts.len() > 6 {
            return Err("too many fxpulse arguments".into());
        }
        let seed = seed
            .parse()
            .map_err(|_| "expected unsigned 32-bit FX seed")?;
        let branches = opts
            .first()
            .unwrap_or(&"2")
            .parse::<u32>()
            .ok()
            .filter(|v| *v <= 6)
            .ok_or("branches must be 0..6")?;
        let period = number(opts.get(4).unwrap_or(&"0"), "period", 0., 600.)?;
        if period != 0. && period < 0.05 {
            return Err("period must be 0 or .05..600 seconds".into());
        }
        Ok(Self {
            seed,
            branches,
            drift: number(opts.get(1).unwrap_or(&".025"), "drift", 0., 10.)?,
            flicker: number(opts.get(2).unwrap_or(&".25"), "flicker", 0., 1.)?,
            impact: opts
                .get(3)
                .map(|v| number(v, "impact", 0., 600.))
                .transpose()?,
            period,
            taper: number(opts.get(5).unwrap_or(&"1"), "taper", 0.1, 8.)?,
        })
    }

    // Integer harmonics on a repeating timeline make both value and derivative
    // continuous at the seam. Compute phase in f64 even for long-running shots.
    fn phase(self, time: f32, hz: f32, stream: u32) -> f32 {
        self.harmonic(time, hz, noise(self.seed.wrapping_add(stream)))
    }

    fn harmonic(self, time: f32, hz: f32, seed: f32) -> f32 {
        let hz = if self.period > 0. {
            (hz * self.period).round().max(1.) as f64 / self.period as f64
        } else {
            hz as f64
        };
        let cycles = (time as f64 * hz).fract() as f32;
        (cycles + seed) * TAU
    }

    pub(crate) fn gain(self, time: f32) -> f32 {
        let flicker =
            0.50 + 0.32 * self.phase(time, 6., 0).sin() + 0.18 * self.phase(time, 11., 1).sin();
        let boost = self.impact.map_or(1., |at| {
            let mut dt = time as f64 - at as f64;
            if self.period > 0. {
                let period = self.period as f64;
                dt -= period * (dt / period).round();
            }
            let width = if self.period > 0. {
                (self.period * 0.16).min(0.12)
            } else {
                0.12
            };
            0.25 + 0.75 * (-(dt as f32 / width).powi(2)).exp()
        });
        (1. - self.flicker * flicker) * boost
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Glow {
    pub core: f32,
    pub spill: f32,
    pub bloom: f32,
    pub radius: f32,
    pub knee: f32,
    pub focus: f32,
    pub range: f32,
}
impl Glow {
    pub(crate) fn parse(args: &[&str]) -> Res<Self> {
        let [core, spill, bloom, opts @ ..] = args else {
            return Err("fxglow S core spill bloom [radius knee focus range]".into());
        };
        if opts.len() > 4 {
            return Err("too many fxglow arguments".into());
        }
        Ok(Self {
            core: number(core, "core", 0., 64.)?,
            spill: number(spill, "spill", 0., 10.)?,
            bloom: number(bloom, "bloom", 0., 4.)?,
            radius: number(opts.first().unwrap_or(&"8"), "radius", 1., 64.)?,
            knee: number(opts.get(1).unwrap_or(&".68"), "knee", 0.05, 0.99)?,
            focus: number(opts.get(2).unwrap_or(&"1"), "focus", 0., 1.)?,
            range: number(opts.get(3).unwrap_or(&"1.5"), "range", 0.01, 16.8)?,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Lens {
    pub ev: f32,
    pub bloom: bool,
}
impl Default for Lens {
    fn default() -> Self {
        Self {
            ev: 0.,
            bloom: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Style {
    pub axes: Mat3,
    pub attached: bool,
    // Retain the exact authored direction. Recovering it by inverting
    // the moving frame can change the sign of a zero component and flip
    // an orthonormal basis (and every fork) between adjacent frames.
    pub beam_span: Option<Vec3>,
    pub pulse: Option<Pulse>,
    pub glow: Option<Glow>,
}
impl Style {
    pub(crate) fn gain(&self, time: f32) -> f32 {
        self.pulse.map_or(1., |pulse| pulse.gain(time))
    }
    pub(crate) fn seed(&self, name: &str) -> u32 {
        self.pulse.map_or_else(
            || {
                name.bytes().fold(0x811c9dc5u32, |v, b| {
                    (v ^ u32::from(b)).wrapping_mul(0x01000193)
                })
            },
            |p| p.seed,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Knot {
    pub point: Vec3,
    pub width: f32,
    pub t: f32,
}

/// A phase and a pair of basis vectors describe the same continuous
/// movement in Rust and on the native client without per-frame data.
#[derive(Clone, Copy)]
pub(crate) struct Control {
    pub base: Vec3,
    pub t: f32,
    pub width: f32,
    /// Two phase offsets and the amplitude of the main stroke.
    pub drift: Vec3,
    /// Fork distance, static deflection and deflection amplitude.
    pub fork: Vec3,
    /// Initial angle, angle phase and deflection phase.
    pub phase: Vec3,
}
pub(crate) struct Stroke {
    pub side: Vec3,
    pub up: Vec3,
    pub branches: Vec<Vec<Control>>,
}

impl Control {
    fn sample(self, side: Vec3, up: Vec3, pulse: Option<Pulse>, time: f32, gain: f32) -> Knot {
        let mut point = self.base;
        if let Some(p) = pulse {
            let sin = |hz, phase| p.harmonic(time, hz, phase).sin();
            let mut u = self.drift.z * sin(2., self.drift.x);
            let mut v = self.drift.z * sin(2., self.drift.y);
            if self.fork.x > 0. {
                let phase = TAU * self.phase.x + 0.13 * sin(1.5, self.phase.y);
                let wiggle = self.fork.y + self.fork.z * sin(2.5, self.phase.z);
                let (s, c) = phase.sin_cos();
                u += self.fork.x * c - wiggle * s;
                v += self.fork.x * s + wiggle * c;
            }
            point += side * u + up * v;
        }
        Knot {
            point,
            width: self.width * gain,
            t: self.t,
        }
    }
}

/// Branch zero is the main stroke. Each fork shares its root's exact drift.
/// Work in anchor-local coordinates to keep the pattern stable in motion.
pub(crate) fn stroke(fx: &Effect, style: Style, steps: usize) -> Option<Stroke> {
    let Effect::Beam {
        from,
        to,
        width,
        end_width,
        bend,
        ..
    } = *fx
    else {
        return None;
    };
    let pulse = style.pulse;
    let steps = if pulse.is_some() {
        steps.clamp(16, 128)
    } else {
        steps.clamp(1, 128)
    };
    let local = style.beam_span.unwrap_or(to - from);
    let dir = local.normalize_or(Vec3::Z);
    let side_local = dir.any_orthonormal_vector();
    let side = style.axes * side_local;
    let up = style.axes * dir.cross(side_local);
    let lift = style.axes.z_axis * bend;
    let mut main = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let arc = 4. * t * (1. - t);
        let mut base = if i == 0 {
            from
        } else if i == steps {
            to
        } else {
            from.lerp(to, t) + lift * arc
        };
        let mut drift = Vec3::ZERO;
        if let Some(p) = pulse {
            let k = 17 + i as u32 * 2;
            let x = noise(p.seed.wrapping_add(k));
            let y = noise(p.seed.wrapping_add(k + 1));
            let distance = arc * p.drift;
            base += (side * (x * 1.3 - 0.65) + up * (y * 1.3 - 0.65)) * distance;
            drift = Vec3::new(x, y, distance * 0.35);
        }
        let frac = pulse.map_or(t, |p| t.powf(p.taper));
        main.push(Control {
            base,
            t,
            width: width + (end_width - width) * frac,
            drift,
            fork: Vec3::ZERO,
            phase: Vec3::ZERO,
        });
    }
    let mut branches = vec![main];
    if let Some(p) = pulse {
        for b in 0..p.branches {
            let k = 1000 + b * 32;
            let rnd = |i| noise(p.seed.wrapping_add(k + i));
            let start = 1 + (rnd(0) * (steps - 2) as f32) as usize;
            let root = branches[0][start];
            let distance = local.length() * (0.065 + 0.19 * rnd(3));
            let step = style.axes * dir * (rnd(4) * 0.6 + 0.2);
            let mut fork = Vec::with_capacity(6);
            for j in 0..=5 {
                let f = j as f32 / 5.;
                let stretch = distance * f;
                let wiggle = p.drift.min(distance) * 2. * f * (1. - f);
                fork.push(Control {
                    base: root.base + step * stretch,
                    drift: root.drift,
                    t: root.t + (1. - root.t) * f,
                    width: root.width * 0.58 * (1. - f).powf(p.taper),
                    fork: Vec3::new(stretch, (rnd(j + 7) - 0.5) * wiggle, 0.2 * wiggle),
                    phase: Vec3::new(rnd(1), rnd(2), rnd(j + 10)),
                });
            }
            branches.push(fork);
        }
    }
    Some(Stroke { side, up, branches })
}

pub(crate) fn paths(fx: &Effect, style: Style, time: f32, steps: usize) -> Vec<Vec<Knot>> {
    let Some(Stroke { side, up, branches }) = stroke(fx, style, steps) else {
        return Vec::new();
    };
    let gain = style.pulse.map_or(1., |p| 0.72 + 0.28 * p.gain(time));
    branches
        .into_iter()
        .map(|branch| {
            branch
                .into_iter()
                .map(|k| k.sample(side, up, style.pulse, time, gain))
                .collect()
        })
        .collect()
}

pub(crate) fn noise(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    ((x ^ (x >> 16)) >> 8) as f32 / 16_777_216.
}

pub(crate) struct Particle {
    pub position: Vec3,
    pub diameter: f32,
    pub age: f32,
    pub rotation: f32,
}

/// Iterate by birth index, keeping each retained particle stable under the
/// viewport overdraw budget. The GLB baker uses the same generator at stride 1.
pub(crate) fn particles(
    fx: &Effect,
    axes: Mat3,
    seed: u32,
    time: f32,
    stride: usize,
    mut emit: impl FnMut(Particle),
) {
    let Effect::Particles {
        position,
        kind,
        rate,
        lifetime,
        speed,
        size,
        ..
    } = *fx
    else {
        return;
    };
    let count = (rate * lifetime).ceil().min(2048.) as u32;
    let cone = match kind {
        Kind::Fire => 10_f32,
        Kind::Smoke => 15.,
        Kind::Sparks => 25.,
    }
    .to_radians();
    let ticks = (time as f64) * (rate as f64) + f64::from(noise(seed));
    let head = ticks.floor() as u64;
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
        let velocity = drift.extend(angle.cos()) * speed * (0.8 + 0.4 * noise(id.wrapping_add(2)));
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
        emit(Particle {
            position: position + axes * offset,
            diameter,
            age,
            rotation,
        });
    }
}

/// Schedule shared with export preflight. A delayed or transparent ring
/// should never be advertised as a visible snapshot.
pub(crate) fn wave_sample(fx: &Effect, time: f32) -> Option<(Vec3, f32, f32, f32)> {
    let Effect::Wave {
        position,
        radius,
        width,
        duration,
        delay,
        period,
        opacity,
        ..
    } = *fx
    else {
        return None;
    };
    let mut local = time as f64 - delay as f64;
    if local < 0. {
        return None;
    }
    if period > 0. {
        local %= period as f64;
    }
    let age = (local / duration as f64) as f32;
    if !(0.0..1.).contains(&age) {
        return None;
    }
    let remain = 1. - age;
    let alpha = opacity * (age / 0.045).min(1.) * remain * remain.sqrt();
    if alpha < 1. / 1024. {
        return None;
    }
    let radius = radius * (1. - remain * remain);
    let width = width * (1. - 0.65 * age);
    Some((position, radius, width, alpha))
}

/// Same centerline, width and envelope as the analytic horizontal ring.
pub(crate) fn ring(fx: &Effect, style: Style, time: f32) -> Option<(Vec<Knot>, f32)> {
    let (position, radius, width, alpha) = wave_sample(fx, time)?;
    let points = (0..=96)
        .map(|i| {
            let t = i as f32 / 96.;
            let offset = Vec2::from_angle(TAU * t).extend(0.) * radius;
            Knot {
                point: position + style.axes * offset,
                width,
                t,
            }
        })
        .collect();
    Some((points, alpha))
}
