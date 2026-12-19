//! Integrate hub speed projected on the rolling direction. Do not interpolate
//! a turn counter as a quaternion, or pose at the wrapped time at clip end.
use super::motion::rotation_vector;
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Wheel {
    radius: f64,
    extent: f64,
    error: f64,
    axis: DVec3,
    slip: f64,
    phase: f64,
    lifts: Vec<[f32; 2]>,
    drive: Vec<(f32, f32, f64)>,
}

struct Bake<'a> {
    rig: &'a Rig,
    clip: &'a Clip,
    j: usize,
    spec: &'a Wheel,
    keys: Vec<Key>,
    angle: f64,
    distance: f64,
    max_step: f64,
    error: f64,
    remaining: usize,
}

impl Wheel {
    fn parse(radius: &str, opts: &[&str], seconds: f32) -> Res<Self> {
        let radius = positive(radius)?;
        let mut spec = Self {
            radius,
            extent: radius,
            error: 0.0001,
            axis: DVec3::X,
            slip: 0.,
            phase: 0.,
            lifts: vec![],
            drive: vec![],
        };
        let mut seen = BTreeSet::new();
        if opts.len() > 256 {
            return Err("wheel accepts at most 256 settings".into());
        }
        for opt in opts {
            match option(opt, &mut seen, &["lift", "drive"])? {
                ("error", v) => spec.error = positive(v)? / 1000.,
                ("extent", v) => spec.extent = positive(v)?,
                ("axis", v) => spec.axis = axis(v)?.as_dvec3().normalize(),
                ("slip", v) => spec.slip = real(v)?,
                ("phase", v) => spec.phase = real(v)?.to_radians(),
                ("lift", v) => {
                    let (a, b) = v.split_once(',').ok_or("expected lift=t0,t1")?;
                    let times = [number(a)?, number(b)?];
                    check_times(&times, seconds)?;
                    spec.lifts.push(times);
                }
                ("drive", v) => {
                    let [a, b, deg] = vec(v)?.to_array();
                    check_times(&[a, b], seconds)?;
                    spec.drive.push((a, b, (deg as f64).to_radians()));
                }
                _ => return Err("unknown wheel option".into()),
            }
        }
        if radius < 1e-6
            || spec.extent < radius
            || !(-1.0..=100.).contains(&spec.slip)
            || spec.error < spec.extent * 2e-6
        {
            return Err("wheel radius >=1e-6, extent >= radius, slip -1..100 and attainable positive error in mm required".into());
        }
        Ok(spec)
    }
}

impl Bake<'_> {
    fn speed(&mut self, t: f64, left: bool) -> Res<(f64, f64)> {
        spend(&mut self.remaining, 1)?;
        let (parent, hub) = self.rig.frame_and_parent(self.clip, self.j, t, left);
        let axis = parent.r * self.rig.rest_rotation(self.j).as_dquat() * self.spec.axis;
        let along = axis.cross(DVec3::Z);
        if along.length_squared() < 1e-10 {
            return Err("wheel axle is vertical, rolling direction undefined".into());
        }
        Ok((
            hub.v.dot(along.normalize()),
            parent.w.length() / along.length(),
        ))
    }
    fn push(&mut self, t: f32) -> Res<()> {
        if self.keys.len() >= MAX_KEYS || !self.angle.is_finite() {
            return Err("wheel exceeds 65536 keys, reduce travel or relax tolerance".into());
        }
        self.keys.push(Key {
            t,
            rot: DQuat::from_axis_angle(self.spec.axis, self.angle)
                .as_quat()
                .normalize(),
            offset: Vec3::ZERO,
        });
        Ok(())
    }
    fn integrate(&mut self, a: f32, b: f32, depth: u8) -> Res<()> {
        let (t0, t1) = (a as f64, b as f64);
        let dt = t1 - t0;
        let mid = (t0 + t1) * 0.5;
        let mut speed = [0.; 5];
        let mut turn: f64 = 0.;
        for (i, s) in speed.iter_mut().enumerate() {
            let (v, w) = self.speed(t0 + dt * i as f64 / 4., i == 4)?;
            *s = v;
            turn = turn.max(w * dt);
        }
        let [u, v, w, x, y] = speed;
        let first = dt * (u + 4. * v + w) / 12.;
        let second = dt * (w + 4. * x + y) / 12.;
        let d = first + second;
        let spec = self.spec;
        let lifted = spec
            .lifts
            .iter()
            .any(|&[s, e]| (s as f64) <= mid && mid < (e as f64));
        let scale = if lifted {
            0.
        } else {
            (1. + spec.slip) / spec.radius
        };
        let free = spec
            .drive
            .iter()
            .filter(|(s, e, _)| (*s as f64) <= mid && mid < (*e as f64))
            .map(|(s, e, r)| dt * r / (*e as f64 - *s as f64))
            .sum::<f64>();
        let angle = d * scale + free;
        // The range of sampled speeds bounds interior timing error on each
        // short arc. Double-Simpson also checks the accumulated integral.
        let deviation = speed
            .iter()
            .map(|v| (v * dt - d).abs())
            .fold(0f64, f64::max)
            * scale;
        let integral = (d - dt * (u + 4. * w + y) / 6.).abs() * scale;
        let nlerp = angle.abs().powi(3) / 100.;
        let error = (deviation + nlerp) * spec.extent;
        if turn > 0.2
            || angle.abs() > 0.22
            || error > spec.error * 0.35
            || integral * spec.extent > spec.error * 0.05 * dt / self.clip.seconds as f64
        {
            let m = mid as f32;
            if depth >= 28 || m <= a || m >= b {
                return Err("wheel time precision exhausted, shorten clip or relax error".into());
            }
            self.integrate(a, m, depth + 1)?;
            return self.integrate(m, b, depth + 1);
        }
        self.distance += d;
        self.angle += angle;
        self.max_step = self.max_step.max(angle.abs());
        self.error = self.error.max(error);
        self.push(b)
    }
}

impl Rig {
    fn bake_wheel<'a>(&'a self, name: &str, j: usize, spec: &'a Wheel) -> Res<Bake<'a>> {
        let clip = self.clip(name)?;
        if self.joints[j].parent.is_none() || self.joints[j].control {
            return Err("wheel needs a deform spindle under a hub or vehicle parent".into());
        }
        if clip
            .tracks
            .get(&j)
            .is_some_and(|keys| keys.iter().any(|k| k.offset != Vec3::ZERO))
        {
            return Err("animate suspension and steering on the spindle parent".into());
        }
        let mut times = vec![0., clip.seconds];
        for i in self.ancestors(self.joints[j].parent.unwrap()) {
            if let Some(keys) = clip.tracks.get(&i) {
                if times.len() + keys.len() > MAX_KEYS {
                    return Err("wheel source exceeds key budget".into());
                }
                times.extend(keys.iter().map(|k| k.t));
            }
        }
        for &(a, b, _) in &spec.drive {
            check_times(&[a, b], clip.seconds)?;
            times.extend([a, b]);
        }
        for span in &spec.lifts {
            check_times(span, clip.seconds)?;
            times.extend(span);
        }
        sort_dedup_times(&mut times);
        let mut bake = Bake {
            rig: self,
            clip,
            j,
            spec,
            keys: vec![],
            angle: spec.phase,
            distance: 0.,
            max_step: 0.,
            error: 0.,
            remaining: self.budget()?,
        };
        bake.push(0.)?;
        for pair in times.windows(2) {
            bake.integrate(pair[0], pair[1], 0)?;
        }
        Ok(bake)
    }
    pub(super) fn wheel(
        &mut self,
        name: &str,
        joint: &str,
        radius: &str,
        opts: &[&str],
    ) -> Res<()> {
        let j = self.deform_joint(joint)?;
        let clip = self.clip(name)?;
        if clip.tracks.contains_key(&j)
            && !self
                .kin
                .wheels
                .get(name)
                .is_some_and(|m| m.contains_key(&j))
        {
            return Err("wheel requires an unkeyed spindle or an existing wheel bake".into());
        }
        let spec = Wheel::parse(radius, opts, clip.seconds)?;
        let bake = self.bake_wheel(name, j, &spec)?;
        self.write_track(name, j, bake.keys)?;
        Arc::make_mut(&mut self.kin)
            .wheels
            .entry(name.to_owned())
            .or_default()
            .insert(j, spec);
        Ok(())
    }
    pub(in crate::rig) fn wheel_check(&self, name: &str, filter: Option<&str>) -> Res<String> {
        let c = self.clip(name)?;
        let wheels = self.kin.wheels.get(name).ok_or("no wheel bake on clip")?;
        let mut lines = vec![];
        for (&j, spec) in wheels {
            let id = &self.joints[j].name;
            if filter.is_some_and(|k| k != id) {
                continue;
            }
            let bake = self.bake_wheel(name, j, spec)?;
            if c.tracks.get(&j).is_none_or(|x| {
                x.len() != bake.keys.len()
                    || x.iter()
                        .zip(&bake.keys)
                        .any(|(a, b)| a.t != b.t || a.rot != b.rot || a.offset != b.offset)
            }) {
                return Err(format!(
                    "stale wheel {name} {id}, rebake after changing motion"
                ));
            }
            lines.push(format!("wheel={id} distance_m={:.9} turns={:.9} keys={} step_deg={:.6} spin_bound_mm={:.6} target_mm={:.6}",
                bake.distance,(bake.angle-spec.phase)/std::f64::consts::TAU,bake.keys.len(),
                bake.max_step.to_degrees(),bake.error*1000.,spec.error*1000.));
        }
        if lines.is_empty() {
            return Err("unknown wheel on clip".into());
        }
        Ok(lines.join("\n"))
    }
    // glTF uses SLERP, while component curves in some importers normalize a
    // linear quaternion interpolation. Bound that second error on steering,
    // suspension and vehicle rotations without changing authored keys.
    pub(in crate::rig) fn wheel_export(&self, names: &[String]) -> Res<Option<Rig>> {
        if self.kin.wheels.is_empty() {
            return Ok(None);
        }
        let mut copy = None;
        for name in names {
            let Some(wheels) = self.kin.wheels.get(name) else {
                continue;
            };
            self.wheel_check(name, None)?;
            let clip = self.clip(name)?;
            let mut steps = BTreeMap::<usize, f64>::new();
            for (&j, spec) in wheels {
                let mut radius = spec.extent;
                let depth = self.joints[j].parent.map_or(0, |p| {
                    self.ancestors(p)
                        .filter(|i| clip.tracks.contains_key(i))
                        .count()
                });
                let mut p = j;
                while let Some(i) = self.joints[p].parent {
                    radius += self.delta(p).length() as f64;
                    if let Some(track) = clip.tracks.get(&p) {
                        radius += track
                            .iter()
                            .map(|k| k.offset.length() as f64)
                            .fold(0f64, f64::max);
                    }
                    let cap = (30. * spec.error / (radius * depth.max(1) as f64))
                        .cbrt()
                        .min(0.2);
                    let step = steps.entry(i).or_insert(cap);
                    *step = step.min(cap);
                    p = i;
                }
            }
            for (i, cap) in steps {
                let Some(track) = clip.tracks.get(&i) else {
                    continue;
                };
                let mut refined = vec![];
                let (start, end) = clip.endpoints(track);
                let mut a = start;
                for &b in track.iter().chain(std::iter::once(&end)) {
                    if b.t > a.t {
                        let rv = rotation_vector(
                            b.rot.as_dquat().normalize() * a.rot.as_dquat().normalize().conjugate(),
                        );
                        let count = (rv.length() / cap).ceil().max(1.) as usize;
                        if count > MAX_KEYS - refined.len() {
                            return Err("wheel parent interpolation exceeds key budget".into());
                        }
                        let (a64, dt64) = (a.t as f64, b.t as f64 - a.t as f64);
                        for k in 0..count {
                            let t = if k == 0 {
                                canon_zero(a.t)
                            } else {
                                canon_zero((a64 + dt64 * (k as f64 / count as f64)) as f32)
                            };
                            if t >= b.t || refined.last().is_some_and(|prev: &Key| prev.t >= t) {
                                continue;
                            }
                            let (rot, offset) = clip.sample(i, t);
                            refined.push(Key { t, rot, offset });
                        }
                    }
                    a = b;
                }
                if refined.last().is_none_or(|prev| prev.t < end.t) {
                    refined.push(end);
                }
                if refined.len()
                    > track.len()
                        + usize::from(track[0].t > 0.)
                        + usize::from(track.last().unwrap().t < clip.seconds)
                {
                    copy.get_or_insert_with(|| self.clone())
                        .write_track(name, i, refined)?;
                }
            }
        }
        Ok(copy)
    }
}
