use glam::{Quat, Vec3};
use joltcad::Scene;
use serde_json::Value;
use std::path::Path;

fn build(src: &str) -> Scene {
    let (s, log, _) = Scene::default().batch(src, Path::new(".")).unwrap();
    let s = s.unwrap();
    let replay = Scene::default()
        .batch(&log, Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert_eq!(
        s.rig().query(&["rig"]).unwrap(),
        replay.rig().query(&["rig"]).unwrap()
    );
    s
}
fn query(s: &Scene, cmd: &str) -> String {
    let (next, log, note) = s.batch(cmd, Path::new(".")).unwrap();
    assert!(next.is_none() && log.is_empty());
    note
}
fn reject(s: &Scene, cmd: &str) -> String {
    s.batch(cmd, Path::new(".")).expect_err(cmd)
}
fn unpack(glb: &[u8]) -> (Value, &[u8]) {
    let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&glb[20..20 + n]).unwrap(),
        &glb[28 + n..],
    )
}
fn floats(root: &Value, bin: &[u8], index: &Value) -> Vec<f32> {
    let a = &root["accessors"][index.as_u64().unwrap() as usize];
    let v = &root["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
    let p = v["byteOffset"].as_u64().unwrap() as usize;
    let n = v["byteLength"].as_u64().unwrap() as usize;
    bin[p..p + n]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&x| f32::from_le_bytes(x))
        .collect()
}
const CAR: &str = "joint Root - 0 0 0; joint Mount Root 1 0 .3875; joint Spin Mount 1 0 .3875;
box Rotor .1 .3 .3 @1,0,.3875; bind Rotor Spin; box Caliper .1 .1 .1 @1,0,.65; bind Caliper Mount";
const DRIVE:&str="clip Move 3; track Move Root 0,0,0,0 1,0,0,0,0,-4.869468613,0 1.25,0,0,0,0,-4.869468613,0 2.25,0,0,0,0,-2.434734306,0;
track Move Mount 0,0,0,0 2.5,0,0,0 3,0,0,15;wheel Move Spin .3875";
#[test]
fn multiple_turns_hold_reverse_steer_export_subframes() {
    let s = build(&format!("{CAR};{DRIVE}"));
    let note = query(&s, "wheelcheck Move");
    let glb = s.glb(Some("Move")).unwrap();
    let (root, bin) = unpack(&glb);
    let anim = &root["animations"][0];
    let spin = anim["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| root["nodes"][k["target"]["node"].as_u64().unwrap() as usize]["name"] == "Spin")
        .unwrap();
    let sample = &anim["samplers"][spin["sampler"].as_u64().unwrap() as usize];
    let times = floats(&root, bin, &sample["input"]);
    let rotations = floats(&root, bin, &sample["output"]);
    let qs: Vec<_> = rotations
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&p| Quat::from_array(p))
        .collect();
    assert!(qs.windows(2).all(|q| q[0].dot(q[1]) > 0.99), "{note}");
    for frame in 0..=288 {
        let t = frame as f32 / 96.;
        let turns = (2. * t).min(2.) - (t - 1.25).clamp(0., 1.);
        let angle = std::f32::consts::TAU * turns;
        let k = times.partition_point(|&x| x < t).clamp(1, times.len() - 1);
        let u = (t - times[k - 1]) / (times[k] - times[k - 1]);
        let q = qs[k - 1].lerp(qs[k], u);
        let expected = Quat::from_rotation_x(angle);
        assert!(
            (q * Vec3::Z).distance(expected * Vec3::Z) * 0.3875 < 0.0001,
            "{frame} {note}"
        );
        let pose = s.pose("Move", t).unwrap();
        let yaw = Quat::from_rotation_z((t - 2.5).max(0.) * 30f32.to_radians());
        assert!(
            pose[1]
                .matrix
                .transform_vector3(Vec3::Z)
                .distance(yaw * expected * Vec3::Z)
                * 0.3875
                < 0.0001,
            "{frame} {note}"
        );
        assert!(pose[0].matrix.transform_vector3(Vec3::Z).distance(Vec3::Z) < 1e-6);
    }
    let changed = s
        .batch("key Move Root 1 0 0 0 0 -3 0", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert!(reject(&changed, "wheelcheck Move").contains("stale"));
    assert!(changed.glb(None).unwrap_err().contains("stale"));
    for bad in [
        "wheel Move Spin 0",
        "wheel Move Spin .3 axis=z",
        "wheel Move Spin .3 lift=1,4",
        "wheel Move Spin .3 slip=NaN",
        "wheel Move Spin .3 error=.0000001",
    ] {
        reject(&s, bad);
    }
}
#[test]
fn wheel_integrates_each_hub_and_explicit_free_spin() {
    let s=build(&format!("{CAR}; joint Inner Root -1 0 .3875;clip Bend 1;track Bend Root 0,0,0,0 1,0,0,-90,0,-4,0;
        wheel Bend Spin .3875;wheel Bend Inner .3875 axis=-x;clip Lift 1;track Lift Root 0,0,0,0 1,0,0,0,0,-2,0;
        wheel Lift Spin .3875 slip=-1 lift=0,.5 drive=0,.5,90;
        clip Coast 1;track Coast Root 0,0,0,0 1,0,0,0,0,-2.434734306,0;
        wheel Coast Spin .3875 slip=.2 phase=15 lift=.25,.75"));
    let read = |id: &str| {
        let note = query(&s, &format!("wheelcheck Bend {id}"));
        note.split_once("distance_m=")
            .unwrap()
            .1
            .split_whitespace()
            .next()
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    let angle = std::f64::consts::FRAC_PI_2;
    assert!((read("Spin") - 4. / angle - angle).abs() < 1e-5);
    assert!((-read("Inner") - 4. / angle + angle).abs() < 1e-5);
    assert!(query(&s, "wheelcheck Lift").contains("turns=0.250000"));
    // 20% overspeed on the ground, a stationary rotor in flight. The
    // initial phase contributes to orientation but not to turns traveled.
    for step in 0..=96 {
        let t = step as f32 / 96.;
        let turns = (t.min(0.25) + (t - 0.75).max(0.)) * 1.2;
        let a = 15f32.to_radians() + turns * std::f32::consts::TAU;
        let v = s.pose("Coast", t).unwrap()[1]
            .matrix
            .transform_vector3(Vec3::Z);
        assert!(v.distance(Quat::from_rotation_x(a) * Vec3::Z) * 0.3875 < 0.0001);
    }
    s.glb(None).unwrap();
}
#[test]
fn one_sided_velocities_and_root_travel() {
    let s = build(
        "joint Root - 0 0 0; joint Wing Root 1 0 0;clip Hover 2 loop;
    track Hover Wing 0,0,0,0 1,0,0,45 2,0,0,0;clip Walk 2 loop;
    track Walk Root 0,0,0,0 2,0,0,0,0,-4,0;clip Jump 1 loop;
    track Jump Wing 0,0,0,0 .9,0,0,0 .999,0,0,0,.01,0,0 1,0,0,0",
    );
    let err = reject(&s, "loopcheck Hover angular=2");
    assert!(
        err.contains("Wing") && err.contains("frame=120") && err.contains("angular_deg_s=90"),
        "{err}"
    );
    let note = query(&s, "loopcheck Hover tip=Wing,1,0,0 fps=30");
    assert!(
        note.contains("tip_jump_mm_s=1570.") && note.contains("before_mm_s="),
        "{note}"
    );
    query(
        &s,
        "loopcheck Walk pose=.01 linear=.01 angular=.01 accel=.01",
    );
    assert!(reject(&s, "loopcheck Jump linear=.1").contains("Wing"));
    reject(&s, "loopcheck Hover alpha=10");
    reject(&s, "loopcheck Hover fps=1.5");
}
#[test]
fn compression_accepted_fold_flip_and_buried_attachment() {
    let s = build(
        "joint Root - 0 0 0;joint L Root 0 0 -.5;joint H Root 0 0 .5;
        box Wing 1 1 1;region lo Wing z min;region hi Wing z max;skin Wing 1 L H;
        pin lo L=1;pin hi H=1;clip Fold 1;track Fold H 0,0,0,0 1,0,0,0,0,0,-.26;
        box Chest 2 2 2 @0,0,1.5;clip Torn 1;track Torn H 0,0,0,0 1,0,0,0,0,0,-1.5;
        clip Touch 1;track Touch H 0,0,0,0 1,0,0,0,0,0,.1",
    );
    let report = query(&s, "strainsweep Fold fps=4");
    assert!(
        report.contains("compression=26.00000%") && report.contains("volume_delta=26."),
        "{report}"
    );
    let reason = reject(&s, "strainsweep Fold fps=4 compression=20");
    assert!(
        reason.contains("first_failure frame=4") && reason.contains("Wing"),
        "{reason}"
    );
    query(&s, "strainsweep Fold fps=4 compression=20 fold=Wing");
    reject(&s, "strainsweep Torn fps=4 flips=0");
    let touching = query(&s, "strainsweep Touch fps=4 contact=Wing,Chest");
    assert!(
        touching.contains("contact_samples=5") && touching.contains("penetration_mm=100."),
        "{touching}"
    );
    reject(
        &s,
        "strainsweep Touch fps=4 contact=Wing,Chest penetration=20",
    );
    reject(&s, "strainsweep Fold gap=0");
}
#[test]
#[ignore = "optional full audit asset from dist/Showdown"]
fn dragon_compression_reproduction() {
    let src = std::fs::read_to_string("dist/Showdown/dragon/joltcad/source.forge").unwrap();
    let scene = Scene::default()
        .batch(&src, Path::new("dist/Showdown/dragon/joltcad"))
        .unwrap()
        .0
        .unwrap();
    let summary = query(&scene, "strainsweep Hover fps=24 target=Selvage3*");
    println!("{summary}");
    assert!(
        summary.contains("compression=26.") && summary.contains("edge=114,121"),
        "{summary}"
    );
    let before = query(&scene, "strainsweep Hover fps=120 target=Selvage3*");
    println!("original at 120 fps {before}");
    let (_,_,after)=scene.batch(
        "weightbrush Selvage3 Shoulder.R 2.15,1.17,.44 .65 .12;
         weightbrush Selvage3.L Shoulder.L -2.15,1.17,.44 .65 .12;
         strainsweep Hover fps=120 target=Selvage3* compression=21.1 stretch=5.66 flips=0 volume=17.7",
        Path::new(".")).unwrap();
    println!("local correction {after}");
    assert!(after.contains("p95_compression=13.9"), "{after}");
    for field in ["compression=", "p95_compression=", "volume_delta="] {
        let read = |note: &str| {
            note.split_once(field)
                .unwrap()
                .1
                .split_once('%')
                .unwrap()
                .0
                .parse::<f64>()
                .unwrap()
        };
        assert!(read(&after) < read(&before), "{field} failed to improve");
    }
}

#[test]
#[ignore = "optional full hover action from dist/Showdown"]
fn dragon_retarget_longer_neck_wider_wings_with_five_locks() {
    let src = std::fs::read_to_string("dist/Showdown/dragon/joltcad/source.forge").unwrap();
    let mut commands = Vec::new();
    let mut variant = Vec::new();
    let mut pairs = Vec::new();
    for cmd in src.split(';').map(str::trim) {
        if cmd.starts_with("clip Hover ") || cmd.starts_with("track Hover ") {
            commands.push(cmd.to_string());
        }
        if let ["joint", name, parent, x, y, z] = &cmd.split_whitespace().collect::<Vec<_>>()[..] {
            commands.push(cmd.to_string());
            if *parent == "-" {
                continue;
            }
            let [mut x, mut y, mut z] = [x, y, z].map(|s| s.parse::<f64>().unwrap());
            // Extend Neck->Nape by 10%, preserving the skull and jaw lengths.
            if matches!(*name, "Nape" | "Skull" | "Jaw") {
                y -= 0.064;
                z += 0.047;
            }
            if ["Ulna", "Palm", "Finger", "Pip"]
                .iter()
                .any(|n| name.starts_with(n))
            {
                x *= 1.1;
            }
            let prefix = if *parent == "Root" { "" } else { "Wide." };
            variant.push(format!("joint Wide.{name} {prefix}{parent} {x} {y} {z}"));
            pairs.push(format!("{name}=Wide.{name}"));
        }
    }
    commands.extend(variant);
    let opts = format!(
        "{} lock=Foot.L,Hock.L lock=Foot.R,Hock.R lock=Jaw,Skull lock=Pip0.L,Finger0.L lock=Pip0.R,Finger0.R fps=120 error=.2",
        pairs.join(" ")
    );
    let base = build(&commands.join(";"));
    // Extending all three bones by 25% instead puts the jaw behind the
    // minimum reach radius. A failed contact must reject the candidate.
    let fail = reject(
        &base,
        &format!(
            "jointframe Wide.Nape y z 0 0,-1.74,.6075;
         jointframe Wide.Skull y z 0 0,-2.5525,.9575;
         jointframe Wide.Jaw y z 0 0,-2.44,.645;
         retarget Hover OutOfReach {opts}"
        ),
    );
    assert!(fail.contains("unsolved contact Wide.Jaw"), "{fail}");
    let s = base
        .batch(&format!("retarget Hover WideHover {opts}"), Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let report = query(&s, &format!("retargetcheck Hover WideHover {opts}"));
    println!("{report}");
    let follow =
        "follow=Pip1.R follow=Pip2.R follow=Pip3.R follow=Pip1.L follow=Pip2.L follow=Pip3.L";
    let candidate = base
        .batch(
            &format!("retarget Hover FollowHover {opts} {follow}"),
            Path::new("."),
        )
        .unwrap()
        .0
        .unwrap();
    let check = query(
        &candidate,
        &format!("retargetcheck Hover FollowHover {opts} {follow}"),
    );
    println!("{check}");
    let peak = |msg: &str| {
        msg.split_whitespace()
            .find_map(|v| v.strip_prefix("position_delta_mm="))
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    assert!(
        peak(&check) < peak(&report) * 0.75 && check.contains("stretch_pct=2.600000"),
        "{check}"
    );
    assert!(
        reject(
            &base,
            &format!("retarget Hover BadHover {opts} {follow} drift=1")
        )
        .contains("drift")
    );
    assert!(
        // Original breathing translates Breast 13 mm along its 500 mm bone.
        report.contains("locks=5") && report.contains("stretch_pct=2.600000"),
        "{report}"
    );
}

#[test]
fn control_mirrors_limits_rest_orientation_and_export_skin() {
    let s=build("joint Root - 0 0 0;controller Wrist Root 2 1 0;joint Wing.L Root 1 0 0;joint Tip.L Wing.L 2 0 0;
        jointframe Wing.L x z 33;jointframe Tip.L x z 33;jointlimit Wing.L -10,-20,-40 10,20,40;
        rigmirror Wing.L .L .R x;rigtemplate Target Wrist;rigstamp Target Root Other. 1,2,3;
        box Feather .2 .1 .1 @2.2,0,0;bind Feather Tip.L;clip Fly 1;
        key Fly Wrist 1 0 0 0;key Fly Wing.L 0 0 0 0;rigexport minimal");
    let p = s.pose("Fly", 0.).unwrap();
    assert!(
        p[0].matrix
            .transform_point3(Vec3::ZERO)
            .distance(Vec3::new(2.2, 0., 0.))
            < 1e-5
    );
    assert!(query(&s, "jointaxes Wing.R").contains("rest=[-1."));
    assert!(query(&s, "skincheck Feather").contains("influences=Tip.L"));
    reject(&s, "key Fly Wing.L .5 0 25 0");
    reject(&s, "bind Feather Wrist");
    reject(&s, "joint Fail Wrist 1 2 3");
    reject(&s, "jointframe Wing.L x -x 0");
    let glb = s.glb(None).unwrap();
    let (root, bin) = unpack(&glb);
    let joints = root["skins"][0]["joints"].as_array().unwrap();
    assert_eq!(joints.len(), 3);
    assert_eq!(root["nodes"][2]["name"], "Wing.L");
    assert_eq!(root["nodes"][3]["name"], "Tip.L");
    let bind = floats(&root, bin, &root["skins"][0]["inverseBindMatrices"]);
    let mut world = glam::Mat4::IDENTITY;
    for i in 0..3 {
        let node = &root["nodes"][1 + i];
        let q = Quat::from_array(serde_json::from_value(node["rotation"].clone()).unwrap());
        let p = Vec3::from_array(serde_json::from_value(node["translation"].clone()).unwrap());
        world *= glam::Mat4::from_rotation_translation(q, p);
        let m = glam::Mat4::from_cols_array(&bind[i * 16..i * 16 + 16].try_into().unwrap());
        assert!((world * m).abs_diff_eq(glam::Mat4::IDENTITY, 1e-5));
    }
}
const ARM: &str =
    "joint Root - 0 0 0; joint Arm Root 0 0 0; joint Elbow Arm 1 0 0; joint Tip Elbow 2 0 0;
    controller Goal Root 1.5 0 0; controller Pole Root 0 0 1;box Cuff .1 .1 .1 @2,0,0;bind Cuff Tip;
    clip Fly 1;track Fly Goal 0,0,0,0 .5,0,0,0,0,.6,0 1,0,0,0";
#[test]
fn ik_bakes_moving_targets_and_reports_unreachable_or_flipped_chains() {
    let s = build(&format!(
        "{ARM};iksolve Fly Arm Tip Goal Pole fps=24 error=.01 flips=0"
    ));
    query(&s, "ikcheck Fly Arm Tip Goal fps=24 error=.01 flips=0");
    let p = s.pose("Fly", 0.5).unwrap()[0]
        .matrix
        .transform_point3(Vec3::ZERO);
    assert!(p.distance(Vec3::new(1.5, 0.6, 0.)) < 1e-5);
    assert!(reject(&s, "iksolve Fly Arm Tip 5,0,0 Pole error=1").contains("unsolved"));
    assert!(reject(&s, "iksolve Fly Arm Tip Goal 1,0,0").contains("pole"));
    reject(&s, "iksolve Fly Arm Tip Tip Pole");
    let f = build(&format!("{ARM};track Fly Elbow 0,0,0,45 1,0,0,-45"));
    assert!(reject(&f, "ikcheck Fly Arm Tip Goal flips=0").contains("flipped"));
    let glb = s.glb(None).unwrap();
    let (root, _) = unpack(&glb);
    assert_eq!(root["skins"][0]["joints"].as_array().unwrap().len(), 4);
    assert!(
        root["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n["name"] != "Goal")
    );
}
#[test]
fn world_space_foot_plant_survives_parent_motion_between_bake_frames() {
    let s = build(
        "joint Root - 0 0 0;joint Hip Root 0 0 1.5;
        joint Knee Hip 0 0 .5;joint Foot Knee 0 0 -.5;
        box Boot .2 .4 .1 @0,0,-.5;bind Boot Foot;clip Walk 1;
        track Walk Root 0,0,0,0 1,0,0,20,0,-.4,0;
        iksolve Walk Hip Foot .15,-.2,0 0,-2,1 space=world fps=60 error=.01 flips=0",
    );
    let report = query(
        &s,
        "ikcheck Walk Hip Foot .15,-.2,0 fps=240 error=.1 flips=0",
    );
    println!("{report}");
    for frame in 0..=240 {
        let boot = &s.pose("Walk", frame as f32 / 240.).unwrap()[0];
        assert!(
            boot.matrix
                .transform_point3(Vec3::ZERO)
                .distance(Vec3::new(0.15, -0.2, 0.))
                < 1e-4
        );
    }
}
#[test]
fn world_space_aim_copy_spline_and_twist() {
    let s = build(&format!(
        "{ARM};aimjoint Fly Arm x 0,1,0;copyrot Fly Elbow Arm space=local blend=.5"
    ));
    let p = s.pose("Fly", 0.).unwrap()[0]
        .matrix
        .transform_point3(Vec3::ZERO);
    assert!(
        p.distance(Vec3::Y + (Vec3::Y - Vec3::X).normalize()) < 1e-5,
        "{p}"
    );
    let s = build(&format!("{ARM};splineik Fly Arm Tip 0,1,0 0,2,0 error=.01"));
    assert!(
        s.pose("Fly", 0.).unwrap()[0]
            .matrix
            .transform_point3(Vec3::ZERO)
            .distance(2. * Vec3::Y)
            < 1e-5
    );
    let s = build(&format!(
        "{ARM};joint Twist Root 0 0 0;bind Cuff Twist;key Fly Arm 0 0 0 90;twistjoint Fly Twist Arm z .5"
    ));
    let v = s.pose("Fly", 0.).unwrap()[0]
        .matrix
        .transform_vector3(Vec3::X);
    assert!(v.distance((Vec3::X + Vec3::Y).normalize()) < 1e-5);
}
#[test]
fn geodesic_barriers_keep_contacting_limbs_separate_and_mirror_weights() {
    let base="joint Root - 0 0 0; joint Chest Root 0 0 1; joint Claw.L Root 1 0 1; joint Claw.R Root -1 0 1;
        taper Wing.L 0,1,1 1,1,1 2,1,1 @1,0,0;mirror Wing.L Wing.R x;box Body 1 1 1 @0,0,1.5;
        skin Wing.* 2;bind Body Chest;region shoulder Wing.L z min;region limb Wing.L z 1;region claw Wing.L z max;
        region opposite Wing.R z max;pin limb Claw.L=1;geoskin Wing.L .3 Chest=shoulder Claw.L=claw barrier=limb;
        weightedit Wing.L smooth 3 .7 barrier=limb;weightedit Wing.L prune .001;weightedit Wing.L normalize;
        weighttransfer Wing.L Wing.R mirror=x map=Claw.L,Claw.R limit=.01;clip Turn 1;key Turn Chest 0 25 0 0";
    let s = build(base);
    let note = query(&s, "weights claw;weights opposite");
    assert!(
        note.contains("mean Claw.L=1.000000")
            && note.contains("mean Claw.R=1.000000")
            && !note.contains("Chest"),
        "{note}"
    );
    let posed = s.pose("Turn", 0.).unwrap();
    let items = s.draws();
    for ((id, rest), deformed) in items.iter().zip(posed) {
        if id.starts_with("Wing") {
            for (&p, &q) in rest.mesh.positions.iter().zip(&deformed.mesh.positions) {
                if p[2] > 1.5 {
                    assert!(rest.matrix.transform_point3(p.into()).distance(q.into()) < 1e-6)
                }
            }
        }
    }
    let x = s
        .batch(
            "weightbrush Wing.L Chest .5,-.5,2 .1 .5 mask=claw;weights claw",
            Path::new("."),
        )
        .unwrap()
        .2;
    assert!(x.contains("Chest=0.125000"), "{x}");
    reject(&s, "geoskin Wing.L .1 Chest=shoulder barrier=limb");
    reject(&s, "weighttransfer Wing.L Wing.R limit=1");
    reject(&s, "weightedit Wing.L prune 1.5");
    s.glb(None).unwrap();
}

#[test]
fn retime_and_reduction_keep_markers_and_root_travel() {
    let s = build(&format!(
        "{ARM}; track Fly Root 0,0,0,0 .5,0,0,0,1,0,0 1,0,0,0,3,0,0;
      marker Fly plant .5;marker Fly release .75;curvekey Fly Root .5 1 ease 24;
      retime Fly Slow .5 1 2;reduce Slow Small .1 .2;posekeep Held Fly .5 Root;
      clip Sample 1;poseapply Held Sample 0;
      retime Fly Constant .5 1 1 arc=Root fps=24"
    ));
    assert_eq!(query(&s, "markers Small"), "plant t=0.5\nrelease t=1");
    assert_eq!(query(&s, "poselist"), "Held");
    let root_x = |name: &str, t: f32| {
        s.pose(name, t).unwrap()[0]
            .matrix
            .transform_point3(Vec3::ZERO)
            .x
            - 2.
    };
    for i in 0..=8 {
        let t = i as f32 / 16.;
        assert!((root_x("Fly", t) - root_x("Slow", t)).abs() < 1e-6);
    }
    assert!((root_x("Small", 1.5) - 3.).abs() < 1e-6);
    assert!((root_x("Sample", 0.) - 1.).abs() < 1e-6);
    assert!((root_x("Constant", 0.625) - 1.5).abs() < 0.005);
    let glb = s.glb(Some("Small")).unwrap();
    let (doc, _) = unpack(&glb);
    let markers = &doc["animations"][0]["extras"]["markers"];
    assert_eq!(markers["plant"], 0.5);
    assert_eq!(markers["release"], 1.0);
    reject(&s, "marker Fly end 2");
    reject(&s, "retime Fly Bad .2 .1 2");
}
#[test]
fn additive_layer_breathing_and_hermite_tangents() {
    let s = build(&format!(
        "{ARM};clip Add 1;key Add Arm 0 0 0 0;
        breathe Add Arm 1 0,0,10 0,0,.1 24;actionlayer Fly Add Composite add .5 fps=24;
        track Fly Arm 0,0,0,0 1,0,0,0;
        curvekey Fly Arm 0 1 hermite 0,0,0/0,0,1 0,0,0/0,0,-1 24"
    ));
    assert!(
        (s.pose("Composite", 0.25).unwrap()[0]
            .matrix
            .transform_point3(Vec3::ZERO)
            .z
            - 0.05)
            .abs()
            < 1e-5
    );
    assert!(
        (s.pose("Fly", 0.5).unwrap()[0]
            .matrix
            .transform_point3(Vec3::ZERO)
            .z
            - 0.25)
            .abs()
            < 1e-5
    );
    query(&s, "loopcheck Add linear=.01 angular=.01");
}

#[test]
fn fixed_step_springs_are_repeatable_periodic_and_collision_limited() {
    let src="joint Root - 0 0 0; joint Mane Root 1 0 1; joint Tip Mane 2 0 1; controller Body Root 0 0 1;
        box Lock .1 .1 .1 @1,0,1;bind Lock Mane; clip Hover 2 loop;
        breathe Hover Mane 1 0,0,0 0,.3,0 60;secondary Hover Mane 2 .8 fps=120 seed=17 noise=.01 floor=0 radius=.05 sphere=Body,.7";
    let a = build(src);
    let b = build(src);
    assert_eq!(a.glb(None).unwrap(), b.glb(None).unwrap());
    query(&a, "loopcheck Hover linear=.01 angular=.01 pose=.01");
    assert!(query(&a, "solveinfo Hover").contains("clearance_mm="));
    assert!(
        a.pose("Hover", 0.).unwrap()[0]
            .matrix
            .transform_point3(Vec3::ZERO)
            .y
            .abs()
            > 0.02
    );
    reject(&a, "secondary Hover Mane 2 .8 floor=10 max=.5");
    let s = build(
        "joint Root - 0 0 0;joint Tail Root 0 0 0;joint Tip Tail 1 0 0;
        box Pom .1 .1 .1 @1,0,0;bind Pom Tip;clip Sway 2 loop;
        breathe Sway Tail 1 0,0,20 0,0,0;secondary Sway Tail 2 .9 tip=Tip",
    );
    query(&s, "loopcheck Sway linear=.02 angular=.02");
    let p = s.pose("Sway", 0.3).unwrap()[0]
        .matrix
        .transform_point3(Vec3::ZERO);
    assert!((p.length() - 1.).abs() < 1e-5);
}
#[test]
fn two_second_hover_has_periodic_velocity_and_surface_clearance() {
    let src = "joint Root - 0 0 0;joint Breast Root 0 0 1;joint Shoulder Root .62 0 1;
        box Body 1 .4 .4 @0,0,1;bind Body Breast;
        box Wing .1 .1 .1 @.62,0,1;bind Wing Shoulder;
        clip Hover 2 loop;breathe Hover Shoulder 1 0,0,0 -.18,0,0 120";
    let base = build(src);
    reject(
        &base,
        "strainsweep Hover target=Wing contact=Wing,Body penetration=0",
    );
    let trained = build(&format!(
        "{src};
        secondary Hover Shoulder 3 .85 fps=120 seed=71 noise=.003 radius=.06 sphere=Breast,.5"
    ));
    let report = query(&trained, "solveinfo Hover");
    println!("{report}");
    assert!(!report.contains("constrained_samples=0 "), "{report}");
    query(
        &trained,
        "loopcheck Hover fps=120 linear=.01 angular=.01 pose=.01",
    );
    let sweep = query(
        &trained,
        "strainsweep Hover fps=240 target=Wing contact=Wing,Body penetration=0",
    );
    assert!(sweep.contains("contact_samples=0 "), "{sweep}");
}
#[test]
fn retarget_wider_chain_locks_attachment_and_respects_limits() {
    let s=build(&format!("{ARM};iksolve Fly Arm Tip Goal Pole fps=60;
        joint Wide Root 0 0 0;joint Lower Wide 1.3 0 0;joint Claw Lower 2.6 0 0;
        joint Neck Root 0 1 0;joint LongNeck Root 0 1.8 0;jointlimit LongNeck -10,-30,-10 10,30,10;
        key Fly Neck 0 0 90 0;marker Fly apex .5;
        retarget Fly WideFly Arm=Wide Elbow=Lower Tip=Claw Neck=LongNeck lock=Tip,Pole twist=Neck,y,.75 fps=60 error=.2"));
    let note = query(
        &s,
        "retargetcheck Fly WideFly Arm=Wide Elbow=Lower Tip=Claw lock=Tip,Pole fps=60 error=.2",
    );
    assert!(
        note.contains("locks=1") && note.contains("stretch_pct=0.0000"),
        "{note}"
    );
    assert!(query(&s, "markers WideFly").contains("apex t=0.5"));
    let r = query(&s, "keys WideFly LongNeck");
    assert!(
        r.lines().all(|x| x.contains("30.") || x.contains("29.99")),
        "{r}"
    );
    reject(&s, "retarget Fly Bad Tip=Claw Arm=Claw");
    reject(&s, "retarget Fly Bad Arm=Wide follow=Tip");
    reject(
        &s,
        "retarget Fly Bad Arm=Wide Elbow=Lower Tip=Claw lock=Tip,Pole follow=Tip",
    );
    reject(&s, "retarget Fly Bad Arm=Wide drift=-1");
    reject(&s, "retarget Fly Bad Arm=Wide lock=Tip,Pole");
}

#[test]
fn dual_quaternions_preserve_cross_section_and_bake_portable_linear_weights() {
    let base =
        "box Sleeve .2 .2 1; joint Root - 0 0 0;joint Neck Root 0 0 0;joint Wrist Root 0 0 0;
        skin Sleeve .5 Neck Wrist;region upper Sleeve z max;clip Twist 1;
        track Twist Wrist 0,0,0,0 1,0,0,160;track Twist Root 0,0,0,0 1,0,0,0,.3,0,0";
    let linear = build(base);
    let dual = build(&format!("{base};skinmode Sleeve dual"));
    let radius = |scene: &Scene| {
        let x = scene.pose("Twist", 1.).unwrap();
        let p = Vec3::from(x[0].mesh.positions[0]) - 0.3 * Vec3::X;
        p.truncate().length()
    };
    assert!(radius(&linear) < 0.03);
    assert!((radius(&dual) - 0.1 * 2f32.sqrt()).abs() < 1e-5);
    let report = query(&dual, "deformcheck Sleeve Twist");
    assert!(
        report.contains("target=linear") && report.contains("volume_error_pct=96."),
        "{report}"
    );
    query(&dual, "strainsweep Twist fps=30 volume=.01 stretch=.01");
    assert!(dual.glb(None).unwrap_err().contains("skinbake"));
    let corrected = dual
        .batch("corrective upper Wrist z 30 120 0,0,.04", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    reject(&corrected, "skinbake Sleeve Aux fps=4 error=.01");
    let baked = corrected
        .batch("skinbake Sleeve Aux fps=120 error=.1", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let note = query(&baked, "deformcheck Sleeve Twist fps=240 error=.1");
    assert!(
        note.contains("helpers=2") && note.contains("target=baked"),
        "{note}"
    );
    let glb = baked.glb(None).unwrap();
    let (doc, bin) = unpack(&glb);
    assert_eq!(doc["skins"][0]["joints"].as_array().unwrap().len(), 5);
    let attrs = &doc["meshes"][0]["primitives"][0]["attributes"];
    for w in floats(&doc, bin, &attrs["WEIGHTS_0"]).as_chunks::<4>().0 {
        assert_eq!(*w, [1., 0., 0., 0.]);
    }
    assert_eq!(
        query(&baked, "rig").lines().next().unwrap(),
        "3 joints 1 bound 1 clips 0 packs"
    );
}
#[test]
fn multiple_high_twist_regions_share_a_minimal_portable_skeleton() {
    let mut src =
        "joint Root - 0 0 0;jointframe Root y z 23;clip Bend 1;rigexport minimal".to_string();
    let cases = [
        ("Shoulder", "160,0,0"),
        ("Neck", "0,170,0"),
        ("Wrist", "0,0,165"),
        ("Tail", "-150,10,0"),
    ];
    for (i, (id, angle)) in cases.iter().enumerate() {
        src.push_str(&format!(
            ";box {id} .2 .2 .5 @{i},0,0;
            joint {id}A Root {i} 0 0;joint {id}B {id}A {i} 0 0;
            skin {id} .1 {id}A {id}B;track Bend {id}B 0,0,0,0 1,{angle};
            skinmode {id} dual"
        ));
    }
    let s = build(&src);
    query(
        &s,
        "strainsweep Bend fps=120 stretch=.01 volume=.01 flips=0",
    );
    for (id, _) in cases {
        let before = query(&s, &format!("deformcheck {id} Bend fps=120"));
        let loss = before
            .split_once("volume_error_pct=")
            .unwrap()
            .1
            .parse::<f64>()
            .unwrap();
        assert!(loss > 90., "{before}");
        src.push_str(&format!(";skinbake {id} Aux{id} fps=60 error=.1"));
    }
    let baked = build(&src);
    for (id, _) in cases {
        let after = query(&baked, &format!("deformcheck {id} Bend fps=240 error=.1"));
        println!("{after}");
        let loss = after
            .split_once("volume_error_pct=")
            .unwrap()
            .1
            .parse::<f64>()
            .unwrap();
        assert!(loss < 0.01, "{after}");
    }
    let bytes = baked.glb(Some("Bend")).unwrap();
    let (doc, _) = unpack(&bytes);
    assert_eq!(doc["skins"][0]["joints"].as_array().unwrap().len(), 5);
}

// Optional independent importer checks. The fixture directory is unique per
// test. Blender runs headless with its default configuration and no user data.
fn check_blender(scene: &Scene, files: &[(&str, &str)], script: &str) {
    use std::process::Command;
    let parent = std::env::current_dir().unwrap().join("target");
    std::fs::create_dir_all(&parent).unwrap();
    let folder = parent.join(format!("kinematics-{}-{}", std::process::id(), files[0].0));
    std::fs::create_dir(&folder).unwrap();
    for &(file, name) in files {
        std::fs::write(folder.join(file), scene.glb(Some(name)).unwrap()).unwrap();
    }
    let out = Command::new("blender")
        .args([
            "-b",
            "--factory-startup",
            "-t",
            "6",
            "--python-exit-code",
            "1",
            "--python-expr",
            script,
            "--",
        ])
        .arg(&folder)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines().filter(|l| l.starts_with("RESULT")) {
        println!("{line}");
    }
    assert!(
        out.status.success(),
        "{}\n{}",
        stdout.lines().rev().take(24).collect::<Vec<_>>().join("\n"),
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::remove_dir_all(folder).unwrap();
}
#[test]
#[ignore = "optional Blender with the full Jeep fixture from dist/ModelingAudit"]
fn wheels_on_all_jeep_vertices_in_blender() {
    let original = std::fs::read_to_string("dist/ModelingAudit/test-clip/jeep.forge").unwrap();
    // Discard the external helper's four spindle tracks, retain the authored
    // chassis, mount keys, materials, geometry and all 1480 rigid bindings.
    let mut source = original
        .split(';')
        .filter(|s| !s.starts_with("track Probe Roll"))
        .collect::<Vec<_>>()
        .join(";")
        .replacen(
            "joint Chassis Root ",
            "joint Pivot Root -4 0 0;joint Chassis Pivot ",
            1,
        );
    for tag in ["FP", "FN", "RP", "RN"] {
        source.push_str(&format!(";wheel Probe Roll{tag} .3875"));
        if tag == "FP" {
            source.push_str(" drive=2.25,2.5,90");
        }
    }
    source.push_str(";clip Bend 1;track Bend Root 0,0,0,0 1,0,0,-90,0,-4,0");
    for tag in ["FP", "FN", "RP", "RN"] {
        source.push_str(&format!(";wheel Bend Roll{tag} .3875"));
        if tag.ends_with('N') {
            source.push_str(" axis=-x");
        }
    }
    // The centerline describes a quarter circle of radius 4 m. All four
    // steering angles are tangent to their own paths, independent of heave.
    source.push_str(";clip Turn 1;track Turn Pivot 0,0,0,0 1,0,0,-90");
    for tag in ["FP", "FN", "RP", "RN"] {
        let x = if tag.ends_with('N') { -0.83 } else { 0.83 };
        let y: f64 = if tag.starts_with('F') { -1.534 } else { 1.43 };
        let steer = y.atan2(4. + x).to_degrees();
        source.push_str(&format!(
            ";track Turn Mount{tag} 0,0,0,{steer} .5,0,0,{steer},0,0,.04 1,0,0,{steer};wheel Turn Roll{tag} .3875"
        ));
        if tag.ends_with('N') {
            source.push_str(" axis=-x");
        }
    }
    let scene = Scene::default()
        .batch(&source, Path::new("."))
        .unwrap()
        .0
        .unwrap();
    check_blender(
        &scene,
        &[
            ("straight.glb", "Probe"),
            ("bend.glb", "Bend"),
            ("turn.glb", "Turn"),
        ],
        r#"
from pathlib import Path
import bpy, numpy as np,json,math
from math import sin,cos,pi
import sys
folder=Path(sys.argv[-1])
groups=json.loads(Path("dist/ModelingAudit/test-clip/joints.json").read_text())
radius=.3875
axes={"FP":(.83,-1.534),"FN":(-.83,-1.534),"RP":(.83,1.43),"RN":(-.83,1.43)}
def rz(a):
    return np.array([[cos(a),-sin(a),0],[sin(a),cos(a),0],[0,0,1]])
def rx(a):
    return np.array([[1,0,0],[0,cos(a),-sin(a)],[0,sin(a),cos(a)]])
def pos(o):
    data=o.data
    v=np.empty(len(data.vertices)*3,dtype='f')
    data.vertices.foreach_get('co',v)
    t=np.array(o.matrix_world,dtype=float)
    return v.reshape(-1,3)@t[:3,:3].T+t[:3,3]
for variant in ['straight','bend','turn']:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    assert 'FINISHED' in bpy.ops.import_scene.gltf(filepath=str(folder/(variant+'.glb')),merge_vertices=False)
    sc=bpy.context.scene
    assert sc.render.fps==24
    start=int(min(a.frame_range[0] for a in bpy.data.actions))
    sc.frame_set(start);bpy.context.view_layer.update()
    sets={}
    for o in sc.objects:
        if o.type=='MESH' and o.name in groups:
            sets.setdefault(groups[o.name],[]).append(o)
    print("CHECK",variant,len(sets),sum(len(a) for a in sets.values()),flush=True)
    assert sum(len(a) for a in sets.values())==1480
    rest={key:np.concatenate([pos(o) for o in members]) for key,members in sets.items()}
    maxima={key:0. for key in sets}
    end=72 if variant=='straight' else 24
    for step in range(end*4+1):
        f=step/4
        sc.frame_set(start+int(f),subframe=f-int(f))
        dg=bpy.context.evaluated_depsgraph_get()
        if variant=="straight":
            turns=min(f/12,2)-max(0,min(1,(f-30)/24))
            delta=np.array([0,-turns*2*pi*radius,0])
            yaw=0
        else:
            delta=np.array([0,-4*f/24,0])
            yaw=-pi/2*f/24
            if variant=="turn":
                pivot=np.array([-4.,0.,0.])
                delta=pivot-rz(yaw)@pivot
        for key,members in sets.items():
            p=rest[key]
            pts=np.concatenate([pos(o.evaluated_get(dg)) for o in members])
            if key!="Chassis":
                x,y=axes[key[-2:]]
                center=np.array([x,y,radius])
                if variant=="straight":
                    a=2*pi*turns+(pi/2*min(1,max(0,(f-54)/6)) if key=='RollFP' else 0)
                    b=pi/12*max(0,(f-60)/12) if key[-2]=='F' else 0
                elif variant=="turn":
                    a=-yaw*np.hypot(4+x,y)/radius
                    b=np.arctan2(y,4+x)
                else:
                    a=(-4*sin(yaw)/(pi/2)-x*yaw)/radius
                    b=0
                if key.startswith("Mount"):
                    a=0
                p=(p-center)@(rz(b)@rx(a)).T+center
                if variant=="turn":
                    p[:,2]+=.04*(1-abs(f/12-1))
            expected=p@rz(yaw).T+delta
            max_mm=1000*float(np.linalg.norm(pts-expected,axis=1).max())
            maxima[key]=max(max_mm,maxima[key])
        if step%96==0:print("STEP",variant,f,max(maxima.values()),flush=True)
    print("RESULT",variant,end*4+1,maxima,flush=True)
    assert max(maxima.values())<0.1

"#,
    );
}

#[test]
#[ignore = "optional Blender rig orientation and deform bake"]
fn rest_frames_and_portable_skin_in_blender() {
    let scene=build("joint Root - 0 0 0;controller Guide Root 0 1 0;
        joint Wing.L Root 1 0 0;joint Tip.L Wing.L 2 0 0;
        jointframe Wing.L x z 33;jointframe Tip.L x z 33;rigmirror Wing.L .L .R x;
        box Feather .1 .1 .1 @2.1,0,0;bind Feather Tip.L;
        joint Neck Root 0 0 0;joint Wrist Root 0 0 0;
        box Sleeve .2 .2 1;skin Sleeve .5 Neck Wrist;region upper Sleeve z max;
        clip Twist 1;track Twist Wrist 0,0,0,0 1,0,0,160;track Twist Root 0,0,0,0 1,0,0,0,.3,0,0;
        skinmode Sleeve dual;corrective upper Wrist z 30 120 0,0,.04;skinbake Sleeve Aux fps=120 error=.1;marker Twist apex .5");
    check_blender(
        &scene,
        &[("oriented.glb", "Twist")],
        r#"
import bpy,sys,numpy as np
from pathlib import Path
from math import cos,sin,radians
bpy.ops.wm.read_factory_settings(use_empty=True)
assert 'FINISHED' in bpy.ops.import_scene.gltf(filepath=str(Path(sys.argv[-1])/'oriented.glb'),bone_heuristic='BLENDER',merge_vertices=False)
sc=bpy.context.scene
arm,=[o for o in sc.objects if o.type=='ARMATURE']
assert 'Guide' not in arm.data.bones
a=radians(33)
L=np.array([[0,1,0],[-cos(a),0,-sin(a)],[-sin(a),0,cos(a)]])
S=np.diag([-1,1,1])
for name,expected in [('Wing.L',L),('Tip.L',L),('Wing.R',S@L@S),('Tip.R',S@L@S)]:
    actual=np.array(arm.matrix_world @ arm.data.bones[name].matrix_local)[:3,:3]
    print("RESULT",name,actual.tolist())
    assert np.abs(actual-expected).max()<1e-5
obj=bpy.data.objects["Sleeve"]
def pos(o):
    v=np.empty(3*len(o.data.vertices),dtype='f')
    o.data.vertices.foreach_get('co',v)
    t=np.array(o.matrix_world,dtype=float)
    return v.reshape(-1,3)@t[:3,:3].T+t[:3,3]
start=int(min(a.frame_range[0] for a in bpy.data.actions))
sc.frame_set(start)
p=pos(obj);peak=0.
for i in range(97):
    sc.frame_set(start+i//4,subframe=(i%4)/4)
    t=i/96
    a=radians(t*80)
    q=np.array([[cos(a),-sin(a),0],[sin(a),cos(a),0],[0,0,1]])
    expected=p@q.T+np.array([t*.3,0,0])
    u=min(1,max(0,(160*t-30)/90))
    expected[p[:,2]>0,2]+=.04*u*u*(3-2*u)
    observed=pos(obj.evaluated_get(bpy.context.evaluated_depsgraph_get()))
    peak=max(peak,float(np.linalg.norm(expected-observed,axis=1).max())*1000)
print("RESULT skinbake_mm",peak)
assert peak<.1
"#,
    );
}

#[test]
fn examples_replay_unchanged() {
    let chapter = include_str!("../docs/kinematics.md");
    let mut examples = 0;
    for block in chapter.split("```text\n").skip(1) {
        let code = block.split_once("```").unwrap().0;
        let scene = build(code);
        if !scene.rig().selection(None).unwrap().is_empty() {
            scene.glb(None).unwrap();
        }
        examples += 1;
    }
    assert_eq!(examples, 4);
}

#[test]
fn corrective_contributes_to_drift_and_guards_export() {
    let src = "joint Root - 0 0 0;joint Bone Root 0 0 0;controller Driver Root 1 0 0;
        box Cuff 1 1 1;skin Cuff .2 Bone;region Top Cuff z max;
        clip Rest 1;key Rest Driver 0 0 0 0;clip Act 1;track Act Driver 0,0,0,0 1,0,0,90;
        corrective Top Driver z 0 90 0,0,.025";
    let s = build(src);
    let moved = s
        .batch(
            "offset Top 0 0 .1;skinbake Cuff Aux fps=60 error=.1",
            Path::new("."),
        )
        .unwrap()
        .0
        .unwrap();
    let max_z = |scene: &Scene| {
        scene.pose("Act", 1.).unwrap()[0]
            .mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::NEG_INFINITY, f32::max)
    };
    assert!((max_z(&moved) - 0.625).abs() < 1e-6);
    assert!((max_z(&s) - 0.525).abs() < 1e-6);
    moved.glb(None).unwrap();
    let err = reject(&s, "drift Rest Act 24 20");
    assert!(err.contains("Cuff") && err.contains("vertex="), "{err}");
    let baked = s
        .batch("skinbake Cuff Aux fps=60 error=.1", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    query(&baked, "deformcheck Cuff Act fps=120 error=.1");
    let glb = baked.glb(None).unwrap();
    let (doc, _) = unpack(&glb);
    assert!(
        doc["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n["name"] != "Driver")
    );
}
#[test]
fn protected_wheel_bake_survives_reduction_and_replay() {
    let scene = build(&format!(
        "{CAR};{DRIVE};marker Move stop 1;reduce Move Reduced 40 100"
    ));
    query(&scene, "wheelcheck Reduced");
    assert_eq!(query(&scene, "markers Reduced"), "stop t=1");
    assert_eq!(
        query(&scene, "keys Move Spin"),
        query(&scene, "keys Reduced Spin")
    );
    scene.glb(Some("Reduced")).unwrap();
}

#[test]
fn contact_distinguishes_coincident_shells_grazing_edges_and_gaps() {
    let scene = build(
        "joint Root - 0 0 0;joint Bone Root 0 0 0;
        box A 2 .1 .1;box B .1 2 .1 @0,0,.12;copy A Coincident;bind A Bone;
        clip Still 1;key Still Bone 0 0 0 0",
    );
    query(
        &scene,
        "strainsweep Still fps=1 contact=A,B gap=20.001 penetration=0",
    );
    reject(&scene, "strainsweep Still fps=1 contact=A,B gap=19.999");
    reject(
        &scene,
        "strainsweep Still fps=1 contact=A,Coincident penetration=1",
    );
    let touching = scene
        .batch("at B 0 0 .1", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    query(
        &touching,
        "strainsweep Still fps=1 contact=A,B gap=.001 penetration=.001",
    );
}

#[test]
fn retarget_follow_aims_without_stretch_or_changes_to_the_locked_branch() {
    let s = build(&format!(
        "{ARM};joint Extra Elbow 1 1 0;joint End Extra 1 2 0;joint Wide Root 0 0 0;joint Lower Wide 1.2 0 0;joint Claw Lower 2.4 0 0;joint Adj Lower 1.2 1 0;joint Far Adj 1.2 2 0"
    ));
    let opts = "Arm=Wide Elbow=Lower Tip=Claw Extra=Adj End=Far lock=Tip,Pole error=.1";
    let a = s
        .batch(
            &format!("retarget Fly With {opts} follow=End"),
            Path::new("."),
        )
        .unwrap()
        .0
        .unwrap();
    let check = query(&a, &format!("retargetcheck Fly With {opts} follow=End"));
    assert!(
        check.contains("stretch_pct=0.000") && check.contains("followed=1"),
        "{check}"
    );
    assert!(
        reject(
            &s,
            &format!("retarget Fly Bad {opts} follow=End drift=.001")
        )
        .contains("drift")
    );
}

#[test]
fn one_line_moves_a_chain_and_its_other_side() {
    let rig = "joint root - 0 0 0;joint a root .2 0 1;joint b a .3 0 1;joint a.r root -.2 0 1;\
        joint b.r a.r -.3 0 1;box x .1 .1 .1 @.3,0,1;box y .1 .1 .1 @-.3,0,1;bind x b;bind y b.r;clip T 2 loop;";
    let s = build(&format!(
        "{rig}swing T a,b 0,20,0 0,0,.02 cycles=2 mirror=x;swing T root 2,0,0 mirror=x"
    ));
    // Both sides stand in a mirror at every moment.
    for t in [0., 0.13, 0.5, 0.77, 1.4, 2.] {
        let draws = s.pose("T", t).unwrap();
        let [x, y] = [0, 1].map(|i| draws[i].matrix.transform_point3(Vec3::ZERO));
        assert!(
            (x * Vec3::new(-1., 1., 1.)).distance(y) < 1e-3,
            "{t}: {x} {y}"
        );
    }
    let wrap = query(&s, "loopcheck T");
    assert!(wrap.contains("pose_mm=0.0"), "{wrap}");
    // Half a cycle later on the other side.
    let s = build(&format!("{rig}swing T a 0,20,0 cycles=1 mirror=x,.5"));
    let at = |t: f32, i: usize| {
        s.pose("T", t).unwrap()[i]
            .matrix
            .transform_point3(Vec3::ZERO)
    };
    let flip = Vec3::new(-1., 1., 1.);
    assert!((at(0.3, 0) * flip).distance(at(1.3, 1)) < 1e-3);
    // A pulse is over where it was told to be and holds in between.
    let s = build(&format!("{rig}pulse T b 90,0,0 at=.5,1.9 dur=.2 hold=.3"));
    let turn = |t: f32| {
        let q = s.pose("T", t).unwrap()[0]
            .matrix
            .to_scale_rotation_translation()
            .1;
        q.angle_between(Quat::IDENTITY).to_degrees()
    };
    assert!(
        turn(0.45) < 0.1 && turn(1.05) < 0.1,
        "{} {}",
        turn(0.45),
        turn(1.05)
    );
    assert!((turn(0.75) - 90.).abs() < 0.5, "{}", turn(0.75));
    // The last one runs over the end of the loop.
    assert!((turn(0.1) - 90.).abs() < 0.5 && (turn(0.) - turn(2.)).abs() < 0.1);
    reject(&s, "swing T b 1,0,0 cycles=1.5");
    reject(&s, "swing T b 1,0,0 speed=2");
    reject(&s, "pulse T b 1,0,0");
    reject(&s, "pulse T b 1,0,0 at=3");
}
