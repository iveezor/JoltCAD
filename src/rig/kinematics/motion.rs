use super::*;

// World pose and its one-sided derivatives. Using the authored key span avoids
// subtracting nearly equal f32 positions, including at nonzero root offsets.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub r: DQuat,
    pub p: DVec3,
    pub v: DVec3,
    pub w: DVec3,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            r: DQuat::IDENTITY,
            p: DVec3::ZERO,
            v: DVec3::ZERO,
            w: DVec3::ZERO,
        }
    }
}

pub(super) fn rotation_vector(q: DQuat) -> DVec3 {
    let q = if q.w < 0. { -q } else { q };
    let s = q.xyz().length();
    if s < 1e-15 {
        q.xyz() * 2.
    } else {
        q.xyz() * (2. * s.atan2(q.w) / s)
    }
}

fn local(c: &Clip, j: usize, t: f64, left: bool) -> Frame {
    let Some(track) = c.tracks.get(&j) else {
        return Frame::default();
    };
    let k = track.partition_point(|v| (v.t as f64) < t || (!left && v.t as f64 == t));
    let (start, end) = c.endpoints(track);
    let a = if k == 0 { start } else { track[k - 1] };
    let b = track.get(k).copied().unwrap_or(end);
    let dt = b.t as f64 - a.t as f64;
    let r = a.rot.as_dquat().normalize();
    let p = a.offset.as_dvec3();
    if dt <= 0. {
        return Frame {
            r,
            p,
            ..Frame::default()
        };
    }
    let u = (t - a.t as f64) / dt;
    let d = b.offset.as_dvec3() - p;
    let rv = rotation_vector(b.rot.as_dquat().normalize() * r.conjugate());
    Frame {
        r: (DQuat::from_scaled_axis(rv * u) * r).normalize(),
        p: p + u * d,
        v: d / dt,
        w: rv / dt,
    }
}

impl Rig {
    #[inline]
    fn step_frame(&self, c: &Clip, i: usize, parent: Frame, t: f64, left: bool) -> Frame {
        let s = local(c, i, t, left);
        let rest = parent.r * self.rest_rotation(i).as_dquat().normalize();
        let d = parent.r * (self.delta(i).as_dvec3() + s.p);
        Frame {
            r: (rest * s.r).normalize(),
            p: parent.p + d,
            v: parent.v + parent.w.cross(d) + parent.r * s.v,
            w: parent.w + rest * s.w,
        }
    }
    pub(super) fn frames(&self, c: &Clip, t: f64, left: bool) -> Vec<Frame> {
        let mut out = Vec::<Frame>::with_capacity(self.joints.len());
        for (i, joint) in self.joints.iter().enumerate() {
            let parent = joint.parent.map_or(Frame::default(), |p| {
                debug_assert!(p < i);
                out[p]
            });
            out.push(self.step_frame(c, i, parent, t, left));
        }
        out
    }
    pub(super) fn frame_and_parent(
        &self,
        c: &Clip,
        j: usize,
        t: f64,
        left: bool,
    ) -> (Frame, Frame) {
        let mut chain = [0usize; 256];
        let mut len = 0;
        for i in self.ancestors(j) {
            chain[len] = i;
            len += 1;
        }
        let mut parent = Frame::default();
        let mut cur = Frame::default();
        for &i in chain[..len].iter().rev() {
            parent = cur;
            cur = self.step_frame(c, i, parent, t, left);
        }
        (parent, cur)
    }
    pub(super) fn frame_of(&self, c: &Clip, j: usize, t: f64, left: bool) -> Frame {
        self.frame_and_parent(c, j, t, left).1
    }
    pub(super) fn loop_check(&self, name: &str, opts: &[&str]) -> Res<String> {
        let c = self.clip(name)?;
        if c.tracks.is_empty() {
            return Err("loopcheck needs keyed animation".into());
        }
        let mut fps = 60;
        let mut tip = None;
        let mut seen = BTreeSet::new();
        let mut metrics = [
            Peak::new("pose_mm"),
            Peak::new("angle_deg"),
            Peak::new("linear_mm_s"),
            Peak::new("angular_deg_s"),
            Peak::new("accel_m_s2"),
            Peak::new("alpha_deg_s2"),
        ];
        for opt in opts {
            let (key, val) = option(opt, &mut seen, &[])?;
            match key {
                "fps" => fps = count(val, 1, 240)?,
                "tip" => {
                    let (joint, p) = val.split_once(',').ok_or("expected tip=joint,x,y,z")?;
                    tip = Some((self.joint(joint)?, vec(p)?.as_dvec3()));
                }
                _ => {
                    let i = ["pose", "angle", "linear", "angular", "accel", "alpha"]
                        .iter()
                        .position(|&s| s == key)
                        .ok_or("unknown loopcheck option")?;
                    let cap = real(val)?;
                    if cap < 0. {
                        return Err("loop tolerances must be nonnegative".into());
                    }
                    metrics[i].limit = Some(cap);
                }
            }
        }
        let times = sample_times(c, fps, true)?;
        if times.len() > self.budget()? {
            return Err("loopcheck exceeds 2M joint samples".into());
        }
        let sample = |t: f32, left: bool| {
            let mut f = self.frames(c, t.into(), left);
            if let Some((i, q)) = tip {
                let x = f[i];
                let d = x.r * q;
                f.push(Frame {
                    p: x.p + d,
                    v: x.v + x.w.cross(d),
                    ..x
                });
            }
            f
        };
        let start = sample(0., false);
        let end = sample(c.seconds, true);
        let travel = end[0].p - start[0].p;
        let last = c.seconds as f64 * fps as f64;
        for (i, (a, b)) in end.iter().zip(&start).enumerate() {
            let v = (a.v - b.v).length();
            let w = (a.w - b.w).length().to_degrees();
            for (peak, value) in metrics.iter_mut().zip([
                (a.p - b.p - travel).length() * 1000.,
                rotation_vector(a.r * b.r.conjugate()).length().to_degrees(),
                v * 1000.,
                w,
                v * fps as f64,
                w * fps as f64,
            ]) {
                peak.record(i, last, value);
            }
        }
        let mut key_times: Vec<f32> = c.tracks.values().flatten().map(|k| k.t).collect();
        sort_dedup_times(&mut key_times);
        let mut before = start.clone();
        let mut previous = 0.;
        for &t in &times[1..] {
            crate::operation::checkpoint()?;
            let is_key = t < c.seconds && key_times.binary_search_by(|x| x.total_cmp(&t)).is_ok();
            let left = sample(t, true);
            let after = is_key.then(|| sample(t, false));
            let dt = t as f64 - previous;
            let frame = t as f64 * fps as f64;
            for i in 0..left.len() {
                let v = before[i].v.distance(left[i].v) / dt;
                let w = before[i].w.distance(left[i].w) / dt;
                let (spike, spin) = match &after {
                    Some(r) => (
                        left[i].v.distance(r[i].v) * fps as f64,
                        left[i].w.distance(r[i].w) * fps as f64,
                    ),
                    None => (0., 0.),
                };
                metrics[4].record(i, frame, v.max(spike));
                metrics[5].record(i, frame, w.max(spin).to_degrees());
            }
            previous = t as f64;
            before = after.unwrap_or(left);
        }
        let mut note = format!(
            "loop={name} wrap={last:.5}->0 root_travel_m={:?} fps={fps}",
            travel.to_array()
        );
        if let Some((i, _)) = tip {
            let a = end.last().unwrap();
            let b = start.last().unwrap();
            note.push_str(&format!(
                " tip={} before_mm_s={:?} after_mm_s={:?} tip_jump_mm_s={:.6}",
                self.joints[i].name,
                (a.v * 1000.).to_array(),
                (b.v * 1000.).to_array(),
                a.v.distance(b.v) * 1000.
            ));
        }
        let mut failure = None;
        for p in metrics {
            if !p.value.is_finite() {
                return Err("nonfinite motion derivative".into());
            }
            let joint = self.joints.get(p.joint).map_or_else(
                || format!("{}.tip", self.joints[tip.unwrap().0].name),
                |j| j.name.clone(),
            );
            let over = p.limit.is_some_and(|limit| p.value > limit);
            if over && failure.is_none() {
                failure = Some(format!(
                    "{}={:.6} over_limit joint={joint} frame={:.5}",
                    p.name, p.value, p.frame
                ));
            }
            note.push_str(&format!(
                "\n{}={:.6} joint={joint} frame={:.5}{}",
                p.name,
                p.value,
                p.frame,
                if over { " over_limit" } else { "" }
            ));
        }
        if let Some(reason) = failure {
            Err(format!("{reason} {note}"))
        } else {
            Ok(note)
        }
    }
}

struct Peak {
    name: &'static str,
    limit: Option<f64>,
    joint: usize,
    frame: f64,
    value: f64,
}
impl Peak {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            limit: None,
            joint: 0,
            frame: 0.,
            value: -1.,
        }
    }
    fn record(&mut self, joint: usize, frame: f64, value: f64) {
        if value > self.value || !value.is_finite() {
            self.joint = joint;
            self.frame = frame;
            self.value = value;
        }
    }
}

impl Rig {
    /// Keep true endpoints and authored events. Fill the remaining slots with
    /// distributed samples favoring large angular or root-relative movement.
    pub(crate) fn motion_phases(&self, name: &str, limit: usize) -> Res<Vec<f32>> {
        let c = self.clip(name)?;
        if !(2..=256).contains(&limit) {
            return Err("motion phase limit 2..256".into());
        }
        let mut chosen = vec![0., c.seconds];
        let mut events = self
            .kin
            .events
            .get(name)
            .into_iter()
            .flatten()
            .map(|(_, t)| *t)
            .collect::<Vec<_>>();
        sort_dedup_times(&mut events);
        for t in events {
            if chosen.len() < limit && t > 0. && t < c.seconds {
                chosen.push(t)
            }
        }
        if chosen.len() < limit {
            let mut times = sample_times(c, 24, true)?;
            if times.len() > self.budget()? {
                return Err("phase check exceeds 2M joint samples".into());
            }
            times.retain(|t| !chosen.contains(t));
            let mut priorities = Vec::with_capacity(times.len());
            for &t in &times {
                crate::operation::checkpoint()?;
                let pose = self.transforms_at(c, t);
                let root = c.sample(0, t).1;
                let mut amplitude = 0f32;
                for (i, j) in self.joints.iter().enumerate() {
                    if j.control {
                        continue;
                    }
                    let p = pose[i].transform_point3(j.origin) - root;
                    let q = c.sample(i, t).0;
                    amplitude = amplitude.max(p.distance(j.origin) + q.xyz().length());
                }
                let dt = chosen
                    .iter()
                    .map(|&x| (t - x).abs())
                    .fold(f32::INFINITY, f32::min);
                priorities.push((t, 1. + amplitude, dt));
            }
            while chosen.len() < limit && !priorities.is_empty() {
                let i = priorities
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| (a.1 * a.2).total_cmp(&(b.1 * b.2)))
                    .unwrap()
                    .0;
                let t = priorities.swap_remove(i).0;
                chosen.push(t);
                for (x, _, d) in &mut priorities {
                    *d = d.min((*x - t).abs());
                }
            }
        }
        chosen.sort_by(f32::total_cmp);
        Ok(chosen)
    }
}
