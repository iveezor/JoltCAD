//! Bounded, offline search on authored clips. No learned data or runtime controller.
use super::{Clip, Key, Quat, Res, Rig, Vec3, identifier, number};
use std::sync::Arc;

struct Pose {
    rot: Quat,
    turn: Quat,
    position: Vec3,
    travel: Vec3,
}

impl Pose {
    fn distance(&self, b: &Self) -> f32 {
        // Quaternion signs are interchangeable. Compare 100 ms of predicted
        // travel and turn as well as the current pose.
        let chord = |p: Quat, q: Quat| 1. - p.dot(q).abs().min(1.);
        self.position.distance_squared(b.position)
            + self.travel.distance_squared(b.travel)
            + chord(self.rot, b.rot)
            + chord(self.turn, b.turn)
    }
}

struct Pick {
    name: String,
    time: f32,
    score: f32,
    fade: f32,
    fps: f32,
}

impl Rig {
    fn features(&self, c: &Clip, time: f32) -> Vec<Pose> {
        let dt = 0.1_f32.min(c.seconds);
        let a = time.min(c.seconds - dt);
        let b = a + dt;
        let world = self.transforms_at(c, time);
        let start = self.transforms_at(c, a);
        let end = self.transforms_at(c, b);
        let root = c.sample(0, time).1;
        self.joints
            .iter()
            .enumerate()
            .map(|(i, j)| Pose {
                rot: c.sample(i, time).0,
                turn: c.sample(i, a).0.inverse() * c.sample(i, b).0,
                position: world[i].transform_point3(j.origin) - root,
                travel: end[i].transform_point3(j.origin) - start[i].transform_point3(j.origin),
            })
            .collect()
    }

    fn pick(&self, from: &str, cut: f32, target: &str, opts: &[&str]) -> Res<Pick> {
        let fade = number(opts.first().unwrap_or(&"0.2"))?;
        let fps = number(opts.get(1).unwrap_or(&"30"))?;
        if opts.len() > 2
            || !(0.01..=10.).contains(&fade)
            || !(1.0..=60.).contains(&fps)
            || fps.fract() != 0.
        {
            return Err("expected [fade=0.2 [fps=30]], fade 0.01..10, integer fps 1..60".into());
        }
        let a = self.clip(from)?;
        if a.tracks.is_empty() || !(0.0..=a.seconds).contains(&cut) {
            return Err("match needs keyed source and a cut inside its duration".into());
        }
        let pose = self.features(a, cut);
        let mut best: Option<Pick> = None;
        let mut count = 0;
        for name in self.selection(Some(target))? {
            if name == from && target.starts_with('@') {
                continue;
            }
            let c = self.clip(&name)?;
            if c.tracks.is_empty() || c.seconds < fade {
                continue;
            }
            let last = if c.looping {
                c.seconds
            } else {
                c.seconds - fade
            };
            for i in 0..=(last * fps).ceil() as usize {
                let t = (i as f32 / fps).min(last);
                if c.looping && t >= last {
                    break;
                }
                count += 1;
                if count > 4096 || count * pose.len() > 524288 {
                    return Err("motion search too large, narrow the pack or lower fps".into());
                }
                let candidate = self.features(c, t);
                let score = candidate
                    .iter()
                    .zip(&pose)
                    .map(|(x, y)| x.distance(y))
                    .sum::<f32>()
                    / pose.len() as f32;
                if score.is_finite() && best.as_ref().is_none_or(|p| score < p.score) {
                    best = Some(Pick {
                        name: name.clone(),
                        time: t,
                        score,
                        fade,
                        fps,
                    });
                }
            }
        }
        best.ok_or_else(|| "no other keyed target with enough time for the fade".into())
    }

    pub(super) fn match_pose(
        &self,
        from: &str,
        cut: &str,
        target: &str,
        opts: &[&str],
    ) -> Res<String> {
        let p = self.pick(from, number(cut)?, target, opts)?;
        Ok(format!(
            "match={} second={} score={:.6} fade={} fps={}",
            p.name, p.time, p.score, p.fade, p.fps
        ))
    }

    pub(super) fn join_clip(
        &mut self,
        new: &str,
        from: &str,
        cut: &str,
        target: &str,
        opts: &[&str],
    ) -> Res<()> {
        identifier(new)?;
        if self.clips.contains_key(new) || self.clips.len() >= 128 {
            return Err("joinclip needs a fresh clip name and a free slot".into());
        }
        let cut = number(cut)?;
        let p = self.pick(from, cut, target, opts)?;
        let a = self.clip(from)?;
        let b = self.clip(&p.name)?;
        let tail = if b.looping {
            b.seconds
        } else {
            b.seconds - p.time
        };
        let seconds = cut + tail;
        if seconds > 3600. || seconds <= cut {
            return Err("joined clip duration outside range".into());
        }
        let steps = (p.fade * p.fps).ceil().max(4.) as usize;
        let mut out = Clip {
            seconds,
            looping: false,
            tracks: Default::default(),
        };
        let mut count = 0;
        for j in 0..self.joints.len() {
            if !a.tracks.contains_key(&j) && !b.tracks.contains_key(&j) {
                continue;
            }
            let root_delta = if j == 0 {
                a.sample(j, cut).1 - b.sample(j, p.time).1
            } else {
                Vec3::ZERO
            };
            let stride = if j == 0 {
                b.sample(j, b.seconds).1 - b.sample(j, 0.).1
            } else {
                Vec3::ZERO
            };
            let keys = out.tracks.entry(j).or_default();
            // Keep the original key timing outside the transition window.
            if let Some(track) = a.tracks.get(&j) {
                let keep = track.partition_point(|k| k.t < cut);
                if count + keep > 65536 {
                    return Err("joinclip exceeds 65536 keys".into());
                }
                keys.extend_from_slice(&track[..keep]);
            }
            let mut times = vec![0., tail];
            times.extend((1..=steps).map(|i| (i as f32 / steps as f32 * p.fade).min(tail)));
            if let Some(track) = b.tracks.get(&j) {
                if track.len() > 65536 {
                    return Err("reduce target before joining".into());
                }
                for key in track {
                    let mut t = key.t - p.time;
                    if b.looping && t < 0. {
                        t += b.seconds;
                    }
                    if t > 0. && t < tail {
                        times.push(t);
                    }
                }
            }
            if b.looping {
                times.push(b.seconds - p.time);
            }
            times.sort_by(f32::total_cmp);
            for elapsed in times {
                let t = cut + elapsed;
                if keys.last().is_some_and(|k| k.t == t) {
                    continue;
                }
                let (mut rot, mut offset) = a.sample(j, t.min(a.seconds));
                if elapsed > 0. {
                    let wrapped = b.looping && elapsed >= b.seconds - p.time;
                    let local = if wrapped {
                        elapsed - (b.seconds - p.time)
                    } else {
                        (p.time + elapsed).min(b.seconds)
                    };
                    let (r, d) = b.sample(j, local);
                    let x = (elapsed / p.fade).min(1.);
                    let alpha = x * x * (3. - 2. * x);
                    rot = rot.slerp(r, alpha).normalize();
                    offset = offset.lerp(
                        d + root_delta + if wrapped { stride } else { Vec3::ZERO },
                        alpha,
                    );
                }
                if offset.abs().max_element() > 1e6 || !offset.is_finite() || !rot.is_finite() {
                    return Err("joined pose outside range".into());
                }
                keys.push(Key { t, rot, offset });
            }
            count += keys.len();
            if count > 65536 {
                return Err("joinclip exceeds 65536 keys".into());
            }
        }
        self.clips.insert(new.into(), Arc::new(out));
        Ok(())
    }
}
