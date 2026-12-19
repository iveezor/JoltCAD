//! Local key thinning and an independent, world-space acceptance check.
use super::{Binding, Draw, Key, Mat4, Res, Rig, Weights, identifier, number};
use std::sync::Arc;

fn reduce_track(
    track: &mut Vec<Key>,
    degrees: f64,
    meters: f64,
    events: &[f32],
    work: &mut usize,
) -> Res<()> {
    if track.len() < 3 {
        return Ok(());
    }
    let last = track.len() - 1;
    let mut fixed = vec![false; track.len()];
    fixed[0] = true;
    fixed[last] = true;
    for &t in events {
        let k = track.partition_point(|v| v.t < t);
        if k <= last {
            fixed[k] = true;
            if k > 0 && track[k].t != t {
                fixed[k - 1] = true
            }
        }
    }
    let mut spans = Vec::new();
    let mut start = 0;
    for (i, &keep) in fixed.iter().enumerate().skip(1) {
        if keep {
            spans.push((start, i));
            start = i
        }
    }
    while let Some((left, right)) = spans.pop() {
        let (a, b) = (track[left], track[right]);
        let mut worst = 1.;
        let mut split = None;
        *work = work
            .checked_sub(right - left - 1)
            .ok_or("reduction exceeds comparison budget")?;
        for (i, &key) in track.iter().enumerate().take(right).skip(left + 1) {
            let u = (key.t - a.t) / (b.t - a.t);
            let position = a
                .offset
                .lerp(b.offset, u)
                .as_dvec3()
                .distance(key.offset.as_dvec3());
            let estimate = a.rot.slerp(b.rot, u).normalize();
            // atan2 is stable for sub-degree errors and treats q and -q equally.
            let q = estimate.as_dquat().conjugate() * key.rot.as_dquat();
            let angle = 2. * q.xyz().length().atan2(q.w.abs()).to_degrees();
            let score = (position / meters).max(angle / degrees);
            if score > worst {
                worst = score;
                split = Some(i)
            }
        }
        if let Some(i) = split {
            fixed[i] = true;
            spans.extend([(left, i), (i, right)]);
        }
    }
    let mut keep = fixed.into_iter();
    track.retain(|_| keep.next().unwrap());
    Ok(())
}

impl Rig {
    pub(super) fn reduce(&mut self, name: &str, new: &str, opts: &[&str]) -> Res<()> {
        identifier(new)?;
        if self.clips.contains_key(new) || self.clips.len() >= 128 {
            return Err("reduce requires a new clip name and a free clip slot".into());
        }
        let mut clip = self.clip(name)?.clone();
        let degrees = number(opts.first().copied().unwrap_or("0.08"))?;
        let mm = number(opts.get(1).copied().unwrap_or("0.2"))?;
        if degrees <= 0. || degrees > 180. || mm <= 0. {
            return Err("expected positive degrees (up to 180) and millimeters".into());
        }
        let events = opts
            .iter()
            .skip(2)
            .map(|t| number(t))
            .collect::<Res<Vec<_>>>()?;
        if events.len() > 256 || events.iter().any(|t| !(0. ..=clip.seconds).contains(t)) {
            return Err("protect up to 256 times inside the clip".into());
        }
        let mut work = 16_000_000;
        for track in clip.tracks.values_mut() {
            reduce_track(track, degrees.into(), mm as f64 / 1000., &events, &mut work)?;
        }
        self.clips.insert(new.into(), Arc::new(clip));
        Ok(())
    }

    pub(crate) fn drift(
        &self,
        items: &[(String, Draw)],
        from: &str,
        to: &str,
        opts: &[&str],
    ) -> Res<String> {
        let a = self.clip(from)?;
        let b = self.clip(to)?;
        if a.seconds != b.seconds || a.looping != b.looping {
            return Err("drift requires equal duration and loop mode".into());
        }
        let fps = opts
            .first()
            .copied()
            .unwrap_or("48")
            .parse::<u32>()
            .ok()
            .filter(|f| (1..=240).contains(f))
            .ok_or("fps must be 1..240")?;
        let limit = opts.get(1).map(|x| number(x)).transpose()?;
        if limit.is_some_and(|v| v <= 0.) {
            return Err("expected positive drift limit in mm".into());
        }
        let frames = (a.seconds * fps as f32).ceil() as usize;
        let vertices: usize = items
            .iter()
            .filter(|(id, _)| self.is_bound(id))
            .map(|(_, d)| d.mesh.positions.len())
            .sum();
        if vertices == 0 {
            return Err("drift needs bound geometry".into());
        }
        if (frames + 1) as u64 * (vertices + self.joints.len()) as u64 > 250_000_000 {
            return Err("drift exceeds 250M samples, reduce fps or clip length".into());
        }
        let mut samples = Vec::new();
        for (id, d) in items {
            let Some(binding) = self.bindings.get(id) else {
                continue;
            };
            let weights = match binding {
                Binding::Rigid(_) => None,
                Binding::Smooth { .. } => Some(self.paint(d, binding)),
            };
            let points = d
                .mesh
                .positions
                .iter()
                .map(|&p| d.matrix.transform_point3(p.into()))
                .collect::<Vec<_>>();
            samples.push((id, binding, points, weights, &d.mesh.positions));
        }
        let mut worst = (-1f32, 0., "", 0);
        for f in 0..=frames {
            let t = if f == frames {
                a.seconds
            } else {
                f as f32 / fps as f32
            };
            // Sample the actual terminal pose even for a looping clip.
            let l = self.transforms_at(a, t);
            let r = self.transforms_at(b, t);
            for (id, binding, points, weights, local) in &samples {
                let left = self.deformation_eval(id, &l, a, t);
                let right = self.deformation_eval(id, &r, b, t);
                for (i, &p) in points.iter().enumerate() {
                    let error = match binding {
                        Binding::Rigid(j) => l[*j]
                            .transform_point3(p)
                            .distance_squared(r[*j].transform_point3(p)),
                        Binding::Smooth { .. } => {
                            let w = &weights.as_ref().unwrap()[i];
                            let u = left
                                .as_ref()
                                .map_or_else(|| w.blend(&l), |e| e.matrix(&l, w, local[i]));
                            let v = right
                                .as_ref()
                                .map_or_else(|| w.blend(&r), |e| e.matrix(&r, w, local[i]));
                            u.transform_point3(p)
                                .distance_squared(v.transform_point3(p))
                        }
                    };
                    if !error.is_finite() {
                        return Err(format!("non-finite pose on {id}"));
                    }
                    if error > worst.0 {
                        worst = (error, t, id, i)
                    }
                }
            }
        }
        let (distance, t, object, index) = worst;
        let mm = distance.sqrt() * 1000.;
        let summary = format!(
            "{from}->{to} keys={}->{} max_mm={mm:.6} object={object} vertex={index} t={t} fps={fps} samples={} vertices={vertices}",
            a.count(),
            b.count(),
            frames + 1
        );
        if let Some(limit) = limit
            && mm >= limit
        {
            return Err(format!("drift must be <{limit}mm: {summary}"));
        }
        Ok(summary)
    }
}

impl Weights {
    pub(super) fn blend(&self, pose: &[Mat4]) -> Mat4 {
        let mut sum = Mat4::ZERO;
        for (&idx, &factor) in self.ids.iter().zip(&self.values) {
            if factor == 0. {
                break;
            }
            sum += pose[idx as usize] * factor;
        }
        sum
    }
}
