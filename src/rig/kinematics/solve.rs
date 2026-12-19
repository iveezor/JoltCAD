use super::motion::{Frame, rotation_vector};
use super::*;

#[derive(Clone, Copy)]
enum Goal {
    Joint(usize),
    Position(DVec3),
}
impl Goal {
    fn sample(self, frames: &[Frame], space: Option<usize>) -> DVec3 {
        match self {
            Goal::Joint(i) => frames[i].p,
            Goal::Position(p) => space.map_or(p, |i| frames[i].p + frames[i].r * p),
        }
    }
}
#[derive(Clone, Copy)]
struct Settings {
    fps: usize,
    blend: f64,
    space: Option<usize>,
    local: bool,
    error: f64,
    flips: usize,
}
impl Settings {
    fn new(rig: &Rig, i: usize, opts: &[&str]) -> Res<Self> {
        let mut q = Self {
            fps: 60,
            blend: 1.,
            space: None,
            local: false,
            error: f64::INFINITY,
            flips: usize::MAX,
        };
        let mut seen = BTreeSet::new();
        for opt in opts {
            match option(opt, &mut seen, &[])? {
                ("fps", v) => q.fps = count(v, 1, 240)?,
                ("blend", v) => q.blend = real(v)?,
                ("space", "world") => (),
                ("space", "local") => q.local = true,
                ("space", "parent") => q.space = rig.joints[i].parent,
                ("space", v) => q.space = Some(rig.joint(v)?),
                ("error", v) => q.error = real(v)?,
                ("flips", v) => q.flips = count(v, 0, MAX_KEYS)?,
                _ => return Err("unknown constraint setting".into()),
            }
        }
        if !(0.0..=1.).contains(&q.blend) || q.error < 0. {
            return Err("blend 0..1 and nonnegative target tolerance expected".into());
        }
        Ok(q)
    }
}
enum Job {
    Two(Goal, Goal),
    Spline(Vec<Goal>),
    Aim(DVec3, Goal),
    Rotation(usize),
    Twist(usize, DVec3, f64),
}
fn direction(v: DVec3) -> Res<DVec3> {
    v.try_normalize()
        .filter(|_| v.length_squared() > 1e-20)
        .ok_or_else(|| "degenerate constraint axis or bone".into())
}
pub(super) fn arc(a: DVec3, b: DVec3) -> Res<DQuat> {
    let (a, b) = (direction(a)?, direction(b)?);
    let axis = a.cross(b);
    let d = a.dot(b).clamp(-1., 1.);
    if axis.length_squared() < 1e-24 {
        return Ok(if d > 0. {
            DQuat::IDENTITY
        } else {
            DQuat::from_axis_angle(a.any_orthonormal_vector(), std::f64::consts::PI)
        });
    }
    Ok(DQuat::from_axis_angle(
        axis.normalize(),
        axis.length().atan2(d),
    ))
}
fn elbow(a: DVec3, b: DVec3, c: DVec3, goal: DVec3, pole: DVec3) -> Res<[DVec3; 3]> {
    let (l, m) = (a.distance(b), b.distance(c));
    let v = direction(goal - a)?;
    let side =
        direction((pole - a) - v * (pole - a).dot(v)).map_err(|_| "pole lies on target axis")?;
    if l.min(m) < 1e-8 {
        return Err("zero length IK bone".into());
    }
    let d = goal.distance(a).clamp((l - m).abs(), l + m);
    let x = (l * l - m * m + d * d) / (2. * d);
    let h = (l * l - x * x).max(0.).sqrt();
    Ok([a, a + v * x + side * h, a + v * d])
}
// Sample the Catmull-Rom spine, then place joints by the first intersection
// with a sphere of the original segment length. The tail may extend past
// a short curve. That residual is reported by ikcheck.
fn spline(points: &[DVec3], lengths: &[f64]) -> Res<Vec<DVec3>> {
    let mut clean = Vec::with_capacity(points.len());
    for &p in points {
        if clean
            .last()
            .is_none_or(|prev: &DVec3| prev.distance_squared(p) > 1e-20)
        {
            clean.push(p);
        }
    }
    if clean.len() < 2 {
        return Err("degenerate constraint axis or bone".into());
    }
    let points = clean.as_slice();
    let mut path = vec![points[0]];
    for i in 0..points.len() - 1 {
        let (a, b, c, d) = (
            points[i.saturating_sub(1)],
            points[i],
            points[i + 1],
            points[(i + 2).min(points.len() - 1)],
        );
        for k in 1..=32 {
            let t = k as f64 / 32.;
            let q = 0.5
                * (2. * b
                    + (c - a) * t
                    + (2. * a - 5. * b + 4. * c - d) * t * t
                    + (3. * (b - c) + d - a) * t * t * t);
            if path.last().unwrap().distance_squared(q) > 1e-20 {
                path.push(q);
            }
        }
    }
    if path.len() < 2 {
        return Err("degenerate constraint axis or bone".into());
    }
    let mut out = vec![path[0]];
    let mut j = 1;
    for &length in lengths {
        let a = *out.last().unwrap();
        while j < path.len() && path[j].distance(a) < length {
            j += 1;
        }
        let d = if j >= path.len() {
            direction(path[path.len() - 1] - path[path.len() - 2])?
        } else {
            let e = path[j - 1] - a;
            let v = direction(path[j] - path[j - 1])?;
            let b = v.dot(e);
            direction(
                e + v
                    * (-b
                        + (b * b - e.length_squared() + length * length)
                            .max(0.)
                            .sqrt()),
            )?
        };
        out.push(a + d * length);
    }
    Ok(out)
}
pub(super) fn twist(q: DQuat, axis: DVec3) -> DQuat {
    let projection = axis * q.xyz().dot(axis);
    let r = DQuat::from_xyzw(projection.x, projection.y, projection.z, q.w);
    if r.length_squared() < 1e-18 {
        DQuat::IDENTITY
    } else {
        r.normalize()
    }
}

impl Rig {
    fn chain(&self, a: &str, b: &str) -> Res<Vec<usize>> {
        let first = self.joint(a)?;
        let mut path = vec![self.joint(b)?];
        while *path.last().unwrap() != first {
            let p = self.joints[*path.last().unwrap()]
                .parent
                .ok_or("end must descend from first joint")?;
            path.push(p);
        }
        if path.len() < 2 {
            return Err("expected distinct first and end joints".into());
        }
        path.reverse();
        Ok(path)
    }
    fn goal(&self, s: &str) -> Res<Goal> {
        if s.contains(',') {
            Ok(Goal::Position(vec(s)?.as_dvec3()))
        } else {
            Ok(Goal::Joint(self.joint(s)?))
        }
    }
    pub(super) fn solver_edit(&mut self, fields: &[&str]) -> Res<bool> {
        let (name, path, job, opts) = match fields {
            ["iksolve", name, a, c, goal, pole, opts @ ..] => {
                let path = self.chain(a, c)?;
                if path.len() != 3 {
                    return Err("iksolve requires exactly two bones".into());
                }
                (
                    *name,
                    path,
                    Job::Two(self.goal(goal)?, self.goal(pole)?),
                    opts,
                )
            }
            ["splineik", name, a, c, rest @ ..] => {
                let n = rest.iter().take_while(|x| !x.contains('=')).count();
                if !(2..=64).contains(&n) {
                    return Err("splineik needs 2..64 guide points after the root".into());
                }
                let points = rest[..n]
                    .iter()
                    .map(|s| self.goal(s))
                    .collect::<Res<Vec<_>>>()?;
                (*name, self.chain(a, c)?, Job::Spline(points), &rest[n..])
            }
            ["aimjoint", name, bone, local, goal, opts @ ..] => (
                *name,
                vec![self.joint(bone)?],
                Job::Aim(axis(local)?.as_dvec3(), self.goal(goal)?),
                opts,
            ),
            ["copyrot", name, bone, source, opts @ ..] => (
                *name,
                vec![self.joint(bone)?],
                Job::Rotation(self.joint(source)?),
                opts,
            ),
            ["twistjoint", name, bone, source, local, fraction, opts @ ..] => {
                let weight = real(fraction)?;
                if weight.abs() > 1. {
                    return Err("twist fraction must be -1..1".into());
                }
                (
                    *name,
                    vec![self.joint(bone)?],
                    Job::Twist(
                        self.joint(source)?,
                        axis(local)?.as_dvec3().normalize(),
                        weight,
                    ),
                    opts,
                )
            }
            _ => return Ok(false),
        };
        if !matches!(job, Job::Two(..) | Job::Spline(..))
            && opts
                .iter()
                .any(|x| x.starts_with("error=") || x.starts_with("flips="))
        {
            return Err("error and flips apply only to IK constraints".into());
        }
        if matches!(job, Job::Twist(..)) && opts.iter().any(|x| x.starts_with("space=")) {
            return Err("twistjoint operates on local rotations".into());
        }
        let settings = Settings::new(self, path[0], opts)?;
        self.solve(name, &path, job, settings)?;
        Ok(true)
    }
    fn solve(&mut self, name: &str, path: &[usize], job: Job, settings: Settings) -> Res<()> {
        if settings.local && !matches!(job, Job::Rotation(_)) {
            return Err("local space only applies to copyrot".into());
        }
        let c = self.clip(name)?;
        let times = sample_times(c, settings.fps, true)?;
        let n = if path.len() > 1 { path.len() - 1 } else { 1 };
        if times.len() > self.budget()? || times.len() * n > MAX_KEYS {
            return Err("constraint bake too large".into());
        }
        let affected = self.descendants(path[0]);
        let check = |g: Goal| -> Res<()> {
            if let Goal::Joint(i) = g
                && affected.contains(&i)
            {
                return Err("target cannot descend from the driven joint".into());
            }
            Ok(())
        };
        if let Some(i) = settings.space {
            check(Goal::Joint(i))?;
        }
        match &job {
            Job::Two(a, b) => {
                check(*a)?;
                check(*b)?;
            }
            Job::Spline(v) => {
                for &g in v {
                    check(g)?;
                }
            }
            Job::Aim(_, g) => check(*g)?,
            Job::Rotation(i) | Job::Twist(i, _, _) => check(Goal::Joint(*i))?,
        }
        let mut tracks = vec![vec![]; n];
        let mut prev_twist = None;
        let mut previous_angle = 0.;
        for &t in &times {
            crate::operation::checkpoint()?;
            let frames = self.frames(c, t.into(), t == c.seconds);
            let first = frames[path[0]];
            let parent = self.joints[path[0]]
                .parent
                .map_or(Frame::default(), |p| frames[p]);
            let target = |x: Goal| x.sample(&frames, settings.space);
            let points = match &job {
                Job::Two(g, pole) => elbow(
                    first.p,
                    frames[path[1]].p,
                    frames[path[2]].p,
                    target(*g),
                    target(*pole),
                )?
                .to_vec(),
                Job::Spline(g) => {
                    let mut guides = vec![first.p];
                    guides.extend(g.iter().copied().map(target));
                    let lengths = path
                        .windows(2)
                        .map(|p| frames[p[0]].p.distance(frames[p[1]].p))
                        .collect::<Vec<_>>();
                    spline(&guides, &lengths)?
                }
                _ => vec![],
            };
            let mut r = parent.r;
            let mut p = first.p;
            for i in 0..n {
                let j = path[i];
                let rest = (r * self.rest_rotation(j).as_dquat()).normalize();
                let (rot, offset) = c.sample(j, t);
                let initial = rot.as_dquat().normalize();
                let desired = match &job {
                    Job::Aim(local, g) => {
                        rest.conjugate() * arc(first.r * *local, target(*g) - p)? * first.r
                    }
                    Job::Rotation(src) if settings.local => c.sample(*src, t).0.as_dquat(),
                    Job::Rotation(src) => {
                        if let Some(space) = settings.space {
                            self.rest_rotation(j).as_dquat().normalize().conjugate()
                                * frames[space].r.conjugate()
                                * frames[*src].r
                        } else {
                            rest.conjugate() * frames[*src].r
                        }
                    }
                    Job::Twist(src, axis, fraction) => {
                        let q = twist(c.sample(*src, t).0.as_dquat(), *axis);
                        let step =
                            rotation_vector(q * prev_twist.unwrap_or(DQuat::IDENTITY).conjugate())
                                .dot(*axis);
                        previous_angle += step;
                        prev_twist = Some(q);
                        DQuat::from_axis_angle(*axis, previous_angle * fraction)
                    }
                    _ => {
                        let ray = frames[path[i + 1]].p - frames[j].p;
                        let world = (rest * initial).normalize();
                        let base = world * frames[j].r.conjugate() * ray;
                        let mut solved = arc(base, points[i + 1] - p)? * world;
                        // For 2-bone IK whose middle joint has a single-axis hinge
                        // limit, roll the upper bone around its axis to align the
                        // hinge axis with the IK bend plane normal.
                        if matches!(job, Job::Two(..))
                            && i == 0
                            && let Some((lo, hi)) = self.joints[path[1]].limits
                        {
                            let span = hi - lo;
                            let free: Vec<usize> = (0..3).filter(|&k| span[k] > 1e-3).collect();
                            if free.len() == 1 {
                                let k = free[0];
                                let n = (points[1] - points[0]).cross(points[2] - points[1]);
                                if n.length_squared() > 1e-18 {
                                    let n = n.normalize();
                                    let hinge_local = [DVec3::X, DVec3::Y, DVec3::Z][k];
                                    let w1_rest =
                                        solved * self.rest_rotation(path[1]).as_dquat().normalize();
                                    let h = w1_rest * hinge_local;
                                    let target_n = if hi[k] > 1e-3 && lo[k] >= -1e-3 {
                                        n
                                    } else if lo[k] < -1e-3 && hi[k] <= 1e-3 {
                                        -n
                                    } else if h.dot(n) >= 0. {
                                        n
                                    } else {
                                        -n
                                    };
                                    let u = direction(points[1] - p)?;
                                    let h_perp = h - u * h.dot(u);
                                    let n_perp = target_n - u * target_n.dot(u);
                                    if h_perp.length_squared() > 1e-18
                                        && n_perp.length_squared() > 1e-18
                                    {
                                        let h_n = h_perp.normalize();
                                        let n_n = n_perp.normalize();
                                        let roll = u.dot(h_n.cross(n_n)).atan2(h_n.dot(n_n));
                                        solved = DQuat::from_axis_angle(u, roll) * solved;
                                    }
                                }
                            }
                        }
                        rest.conjugate() * solved
                    }
                };
                let local = self.joints[j].limit(
                    initial
                        .slerp(desired.normalize(), settings.blend)
                        .as_quat()
                        .normalize(),
                );
                tracks[i].push(Key {
                    t,
                    rot: local,
                    offset,
                });
                r = (rest * local.as_dquat()).normalize();
                if path.len() > 1 {
                    let next = path[i + 1];
                    p += r * (self.delta(next) + c.sample(next, t).1).as_dvec3();
                }
            }
        }
        let mut trial = self.clone();
        for (&j, track) in path.iter().zip(tracks) {
            trial.write_track(name, j, track)?;
        }
        let report = match job {
            Job::Two(g, _) => trial.measure(name, path, g, settings)?,
            Job::Spline(v) => trial.measure(name, path, *v.last().unwrap(), settings)?,
            _ => format!(
                "constraint={} samples={}",
                self.joints[path[0]].name,
                times.len()
            ),
        };
        Arc::make_mut(&mut trial.kin)
            .reports
            .insert(name.to_string(), report);
        *self = trial;
        Ok(())
    }
    pub(super) fn ik_report(
        &self,
        name: &str,
        root: &str,
        end: &str,
        target: &str,
        opts: &[&str],
    ) -> Res<String> {
        let path = self.chain(root, end)?;
        if opts
            .iter()
            .any(|x| x.starts_with("blend=") || *x == "space=local")
        {
            return Err("ikcheck takes world, parent or joint space and no blend".into());
        }
        self.measure(
            name,
            &path,
            self.goal(target)?,
            Settings::new(self, path[0], opts)?,
        )
    }
    fn measure(&self, name: &str, path: &[usize], goal: Goal, settings: Settings) -> Res<String> {
        let c = self.clip(name)?;
        let times = sample_times(c, settings.fps, true)?;
        if times.len() > self.budget()? {
            return Err("motion check exceeds 2M samples".into());
        }
        let mut peak = (-1., 0.);
        let mut flips = 0;
        let mut first_flip = None;
        let mut previous = vec![None; path.len()];
        let mut first_error = None;
        let mut unsolved = 0;
        for &t in &times {
            crate::operation::checkpoint()?;
            let f = self.frames(c, t.into(), t == c.seconds);
            let mut mark = |k: usize| {
                first_flip.get_or_insert((t, k));
                flips += 1;
            };
            for (i, tri) in path.windows(3).enumerate() {
                let (a, b, c) = (f[tri[0]], f[tri[1]], f[tri[2]]);
                let normal = (b.p - a.p).cross(c.p - b.p);
                if normal.length() > 1e-10 {
                    let n = normal.normalize();
                    if previous[i].is_some_and(|p: DVec3| p.dot(n) < 0.) {
                        mark(tri[1])
                    }
                    previous[i] = Some(n);
                }
            }
            let error = f[*path.last().unwrap()]
                .p
                .distance(goal.sample(&f, settings.space))
                * 1000.;
            if !error.is_finite() {
                return Err("invalid IK result".into());
            }
            if error > peak.0 {
                peak = (error, t)
            }
            if error
                > if settings.error.is_finite() {
                    settings.error
                } else {
                    0.01
                }
            {
                unsolved += 1;
            }
            if error > settings.error {
                first_error.get_or_insert(t);
            }
        }
        let end = &self.joints[*path.last().unwrap()].name;
        let mut summary = format!(
            "end={end} max_error_mm={:.6} frame={:.5} flips={flips} unsolved={unsolved} samples={}",
            peak.0,
            peak.1 * settings.fps as f32,
            times.len()
        );
        if let Some((t, i)) = first_flip {
            summary += &format!(" first_flip={} t={t}", self.joints[i].name)
        }
        if let Some(t) = first_error {
            return Err(format!("unsolved t={t} {summary}"));
        }
        if flips > settings.flips {
            return Err(format!("chain flipped {summary}"));
        }
        Ok(summary)
    }
}
