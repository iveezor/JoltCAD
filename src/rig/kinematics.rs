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
mod swing;
mod weights;
mod wheel;

pub(super) use deform::Eval;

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
    crate::parse::count(s, lo, hi, "value")
}
fn parse_fps(v: Option<&&str>) -> Res<usize> {
    count(v.copied().unwrap_or("60"), 1, 240)
}
fn reflection(axis: &str) -> Res<Vec3> {
    match axis {
        "x" => Ok(Vec3::new(-1., 1., 1.)),
        "y" => Ok(Vec3::new(1., -1., 1.)),
        "z" => Ok(Vec3::new(1., 1., -1.)),
        _ => Err("mirror plane normal must be x, y or z".into()),
    }
}
/// Deduplicate sorted keys that collided after f32 time rounding, keeping the
/// exact first and last endpoints.
fn dedup_keys(keys: &mut Vec<Key>) {
    if keys.is_empty() {
        return;
    }
    let last = keys.len() - 1;
    let mut out: Vec<Key> = Vec::with_capacity(keys.len());
    for (i, mut k) in keys.drain(..).enumerate() {
        k.t = canon_zero(k.t);
        let len = out.len();
        if let Some(prev) = out.last_mut()
            && prev.t == k.t
        {
            if i == last || len > 1 {
                *prev = k;
            }
            continue;
        }
        out.push(k);
    }
    *keys = out;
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
    sort_dedup_times(&mut t);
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
    fn write_track(&mut self, name: &str, joint: usize, mut keys: Vec<Key>) -> Res<()> {
        for k in &mut keys {
            k.t = canon_zero(k.t);
        }
        self.joints[joint].validate(&keys)?;
        let old = self.clip(name)?;
        let n = old.count() - old.tracks.get(&joint).map_or(0, Vec::len) + keys.len();
        if n > MAX_KEYS
            || self.clips.values().map(|c| c.count()).sum::<usize>() - old.count() + n
                > MAX_TOTAL_KEYS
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
        use crate::parse::map_history_cost as map_cost;
        map_cost(
            &self.reports,
            &new.reports,
            |a, b| a == b,
            |v| v.capacity() + 128,
        ) + map_cost(&self.deforms, &new.deforms, Arc::ptr_eq, |d| {
            128 + d.history_cost()
        }) + map_cost(&self.poses, &new.poses, Arc::ptr_eq, |v| 128 + v.len() * 64)
            + map_cost(&self.templates, &new.templates, Arc::ptr_eq, |t| {
                128 + t.len() * size_of::<Joint>()
            })
            + map_cost(
                &self.wheels,
                &new.wheels,
                |a, b| a == b,
                |v| 128 + v.len() * 384,
            )
            + map_cost(
                &self.events,
                &new.events,
                |a, b| a == b,
                |v| 128 + v.len() * 96,
            )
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

    #[test]
    fn phase2_rig_kinematics_bug_regressions() {
        let run = |s: &Scene, code: &str| {
            s.batch(code, Path::new("."))
                .unwrap_or_else(|e| panic!("{code}: {e}"))
                .0
                .unwrap()
        };

        // 1. secondary: wrap tangent keeps non-driven channel intact, re-projects floor
        //    collisions at wrap, and enforces jointlimit.
        let sec = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint Tail Root 0 0 1;joint Tip Tail 1 0 1;
            clip Loop 2 loop;
            breathe Loop Tail 1 0,0,15 0,0,.05 60;
            jointlimit Tail -25,-25,-25 25,25,25;
            secondary Loop Tail 2 .85 tip=Tip fps=60",
        );
        let orig = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint Tail Root 0 0 1;joint Tip Tail 1 0 1;
            clip Loop 2 loop;breathe Loop Tail 1 0,0,15 0,0,.05 60",
        );
        let t_orig = &orig.rig().clip("Loop").unwrap().tracks[&1];
        let t_sec = &sec.rig().clip("Loop").unwrap().tracks[&1];
        assert!(
            t_sec[1].offset.distance(t_orig[1].offset) < 1e-5,
            "tip secondary overwrote authored offset"
        );
        // Resting on floor at t=0 must not fail post-bake verification after wrap fixup,
        // and translational secondary must not overwrite authored rotation.
        let bob = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint Bob Root 0 0 0;clip Bounce 2 loop;
            breathe Bounce Bob 1 0,0,15 0,0,.1 60;
            secondary Bounce Bob 2 .8 fps=60 floor=0",
        );
        let bob_orig = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint Bob Root 0 0 0;clip Bounce 2 loop;
            breathe Bounce Bob 1 0,0,15 0,0,.1 60",
        );
        assert!(
            bob.rig().clip("Bounce").unwrap().tracks[&1][1]
                .rot
                .dot(bob_orig.rig().clip("Bounce").unwrap().tracks[&1][1].rot)
                .abs()
                > 0.99999,
            "translational secondary overwrote authored rotation"
        );

        // 2. copyrot with space=parent on an oriented rig matches space=world when parent is identity.
        let oriented = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint Bone Root 1 0 0;joint Src Root 0 1 0;
            jointframe Bone x z 33;clip Act 1;key Act Src 0 10 20 30;key Act Src 1 10 20 30",
        );
        let cw = run(&oriented, "copyrot Act Bone Src space=world fps=10");
        let cp = run(&oriented, "copyrot Act Bone Src space=parent fps=10");
        let fw = cw.rig().frames(cw.rig().clip("Act").unwrap(), 0., false)[1].r;
        let fp = cp.rig().frames(cp.rig().clip("Act").unwrap(), 0., false)[1].r;
        assert!(
            fw.dot(fp).abs() > 0.999999,
            "copyrot space=parent differed on oriented rig: {fw:?} vs {fp:?}"
        );

        // 3. splineik tolerates coincident guide points; 2-bone IK aligns hinge limit.
        let sp = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint A Root 0 0 0;joint B A 1 0 0;joint C B 2 0 0;
            clip Act 1;key Act A 0 0 0 0;splineik Act A C 0,0,0 0,1,0 0,1,0 0,2,0 error=.01",
        );
        let tip = sp.rig().frames(sp.rig().clip("Act").unwrap(), 0., false)[3].p;
        assert!(tip.distance(DVec3::new(0., 2., 0.)) < 1e-4);

        let hinge = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint A Root 0 0 0;joint B A 1 0 0;joint C B 2 0 0;
            jointlimit B 0,-150,0 0,150,0;clip Act 1;key Act A 0 0 0 0;
            iksolve Act A C 1.2,.4,.3 0,0,1 fps=10 error=.05",
        );
        let end = hinge
            .rig()
            .frames(hinge.rig().clip("Act").unwrap(), 0., false)[3]
            .p;
        assert!(end.distance(DVec3::new(1.2, 0.4, 0.3)) < 1e-4, "{end}");

        // 4. f32 timestamp collision dedup in curvekey & retime, plus atomic poseapply.
        let rt = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint A Root 1 0 0;joint B Root 0 1 0;
            jointlimit B -10,-10,-10 10,10,10;
            clip Long 200;track Long Root 0,0,0,0 100,0,0,0,0,0,0 100.0001,0,0,0,1,0,0 200,0,0,0,1,0,0;
            curvekey Long Root 100 100.0001 ease 240;
            retime Long Arced 100 200 1 arc=Root fps=10",
        );
        // poseapply atomic on limit error (call kinetics_edit directly so Scene rollback isn't hiding partial mutation)
        let pose_scene = run(
            &rt,
            "clip Src 1;key Src A 0 0 0 30;key Src B 0 0 0 5;
            posekeep P Src 0 A B;unkey Src B 0;clip Dst 1;key Dst A 0 0 0 0;key Dst B 0 0 0 0;
            jointlimit B -1,-1,-1 1,1,1",
        );
        let mut atomic_rig = pose_scene.rig().clone();
        assert!(
            atomic_rig
                .kinetics_edit(&["poseapply", "P", "Dst", "0"])
                .is_err()
        );
        assert_eq!(
            atomic_rig.clip("Dst").unwrap().sample(1, 0.).0,
            Quat::IDENTITY
        );

        // 5. Euler gimbal lock (±90°) and double-cover (±180°) jointlimit handling.
        let lim = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint Shoulder Root 0 0 0;joint Hinge Root 1 0 0;
            jointlimit Shoulder -45,-90,-45 45,90,45;
            jointlimit Hinge -180,-30,-30 180,30,30;
            clip Act 1;key Act Shoulder .5 30 90 -20;key Act Hinge .5 180 0 0",
        );
        assert!(
            lim.batch("key Act Shoulder .6 60 90 -60", Path::new("."))
                .is_err()
        );
        let clamped = lim.rig().joints[2].limit(controls::euler(Vec3::new(180., 40., 0.)));
        let expected = controls::euler(Vec3::new(180., 30., 0.));
        assert!(
            clamped.dot(expected).abs() > 0.9999,
            "limit popped instead of clamping to (180,30,0)"
        );

        // 6. pins: descending sort + offset_weights preserves unpinned automatic skin.
        let pin_s = run(
            &Scene::default(),
            "box Cuff 1 1 1;joint Root - 0 0 0;joint A Root 0 0 -.5;joint B Root 0 0 .5;
            skin Cuff .5 A B;region Top Cuff z max",
        );
        let moved = run(&pin_s, "offset Top 0 0 .05");
        assert!(
            !moved.rig().has_pins("Cuff"),
            "offset converted unpinned automatic skin to pinned"
        );
        let pinned = run(&pin_s, "pin Top A=1 B=3");
        let Binding::Smooth { pins, .. } = &pinned.rig().bindings["Cuff"] else {
            panic!("missing smooth binding");
        };
        let w = pins.values().next().unwrap();
        assert_eq!(w.ids[0], 2);
        assert!((w.values[0] - 0.75).abs() < 1e-6);

        // 7. corrective ±180° does not snap to 0.
        let corr = run(
            &Scene::default(),
            "box Part 1 1 1;joint Root - 0 0 0;joint Arm Root 0 0 0;
            skin Part .2 Arm;region Top Part z max;clip Twist 1;
            key Twist Arm 0 0 0 0;key Twist Arm 1 0 0 180;
            corrective Top Arm z 90 180 0,0,.05",
        );
        let max_z = corr.pose("Twist", 1.).unwrap()[0]
            .mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            (max_z - 0.55).abs() < 1e-5,
            "180 deg corrective snapped: max_z={max_z}"
        );

        // 8. strainsweep total flips check & empty volume guard.
        assert_eq!(sweep::volume(&[], &[]), 0.);
        let flip_s = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint L Root 0 0 -.5;joint H Root 0 0 .5;
            box Wing 1 1 1;region lo Wing z min;region hi Wing z max;skin Wing 1 L H;
            pin lo L=1;pin hi H=1;clip Torn 1;track Torn H 0,0,0,0 1,0,0,0,0,0,-1.5",
        );
        // At fps=4 there are flips on multiple frames; cap at 12 (<= single-frame flips on a 12-tri box)
        // must fail once total flips exceed 12 across frames.
        assert!(
            flip_s
                .batch("strainsweep Torn fps=4 flips=12", Path::new("."))
                .is_err()
        );

        // 9. set_surface_weights catches conflicting extra joint on split vertex even when
        //    existing joints stay within 1e-5; transfer_weights checks smooth target early.
        let pin3 = run(&pin_s, "joint C Root 0 .5 0");
        let mut r = pin3.rig().clone();
        let d = &pin3.draws()[0].1;
        let mut sw = r.surface_weights("Cuff", d).unwrap();
        let mut dup = None;
        for i in 0..d.mesh.positions.len() {
            for j in (i + 1)..d.mesh.positions.len() {
                if crate::surface::key(d.mesh.positions[i])
                    == crate::surface::key(d.mesh.positions[j])
                {
                    dup = Some((i, j));
                    break;
                }
            }
            if dup.is_some() {
                break;
            }
        }
        let (i0, i1) = dup.unwrap();
        sw[i0] = ([1, 2, 0, 0], [0.5, 0.5, 0., 0.]);
        sw[i1] = ([1, 2, 3, 0], [0.499991, 0.499991, 0.000018, 0.]);
        assert!(r.set_surface_weights("Cuff", d, &sw).is_err());

        let rigid_s = run(&pin_s, "box Rigid 1 1 1;bind Rigid A");
        assert!(
            rigid_s
                .batch("weighttransfer Cuff Rigid", Path::new("."))
                .is_err()
        );

        // 10. joinclip validates jointlimit (rejects out-of-bounds SLERP midpoint).
        let jc = run(
            &Scene::default(),
            "joint Root - 0 0 0;joint A Root 0 0 0;
            jointlimit A 0,-2,0 70,2,70;
            clip C1 1;key C1 A 0 60 0 0;key C1 A 1 60 0 0;
            clip C2 1;key C2 A 0 0 0 60;key C2 A 1 0 0 60",
        );
        assert!(
            jc.batch("joinclip Bad C1 .5 C2 .2", Path::new("."))
                .is_err(),
            "joinclip should reject SLERP curve exceeding jointlimit"
        );
        let jc_ok = run(&jc, "jointlimit A 0,-15,0 70,15,70");
        run(&jc_ok, "joinclip Joined C1 .5 C2 .2");
    }
}
