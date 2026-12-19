//! Retarget between named native skeleton variants in a shared rest scene.
//! Preserve the source action. End locks are solved before discarding source
//! channels and independently audited against the original clip afterwards.
use super::motion::rotation_vector;
use super::solve::twist;
use super::*;

struct Mapping<'a> {
    bones: BTreeMap<usize, usize>,
    locks: BTreeMap<usize, &'a str>,
    twists: BTreeMap<usize, (DVec3, f64)>,
    fps: usize,
    error: f64,
    space_world: bool,
    follow: BTreeSet<usize>,
    drift: f64,
}
impl<'a> Mapping<'a> {
    fn parse(rig: &Rig, opts: &[&'a str]) -> Res<Self> {
        let mut m = Self {
            bones: BTreeMap::new(),
            locks: BTreeMap::new(),
            twists: BTreeMap::new(),
            fps: 60,
            error: f64::INFINITY,
            space_world: false,
            follow: BTreeSet::new(),
            drift: f64::INFINITY,
        };
        let mut seen = BTreeSet::new();
        let mut destinations = BTreeSet::new();
        for arg in opts {
            match option(arg, &mut seen, &["lock", "twist", "follow"])? {
                ("drift", v) => m.drift = real(v)?,
                ("follow", v) => {
                    if !m.follow.insert(rig.deform_joint(v)?) {
                        return Err("duplicate follow endpoint".into());
                    }
                }
                ("fps", v) => m.fps = count(v, 1, 240)?,
                ("error", v) => m.error = real(v)?,
                ("space", "world") => m.space_world = true,
                ("space", "local") => (),
                ("space", _) => return Err("retarget space must be local or world".into()),
                ("lock", v) => {
                    let (source, pole) = v.split_once(',').ok_or("expected lock=source,pole")?;
                    if m.locks.insert(rig.deform_joint(source)?, pole).is_some() {
                        return Err("duplicate end lock".into());
                    }
                }
                ("twist", v) => {
                    let (source, rest) = v
                        .split_once(',')
                        .ok_or("expected twist=source,axis,fraction")?;
                    let (dir, fraction) = rest
                        .split_once(',')
                        .ok_or("expected twist=source,axis,fraction")?;
                    let a = axis(dir)?.as_dvec3().normalize();
                    let f = real(fraction)?;
                    if f.abs() > 1. || m.twists.insert(rig.deform_joint(source)?, (a, f)).is_some()
                    {
                        return Err(
                            "distinct twist sources with fractions in -1..1 expected".into()
                        );
                    }
                }
                (a, b) => {
                    let (src, dst) = (rig.deform_joint(a)?, rig.deform_joint(b)?);
                    if src == dst || !destinations.insert(dst) || m.bones.insert(src, dst).is_some()
                    {
                        return Err(
                            "retarget requires distinct source and destination joints".into()
                        );
                    }
                }
            }
        }
        if m.bones.is_empty()
            || m.error < 0.
            || m.drift < 0.
            || m.bones.keys().any(|i| destinations.contains(i))
        {
            return Err(
                "expected disjoint source=destination pairs with nonnegative tolerance".into(),
            );
        }
        if m.locks
            .keys()
            .chain(m.twists.keys())
            .chain(m.follow.iter())
            .any(|j| !m.bones.contains_key(j))
        {
            return Err("unmapped contact, follow or twist source".into());
        }
        for &v in m.locks.values() {
            if v.contains(',') {
                vec(v)?;
            } else {
                rig.joint(v)?;
            }
        }
        let mut fixed = BTreeSet::new();
        for src in m.locks.keys().chain(&m.follow) {
            let endpoint = m.bones[src];
            let parent = rig.joints[endpoint]
                .parent
                .ok_or("endpoint has no parent")?;
            if m.follow.contains(src)
                && (parent == 0 || !destinations.contains(&parent) || !fixed.insert(parent))
            {
                return Err("follow needs a distinct mapped parent below root".into());
            }
        }
        for src in m.locks.keys().chain(&m.follow) {
            let mut joint = rig.joints[m.bones[src]].parent;
            if m.follow.contains(src) && !m.locks.contains_key(src) {
                joint = joint.and_then(|i| rig.joints[i].parent);
            }
            if let Some(start) = joint
                && rig.ancestors(start).any(|i| fixed.contains(&i))
            {
                return Err("follow cannot rotate another endpoint's ancestor".into());
            }
        }
        Ok(m)
    }
    fn rotation(&self, rig: &Rig, src: usize, dst: usize, q: Quat) -> DQuat {
        let mut r = q.as_dquat().normalize();
        if let Some(&(a, u)) = self.twists.get(&src) {
            let t = twist(r, a);
            r = r * t.conjugate() * DQuat::from_scaled_axis(rotation_vector(t) * u);
        }
        if self.space_world {
            let basis = (rig.joints[dst].frame.conjugate() * rig.joints[src].frame)
                .as_dquat()
                .normalize();
            r = basis * r * basis.conjugate();
        }
        r.normalize()
    }
    fn report(&self, rig: &Rig, source: &str, name: &str) -> Res<String> {
        let a = rig.clip(source)?;
        let b = rig.clip(name)?;
        if a.seconds != b.seconds || a.looping != b.looping {
            return Err("retarget check requires matching duration and repeat mode".into());
        }
        let mut times = sample_times(b, (self.fps * 2).min(240), true)?;
        times.extend(a.tracks.values().flatten().map(|k| k.t));
        sort_dedup_times(&mut times);
        if times.len() > rig.budget()? {
            return Err("retarget validation exceeds 2M joint samples".into());
        }
        let mut contact = (0., 0., 0usize);
        let mut stretch = (0., 0., 0usize);
        let mut pose = (0., 0., 0usize);
        let mut position = (0., 0., 0usize);
        let mut first = None;
        for &t in &times {
            crate::operation::checkpoint()?;
            let (from, to) = (
                rig.frames(a, t.into(), false),
                rig.frames(b, t.into(), false),
            );
            for (&src, &dst) in &self.bones {
                let r = self.rotation(rig, src, dst, a.sample(src, t).0);
                let angle = rotation_vector(r * b.sample(dst, t).0.as_dquat().conjugate())
                    .length()
                    .to_degrees();
                if angle > pose.0 {
                    pose = (angle, t, dst);
                }
                let p = rig.joints[dst].parent.unwrap();
                let rest = rig.delta(dst).length() as f64;
                if rest > 1e-9 {
                    let diff = (to[dst].p.distance(to[p].p) / rest - 1.).abs() * 100.;
                    if diff > stretch.0 {
                        stretch = (diff, t, dst);
                    }
                }
                let error = from[src].p.distance(to[dst].p) * 1000.;
                if error > position.0 {
                    position = (error, t, dst);
                }
                if self.locks.contains_key(&src) {
                    if error > contact.0 {
                        contact = (error, t, dst);
                    }
                    if error > self.error {
                        first.get_or_insert((t, dst));
                    }
                }
            }
        }
        let joint = |j: usize| {
            if j == 0 {
                "-"
            } else {
                rig.joints[j].name.as_str()
            }
        };
        let report = format!(
            "{source}->{name} mapped={} samples={} locks={} contact_mm={:.6} peak_joint={} t={} stretch_pct={:.6} stretch_joint={} stretch_t={} pose_delta_deg={:.6} pose_joint={} pose_t={} position_delta_mm={:.6} position_joint={} position_t={} followed={}",
            self.bones.len(),
            times.len(),
            self.locks.len(),
            contact.0,
            joint(contact.2),
            contact.1,
            stretch.0,
            joint(stretch.2),
            stretch.1,
            pose.0,
            joint(pose.2),
            pose.1,
            position.0,
            joint(position.2),
            position.1,
            self.follow.len(),
        );
        if let Some((t, j)) = first {
            return Err(format!(
                "unsolved contact {} t={t} {report}",
                rig.joints[j].name
            ));
        }
        if position.0 > self.drift {
            return Err(format!(
                "retarget drift exceeds {} mm: {report}",
                self.drift
            ));
        }
        Ok(report)
    }
}
impl Rig {
    pub(super) fn retarget_check(&self, source: &str, name: &str, args: &[&str]) -> Res<String> {
        Mapping::parse(self, args)?.report(self, source, name)
    }
    pub(super) fn retarget(&mut self, source: &str, name: &str, args: &[&str]) -> Res<()> {
        self.fresh(name)?;
        let m = Mapping::parse(self, args)?;
        let c = self.clip(source)?;
        let times = sample_times(c, m.fps, true)?;
        if times.len() * m.bones.len() > MAX_KEYS
            || times.len().saturating_mul(1 + m.locks.len()) > self.budget()?
        {
            return Err("retarget exceeds sampling budget".into());
        }
        let mut trial = self.clone();
        // Preserve the original source motion while solving target locks.
        trial
            .clips
            .insert(name.to_owned(), self.clips[source].clone());
        for (&src, &dst) in &m.bones {
            let from = self.delta(src).length();
            let to = self.delta(dst).length();
            let scale = if from > 1e-8 && to > 1e-8 {
                to / from
            } else {
                1.
            };
            let parent = |i: usize| self.joints[self.joints[i].parent.unwrap()].frame;
            let basis = if m.space_world {
                (parent(dst).conjugate() * parent(src)).normalize()
            } else {
                Quat::IDENTITY
            };
            let keys = times
                .iter()
                .map(|&t| {
                    let (r, d) = c.sample(src, t);
                    let rot =
                        self.joints[dst].limit(m.rotation(self, src, dst, r).as_quat().normalize());
                    Key {
                        t,
                        rot,
                        offset: basis * (d * scale),
                    }
                })
                .collect();
            trial.write_track(name, dst, keys)?;
        }
        let mut keep = m.bones.values().copied().collect::<BTreeSet<_>>();
        keep.insert(0);
        let mut lock_order: Vec<(usize, &str)> =
            m.locks.iter().map(|(&src, &pole)| (src, pole)).collect();
        // Sort by ascending destination joint index (topological parent-before-child order).
        lock_order.sort_by_key(|&(src, _)| m.bones[&src]);
        let mut active = BTreeSet::new();
        for (src, pole) in lock_order {
            let dst = m.bones[&src];
            let mid = self.joints[dst].parent.unwrap();
            let first = self.joints[mid]
                .parent
                .ok_or("contact lock needs two bones")?;
            if first == 0 || !active.insert(first) || !active.insert(mid) {
                return Err("use independent two-bone contact chains below root".into());
            }
            keep.insert(mid);
            keep.insert(first);
            let rate = format!("fps={}", m.fps);
            trial.solver_edit(&[
                "iksolve",
                name,
                &self.joints[first].name,
                &self.joints[dst].name,
                &self.joints[src].name,
                pole,
                &rate,
            ])?;
        }
        let mapped = Arc::make_mut(trial.clips.get_mut(name).unwrap());
        mapped.tracks.retain(|i, _| keep.contains(i));
        // A locked digit rotates the palm. Re-aim independent branches, without
        // moving their sockets or changing bone lengths. Resolve all frames
        // before writing any keys, so the result is independent of input order.
        if !m.follow.is_empty() {
            let mut tracks = BTreeMap::<usize, Vec<Key>>::new();
            let target = trial.clip(name)?;
            for &t in &times {
                crate::operation::checkpoint()?;
                let from = self.frames(c, t.into(), false);
                let to = trial.frames(target, t.into(), false);
                for &src in &m.follow {
                    let end = m.bones[&src];
                    let j = self.joints[end].parent.unwrap();
                    let p = self.joints[j].parent.unwrap();
                    let direction = from[src].p - to[j].p;
                    let correction = if direction.length_squared() < 1e-18 {
                        DQuat::IDENTITY
                    } else {
                        super::solve::arc(to[end].p - to[j].p, direction)?
                    };
                    let basis = to[p].r * self.rest_rotation(j).as_dquat().normalize();
                    let local = basis.conjugate() * correction * to[j].r;
                    let rot = self.joints[j].limit(local.as_quat().normalize());
                    let offset = target.sample(j, t).1;
                    tracks.entry(j).or_default().push(Key { t, rot, offset });
                }
            }
            for (j, track) in tracks {
                trial.write_track(name, j, track)?;
            }
        }
        if let Some(events) = self.kin.events.get(source) {
            Arc::make_mut(&mut trial.kin)
                .events
                .insert(name.to_string(), events.clone());
        }
        let report = m.report(&trial, source, name)?;
        Arc::make_mut(&mut trial.kin)
            .reports
            .insert(name.to_string(), report);
        *self = trial;
        Ok(())
    }
}
