//! Offline animation authoring. All output is ordinary keyed joint transforms
//! and four-weight skins. Solver inputs and diagnostics are replayable commands.
use super::*;
use glam::{DQuat, DVec3};
use std::collections::{BTreeMap, BTreeSet};

mod actions;
mod anatomy;
mod contact;
mod controls;
mod deform;
mod motion;
mod secondary;
mod solve;
mod sweep;
mod weights;
mod wheel;

const MAX_KEYS: usize = 65_536;
const MAX_SAMPLES: usize = 2_000_000;
type Items = [(String, Draw)];
type SavedPose = Arc<BTreeMap<usize, (Quat, Vec3)>>;

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    pub(super) oriented: bool,
    reports: BTreeMap<String, String>,
    deforms: BTreeMap<String, Arc<deform::Deform>>,
    minimal: bool,
    templates: BTreeMap<String, Arc<controls::Template>>,
    pub(super) export_map: Option<Vec<usize>>,
    wheels: BTreeMap<String, BTreeMap<usize, wheel::Wheel>>,
    pub(super) events: BTreeMap<String, BTreeMap<String, f32>>,
    poses: BTreeMap<String, SavedPose>,
}

fn real(s: &str) -> Res<f64> {
    s.parse::<f64>()
        .ok()
        .filter(|n| n.abs() <= 1e6)
        .ok_or_else(|| format!("expected a finite number within ±1e6, got {s:.32}"))
}
fn positive(s: &str) -> Res<f64> {
    let n = real(s)?;
    if n <= 0. {
        Err("expected positive number".into())
    } else {
        Ok(n)
    }
}
fn count(s: &str, lo: usize, hi: usize) -> Res<usize> {
    s.parse::<usize>()
        .ok()
        .filter(|n| (lo..=hi).contains(n))
        .ok_or_else(|| format!("expected an integer in {lo}..{hi}"))
}
fn vec(s: &str) -> Res<Vec3> {
    let mut a = s.split(',');
    match (a.next(), a.next(), a.next(), a.next()) {
        (Some(x), Some(y), Some(z), None) => xyz(x, y, z),
        _ => Err("expected x,y,z".into()),
    }
}
fn axis(s: &str) -> Res<Vec3> {
    match s {
        "x" => Ok(Vec3::X),
        "-x" => Ok(-Vec3::X),
        "y" => Ok(Vec3::Y),
        "-y" => Ok(-Vec3::Y),
        "z" => Ok(Vec3::Z),
        "-z" => Ok(-Vec3::Z),
        _ => vec(s)?
            .try_normalize()
            .ok_or_else(|| "expected a nonzero axis".into()),
    }
}
fn option<'a>(
    s: &'a str,
    seen: &mut BTreeSet<&'a str>,
    repeat: &[&str],
) -> Res<(&'a str, &'a str)> {
    let (key, val) = s
        .split_once('=')
        .filter(|(a, b)| !a.is_empty() && !b.is_empty())
        .ok_or_else(|| format!("expected option=value, got {s:.60}"))?;
    if !seen.insert(key) && !repeat.contains(&key) {
        return Err(format!("duplicate option {key:.32}"));
    }
    Ok((key, val))
}
fn check_times(t: &[f32], seconds: f32) -> Res<()> {
    if t.is_empty()
        || t.iter().any(|&v| !(0.0..=seconds).contains(&v))
        || t.windows(2).any(|w| w[1] <= w[0])
    {
        return Err("expected increasing times inside clip".into());
    }
    Ok(())
}
fn sample_times(c: &Clip, fps: usize, keys: bool) -> Res<Vec<f32>> {
    let n = (c.seconds as f64 * fps as f64).ceil() as usize;
    if fps == 0 || n + 1 > MAX_KEYS || (keys && c.count() > MAX_KEYS) {
        return Err("sampling exceeds 65536 frames or keys, lower fps or reduce clip".into());
    }
    let mut t: Vec<_> = (0..n)
        .map(|i| (i as f32 / fps as f32).min(c.seconds))
        .collect();
    t.push(c.seconds);
    if keys {
        t.extend(c.tracks.values().flatten().map(|k| k.t));
    }
    t.sort_by(f32::total_cmp);
    t.dedup();
    if t.len() > MAX_KEYS {
        return Err("too many distinct samples".into());
    }
    Ok(t)
}
fn spend(remaining: &mut usize, amount: usize) -> Res<()> {
    if *remaining / 4096 != remaining.saturating_sub(amount) / 4096 {
        crate::operation::checkpoint()?;
    }
    *remaining = remaining
        .checked_sub(amount)
        .ok_or("motion exceeds sampling budget, narrow selection or lower fps")?;
    Ok(())
}

impl Rig {
    fn budget(&self) -> Res<usize> {
        MAX_SAMPLES
            .checked_div(self.joints.len())
            .ok_or_else(|| "create joints first".into())
    }
    fn write_track(&mut self, name: &str, joint: usize, keys: Vec<Key>) -> Res<()> {
        self.joints[joint].validate(&keys)?;
        let old = self.clip(name)?;
        let n = old.count() - old.tracks.get(&joint).map_or(0, Vec::len) + keys.len();
        if n > MAX_KEYS
            || self.clips.values().map(|c| c.count()).sum::<usize>() - old.count() + n > 1_048_576
        {
            return Err("bake exceeds 65536 keys per clip or 1048576 total keys".into());
        }
        if keys.is_empty()
            || keys.windows(2).any(|k| k[0].t >= k[1].t)
            || keys.iter().any(|k| {
                !(0.0..=old.seconds).contains(&k.t)
                    || !k.rot.is_normalized()
                    || !k.offset.is_finite()
                    || k.offset.abs().max_element() > 1e6
            })
        {
            return Err("baked key invalid, out of range or time precision exhausted".into());
        }
        Arc::make_mut(self.clips.get_mut(name).unwrap())
            .tracks
            .insert(joint, keys);
        Ok(())
    }
    pub(crate) fn kinetics_query(&self, f: &[&str]) -> Res<Option<String>> {
        let text = match f {
            ["retargetcheck", source, name, opts @ ..] => {
                self.retarget_check(source, name, opts)?
            }
            ["markers", name] => self.event_query(name)?,
            ["poselist"] => self.kin.poses.keys().cloned().collect::<Vec<_>>().join(" "),
            ["ikcheck", name, first, end, target, opts @ ..] => {
                self.ik_report(name, first, end, target, opts)?
            }
            ["solveinfo", name] => self
                .kin
                .reports
                .get(*name)
                .ok_or("no solver report")?
                .clone(),
            ["jointaxes", name] => self.axes(name)?,
            ["wheelcheck", name, opts @ ..] if opts.len() <= 1 => {
                self.wheel_check(name, opts.first().copied())?
            }
            ["loopcheck", name, opts @ ..] => self.loop_check(name, opts)?,
            _ => return Ok(None),
        };
        Ok(Some(text))
    }
    pub(crate) fn kinetics_edit(&mut self, f: &[&str]) -> Res<bool> {
        match f {
            ["skinmode", id, mode] => self.skin_mode(id, mode)?,
            ["retarget", source, name, opts @ ..] => self.retarget(source, name, opts)?,
            ["secondary", name, joint, hz, damping, opts @ ..] => {
                self.secondary(name, joint, hz, damping, opts)?
            }
            ["wheel", name, joint, radius, opts @ ..] => self.wheel(name, joint, radius, opts)?,
            _ => {
                return Ok(self.control_edit(f)? || self.solver_edit(f)? || self.action_edit(f)?);
            }
        }
        Ok(true)
    }
}

impl Rig {
    pub(crate) fn fx_joints(&self, playback: Option<(&str, f32)>) -> Res<Vec<(String, Mat4)>> {
        let pose = playback
            .map(|(name, t)| self.transforms(self.clip(name)?, t))
            .transpose()?;
        Ok(self
            .joints
            .iter()
            .enumerate()
            .map(|(i, j)| {
                let rest = Mat4::from_rotation_translation(j.frame, j.origin);
                (j.name.clone(), pose.as_ref().map_or(rest, |x| x[i] * rest))
            })
            .collect())
    }
    pub(crate) fn fx_has_keys(&self, clip: &str) -> Res<bool> {
        Ok(!self.clip(clip)?.tracks.is_empty())
    }
    pub(crate) fn fx_rigid_joint(&self, id: &str) -> Option<&str> {
        match self.bindings.get(id)? {
            Binding::Rigid(j) => Some(&self.joints[*j].name),
            _ => None,
        }
    }
}

impl State {
    pub(super) fn history_cost(&self, new: &Self) -> usize {
        self.reports
            .values()
            .map(|v| v.capacity() + 128)
            .sum::<usize>()
            + self
                .deforms
                .iter()
                .map(|(k, d)| {
                    if new.deforms.get(k).is_some_and(|v| Arc::ptr_eq(v, d)) {
                        128
                    } else {
                        128 + d.history_cost()
                    }
                })
                .sum::<usize>()
            + self
                .poses
                .values()
                .map(|v| 128 + v.len() * 64)
                .sum::<usize>()
            + self.templates.len() * 256 * 192
            + self
                .wheels
                .values()
                .map(|v| 128 + v.len() * 384)
                .sum::<usize>()
            + self
                .events
                .values()
                .map(|v| 128 + v.len() * 96)
                .sum::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scene;
    use std::path::Path;

    #[test]
    fn motion_samples_include_events_and_do_not_wrap_the_last_frame() {
        let s=Scene::default().batch("box Part 1 1 1;joint Root - 0 0 0;joint Hinge Root 0 0 0;
            bind Part Hinge;clip Fly 1 loop;track Fly Root 0,0,0,0 1,0,0,0,0,-1,0;marker Fly contact .3",Path::new(".")).unwrap().0.unwrap();
        let rig = s.rig();
        assert_eq!(rig.motion_phases("Fly", 3).unwrap(), [0., 0.3, 1.]);
        assert_eq!(rig.fx_rigid_joint("Part"), Some("Hinge"));
        assert!(rig.fx_has_keys("Fly").unwrap());
        assert_eq!(
            rig.fx_joints(Some(("Fly", 0.5))).unwrap()[1].1.w_axis.y,
            -0.5
        );
        let x = rig.pose_exact(&s.draws(), "Fly", 1.).unwrap();
        assert_eq!(x[0].1.matrix.w_axis.y, -1.);
        let m = rig
            .surface_matrices("Part", &s.draws()[0].1, "Fly", 1.)
            .unwrap();
        assert!(m.iter().all(|&v| v == x[0].1.matrix));
        assert_eq!(s.pose("Fly", 1.).unwrap()[0].matrix.w_axis.y, 0.);
    }
    #[test]
    fn transferred_masks_keep_rigid_looking_corrective_skins_smooth() {
        let s = Scene::default()
            .batch(
                "box Part 1 1 1;joint Root - 0 0 0;joint Arm Root 0 0 0;
            jointframe Arm y z 20;skin Part .2 Arm;region Upper Part z max;
            clip Fly 1;key Fly Arm 1 0 0 60;skinmode Part dual;corrective Upper Arm z 0 50 0,0,.05",
                Path::new("."),
            )
            .unwrap()
            .0
            .unwrap();
        let mut r = s.rig().clone();
        let draw = &s.draws()[0].1;
        assert_eq!(r.deformation_flags("Part"), (true, true, true));
        let posed = r.pose_exact(&s.draws(), "Fly", 1.).unwrap();
        let matrices = r.surface_matrices("Part", draw, "Fly", 1.).unwrap();
        for ((p, q), m) in draw
            .mesh
            .positions
            .iter()
            .zip(&posed[0].1.mesh.positions)
            .zip(matrices)
        {
            assert!(m.transform_point3((*p).into()).distance((*q).into()) < 1e-6);
        }
        assert!(r.surface_matrices("Part", draw, "Fly", f32::NAN).is_err());
        let ws = r.surface_weights("Part", draw).unwrap();
        let masks = r.corrective_masks("Part", draw).unwrap();
        r.set_surface_weights("Part", draw, &ws).unwrap();
        r.set_corrective_masks("Part", draw, &masks).unwrap();
        assert!(r.fx_rigid_joint("Part").is_none());
        let bad = vec![0; ws.len()];
        assert!(r.set_corrective_masks("Part", draw, &bad).is_err());
        assert_eq!(r.corrective_masks("Part", draw).unwrap(), masks);
        let mut invalid = ws.clone();
        invalid[0].1[0] = f32::NAN;
        assert!(r.set_surface_weights("Part", draw, &invalid).is_err());
        assert_eq!(r.surface_weights("Part", draw).unwrap(), ws);
    }
    #[test]
    fn restoring_automatic_skin_preserves_original_candidates_and_glb() {
        let s = Scene::default()
            .batch(
                "box Part 1 1 1;joint Root - 0 0 0;joint Upper Root 0 0 .5;
                joint Lower Root 0 0 -.5;skin Part .45 Lower Upper;
                region Top Part z max;pin Top Upper=.9 Lower=.1;
                clip Wave 1;key Wave Upper 1 0 25 0",
                Path::new("."),
            )
            .unwrap()
            .0
            .unwrap();
        let mut rig = s.rig().clone();
        let items = s.draws();
        let snapshot = rig.save_surface_binding("Part").unwrap();
        let glb = |r: &Rig| r.glb(&items, &["Part".into()], Some("Wave")).unwrap();
        let original = glb(&rig);
        let d = &items[0].1;
        let replacement = vec![([1, 0, 0, 0], [1., 0., 0., 0.]); d.mesh.positions.len()];
        rig.set_surface_weights("Part", d, &replacement).unwrap();
        assert_ne!(glb(&rig), original);
        rig.restore_surface_binding("Part", &snapshot);
        assert_eq!(glb(&rig), original);
        let Binding::Smooth { pins, radius, .. } = &rig.bindings["Part"] else {
            panic!("automatic binding lost");
        };
        assert_eq!(*radius, 0.45);
        assert_eq!(pins.len(), 4);
    }
}
