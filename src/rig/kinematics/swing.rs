//! Motion in layers: swings and pulses laid over a clip for a whole chain of
//! joints, each a little later than the one before, and for its other side.
use super::controls::euler;
use super::*;

/// What one command adds to one joint, by the time in the clip.
struct Layer {
    joint: usize,
    rotation: Vec3,
    offset: Vec3,
    /// Part of a cycle, or seconds for a pulse, this joint comes later.
    late: f64,
}

fn numbers(v: &str, key: &str) -> Res<Vec<f64>> {
    v.split(',')
        .map(|n| {
            n.parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && n.abs() <= 1e6)
                .ok_or_else(|| format!("expected numbers in {key}"))
        })
        .collect()
}
fn smooth(x: f64) -> f64 {
    let x = x.clamp(0., 1.);
    x * x * x * (x * (x * 6. - 15.) + 10.)
}

impl Rig {
    fn reach(&self) -> f32 {
        let far = self.joints.iter().map(|j| j.origin.abs().max_element());
        far.fold(1e-3, f32::max)
    }
    /// The joint across the middle plane, by where it stands.
    fn opposite(&self, joint: usize, axis: usize) -> Res<usize> {
        let mut want = self.joints[joint].origin;
        want[axis] = -want[axis];
        let size = self.reach();
        let mut others = (0..self.joints.len())
            .filter(|&i| i != joint && self.joints[i].origin.distance(want) < size * 0.01);
        others.next().ok_or_else(|| {
            format!(
                "no joint faces {} across the middle",
                self.joints[joint].name
            )
        })
    }
    /// `joints rotation [offset]`, then the options both verbs share.
    fn layers<'a>(
        &self,
        joints: &str,
        rotation: &str,
        rest: &[&'a str],
        lag: f64,
    ) -> Res<(Vec<Layer>, BTreeMap<&'a str, &'a str>)> {
        let (offset, rest) = match rest {
            [d, rest @ ..] if !d.contains('=') => (vec(d)?, rest),
            _ => (Vec3::ZERO, rest),
        };
        let rotation = vec(rotation)?;
        let mut seen = BTreeSet::new();
        let mut options: BTreeMap<&str, &str> = BTreeMap::new();
        for o in rest {
            let (k, v) = option(o, &mut seen, &[])?;
            options.insert(k, v);
        }
        let lag = match options.remove("lag") {
            Some(v) => numbers(v, "lag")?[0],
            None => lag,
        };
        let fade = match options.remove("grow") {
            Some(v) => numbers(v, "grow")?[0],
            None => 1.,
        };
        let mirror = options.remove("mirror");
        let mut out: Vec<Layer> = vec![];
        for (i, name) in joints.split(',').filter(|n| !n.is_empty()).enumerate() {
            let size = fade.powi(i as i32) as f32;
            out.push(Layer {
                joint: self.joint(name)?,
                rotation: rotation * size,
                offset: offset * size,
                late: lag * i as f64,
            });
        }
        if let Some(v) = mirror {
            let (axis, shift) = v.split_once(',').unwrap_or((v, "0"));
            let axis = ["x", "y", "z"]
                .iter()
                .position(|a| *a == axis)
                .ok_or("mirror=x|y|z or mirror=x,.5 for half a cycle later")?;
            let shift = numbers(shift, "mirror")?[0];
            let size = self.reach();
            for i in 0..out.len() {
                let l = &out[i];
                // The spine is its own other side.
                if self.joints[l.joint].origin[axis].abs() < size * 0.005 {
                    continue;
                }
                // A turn seen in a mirror keeps its sign around the axis only.
                let mut flip = Vec3::NEG_ONE;
                flip[axis] = 1.;
                let copy = Layer {
                    joint: self.opposite(l.joint, axis)?,
                    rotation: l.rotation * flip,
                    offset: l.offset * -flip,
                    late: l.late + shift,
                };
                if out.iter().all(|l| l.joint != copy.joint) {
                    out.push(copy);
                }
            }
        }
        if out.is_empty() {
            return Err("name at least one joint".into());
        }
        Ok((out, options))
    }
    /// Lay the layers over the clip, sampled finely enough for `shortest`.
    fn lay(
        &mut self,
        name: &str,
        layers: &[Layer],
        shortest: f64,
        amount: &dyn Fn(f64, f64) -> f64,
    ) -> Res<()> {
        let c = self.clip(name)?;
        let fps = (14. / shortest).ceil().clamp(12., 60.) as usize;
        let times = sample_times(c, fps, false)?;
        let mut done = vec![];
        for l in layers {
            let mut times = times.clone();
            times.extend(c.tracks.get(&l.joint).into_iter().flatten().map(|k| k.t));
            sort_dedup_times(&mut times);
            let keys: Vec<Key> = times
                .into_iter()
                .map(|t| {
                    let (q, d) = c.sample(l.joint, t);
                    let x = amount(t as f64, l.late) as f32;
                    Key {
                        t,
                        rot: (q * euler(l.rotation * x)).normalize(),
                        offset: d + l.offset * x,
                    }
                })
                .collect();
            done.push((l.joint, keys));
        }
        for (joint, keys) in done {
            self.write_track(name, joint, keys)?;
        }
        Ok(())
    }
    /// A steady swing. The down stroke may be quicker than the way back.
    pub(super) fn swing(&mut self, name: &str, joints: &str, turn: &str, rest: &[&str]) -> Res<()> {
        let (layers, mut o) = self.layers(joints, turn, rest, 0.1)?;
        let mut one = |key: &str, default: f64, lo: f64, hi: f64| -> Res<f64> {
            let Some(v) = o.remove(key) else {
                return Ok(default);
            };
            let v = numbers(v, key)?[0];
            if !(lo..=hi).contains(&v) {
                return Err(format!("{key}={lo}..{hi}"));
            }
            Ok(v)
        };
        let cycles = one("cycles", 1., 1., 1000.)?;
        let phase = one("phase", 0., -10., 10.)?;
        let stroke = one("stroke", 0.5, 0.1, 0.9)?;
        if let Some(k) = o.keys().next() {
            return Err(format!(
                "swing takes cycles phase lag grow mirror stroke, not {k:.32}"
            ));
        }
        if cycles.fract() != 0. {
            return Err("cycles is a whole number, so a loop closes".into());
        }
        let seconds = self.clip(name)?.seconds as f64;
        let period = seconds / cycles;
        self.lay(name, &layers, period, &|t, late| {
            let u = (t / period + phase - late).rem_euclid(1.);
            // From the top through zero to the bottom in `stroke` of a cycle.
            // Starting at zero keeps the rest pose at the start of the clip.
            let u = (u + stroke * 0.5).rem_euclid(1.);
            if u < stroke {
                -(std::f64::consts::PI * u / stroke).cos()
            } else {
                (std::f64::consts::PI * (u - stroke) / (1. - stroke)).cos()
            }
        })
    }
    /// Out and back at given moments: a blink, a glance, an ear flick, a hit.
    pub(super) fn pulse(&mut self, name: &str, joints: &str, turn: &str, rest: &[&str]) -> Res<()> {
        let (layers, mut o) = self.layers(joints, turn, rest, 0.)?;
        let at = numbers(o.remove("at").ok_or("pulse needs at=seconds,..")?, "at")?;
        let one = |v: Option<&str>, key: &str, default: f64| -> Res<f64> {
            let v = v.map_or(Ok(default), |v| Ok::<_, String>(numbers(v, key)?[0]))?;
            if !(0.0..=3600.).contains(&v) {
                return Err(format!("{key} is seconds"));
            }
            Ok(v)
        };
        let dur = one(o.remove("dur"), "dur", 0.2)?.max(0.02);
        let hold = one(o.remove("hold"), "hold", 0.)?;
        if let Some(k) = o.keys().next() {
            return Err(format!(
                "pulse takes at dur hold lag grow mirror, not {k:.32}"
            ));
        }
        let c = self.clip(name)?;
        let (seconds, round) = (c.seconds as f64, c.looping);
        if at.iter().any(|t| !(0.0..=seconds).contains(t)) {
            return Err(format!("at= lies in 0..{seconds} s"));
        }
        self.lay(name, &layers, dur, &|t, late| {
            let one = |start: f64| {
                let t = t - start;
                let half = dur * 0.5;
                smooth(t / half) - smooth((t - half - hold) / half)
            };
            at.iter()
                .map(|&a| {
                    let start = a + late;
                    // What runs over the end of a loop goes on at its start.
                    one(start) + if round { one(start - seconds) } else { 0. }
                })
                .sum::<f64>()
                .clamp(-1., 1.)
        })
    }
}
