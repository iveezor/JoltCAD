//! Clips for a fitted body. Feet are goals on the ground and legs are solved
//! as hinges, so a planted foot never slides and a knee never bows sideways.
use super::*;
use std::f32::consts::{PI, TAU};

pub(super) const NAMES: [&str; 9] = [
    "Idle", "Walk", "Run", "Attack", "Hit", "Jump", "Cheer", "Death", "Fly",
];
const FPS: f32 = 30.;
/// How far the heel of a walking animal is up when its toe leaves.
const HEEL: f32 = 16.;

#[derive(Clone, Copy, Default)]
struct Goal {
    shift: Vec3,
    /// Toes down in degrees, turning on the toe, or on the heel when negative.
    pitch: f32,
    held: bool,
}
#[derive(Clone, Copy)]
struct Arm {
    /// Degrees from hanging: forward, outward, and the bend of the elbow.
    fwd: f32,
    out: f32,
    bend: f32,
}
/// One moment of a clip.
#[derive(Clone)]
struct Frame {
    rot: Vec<Quat>,
    off: Vec<Vec3>,
    feet: Vec<Goal>,
    arms: Vec<Option<Arm>>,
}

pub(super) struct Actor<'a> {
    plan: &'a Plan,
    rest: Vec<Vec3>,
    parent: Vec<usize>,
    /// Size of this body next to the body the four-legged clips were made on.
    k: f32,
    /// Hip to ground.
    leg: f32,
    energy: f32,
    stride: f32,
}

pub(super) struct Clip {
    pub seconds: f32,
    pub looping: bool,
    pub tracks: Vec<Vec<(f32, Quat, Vec3)>>,
    pub note: String,
}

fn turn(x: f32, y: f32, z: f32) -> Quat {
    Quat::from_rotation_z(z.to_radians())
        * Quat::from_rotation_y(y.to_radians())
        * Quat::from_rotation_x(x.to_radians())
}
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Smooth curve through (frame, value) pairs that never overshoots a key.
fn curve(f: f32, keys: &[(f32, f32)]) -> f32 {
    let n = keys.len();
    let i = keys.partition_point(|k| k.0 <= f);
    if i == 0 {
        return keys[0].1;
    }
    if i == n {
        return keys[n - 1].1;
    }
    let slope = |a: usize| (keys[a + 1].1 - keys[a].1) / (keys[a + 1].0 - keys[a].0);
    let tangent = |a: usize| {
        if a == 0 || a == n - 1 {
            return 0.;
        }
        let (l, r) = (slope(a - 1), slope(a));
        if l * r <= 0. {
            0.
        } else {
            2. * l * r / (l + r)
        }
    };
    let (a, b) = (keys[i - 1], keys[i]);
    let h = b.0 - a.0;
    let t = (f - a.0) / h;
    let (t2, t3) = (t * t, t * t * t);
    a.1 * (2. * t3 - 3. * t2 + 1.)
        + tangent(i - 1) * h * (t3 - 2. * t2 + t)
        + b.1 * (3. * t2 - 2. * t3)
        + tangent(i) * h * (t3 - t2)
}

/// A step in place: forward travel in -0.5..0.5, height 0..1 and swing 0..1.
fn step(u: f32, duty: f32) -> (f32, f32, Option<f32>) {
    let u = u.rem_euclid(1.);
    if u < duty {
        return (0.5 - u / duty, 0., None);
    }
    let t = (u - duty) / (1. - duty);
    // Leave and meet the ground at the speed of the ground.
    let m = -(1. - duty) / duty;
    let (t2, t3) = (t * t, t * t * t);
    let x = -0.5 * (2. * t3 - 3. * t2 + 1.)
        + m * (t3 - 2. * t2 + t)
        + 0.5 * (3. * t2 - 2. * t3)
        + m * (t3 - t2);
    (x, (PI * t.powf(0.85)).sin().max(0.), Some(t))
}

impl<'a> Actor<'a> {
    pub fn new(
        plan: &'a Plan,
        rest: Vec<Vec3>,
        parent: Vec<usize>,
        energy: f32,
        stride: f32,
    ) -> Self {
        let ground = rest[0].z;
        let leg = plan
            .legs
            .iter()
            .map(|l| rest[l.bones[0]].z - ground)
            .fold(f32::INFINITY, f32::min);
        Self {
            plan,
            rest,
            parent,
            k: plan.leg / 0.571,
            leg,
            energy,
            stride,
        }
    }
    fn blank(&self) -> Frame {
        Frame {
            rot: vec![Quat::IDENTITY; self.rest.len()],
            off: vec![Vec3::ZERO; self.rest.len()],
            feet: vec![
                Goal {
                    held: true,
                    ..Goal::default()
                };
                self.plan.legs.len()
            ],
            arms: vec![None; self.plan.arms.len()],
        }
    }
    fn left(&self, joint: usize) -> f32 {
        if self.rest[joint].x > self.rest[self.plan.hips].x {
            1.
        } else {
            -1.
        }
    }
    /// Every tail joint follows the one before a little later.
    fn tail(&self, f: &mut Frame, lift: f32, sway: f32, phase: f32) {
        for (i, &j) in self.plan.tail.iter().enumerate() {
            let i = i as f32;
            f.rot[j] = turn(
                lift * (1. - 0.25 * i),
                0.,
                sway * (1. + 0.3 * i) * (phase - 0.6 * i).sin(),
            );
        }
    }
    fn ears(&self, f: &mut Frame, pitch: f32, out: f32) {
        for &e in &self.plan.ears {
            f.rot[e] = turn(pitch, self.left(e) * out, 0.);
        }
    }
    /// `up` raises the whole wing, `bend` folds the outer part after it.
    fn wing(&self, f: &mut Frame, up: f32, bend: f32, sweep: f32) {
        for w in &self.plan.wings {
            let s = self.left(w[0]);
            f.rot[w[0]] = turn(0., -s * up, s * sweep);
            f.rot[w[1]] = turn(0., -s * bend, s * sweep * 0.5);
            f.rot[w[2]] = turn(0., -s * bend * 1.2, s * sweep * 0.3);
        }
    }
    fn arm(&self, f: &mut Frame, i: usize, fwd: f32, out: f32, bend: f32) {
        if let Some(a) = f.arms.get_mut(i) {
            *a = Some(Arm { fwd, out, bend });
        }
    }
    /// Stands like a human, chest over the hips.
    fn upright(&self) -> bool {
        let up = self.rest[self.plan.chest] - self.rest[self.plan.hips];
        !self.four() && up.z > up.y.abs()
    }
    fn four(&self) -> bool {
        self.plan.legs.len() == 4
    }

    /// Global rotation and position of every joint. Legs and arms are solved
    /// here and written back as plain joint turns.
    /// Joint turns and places, and how far planted hind and front feet are out
    /// of reach. Below zero a leg that stands straight at rest has to fold.
    fn solve(&self, f: &mut Frame) -> (Vec<Quat>, Vec<Vec3>, [f32; 2]) {
        let n = self.rest.len();
        let mut g = vec![Quat::IDENTITY; n];
        let mut p = vec![Vec3::ZERO; n];
        let mut short = [f32::NEG_INFINITY; 2];
        let mut leg_of = vec![None; n];
        for (i, l) in self.plan.legs.iter().enumerate() {
            leg_of[l.bones[0]] = Some(i);
        }
        let mut arm_of = vec![None; n];
        for (i, a) in self.plan.arms.iter().enumerate() {
            arm_of[a[0]] = Some(i);
        }
        let mut done = vec![false; n];
        for j in 0..n {
            let q = self.parent[j];
            if j == 0 {
                g[0] = f.rot[0];
                p[0] = self.rest[0] + f.off[0];
                continue;
            }
            p[j] = p[q] + g[q] * (self.rest[j] - self.rest[q] + f.off[j]);
            if done[j] {
                g[j] = g[q] * f.rot[j];
                continue;
            }
            if let Some(i) = leg_of[j] {
                let [a, b, c] = self.plan.legs[i].bones;
                let goal = f.feet[i];
                let toe = self.plan.legs[i].toe;
                let ankle = self.rest[c];
                // Turn on the toe or on the heel.
                let pivot = if goal.pitch >= 0. {
                    toe
                } else {
                    Vec3::new(ankle.x, ankle.y, toe.z)
                };
                let target = |pitch: f32| {
                    let up = turn(pitch, 0., 0.) * (ankle - pivot);
                    p[0] + g[0] * (pivot + up + goal.shift - self.rest[0])
                };
                let (l1, l2) = (
                    self.rest[a].distance(self.rest[b]),
                    self.rest[b].distance(self.rest[c]),
                );
                let reach = 0.998 * (l1 + l2);
                let stands = self.rest[a].distance(self.rest[c]) / (l1 + l2);
                let straight = ease((stands - 0.94) / 0.045);
                let mut pitch = goal.pitch;
                if goal.held && pitch > 0. && straight > 0. {
                    // The heel of a straight leg stays down until the leg is
                    // stretched, and is up when the foot leaves.
                    let least = pitch * (pitch / HEEL).min(1.).powi(2);
                    let far = |pitch: f32| target(pitch).distance(p[a]) > 0.997 * reach;
                    let (mut lo, mut hi) = (least, pitch);
                    if !far(lo) {
                        hi = lo;
                    } else {
                        for _ in 0..12 {
                            let mid = 0.5 * (lo + hi);
                            *(if far(mid) { &mut lo } else { &mut hi }) = mid;
                        }
                    }
                    pitch += (hi - pitch) * straight;
                }
                let lean = turn(pitch, 0., 0.);
                let line = target(pitch) - p[a];
                let d = line.length().clamp((l1 - l2).abs() * 1.02 + 1e-6, reach);
                if goal.held {
                    let end = &mut short[usize::from(self.plan.legs[i].front)];
                    let out = line.length() - reach;
                    *end = end.max(if out > 0. { out } else { out * straight });
                }
                let e1 = line.normalize_or(Vec3::NEG_Z);
                let hint = g[0] * Vec3::new(0., self.bend(i), 0.);
                let e2 = (hint - e1 * hint.dot(e1)).normalize_or(Vec3::Y);
                let x = (l1 * l1 - l2 * l2 + d * d) / (2. * d);
                let y = (l1 * l1 - x * x).max(0.).sqrt();
                let knee = p[a] + e1 * x + e2 * y;
                let foot = p[a] + e1 * d;
                let r0 = (self.rest[b] - self.rest[a]).normalize();
                let r1 = (self.rest[c] - self.rest[b]).normalize();
                // Both bones turn in the plane of the bend, without twist.
                let axis = e1.cross(e2);
                let frame = |rest: Vec3, now: Vec3| {
                    let side = self.side(i);
                    let from = glam::Mat3::from_cols(rest, side, rest.cross(side).normalize());
                    let to = glam::Mat3::from_cols(now, axis, now.cross(axis).normalize());
                    let from = glam::Mat3::from_cols(
                        from.x_axis,
                        from.z_axis.cross(from.x_axis),
                        from.z_axis,
                    );
                    Quat::from_mat3(&(to * from.transpose())).normalize()
                };
                let (ga, gb) = (
                    frame(r0, (knee - p[a]).normalize()),
                    frame(r1, (foot - knee).normalize()),
                );
                let gc = g[0] * lean;
                f.rot[a] = (g[q].conjugate() * ga).normalize();
                f.rot[b] = (ga.conjugate() * gb).normalize();
                f.rot[c] = (gb.conjugate() * gc).normalize();
                (done[a], done[b], done[c]) = (true, true, true);
            } else if let Some((i, arm)) = arm_of[j].and_then(|i| Some((i, f.arms[i]?))) {
                let [a, b, c] = self.plan.arms[i];
                let s = self.left(a);
                let hang = |fwd: f32, out: f32| {
                    let o = out.to_radians();
                    Quat::from_rotation_x(-fwd.to_radians()) * Vec3::new(s * o.sin(), 0., -o.cos())
                };
                let r0 = (self.rest[b] - self.rest[a]).normalize();
                let r1 = (self.rest[c] - self.rest[b]).normalize();
                let chest = g[q];
                let ga = chest * Quat::from_rotation_arc(r0, hang(arm.fwd, arm.out));
                let gb =
                    chest * Quat::from_rotation_arc(r1, hang(arm.fwd + arm.bend, arm.out * 0.35));
                f.rot[a] = (g[q].conjugate() * ga).normalize();
                f.rot[b] = (ga.conjugate() * gb).normalize();
                (done[a], done[b], done[c]) = (true, true, true);
            }
            g[j] = g[q] * f.rot[j];
        }
        (g, p, short.map(|s| if s.is_finite() { s } else { 0. }))
    }
    /// Way a knee folds: from the bones where they show it, else front knees
    /// and human knees forward, hocks and bird legs backward.
    fn bend(&self, i: usize) -> f32 {
        let l = &self.plan.legs[i];
        let [a, b, c] = l.bones.map(|j| self.rest[j]);
        let t = (b - a).dot(c - a) / (c - a).length_squared();
        let off = (b - (a + (c - a) * t)).y;
        if off.abs() > 0.035 * a.distance(c) {
            off.signum()
        } else if l.front || (!self.four() && self.plan.wings.is_empty()) {
            -1.
        } else {
            1.
        }
    }
    /// Hinge axis at rest.
    fn side(&self, i: usize) -> Vec3 {
        let [a, _, c] = self.plan.legs[i].bones.map(|j| self.rest[j]);
        let e1 = (c - a).normalize_or(Vec3::NEG_Z);
        let hint = Vec3::new(0., self.bend(i), 0.);
        let e2 = (hint - e1 * hint.dot(e1)).normalize_or(Vec3::Y);
        e1.cross(e2)
    }

    pub fn clip(&self, name: &str, speed: f32) -> Res<Clip> {
        let (frames, looping) = match (name, self.four()) {
            ("Idle", _) => (144., true),
            // Heavy bodies take their time.
            ("Walk", true) => ((32. + 12. * self.plan.heft).round(), true),
            ("Walk", false) => (30., true),
            ("Run", true) => (16., true),
            ("Run", false) => (19., true),
            ("Attack", true) => (40., false),
            ("Attack", false) => (30., false),
            ("Hit", _) => (18., false),
            ("Jump", _) => (32., false),
            ("Cheer", _) => (40., false),
            ("Death", _) => (45., false),
            ("Fly", _) => (20., true),
            _ => return Err(format!("moves knows {}", NAMES.join(", "))),
        };
        if name == "Fly" && self.plan.wings.is_empty() {
            return Err("Fly needs wings, this body has none".into());
        }
        let n = frames as usize * 2;
        let pose = |i: usize| {
            let f = i as f32 * 0.5;
            // The end of a loop is its start.
            let f = if looping && i == n { 0. } else { f };
            let mut o = self.blank();
            self.play(name, f, frames, &mut o);
            o
        };
        // Sink just enough for every planted foot to be in reach, only around
        // the moment that needs it. Hips and shoulders do so on their own: a
        // body vaults over each standing leg instead of squatting on it.
        let split = self.four() && self.plan.chest != self.plan.hips;
        let lower = |o: &mut Frame, sink: [f32; 2]| {
            o.off[self.plan.hips].z -= sink[0];
            if split {
                o.off[self.plan.chest].z -= sink[1] - sink[0];
            }
        };
        let mut sink = vec![[0f32; 2]; n + 1];
        for round in 0..5 {
            let need: Vec<[f32; 2]> = (0..=n)
                .map(|i| {
                    let mut o = pose(i);
                    lower(&mut o, sink[i]);
                    let [back, front] = self.solve(&mut o).2;
                    match split {
                        true => [back, front],
                        false => [back.max(front), 0.],
                    }
                })
                .collect();
            let most = need.iter().flatten().fold(0f32, |a, b| a.max(*b));
            if most <= 1e-5 && round > 0 {
                break;
            }
            for end in 0..2 {
                // A walk keeps its standing legs long. Other clips only sink.
                let least = if name == "Walk" && round == 0 {
                    -0.05 * self.leg
                } else {
                    0.
                };
                let need: Vec<f32> = need.iter().map(|v| v[end].max(least)).collect();
                if looping && split {
                    // The largest need close by, then the mean of those.
                    let around = |v: &[f32], i: usize, r: usize| -> Vec<f32> {
                        (0..=2 * r).map(|k| v[(i + n - r + k) % n]).collect()
                    };
                    let r = (n / 28).max(1);
                    let wide: Vec<f32> = (0..n)
                        .map(|i| around(&need, i, 2 * r).into_iter().fold(least, f32::max))
                        .collect();
                    let mean = |v: &[f32]| -> Vec<f32> {
                        (0..n)
                            .map(|i| around(v, i, r).iter().sum::<f32>() / (2 * r + 1) as f32)
                            .collect()
                    };
                    let soft = mean(&mean(&wide));
                    for (i, s) in sink.iter_mut().enumerate() {
                        s[end] += soft[i % n] + 0.05 * soft[i % n].max(0.) + 1e-5;
                    }
                    continue;
                }
                let most = need.iter().fold(0f32, |a, b| a.max(*b));
                for (i, s) in sink.iter_mut().enumerate() {
                    s[end] += if looping {
                        most * 1.15 + 1e-5
                    } else {
                        let wide = 10f32.min(i as f32).min((n - i) as f32);
                        let near = |j: usize| {
                            let t = (j as f32 - i as f32).abs() / (wide + 1.);
                            (1. - t * t).max(0.).powi(2)
                        };
                        (0..=n)
                            .map(|j| {
                                (need[j] * 1.2 + if need[j] > 0. { 2e-5 } else { 0. }) * near(j)
                            })
                            .fold(0., f32::max)
                    };
                }
            }
        }
        let deep = sink.iter().flatten().fold(0f32, |a, b| a.max(*b));
        let mut tracks = vec![Vec::with_capacity(n + 1); self.rest.len()];
        let (mut slip, mut low) = (0f32, 0f32);
        let mut last: Vec<Option<Vec3>> = vec![None; self.plan.legs.len()];
        let rate = self.travel(name, frames);
        for (i, sink) in sink.iter().enumerate() {
            let mut o = pose(i);
            lower(&mut o, *sink);
            let (g, p, _) = self.solve(&mut o);
            let t = i as f32 * 0.5 / FPS / speed;
            for (j, track) in tracks.iter_mut().enumerate() {
                track.push((t, o.rot[j], o.off[j]));
            }
            for (k, l) in self.plan.legs.iter().enumerate() {
                let c = l.bones[2];
                let toe = p[c] + g[c] * (l.toe - self.rest[c]);
                low = low.min(toe.z - l.toe.z);
                let goal = o.feet[k];
                // Against ground that moves back under a body in place.
                if goal.held && goal.pitch >= 0. {
                    if let Some(q) = last[k] {
                        let moved = toe - q - Vec3::new(0., rate / FPS * 0.5, 0.);
                        if looping {
                            slip = slip.max(moved.length());
                        }
                    }
                    last[k] = Some(toe);
                } else {
                    last[k] = None;
                }
            }
        }
        for t in &mut tracks {
            thin(t);
        }
        let seconds = frames / FPS / speed;
        let mut note = format!("{name} {seconds:.2}s");
        if rate > 0. {
            note += &format!(" at {:.2} m/s", rate * speed);
        }
        if looping && rate > 0. {
            note += &format!(", feet slip {:.1} mm", slip * 1e3);
        }
        if low < -0.01 * self.leg {
            note += &format!(", toes {:.0} mm under ground", -low * 1e3);
        }
        if deep > 0.12 * self.leg {
            note += ", deep crouch, lower stride";
        }
        Ok(Clip {
            seconds,
            looping,
            tracks,
            note,
        })
    }

    fn gait(&self, name: &str) -> Option<(f32, f32)> {
        // Travel of a planted foot and its share of the cycle.
        let r = match (name, self.four()) {
            ("Walk", true) => (
                0.3 * self.k * (1. - 0.12 * self.plan.heft),
                0.6 + 0.06 * self.plan.heft,
            ),
            ("Walk", false) => (0.62 * self.leg, 0.6),
            ("Run", true) => (0.42 * self.k, 0.4),
            ("Run", false) => (0.78 * self.leg, 0.38),
            _ => return None,
        };
        Some((r.0 * self.stride, r.1))
    }
    fn travel(&self, name: &str, frames: f32) -> f32 {
        self.gait(name)
            .map_or(0., |(s, duty)| s / (duty * frames / FPS))
    }

    fn play(&self, name: &str, f: f32, frames: f32, o: &mut Frame) {
        let a = TAU * f / frames;
        for i in 0..self.plan.arms.len() {
            if self.plan.hang > 0. {
                self.arm(o, i, 2., self.plan.hang, 14.);
            }
        }
        match name {
            "Idle" => self.idle(a, o),
            "Walk" if self.four() => self.walk4(f / frames, a, o),
            "Run" if self.four() => self.run4(f / frames, a, o),
            "Walk" => self.walk2(f / frames, a, o),
            "Run" => self.run2(f / frames, a, o),
            "Attack" if self.four() => self.attack4(f, o),
            "Attack" => self.attack2(f, o),
            "Hit" => self.hit(f, o),
            "Jump" => self.hop(f, 32., 0.55, false, o),
            "Cheer" => self.hop(f, 40., 0.45, true, o),
            "Death" => self.death(f, o),
            _ => self.fly(a, o),
        }
    }
    fn trunk(&self, o: &mut Frame, j: usize, x: f32, y: f32, z: f32) {
        let e = self.energy;
        // Joints that do the work of two get both turns.
        o.rot[j] *= turn(x * e, y * e, z * e);
    }

    fn idle(&self, a: f32, o: &mut Frame) {
        let p = self.plan;
        let e = self.energy;
        // Out, a while there and back, once in the loop.
        let bump = |from: f32, to: f32, edge: f32| {
            let u = a / std::f32::consts::TAU;
            let ease = |x: f32| {
                let x = x.clamp(0., 1.);
                x * x * (3. - 2. * x)
            };
            ease((u - from) / edge) * ease((to - u) / edge)
        };
        // A look to one side, later a shorter one down the other way, ears
        // first, and the body leans after the head.
        let look = bump(0.16, 0.47, 0.07) - 0.55 * bump(0.6, 0.86, 0.08);
        let lean = bump(0.2, 0.54, 0.12) - 0.55 * bump(0.64, 0.93, 0.12);
        let flick = bump(0.13, 0.19, 0.02) + bump(0.57, 0.63, 0.02);
        let once = a;
        let a = 2. * a;
        // Breath only ever sinks, a straight leg cannot stretch.
        let breath = 0.5 - 0.5 * a.cos();
        // Straight legs show even a small drop in the knees.
        let size = if self.four() {
            0.016 * self.k
        } else {
            0.006 * self.leg
        };
        o.off[p.hips].z = -size * breath * e;
        self.trunk(o, p.chest, -5.2 * breath, 0., 7. * lean);
        self.trunk(o, p.spine, 2.4 * breath, 3. * lean, 4. * lean);
        self.trunk(o, p.neck, -2.6 * a.sin(), 0., 11. * look);
        self.trunk(
            o,
            p.head,
            3. * (a - 0.5).sin() + 5. * look.abs(),
            6. * look,
            24. * look,
        );
        // A hand lifts a little as the head turns back.
        let rouse = bump(0.44, 0.7, 0.1);
        if !self.four() {
            // The weight goes from one leg to the other, the chest stays over it.
            let over = once.sin() * e;
            o.off[p.hips].x = 0.05 * self.leg * over;
            self.trunk(o, p.hips, 0., 2.6 * over, 3. * over);
            for i in 0..p.arms.len() {
                if p.hang > 0. {
                    self.arm(
                        o,
                        i,
                        3. + 2.5 * (a - 0.6).sin() + 3.5 * lean,
                        p.hang + 2. * breath,
                        11. + 4. * breath + 5. * rouse,
                    );
                } else {
                    let j = p.arms[i];
                    o.rot[j[0]] = turn(-3. * breath, 0., 0.);
                    o.rot[j[1]] = turn(-4. * breath, 0., 0.);
                }
            }
        }
        self.tail(o, 3., 13. * e, a);
        self.ears(o, 3. * (a - 1.).sin() - 14. * flick, 1.5 * breath);
        let settle = bump(0.5, 0.62, 0.04);
        self.wing(
            o,
            (3. * breath + 9. * settle) * e,
            (2. * breath + 5. * settle) * e,
            0.,
        );
    }

    fn walk4(&self, u: f32, a: f32, o: &mut Frame) {
        let p = self.plan;
        let (s, duty) = self.gait("Walk").unwrap();
        for (i, l) in p.legs.iter().enumerate() {
            // Back left, front left, back right, front right.
            let phase = match (l.front, l.side) {
                (false, Side::Left) => 0.,
                (true, Side::Left) => 0.25,
                (false, Side::Right) => 0.5,
                (true, Side::Right) => 0.75,
            };
            let (x, up, swing) = step(u + phase, duty);
            // The heel leaves first, so the leg behind the body stays long.
            let roll = HEEL * ease(((u + phase).rem_euclid(1.) / duty - 0.6) / 0.4);
            // A thick leg that folds far pinches at the knee.
            let slim = 1. - 0.35 * p.heft;
            o.feet[i] = Goal {
                // Just clear of the ground, as in a real walk. Hind feet stay lower.
                shift: Vec3::new(
                    0.,
                    -x * s,
                    if l.front { 0.105 } else { 0.06 } * self.k * up * self.energy * slim,
                ),
                pitch: swing.map_or(roll, |t| {
                    // The paw hangs from the wrist until it reaches out again.
                    let hang = if l.front { 46. } else { 32. };
                    HEEL * (1. - ease(t / 0.7)) + hang * slim * (PI * t).sin() * (1. - 0.6 * t)
                }),
                held: swing.is_none(),
            };
        }
        // Hips and shoulders swing against each other, the head nods with every
        // front step and looks where it goes.
        let e = self.energy;
        let slow = 1. + 0.3 * p.heft;
        o.off[p.hips].z = 0.014 * self.k * (2. * a).cos() * e;
        self.trunk(o, p.hips, 0., 3. * slow * a.sin(), 5. * slow * a.sin());
        self.trunk(o, p.spine, 0., -a.sin(), -3. * slow * a.sin());
        self.trunk(
            o,
            p.chest,
            1.2 * (2. * a).sin(),
            -3. * slow * a.sin(),
            -5. * a.sin(),
        );
        self.trunk(o, p.neck, 6. * (2. * a + 0.3).cos(), 0., -1.5 * a.sin());
        self.trunk(o, p.head, -2.5 * (2. * a - 0.4).cos(), 0., 4. * a.sin());
        self.tail(o, 5., 14. * e, a + 1.);
        self.ears(o, 3. * (2. * a).sin(), 0.);
        self.wing(o, 3. * (2. * a).sin(), 2. * (2. * a - 0.8).sin(), 0.);
    }

    fn run4(&self, u: f32, a: f32, o: &mut Frame) {
        let p = self.plan;
        let e = self.energy;
        let (s, duty) = self.gait("Run").unwrap();
        for (i, l) in p.legs.iter().enumerate() {
            // Back pair pushes, front pair catches.
            let phase = match (l.front, l.side) {
                (false, Side::Left) => 0.,
                (false, Side::Right) => 0.92,
                (true, Side::Left) => 0.5,
                (true, Side::Right) => 0.42,
            };
            let (x, up, swing) = step(u + phase, duty);
            o.feet[i] = Goal {
                shift: Vec3::new(0., -x * s, 0.17 * self.k * up * e),
                pitch: swing.map_or(0., |t| 40. * (PI * t).sin() * (1. - 0.5 * t)),
                held: swing.is_none(),
            };
        }
        let bend = (a - 0.6).sin();
        o.off[p.hips].z = 0.03 * self.k * (2. * a + 0.4).cos() * e;
        self.trunk(o, p.hips, 6. * bend, 0., 0.);
        self.trunk(o, p.spine, -6. * bend, 0., 0.);
        self.trunk(o, p.chest, -7. * bend, 0., 0.);
        self.trunk(o, p.neck, 6. + 4. * bend, 0., 0.);
        self.trunk(o, p.head, -4. + 5. * (a - 1.).sin(), 0., 0.);
        for (i, &j) in p.tail.iter().enumerate() {
            o.rot[j] = turn((8. + 9. * (a - 0.7 * i as f32).sin()) * e, 0., 4. * a.sin());
        }
        self.ears(o, 14. + 6. * (a - 1.).sin(), 0.);
        self.wing(o, 6. * a.sin() * e, 5. * (a - 0.8).sin(), 0.);
    }

    fn walk2(&self, u: f32, a: f32, o: &mut Frame) {
        let p = self.plan;
        let e = self.energy;
        let (s, duty) = self.gait("Walk").unwrap();
        // Short legs under a big body waddle.
        let short = (1. - self.leg / (0.5 * p.tall)).clamp(0., 0.7);
        for (i, l) in p.legs.iter().enumerate() {
            let phase = if l.side == Side::Left { 0. } else { 0.5 };
            let v = (u + phase).rem_euclid(1.);
            let (x, up, swing) = step(v, duty);
            let pitch = match swing {
                None => {
                    -14. * (1. - ease(v / (0.14 * duty))) + 30. * ease((v / duty - 0.68) / 0.32)
                }
                Some(t) => 30. + 11. * (PI * t).sin() - 44. * ease((t - 0.08) / 0.8),
            } * (1. - 0.6 * short);
            // Turning on the toe already lifts the ankle.
            o.feet[i] = Goal {
                shift: Vec3::new(0., -x * s, 0.075 * self.leg * up * e),
                pitch,
                held: swing.is_none(),
            };
        }
        let beat = a - 0.3;
        o.off[p.hips] = Vec3::new(
            (0.02 + 0.05 * short) * self.leg * beat.sin(),
            0.,
            -0.016 * self.leg * (2. * beat).cos(),
        );
        let roll = 2.5 + 6. * short;
        self.trunk(o, p.hips, 2., -roll * beat.sin(), -5. * a.cos());
        self.trunk(o, p.spine, 0., 0.6 * roll * beat.sin(), 5. * a.cos());
        self.trunk(o, p.chest, 1., 0.5 * roll * beat.sin(), 5. * a.cos());
        self.trunk(o, p.neck, -1., 0., -2.5 * a.cos());
        self.trunk(
            o,
            p.head,
            -1. + 1.5 * (2. * a).cos(),
            -0.2 * roll * beat.sin(),
            -2.5 * a.cos(),
        );
        for i in 0..p.arms.len() {
            let s = self.left(p.arms[i][0]);
            let back = s * a.cos();
            if p.hang > 0. {
                self.arm(o, i, -24. * back * e, p.hang, 17. - 10. * back);
            } else {
                let j = p.arms[i];
                o.rot[j[0]] = turn(10. * back * e, 0., 0.);
                o.rot[j[1]] = turn(-6. - 5. * back, 0., 0.);
            }
        }
        self.tail(o, 4., 8. * e, a + 0.6);
        self.ears(o, 4. * (2. * a - 0.8).sin(), 0.);
        self.wing(o, 5. * (2. * a).sin() * e, 4. * (2. * a - 0.8).sin(), 0.);
    }

    fn run2(&self, u: f32, a: f32, o: &mut Frame) {
        let p = self.plan;
        let e = self.energy;
        let (s, duty) = self.gait("Run").unwrap();
        let short = (1. - self.leg / (0.5 * p.tall)).clamp(0., 0.7);
        for (i, l) in p.legs.iter().enumerate() {
            let phase = if l.side == Side::Left { 0. } else { 0.5 };
            let v = (u + phase).rem_euclid(1.);
            let (x, up, swing) = step(v, duty);
            let pitch = match swing {
                None => 38. * ease((v / duty - 0.45) / 0.55),
                Some(t) => 38. + 24. * (PI * t).sin() - 38. * ease((t - 0.35) / 0.65),
            } * (1. - 0.5 * short);
            o.feet[i] = Goal {
                shift: Vec3::new(0., -(x - 0.08) * s, 0.26 * self.leg * up * e),
                pitch,
                held: swing.is_none(),
            };
        }
        // Lowest in the middle of a stance, highest in the air.
        let low = 2. * (a - TAU * 0.5 * duty);
        o.off[p.hips].z = -0.045 * self.leg * low.cos() * e;
        let lean = if self.upright() { 1. } else { 0.3 };
        self.trunk(o, p.hips, 7. * lean, -2. * a.sin(), -8. * a.cos());
        self.trunk(o, p.spine, 4. * lean, 0., 8. * a.cos());
        self.trunk(o, p.chest, 3. * lean, 0., 9. * a.cos());
        self.trunk(o, p.neck, -5. * lean, 0., -4. * a.cos());
        self.trunk(o, p.head, -6. * lean + 2. * low.cos(), 0., -5. * a.cos());
        for i in 0..p.arms.len() {
            let s = self.left(p.arms[i][0]);
            let back = s * a.cos();
            if p.hang > 0. {
                self.arm(o, i, -6. - 38. * back * e, p.hang + 4., 82. - 14. * back);
            } else {
                let j = p.arms[i];
                o.rot[j[0]] = turn(16. * back * e, 0., 0.);
                o.rot[j[1]] = turn(-12. - 8. * back, 0., 0.);
            }
        }
        for (i, &j) in p.tail.iter().enumerate() {
            o.rot[j] = turn(
                6. * (low - 0.8 * i as f32).sin() * e,
                0.,
                5. * (a - 0.5 * i as f32).sin(),
            );
        }
        self.ears(o, 10. + 6. * (low - 0.8).sin(), 0.);
        self.wing(o, 10. + 14. * low.sin() * e, 8. * (low - 0.8).sin(), 0.);
    }

    /// Crouch, pounce, bite and return.
    fn attack4(&self, f: f32, o: &mut Frame) {
        let (p, k) = (self.plan, self.k);
        let c = |keys: &[(f32, f32)]| curve(f, keys);
        o.off[0] = Vec3::new(
            0.,
            c(&[
                (0., 0.),
                (8., 0.06),
                (14., -0.38),
                (18., -0.40),
                (30., -0.05),
                (40., 0.),
            ]),
            c(&[(0., 0.), (8., 0.), (14., 0.05), (18., 0.), (40., 0.)]),
        ) * k;
        o.off[p.hips].z = k * c(&[
            (0., 0.),
            (8., -0.07),
            (14., 0.04),
            (18., 0.),
            (22., -0.02),
            (30., 0.),
            (40., 0.),
        ]);
        self.trunk(
            o,
            p.chest,
            c(&[
                (0., 0.),
                (8., 6.),
                (14., -8.),
                (18., 4.),
                (30., 0.),
                (40., 0.),
            ]),
            0.,
            0.,
        );
        self.trunk(
            o,
            p.neck,
            c(&[(0., 0.), (8., 8.), (14., -10.), (17., 6.), (40., 0.)]),
            0.,
            0.,
        );
        self.trunk(
            o,
            p.head,
            c(&[
                (0., 0.),
                (8., 12.),
                (14., -18.),
                (17., 24.),
                (22., 16.),
                (30., 2.),
                (40., 0.),
            ]),
            0.,
            0.,
        );
        let lift = c(&[(0., 0.), (8., 18.), (14., -10.), (24., 0.), (40., 0.)]);
        for (i, &j) in p.tail.iter().enumerate() {
            o.rot[j] = turn(lift * (1. - 0.4 * i as f32).max(0.), 0., 0.);
        }
        self.ears(
            o,
            c(&[(0., 0.), (8., 20.), (14., -8.), (22., 6.), (40., 0.)]),
            0.,
        );
        self.wing(
            o,
            c(&[(0., 0.), (8., 14.), (16., -18.), (28., 4.), (40., 0.)]),
            c(&[(0., 0.), (10., 10.), (18., -14.), (40., 0.)]),
            0.,
        );
        for (i, l) in p.legs.iter().enumerate() {
            let left = l.side == Side::Left;
            let shift = if l.front {
                let (y, z) = if left { (-0.16, 0.20) } else { (-0.12, 0.16) };
                Vec3::new(
                    0.,
                    c(&[
                        (0., 0.),
                        (8., -0.06),
                        (14., y),
                        (18., 0.),
                        (30., 0.02),
                        (40., 0.),
                    ]),
                    c(&[
                        (0., 0.),
                        (8., 0.),
                        (14., z),
                        (18., 0.),
                        (24., 0.),
                        (30., if left { 0.04 } else { 0. }),
                        (40., 0.),
                    ]),
                )
            } else {
                Vec3::new(
                    0.,
                    c(&[
                        (0., 0.),
                        (8., -0.06),
                        (14., 0.30),
                        (18., 0.33),
                        (30., 0.02),
                        (40., 0.),
                    ]),
                    c(&[
                        (0., 0.),
                        (8., 0.),
                        (14., 0.02),
                        (18., 0.),
                        (24., 0.),
                        (30., if left { 0.05 } else { 0. }),
                        (40., 0.),
                    ]),
                )
            };
            o.feet[i] = Goal {
                shift: shift * k,
                pitch: (shift.z * 90.).min(20.),
                held: shift.z < 0.005,
            };
        }
    }

    /// Wind up, strike with a step, and settle. Arms swing, a body without
    /// free arms strikes with its head.
    fn attack2(&self, f: f32, o: &mut Frame) {
        let (p, l) = (self.plan, self.leg);
        let c = |keys: &[(f32, f32)]| curve(f, keys);
        let strike = c(&[(0., 0.), (8., -1.), (12., 1.), (17., 0.9), (30., 0.)]);
        let punch = p.hang > 0. && p.arms.len() == 2;
        o.off[p.hips] = Vec3::new(
            0.,
            c(&[(0., 0.), (8., 0.08), (12., -0.22), (18., -0.2), (30., 0.)]) * l,
            c(&[(0., 0.), (8., -0.06), (12., -0.07), (18., -0.05), (30., 0.)]) * l,
        );
        let yaw = if punch { 24. } else { 4. };
        self.trunk(o, p.hips, 3. * strike, 0., 0.35 * yaw * strike);
        self.trunk(o, p.spine, 5. * strike, 0., 0.4 * yaw * strike);
        self.trunk(o, p.chest, 6. * strike, 0., 0.6 * yaw * strike);
        let bite = if punch { 0.3 } else { 1. };
        self.trunk(o, p.neck, 14. * strike * bite, 0., -0.5 * yaw * strike);
        self.trunk(
            o,
            p.head,
            bite * c(&[(0., 0.), (8., -22.), (12., 16.), (16., 8.), (30., 0.)]),
            0.,
            -0.7 * yaw * strike,
        );
        for i in 0..p.arms.len() {
            let right = self.left(p.arms[i][0]) < 0.;
            if punch && right {
                self.arm(
                    o,
                    i,
                    c(&[(0., 2.), (8., -48.), (12., 92.), (17., 84.), (30., 2.)]),
                    c(&[(0., p.hang), (8., p.hang + 26.), (12., 4.), (30., p.hang)]),
                    c(&[(0., 14.), (8., 118.), (12., 4.), (17., 12.), (30., 14.)]),
                );
            } else if punch {
                self.arm(
                    o,
                    i,
                    c(&[(0., 2.), (8., 48.), (12., -24.), (18., -18.), (30., 2.)]),
                    p.hang + 6.,
                    c(&[(0., 14.), (8., 84.), (12., 96.), (18., 90.), (30., 14.)]),
                );
            } else {
                let j = p.arms[i];
                let x = c(&[(0., 0.), (8., 24.), (12., -44.), (17., -30.), (30., 0.)]);
                if p.hang > 0. {
                    self.arm(o, i, -x, p.hang + 8., 20.);
                } else {
                    o.rot[j[0]] = turn(x, 0., 0.);
                    o.rot[j[1]] = turn(0.5 * x, 0., 0.);
                }
            }
        }
        for (i, g) in p.legs.iter().enumerate() {
            // The left foot steps into the strike.
            if g.side == Side::Left {
                let y = c(&[
                    (0., 0.),
                    (6., 0.),
                    (12., -0.36),
                    (20., -0.36),
                    (28., 0.),
                    (30., 0.),
                ]);
                let z = c(&[
                    (0., 0.),
                    (6., 0.),
                    (9., 0.12),
                    (12., 0.),
                    (20., 0.),
                    (24., 0.09),
                    (28., 0.),
                ]);
                o.feet[i] = Goal {
                    shift: Vec3::new(0., y, z) * l,
                    pitch: z * 120.,
                    held: z < 0.005,
                };
            } else {
                o.feet[i].pitch = 26. * strike.max(0.);
            }
        }
        for (i, &j) in p.tail.iter().enumerate() {
            o.rot[j] = turn(-10. * strike, 0., 8. * strike * (1. - 0.3 * i as f32));
        }
        self.ears(o, 14. * strike.abs(), 0.);
        self.wing(
            o,
            c(&[(0., 0.), (8., 34.), (13., -26.), (20., -8.), (30., 0.)]),
            c(&[(0., 0.), (9., 14.), (15., -18.), (30., 0.)]),
            0.,
        );
    }

    fn hit(&self, f: f32, o: &mut Frame) {
        let p = self.plan;
        let c = |keys: &[(f32, f32)]| curve(f, keys);
        let blow = c(&[(0., 0.), (3., 1.), (9., 0.25), (18., 0.)]);
        if self.four() {
            // Feet stay while the body is thrown back over them.
            o.off[p.hips] = Vec3::new(0., 0.07 * blow, -0.045 * blow) * self.k;
            self.trunk(o, p.chest, -6. * blow, 0., 4. * blow);
            self.trunk(o, p.neck, -10. * blow, 0., 0.);
            self.trunk(
                o,
                p.head,
                c(&[(0., 0.), (3., -14.), (9., -4.), (18., 0.)]),
                0.,
                -6. * blow,
            );
        } else {
            o.off[p.hips] = Vec3::new(0., 0.12 * blow, -0.07 * blow) * self.leg;
            self.trunk(o, p.hips, 4. * blow, 0., 6. * blow);
            self.trunk(o, p.spine, -9. * blow, 0., 5. * blow);
            self.trunk(o, p.chest, -12. * blow, 0., 6. * blow);
            self.trunk(o, p.neck, 8. * blow, 0., 0.);
            self.trunk(
                o,
                p.head,
                c(&[(0., 0.), (3., -10.), (6., 16.), (18., 0.)]),
                0.,
                -8. * blow,
            );
            for i in 0..p.arms.len() {
                if p.hang > 0. {
                    self.arm(o, i, 2. + 34. * blow, p.hang + 22. * blow, 14. + 50. * blow);
                } else {
                    o.rot[p.arms[i][0]] = turn(-20. * blow, 0., 0.);
                }
            }
        }
        for (i, &j) in p.tail.iter().enumerate() {
            o.rot[j] = turn(-14. * blow * (1. - 0.25 * i as f32), 0., 0.);
        }
        self.ears(o, 26. * blow, 0.);
        self.wing(o, 20. * blow, 16. * blow, 0.);
    }

    /// Crouch, leap and land with a squash.
    fn hop(&self, f: f32, end: f32, high: f32, cheer: bool, o: &mut Frame) {
        let p = self.plan;
        let s = if self.four() {
            self.k * 0.571
        } else {
            self.leg
        };
        let e = self.energy;
        let c = |keys: &[(f32, f32)]| curve(f, keys);
        let (up, land) = (9., 21.);
        let air = ((f - up) / (land - up)).clamp(0., 1.);
        // Free fall, so time in the air looks like weight.
        let z = 4. * air * (1. - air) * high * s * e;
        o.off[0].z = z;
        let squash = c(&[
            (0., 0.),
            (6., 1.),
            (up, 0.),
            (land, 0.),
            (land + 4., 0.85),
            (end, 0.),
        ]);
        o.off[p.hips].z = -0.17 * s * squash;
        let stretch = (PI * air).sin();
        let k = if self.four() { 0.6 } else { 1. };
        self.trunk(o, p.hips, 6. * squash * k, 0., 0.);
        self.trunk(o, p.spine, 7. * squash * k - 3. * stretch, 0., 0.);
        self.trunk(o, p.chest, 7. * squash * k - 6. * stretch, 0., 0.);
        self.trunk(o, p.neck, 4. * squash - 6. * stretch, 0., 0.);
        self.trunk(o, p.head, 5. * squash - 12. * stretch, 0., 0.);
        for i in 0..p.arms.len() {
            let raise = if cheer {
                c(&[
                    (0., 0.),
                    (6., -0.25),
                    (13., 1.),
                    (24., 0.9),
                    (30., 1.),
                    (end, 0.),
                ])
            } else {
                c(&[
                    (0., 0.),
                    (6., -0.35),
                    (13., 0.55),
                    (land, 0.35),
                    (land + 5., 0.1),
                    (end, 0.),
                ])
            };
            if p.hang > 0. {
                self.arm(
                    o,
                    i,
                    2. + 158. * raise,
                    p.hang + 14. * raise.max(0.),
                    14. + 14. * squash,
                );
            } else {
                o.rot[p.arms[i][0]] = turn(-40. * raise, 0., 0.);
            }
        }
        for (i, l) in p.legs.iter().enumerate() {
            let tuck = if l.front { 0.3 } else { 0.24 } * stretch * s;
            let y = if l.front { 0.05 } else { 0.03 } * stretch * s;
            o.feet[i] = Goal {
                shift: Vec3::new(0., y, tuck),
                pitch: 34. * stretch,
                held: air <= 0. || air >= 1.,
            };
        }
        for (i, &j) in p.tail.iter().enumerate() {
            let lag = curve(
                f - 1.5 * i as f32,
                &[
                    (0., 0.),
                    (6., -8.),
                    (13., 22.),
                    (land, 16.),
                    (land + 5., -10.),
                    (end - 5., 0.),
                ],
            );
            o.rot[j] = turn(
                lag * e,
                0.,
                if cheer {
                    10. * (f * 0.5).sin() * stretch
                } else {
                    0.
                },
            );
        }
        self.ears(o, 16. * squash - 14. * stretch, 0.);
        let flap = c(&[
            (0., 0.),
            (7., 38.),
            (13., -30.),
            (18., 22.),
            (24., -10.),
            (end, 0.),
        ]);
        self.wing(o, flap * e, 0.6 * flap, 0.);
    }

    /// Upright bodies fall on their back, others and those with a tail roll
    /// onto a side.
    fn death(&self, f: f32, o: &mut Frame) {
        let p = self.plan;
        let c = |keys: &[(f32, f32)]| curve(f, keys);
        let fall = c(&[
            (0., 0.),
            (6., 0.04),
            (20., 1.),
            (24., 0.95),
            (28., 1.),
            (45., 1.),
        ]);
        let limp = c(&[(0., 0.), (8., 0.3), (22., 1.), (45., 1.)]);
        let ground = self.rest[0].z;
        let roll = !self.upright() || !p.tail.is_empty();
        if roll {
            o.rot[0] = turn(0., 88. * fall, 0.);
            // The flank comes to rest on the ground.
            o.off[0] = Vec3::new(-0.5 * (self.rest[p.hips].z - ground), 0., p.girth) * fall;
        } else {
            o.rot[0] = turn(-88. * fall, 0., 0.);
            o.off[0].z = p.girth * fall;
        }
        self.trunk(o, p.neck, 10. * limp, 0., 0.);
        self.trunk(o, p.head, 12. * limp, 8. * limp, 0.);
        self.trunk(o, p.chest, 4. * limp, 0., 0.);
        for (i, l) in p.legs.iter().enumerate() {
            let left = l.side == Side::Left;
            let k = if left { 1. } else { 0.55 };
            let y = if l.front { -0.12 } else { 0.1 } * k;
            // Legs under a body on its side lie beside it, not in the ground.
            let wide = self.rest[l.bones[2]].x - self.rest[p.hips].x;
            let x = if roll && left {
                (0.6 * p.girth - wide).min(0.)
            } else {
                0.
            };
            o.feet[i] = Goal {
                shift: Vec3::new(x / self.leg, y, 0.13 * k) * self.leg * limp,
                pitch: 24. * limp,
                held: false,
            };
        }
        for i in 0..p.arms.len() {
            if p.hang > 0. {
                let l = if i == 0 { 1. } else { 0.7 };
                self.arm(
                    o,
                    i,
                    2. - 6. * limp,
                    p.hang + 46. * limp * l,
                    14. + 10. * limp,
                );
            }
        }
        for (i, &j) in p.tail.iter().enumerate() {
            o.rot[j] = turn(-6. * limp, 0., 6. * limp * (i as f32 * 0.5));
        }
        self.ears(o, 24. * limp, 0.);
        self.wing(o, -10. * limp, -14. * limp, 0.);
        if roll {
            // The wing under the body folds flat along it.
            for w in p.wings.iter().filter(|w| self.left(w[0]) > 0.) {
                let d = self.rest[w[2]] - self.rest[w[0]];
                let rest = d.z.atan2(d.x.abs()).to_degrees();
                let flat = if rest > 0. { 88. } else { -88. };
                o.rot[w[0]] = turn(0., -(flat - rest) * limp, 0.);
                o.rot[w[1]] = Quat::IDENTITY;
                o.rot[w[2]] = Quat::IDENTITY;
            }
        }
    }

    fn fly(&self, a: f32, o: &mut Frame) {
        let p = self.plan;
        let e = self.energy;
        let s = self.leg;
        // Down strokes are quicker than up strokes and lift the body.
        let b = a + 0.35 * a.sin();
        o.off[0].z = 0.6 * s;
        o.off[p.hips].z = -0.16 * s * (b - 0.5).cos() * e;
        self.wing(
            o,
            46. * b.cos() * e,
            // The outer wing trails: folded on the way up, spread going down.
            -8. + 27. * (b - 1.).cos() * e,
            5. * b.sin(),
        );
        let upright = self.upright();
        self.trunk(
            o,
            p.hips,
            if upright { 12. } else { -2. } + 2. * b.sin(),
            0.,
            0.,
        );
        self.trunk(o, p.chest, 3. * (b - 0.4).sin(), 0., 0.);
        self.trunk(o, p.neck, -4. - 2. * (b - 0.8).sin(), 0., 0.);
        self.trunk(
            o,
            p.head,
            if upright { -8. } else { 2. } - 2. * (b - 1.).sin(),
            0.,
            0.,
        );
        for (i, l) in p.legs.iter().enumerate() {
            let sway = 0.03 * (b - 1.2 - 0.4 * i as f32).sin();
            let (y, z) = if l.front { (0.1, 0.34) } else { (0.2, 0.2) };
            o.feet[i] = Goal {
                shift: Vec3::new(0., y + sway, z + sway) * s,
                pitch: 46.,
                held: false,
            };
        }
        for (i, &j) in p.tail.iter().enumerate() {
            o.rot[j] = turn(
                -3. + 7. * (b - 1. - 0.6 * i as f32).sin() * e,
                0.,
                3. * a.sin(),
            );
        }
        self.ears(o, 10. + 5. * (b - 1.).sin(), 0.);
    }
}

/// Drop keys that a straight blend between the others already gives.
pub(super) fn thin(track: &mut Vec<(f32, Quat, Vec3)>) {
    if track.len() < 3 {
        return;
    }
    let fits = |a: usize, b: usize| {
        let (p, q) = (track[a], track[b]);
        (a + 1..b).all(|i| {
            let k = track[i];
            let t = (k.0 - p.0) / (q.0 - p.0);
            let r = p.1.slerp(q.1, t);
            r.dot(k.1).abs() > 1. - 1.2e-7 * 9. && p.2.lerp(q.2, t).distance(k.2) < 1e-4
        })
    };
    let mut keep = vec![0];
    let mut a = 0;
    while a + 1 < track.len() {
        let mut b = a + 1;
        while b + 1 < track.len() && b - a < 24 && fits(a, b + 1) {
            b += 1;
        }
        keep.push(b);
        a = b;
    }
    let still = keep.len() == 2
        && track[0].1.dot(track[track.len() - 1].1).abs() > 0.999_999
        && track[0].1.w.abs() > 0.999_999
        && track[0].2.length() < 1e-6;
    let mut n = 0;
    let mut k = keep.into_iter().peekable();
    track.retain(|_| {
        let yes = k.peek() == Some(&n);
        if yes {
            k.next();
        }
        n += 1;
        yes
    });
    if still {
        track.clear();
    }
}
