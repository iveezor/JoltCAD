//! Offline fixed-step spring integration. Collision presses the sampled point
//! out of named spherical controls and the floor before converting to local keys.
use super::motion::{Frame, rotation_vector};
use super::solve::arc;
use super::*;

struct Step {
    t: f32,
    parent: Frame,
    pivot: Frame,
    point: DVec3,
    obstacles: Vec<(DVec3, f64)>,
}

impl Rig {
    pub(super) fn secondary(
        &mut self,
        name: &str,
        bone: &str,
        hz: &str,
        damping: &str,
        opts: &[&str],
    ) -> Res<()> {
        let c = self.clip(name)?;
        let j = self.joint(bone)?;
        let parent = self.joints[j]
            .parent
            .ok_or("secondary motion needs a parent")?;
        let hz = positive(hz)?;
        let damping = positive(damping)?;
        let mut seen = BTreeSet::new();
        let (mut rate, mut preroll, mut seed) = (120, 8, 0u32);
        let (mut floor, mut limit, mut noise, mut radius, mut tolerance) =
            (f64::NEG_INFINITY, f64::INFINITY, 0., 0., 0.00001);
        let mut obstacles = vec![];
        let mut tip = None;
        for arg in opts {
            match option(arg, &mut seen, &["sphere"])? {
                ("fps", v) => rate = count(v, 8, 240)?,
                ("preroll", v) => preroll = count(v, 0, 128)?,
                ("seed", v) => seed = v.parse::<u32>().map_err(|_| "expected unsigned seed")?,
                ("noise", v) => noise = real(v)?,
                ("floor", v) => floor = real(v)?,
                ("radius", v) => radius = real(v)?,
                ("max", v) => limit = positive(v)?,
                ("tolerance", v) => tolerance = positive(v)? / 1000.,
                ("tip", v) => tip = Some(self.joint(v)?),
                ("sphere", v) => {
                    let (id, r) = v.split_once(',').ok_or("expected sphere=joint,radius")?;
                    let i = self.joint(id)?;
                    if self.descendants(j).contains(&i) || obstacles.len() >= 16 {
                        return Err("use up to 16 independent collision controls".into());
                    }
                    obstacles.push((i, positive(r)?));
                }
                _ => return Err("unknown secondary option".into()),
            }
        }
        if let Some(child) = tip
            && self.joints[child].parent != Some(j)
        {
            return Err("tip must be an immediate child of the driven joint".into());
        }
        if hz > rate as f64 / 4. || damping > 20. || noise < 0. || radius < 0. {
            return Err("use at least four steps per spring cycle, damping in (0,20], and nonnegative noise and radius".into());
        }
        if !c.looping {
            preroll = 0
        }
        let steps = (c.seconds as f64 * rate as f64).ceil() as usize;
        if steps < 4
            || steps + 1 > MAX_KEYS
            || steps + 1 > self.budget()?
            || (steps + 1) * (preroll + 1) * (obstacles.len() + 1) > 4_000_000
        {
            return Err("secondary needs 4..65535 steps within simulation budget".into());
        }
        let mut states = vec![];
        for k in 0..=steps {
            let t = (c.seconds as f64 * k as f64 / steps as f64) as f32;
            let frame = self.frames(c, t.into(), k == steps);
            states.push(Step {
                t,
                parent: frame[parent],
                pivot: frame[j],
                point: frame[tip.unwrap_or(j)].p,
                obstacles: obstacles
                    .iter()
                    .map(|&(i, r)| (frame[i].p, r + radius))
                    .collect(),
            });
        }
        let travel = c.sample(0, c.seconds).1.as_dvec3() - c.sample(0, 0.).1.as_dvec3();
        if c.looping && (states[steps].point - states[0].point - travel).length() > tolerance {
            return Err("secondary needs a closed driving pose apart from root travel".into());
        }
        let phase =
            (seed.wrapping_mul(2654435761) as f64 / u32::MAX as f64) * std::f64::consts::TAU;
        let dt = c.seconds as f64 / steps as f64;
        let omega = std::f64::consts::TAU * hz;
        let k = omega * omega;
        let drag = 2. * damping * omega;
        let mut p = states[0].point;
        let mut v = if c.looping {
            travel / c.seconds as f64
        } else {
            DVec3::ZERO
        };
        let mut keys = vec![];
        let mut contacts = 0;
        let mut residual = 0.;
        for pass in 0..=preroll {
            crate::operation::checkpoint()?;
            let (start_p, start_v) = (p, v);
            for (i, state) in states.iter().enumerate() {
                let target = state.point;
                if i > 0 {
                    let t = i as f64 / steps as f64 * std::f64::consts::TAU;
                    let jitter = noise
                        * DVec3::new(
                            (3. * t + phase).sin(),
                            (5. * t - phase).sin(),
                            (2. * t + phase).cos(),
                        );
                    // Backward Euler is stable even on stiff, overdamped controls.
                    v = (v + dt * k * (target + jitter - p)) / (1. + dt * drag + dt * dt * k);
                    p += dt * v;
                }
                let before = p;
                let length = (target - state.pivot.p).length();
                if tip.is_some() && length < 1e-8 {
                    return Err("secondary needs a nonzero tip length".into());
                }
                for _ in 0..12 {
                    let last = p;
                    if tip.is_some() {
                        p = state.pivot.p
                            + (p - state.pivot.p).normalize_or((target - state.pivot.p) / length)
                                * length;
                    }
                    if (p - target).length() > limit {
                        p = target + (p - target).normalize() * limit;
                    }
                    p.z = p.z.max(floor + radius);
                    for &(center, r) in &state.obstacles {
                        if p.distance(center) < r {
                            p = center + (p - center).normalize_or(DVec3::Z) * r;
                        }
                    }
                    if p.distance_squared(last) < 1e-20 {
                        break;
                    }
                }
                if !p.is_finite()
                    || p.distance(target) > limit + tolerance
                    || p.z < floor + radius - tolerance
                    || state
                        .obstacles
                        .iter()
                        .any(|&(q, r)| p.distance(q) < r - tolerance)
                    || (tip.is_some() && (p.distance(state.pivot.p) - length).abs() > tolerance)
                {
                    return Err(format!("unsolved secondary collision at t={}", state.t));
                }
                if i > 0 {
                    v += (p - before) / dt;
                }
                if pass != preroll {
                    continue;
                }
                if p.distance(before) > 1e-8 {
                    contacts += 1;
                }
                let (mut rot, mut offset) = c.sample(j, state.t);
                if tip.is_some() {
                    let world = arc(target - state.pivot.p, p - state.pivot.p)? * state.pivot.r;
                    let rest = state.parent.r * self.rest_rotation(j).as_dquat();
                    rot = (rest.conjugate() * world).as_quat().normalize();
                } else {
                    offset = (state.parent.r.conjugate() * (p - state.parent.p)).as_vec3()
                        - self.delta(j);
                }
                keys.push(Key {
                    t: state.t,
                    rot,
                    offset,
                });
            }
            if c.looping {
                p -= travel;
                residual = p.distance(start_p).max(dt * v.distance(start_v));
            }
        }
        if c.looping {
            if residual > tolerance {
                return Err(format!(
                    "secondary did not settle, residual_mm={:.6}, increase preroll",
                    residual * 1000.
                ));
            }
            // Make the one-sided local tangents agree at the wrap. The two
            // endpoint samples represent a single periodic state.
            keys[steps] = Key {
                t: c.seconds,
                ..keys[0]
            };
            let q = keys[0].rot.as_dquat();
            let a = rotation_vector(keys[1].rot.as_dquat() * q.conjugate());
            let b = rotation_vector(q * keys[steps - 1].rot.as_dquat().conjugate());
            let dt0 = keys[1].t as f64;
            let dt1 = (keys[steps].t - keys[steps - 1].t) as f64;
            let w = (a + b) / (dt0 + dt1);
            let speed = (keys[1].offset - keys[steps - 1].offset) / (dt0 + dt1) as f32;
            for (i, t) in [(1, dt0), (steps - 1, -dt1)] {
                keys[i].offset = keys[0].offset + speed * t as f32;
                keys[i].rot = (DQuat::from_scaled_axis(w * t) * q).as_quat().normalize();
            }
        }
        let mut trial = self.clone();
        trial.write_track(name, j, keys)?;
        let baked = trial.clip(name)?;
        let mut closest = f64::INFINITY;
        for i in 0..=steps * 2 {
            let t = (c.seconds as f64 * i as f64 / (steps * 2) as f64) as f32;
            let frame = trial.frames(baked, t.into(), i == steps * 2);
            let p = frame[tip.unwrap_or(j)].p;
            closest = closest.min(p.z - floor - radius);
            for &(k, r) in &obstacles {
                closest = closest.min(p.distance(frame[k].p) - radius - r);
            }
            if closest < -tolerance {
                return Err(format!(
                    "baked secondary collision at t={t}, increase fps or add clearance"
                ));
            }
        }
        let mut note = format!(
            "secondary={bone} steps={steps} seed={seed} preroll={preroll} residual_mm={:.6} constrained_samples={contacts}",
            residual * 1000.
        );
        if closest.is_finite() {
            note += &format!(" clearance_mm={:.6}", closest * 1000.)
        }
        Arc::make_mut(&mut trial.kin)
            .reports
            .insert(name.to_string(), note);
        *self = trial;
        Ok(())
    }
}
