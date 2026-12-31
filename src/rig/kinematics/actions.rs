use super::controls::euler;
use super::motion::rotation_vector;
use super::*;

fn factor(v: &str) -> Res<f32> {
    let f = number(v)?;
    if (0.0..=1.).contains(&f) {
        Ok(f)
    } else {
        Err("expected blend 0..1".into())
    }
}
fn tangents(s: &str) -> Res<(DVec3, DVec3)> {
    let (ang, linear) = s
        .split_once('/')
        .ok_or("expected angularX,Y,Z/linearX,Y,Z tangent")?;
    Ok((
        vec(ang)?.as_dvec3().map(f64::to_radians),
        vec(linear)?.as_dvec3(),
    ))
}
impl Rig {
    pub(super) fn event_query(&self, name: &str) -> Res<String> {
        self.clip(name)?;
        let mut result = vec![];
        for (id, t) in self.kin.events.get(name).into_iter().flatten() {
            result.push(format!("{id} t={t}"));
        }
        Ok(if result.is_empty() {
            "(empty)".into()
        } else {
            result.join("\n")
        })
    }
    pub(in crate::rig) fn fresh(&self, new: &str) -> Res<()> {
        identifier(new)?;
        if self.clips.len() >= 128 || self.clips.contains_key(new) {
            return Err("use a fresh clip name and a free clip slot".into());
        }
        Ok(())
    }
    pub(in crate::rig) fn reduce_protected(
        &mut self,
        name: &str,
        new: &str,
        args: &[&str],
    ) -> Res<()> {
        if !self.kin.events.contains_key(name) && !self.kin.wheels.contains_key(name) {
            return self.reduce_with_events(name, new, args, &[]);
        }
        let events = self.kin.events.get(name).cloned().unwrap_or_default();
        let mut times: Vec<_> = events.values().copied().collect();
        sort_dedup_times(&mut times);
        let mut trial = self.clone();
        trial.reduce_with_events(name, new, args, &times)?;
        if !events.is_empty() {
            Arc::make_mut(&mut trial.kin)
                .events
                .insert(new.to_owned(), events);
        }
        if let Some(wheels) = self.kin.wheels.get(name).cloned() {
            self.wheel_check(name, None)?;
            let mut protect = BTreeSet::new();
            for &j in wheels.keys() {
                protect.extend(self.ancestors(j));
            }
            for j in protect {
                if let Some(track) = self.clip(name)?.tracks.get(&j) {
                    trial.write_track(new, j, track.clone())?;
                }
            }
            Arc::make_mut(&mut trial.kin)
                .wheels
                .insert(new.to_owned(), wheels);
        }
        *self = trial;
        Ok(())
    }
    pub(super) fn action_edit(&mut self, f: &[&str]) -> Res<bool> {
        match f {
            ["marker", name, id, t] => {
                identifier(id)?;
                let t = number(t)?;
                check_times(&[t], self.duration(name)?)?;
                let events = Arc::make_mut(&mut self.kin)
                    .events
                    .entry(name.to_string())
                    .or_default();
                if events.len() >= 256 && !events.contains_key(*id) {
                    return Err("maximum 256 markers per clip".into());
                }
                events.insert(id.to_string(), t);
            }
            ["unmarker", name, id] => {
                if Arc::make_mut(&mut self.kin)
                    .events
                    .get_mut(*name)
                    .and_then(|m| m.remove(*id))
                    .is_none()
                {
                    return Err("no such marker".into());
                }
            }
            ["posekeep", id, name, t, select @ ..] => {
                identifier(id)?;
                let c = self.clip(name)?;
                let t = number(t)?;
                check_times(&[t], c.seconds)?;
                if self.kin.poses.len() >= 128 && !self.kin.poses.contains_key(*id) {
                    return Err("maximum 128 poses".into());
                }
                let mut pose = BTreeMap::new();
                let joints = if select.is_empty() {
                    (0..self.joints.len()).collect()
                } else {
                    select
                        .iter()
                        .map(|s| self.joint(s))
                        .collect::<Res<Vec<_>>>()?
                };
                for j in joints {
                    pose.insert(j, c.sample(j, t));
                }
                Arc::make_mut(&mut self.kin)
                    .poses
                    .insert(id.to_string(), Arc::new(pose));
            }
            ["poseapply", id, name, t, args @ ..] if args.len() <= 1 => {
                if self.kin.wheels.contains_key(*name) {
                    return Err("apply poses before baking wheels".into());
                }
                let pose = self.kin.poses.get(*id).ok_or("unknown pose")?.clone();
                let t = canon_zero(number(t)?);
                check_times(&[t], self.duration(name)?)?;
                let u = factor(args.first().copied().unwrap_or("1"))?;
                let mut trial = self.clone();
                for (&j, &(rot, offset)) in pose.iter() {
                    let c = trial.clip(name)?;
                    let (a, b) = c.sample(j, t);
                    let k = Key {
                        t,
                        rot: a.slerp(rot, u).normalize(),
                        offset: b.lerp(offset, u),
                    };
                    let mut track = c.tracks.get(&j).cloned().unwrap_or_default();
                    let i = track.partition_point(|v| v.t < t);
                    if track.get(i).is_some_and(|x| x.t == t) {
                        track[i] = k
                    } else {
                        track.insert(i, k)
                    }
                    trial.write_track(name, j, track)?;
                }
                *self = trial;
            }
            ["curvekey", name, joint, a, b, kind, args @ ..] => {
                let a = canon_zero(number(a)?);
                let b = canon_zero(number(b)?);
                let c = self.clip(name)?;
                check_times(&[a, b], c.seconds)?;
                let i = self.joint(joint)?;
                let (r0, d0) = c.sample(i, a);
                let (r1, d1) = c.sample(i, b);
                let r0 = r0.as_dquat().normalize();
                let d0 = d0.as_dvec3();
                let delta = rotation_vector(r1.as_dquat().normalize() * r0.conjugate());
                let offset = d1.as_dvec3() - d0;
                let dt = b as f64 - a as f64;
                let zero = (DVec3::ZERO, DVec3::ZERO);
                let linear = (delta / dt, offset / dt);
                let (m, n, rate) = match (*kind, args) {
                    ("ease", x) if x.len() <= 1 => (zero, zero, parse_fps(x.first())?),
                    ("in", x) if x.len() <= 1 => (zero, linear, parse_fps(x.first())?),
                    ("out", x) if x.len() <= 1 => (linear, zero, parse_fps(x.first())?),
                    ("hermite", [p, q, rest @ ..]) if rest.len() <= 1 => {
                        (tangents(p)?, tangents(q)?, parse_fps(rest.first())?)
                    }
                    _ => {
                        return Err(
                            "curvekey requires ease, in, out or hermite with two tangents".into(),
                        );
                    }
                };
                let mut keys = c
                    .tracks
                    .get(&i)
                    .ok_or("curvekey needs an existing track")?
                    .clone();
                keys.retain(|k| k.t < a || k.t > b);
                let steps = ((dt * rate as f64).ceil() as usize).max(4);
                if keys.len() + steps + 1 > MAX_KEYS {
                    return Err("curve exceeds 65536 keys".into());
                }
                let mut curve = Vec::with_capacity(steps + 1);
                for k in 0..=steps {
                    let u = k as f64 / steps as f64;
                    let v = 1. - u;
                    let ease = smoothstep(u);
                    let position = d0 + offset * ease + dt * (m.1 * u * v * v - n.1 * u * u * v);
                    let omega = delta * ease + dt * (m.0 * u * v * v - n.0 * u * u * v);
                    let t = if k == 0 {
                        a
                    } else if k == steps {
                        b
                    } else {
                        (a as f64 + dt * u) as f32
                    };
                    let rot = (DQuat::from_scaled_axis(omega) * r0).as_quat().normalize();
                    curve.push(Key {
                        t,
                        rot,
                        offset: position.as_vec3(),
                    });
                }
                dedup_keys(&mut curve);
                keys.extend(curve);
                keys.sort_by(|a, b| a.t.total_cmp(&b.t));
                self.write_track(name, i, keys)?;
            }
            ["retime", name, new, a, b, mult, opts @ ..] => {
                self.retime(
                    name,
                    new,
                    number(a)?,
                    number(b)?,
                    positive(mult)? as f32,
                    opts,
                )?;
            }
            ["actionlayer", base, layer, new, kind, blend, opts @ ..] => {
                self.layer(base, layer, new, kind, factor(blend)?, opts)?;
            }
            ["swing", name, joints, turn, rest @ ..] => self.swing(name, joints, turn, rest)?,
            ["pulse", name, joints, turn, rest @ ..] => self.pulse(name, joints, turn, rest)?,
            ["breathe", name, joint, cycles, rotation, offset, args @ ..] if args.len() <= 1 => {
                let j = self.joint(joint)?;
                let turns = count(cycles, 1, 1000)?;
                let amplitude = vec(rotation)?;
                let p = vec(offset)?;
                let c = self.clip(name)?;
                let rate = parse_fps(args.first())?;
                if (turns * 8) as f64 > c.seconds as f64 * rate as f64 {
                    return Err("use at least 8 samples per breath".into());
                }
                let times = sample_times(c, rate, true)?;
                let keys = times
                    .into_iter()
                    .map(|t| {
                        let (q, d) = c.sample(j, t);
                        let x = if t == c.seconds {
                            0.
                        } else {
                            (std::f64::consts::TAU * t as f64 * turns as f64 / c.seconds as f64)
                                .sin() as f32
                        };
                        Key {
                            t,
                            rot: (q * euler(amplitude * x)).normalize(),
                            offset: d + p * x,
                        }
                    })
                    .collect();
                self.write_track(name, j, keys)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    fn retime(
        &mut self,
        name: &str,
        new: &str,
        a: f32,
        b: f32,
        factor: f32,
        opts: &[&str],
    ) -> Res<()> {
        self.fresh(new)?;
        if self.kin.wheels.contains_key(name) {
            return Err("retime the vehicle motion before baking wheels".into());
        }
        let c = self.clip(name)?;
        check_times(&[a, b], c.seconds)?;
        let (mut arc, mut rate) = (None, 60);
        let mut seen = BTreeSet::new();
        for arg in opts {
            match option(arg, &mut seen, &[])? {
                ("arc", v) => arc = Some(self.joint(v)?),
                ("fps", v) => rate = count(v, 1, 240)?,
                _ => return Err("unknown retime option".into()),
            }
        }
        let (a64, b64) = (a as f64, b as f64);
        let dt = (b64 - a64) * factor as f64;
        let seconds = (a64 + dt + (c.seconds as f64 - b64)) as f32;
        if !(0.001..=3600.).contains(&seconds) || (a64 + dt) as f32 <= a {
            return Err("retimed duration out of range".into());
        }
        let mut samples = vec![a, b];
        let mut events = self.kin.events.get(name).cloned().unwrap_or_default();
        if arc.is_some() {
            samples.extend(
                sample_times(c, rate, true)?
                    .into_iter()
                    .filter(|&t| t > a && t < b),
            );
            samples.extend(events.values().copied().filter(|&t| t > a && t < b));
            sort_dedup_times(&mut samples);
        }
        if samples.len() > self.budget()? || samples.len() * c.tracks.len() > MAX_KEYS {
            return Err("retime exceeds sample budget".into());
        }
        let mut distance = vec![0f64; samples.len()];
        if let Some(j) = arc {
            let mut prev = None;
            for (i, &t) in samples.iter().enumerate() {
                let p = self.frame_of(c, j, t.into(), false).p;
                if let Some(last) = prev {
                    distance[i] = distance[i - 1] + p.distance(last);
                }
                prev = Some(p);
            }
            if *distance.last().unwrap() < 1e-9 {
                return Err("arc-length retime needs a moving joint".into());
            }
        }
        let total_dist = *distance.last().unwrap();
        let map = |t: f32| -> f32 {
            if t <= a {
                return canon_zero(t);
            }
            if t >= b {
                return if t == c.seconds {
                    seconds
                } else {
                    ((a64 + dt + (t as f64 - b64)) as f32).clamp(0., seconds)
                };
            }
            let u = (t as f64 - a64) / (b64 - a64);
            let mapped = if arc.is_none() {
                a64 + dt * u
            } else {
                let k = samples.partition_point(|&x| x < t);
                // Preserve stationary contacts with a small monotone time term.
                let fraction = distance[k] / total_dist;
                a64 + dt * (0.999 * fraction + 0.001 * u)
            };
            canon_zero((mapped as f32).clamp(0., seconds))
        };
        let mut trial = self.clone();
        trial.clips.insert(
            new.to_owned(),
            Arc::new(Clip {
                seconds,
                looping: c.looping,
                tracks: BTreeMap::new(),
            }),
        );
        for (&j, track) in &c.tracks {
            let mut ts = samples.clone();
            ts.extend(track.iter().map(|k| k.t));
            sort_dedup_times(&mut ts);
            let mut keys: Vec<_> = ts
                .into_iter()
                .map(|t| {
                    let (rot, offset) = c.sample(j, t);
                    Key {
                        t: map(t),
                        rot,
                        offset,
                    }
                })
                .collect();
            keys.sort_by(|x, y| x.t.total_cmp(&y.t));
            dedup_keys(&mut keys);
            trial.write_track(new, j, keys)?;
        }
        if !events.is_empty() {
            for t in events.values_mut() {
                *t = map(*t);
            }
            Arc::make_mut(&mut trial.kin)
                .events
                .insert(new.to_owned(), events);
        }
        *self = trial;
        Ok(())
    }
    fn layer(
        &mut self,
        base: &str,
        layer: &str,
        new: &str,
        kind: &str,
        blend: f32,
        opts: &[&str],
    ) -> Res<()> {
        self.fresh(new)?;
        let a = self.clip(base)?;
        let b = self.clip(layer)?;
        if !matches!(kind, "add" | "mix") || a.seconds != b.seconds || a.looping != b.looping {
            return Err("layer add|mix requires matching durations and repeat mode".into());
        }
        if self.kin.wheels.contains_key(base) || self.kin.wheels.contains_key(layer) {
            return Err("layer actions before wheel baking".into());
        }
        let mut seen = BTreeSet::new();
        let mut filter = BTreeSet::new();
        let mut rate = 60;
        for arg in opts {
            match option(arg, &mut seen, &[])? {
                ("fps", v) => rate = count(v, 1, 240)?,
                ("joints", v) => {
                    for s in v.split(',') {
                        filter.insert(self.joint(s)?);
                    }
                }
                _ => return Err("unknown action layer setting".into()),
            }
        }
        let mut times = sample_times(a, rate, true)?;
        times.extend(b.tracks.values().flatten().map(|k| k.t));
        sort_dedup_times(&mut times);
        let mut trial = self.clone();
        trial
            .clips
            .insert(new.to_string(), self.clips[base].clone());
        let mut any = false;
        for &i in b.tracks.keys() {
            if !filter.is_empty() && !filter.contains(&i) {
                continue;
            }
            any = true;
            let keys = times
                .iter()
                .map(|&t| {
                    let (q, p) = a.sample(i, t);
                    let (r, d) = b.sample(i, t);
                    let (rot, offset) = if kind == "add" {
                        (q * Quat::IDENTITY.slerp(r, blend), p + d * blend)
                    } else {
                        (q.slerp(r, blend), p.lerp(d, blend))
                    };
                    Key {
                        t,
                        rot: rot.normalize(),
                        offset,
                    }
                })
                .collect();
            trial.write_track(new, i, keys)?;
        }
        if !any {
            return Err("no tracks in selected layer".into());
        }
        let mut events = self.kin.events.get(base).cloned().unwrap_or_default();
        for (id, &t) in self.kin.events.get(layer).into_iter().flatten() {
            if events.insert(id.clone(), t).is_some_and(|x| x != t) {
                return Err(format!("marker conflict {id}"));
            }
        }
        if events.len() > 256 {
            return Err("too many markers".into());
        }
        if !events.is_empty() {
            Arc::make_mut(&mut trial.kin)
                .events
                .insert(new.to_owned(), events);
        }
        *self = trial;
        Ok(())
    }
}
