use joltcad::{Scene, view};
use std::{path::Path, sync::Arc};

fn run(scene: &Scene, code: &str) -> Scene {
    scene
        .batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}: {e}"))
        .0
        .unwrap()
}

#[test]
fn bevel_is_sealed_and_preserves_linked_parts() {
    for shape in [
        "box a 2 1 1",
        "cylinder a 1 2 16",
        "extrude a .5 0,0 2,0 1,2",
        "taper a 0,1,2 1,.5,1",
    ] {
        let scene = run(
            &Scene::default(),
            &format!("{shape};link a b @3,0,0;require"),
        );
        for steps in [1, 3, 6] {
            let result = run(&scene, &format!("bevel a .08 {steps};require"));
            let items = result.items();
            assert!(Arc::ptr_eq(&items[0].mesh, &items[1].mesh));
            if shape.starts_with("box") {
                assert_eq!(
                    items[0].mesh.indices.len() / 3,
                    12 + 24 * steps + 8 * steps * steps
                );
            }
        }
        for invalid in ["bevel b .02", "bevel a 0", "bevel a .05 17", "bevel a 100"] {
            assert!(scene.batch(invalid, Path::new(".")).is_err());
        }
    }
    assert!(
        Scene::default()
            .batch("extrude a 1 0,0 2,0 1,1 2,2 0,2;bevel a .1", Path::new("."))
            .is_err()
    );
}

#[test]
fn scattering_survives_paint_and_is_opt_in() {
    let scene = run(
        &Scene::default(),
        "mat wax BB8877;box a 1 .1 1 :wax;lighting studio 14;light rim 0 1 0 FF6060 4 3",
    );
    let wax = run(&scene, "subsurface wax .8 .25 FF9966");
    let render = |s: &Scene| view::render_scene(s, 0., 120, 96, 0., 0.).unwrap();
    assert_ne!(render(&scene), render(&wax));
    assert_eq!(render(&scene), render(&run(&wax, "subsurface wax 0 .25")));
    let file = run(&wax, "unwrap a 128;require").glb(None).unwrap();
    assert!(String::from_utf8_lossy(&file).contains("joltSubsurface"));
    for bad in [
        "subsurface wax 1 -1",
        "subsurface wax 2 1",
        "subsurface wax 1 NaN",
        "subsurface wax .5 1 XYZ",
    ] {
        assert!(scene.batch(bad, Path::new(".")).is_err());
    }
}

#[test]
fn cached_audits_track_geometry_and_budget() {
    let scene = run(&Scene::default(), "box a 1 1 1;require 12");
    let moved = run(&scene, "move a 1 0 0;require 12");
    for cmd in [
        "require 11",
        "bevel a .1;require 12",
        "uv a 0 0;require",
        "copy a b;require 12",
    ] {
        assert!(moved.batch(cmd, Path::new(".")).is_err(), "{cmd}");
    }
    assert!(moved.check(12).contains("flagged=0 over_budget=0"));
}
