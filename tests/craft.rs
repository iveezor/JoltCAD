use glam::Vec3;
use joltcad::Scene;
use std::path::Path;

fn build(s: &str) -> Scene {
    Scene::default()
        .batch(s, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}
fn query(scene: &Scene, s: &str) -> String {
    let (next, log, text) = scene.batch(s, Path::new(".")).unwrap();
    assert!(next.is_none() && log.is_empty());
    text
}

const MOTION: &str =
    "joint root - 0 0 0;joint arm root 0 0 0;box hand .2 .3 .4 @1,0,0;bind hand arm;
clip reach 1;track reach root 0,0,0,0,3,0,0 1,0,0,0,4,0,0;key reach arm 0 0 0 0;
clip wrong 1;key wrong arm 0 0 0 90;
clip step 1 loop;track step root 0,0,0,0,10,0,0 1,0,0,0,11,0,0;
track step arm 0,0,0,60 .5,0,0,0 .6,0,0,0 1,0,0,60;
pack options reach wrong step";

#[test]
fn match_search_skips_source_and_bakes_continuous_root_through_wrap() {
    let a = build(MOTION);
    let q = query(&a, "match reach .75 @options .2 10");
    assert!(q.starts_with("match=step second=0.5 "), "{q}");
    let (b, log, _) = a
        .batch(
            "match reach .75 @options .2 10;joinclip take reach .75 @options .2 10",
            Path::new("."),
        )
        .unwrap();
    let b = b.unwrap();
    assert!(!log.contains("match"));
    let replay = build(&format!("{MOTION};{log}"));
    assert_eq!(
        b.glb(Some("take")).unwrap(),
        replay.glb(Some("take")).unwrap()
    );
    assert_eq!(query(&a, "keys reach"), query(&b, "keys reach"));
    for t in [0., 0.3, 0.75, 0.85, 1.249, 1.25, 1.251, 1.75] {
        let p = b.pose("take", t).unwrap()[0]
            .matrix
            .transform_point3(Vec3::ZERO);
        if t <= 0.75 {
            assert!(
                p.distance(
                    a.pose("reach", t).unwrap()[0]
                        .matrix
                        .transform_point3(Vec3::ZERO)
                ) < 1e-4
            );
        }
        assert!(
            ((p - Vec3::X * (3. + t)).length() - 1.).abs() < 0.0001,
            "root {t} {p:?}"
        );
    }
}
#[test]
fn match_checks_limits_and_retains_oneshot_end() {
    let a = build(MOTION);
    for q in [
        "match reach 1.2 step",
        "match reach NaN step",
        "match reach 0 @no",
        "match reach 0 wrong .1 99",
        "match reach 0 wrong 2",
        "match reach 0 wrong 0",
        "joinclip wrong reach 0 step",
        "joinclip ! reach 0 step",
        "clip long 500;key long arm 0 0 0 0;match reach .4 long",
    ] {
        assert!(a.batch(q, Path::new(".")).is_err(), "{q}");
    }
    let one = build(
        "joint base - 0 0 0;joint pivot base 0 0 0;box tip 1 1 1 @1,0,0;bind tip pivot;clip hold 1;key hold pivot 0 0 0 0;clip turn 1;track turn pivot 0,0,0,-90 .5,0,0,0 1,0,0,90;joinclip move hold .2 turn .1 10",
    );
    let p = one.pose("move", 2.).unwrap()[0]
        .matrix
        .transform_point3(Vec3::ZERO);
    assert!(p.distance(Vec3::Y) < 1e-4, "{p:?}");
}
#[test]
fn strain_finds_a_problem_edge_and_rejects_a_bad_pose_when_requested() {
    let a = build(
        "box sleeve .1 .1 1 @0,0,1;joint root - 0 0 0;joint arm root 0 0 0;joint mid arm 0 0 1;joint tip mid 0 0 2;skin sleeve .3 arm mid;clip bend 1;key bend mid 0 0 0 0;key bend mid 1 0 90 0",
    );
    assert!(query(&a, "strain bend 0 .01").contains("strain=0.000%"));
    assert!(query(&a, "strain bend 1").contains("object=sleeve edge="));
    for cmd in [
        "strain bend .7 -2",
        "strain bend 2",
        "strain bend 1 NaN",
        "pose bend 1;strain bend 1 5",
        "unbind sleeve;strain bend 0",
    ] {
        assert!(a.batch(cmd, Path::new(".")).is_err(), "{cmd}");
    }
}
#[test]
fn focus_is_measured_at_fixed_framing_and_bounded_by_selection() {
    let a = build(
        "box cube 1 1 1;beam main -1 -1 0 1 -1 0 .12 FF8430;beam side -1 -1 .4 1 -1 .4 .4 FFFFFF;wave far 4 0 0 1 FF0033 .1 1 2",
    );
    assert!(query(&a, "fxcheck main").contains("support-dominates"));
    assert!(query(&a, "fxcheck far 0 0 0").contains("unseen"));
    let b = a
        .batch("fxfocus main side .02", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert!(query(&b, "fxcheck main").contains("primary-leads"));
    assert_eq!(
        query(&a, "effects main;effects far"),
        query(&b, "effects main;effects far")
    );
    for q in [
        "fxfocus missing *",
        "fxfocus main * 0",
        "fxfocus main main",
        "fxcheck absent",
        "fxcheck main -1",
        "fxcheck main 1 0 91",
        "lighting solid;fxcheck main",
    ] {
        assert!(a.batch(q, Path::new(".")).is_err(), "{q}");
    }
}
