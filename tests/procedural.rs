use joltcad::Scene;
use std::{path::Path, sync::Arc};
fn apply(s: &Scene, code: &str) -> Scene {
    s.batch(code, Path::new(".")).unwrap().0.unwrap()
}
fn scene(code: &str) -> Scene {
    apply(&Scene::default(), code)
}
fn at(s: &Scene, id: &str, expected: [f32; 3]) {
    let delta = s.selected(id).unwrap()[0].1.matrix.w_axis.truncate() - glam::Vec3::from(expected);
    assert!(delta.length() < 1e-4, "{id} offset {delta}");
}
#[test]
fn kit_grid_uses_shared_mesh_and_keeps_individual_edits() {
    let code = "taper kit.post 0,.4,.5 1,.2,.3,.05,0 2,.4,.5;box kit.cap .6 .6 .1 @0,0,2;pattern kit.* arch grid 3 2 2 5;require";
    let s = scene(code);
    at(&s, "arch.4.cap", [2., 5., 2.]);
    assert_eq!(s.draws().len(), 12);
    assert_eq!(s.glb(None).unwrap(), scene(code).glb(None).unwrap());
    let s = apply(
        &s,
        "unlink arch.2.post;reshape kit.post taper 0,.5,.4 3,.3,.2;move arch.3.cap 0 0 1;require",
    );
    at(&s, "arch.3.cap", [0., 5., 3.]);
    let mesh = |id| s.selected(id).unwrap()[0].1.mesh.clone();
    assert!(Arc::ptr_eq(&mesh("kit.post"), &mesh("arch.1.post")));
    assert!(!Arc::ptr_eq(&mesh("kit.post"), &mesh("arch.2.post")));
    assert_eq!(mesh("kit.post").indices.len(), 36);
    assert_eq!(mesh("arch.2.post").indices.len(), 60);
    let s = apply(&s, "delete arch.*;delete kit.*");
    assert!(s.items().is_empty());
}
#[test]
fn steps_ring_pivot_and_polyline_distance() {
    let s = scene(
        "box seed 1 1 1 @3,0,0;pattern seed rail line 4 0 -1 .5;pattern seed orbit ring 4 360 2,0,0;pattern seed row path 5 0,1,0 0,1,3",
    );
    at(&s, "rail.3", [3., -3., 1.5]);
    at(&s, "orbit.1", [2., 1., 0.]);
    at(&s, "orbit.3", [2., -1., 0.]);
    at(&s, "row.1", [3., 1., 0.]);
    at(&s, "row.2", [3., 1., 1.]);
    at(&s, "row.4", [3., 1., 3.]);
    assert!(
        s.items()
            .iter()
            .all(|d| Arc::ptr_eq(&d.mesh, &s.items()[0].mesh))
    );
}
#[test]
fn overflow_collisions_and_bad_profiles_roll_back() {
    let s = scene("box a 1 1 1;box b.2 1 1 1;link a follower");
    for cmd in [
        "pattern a b line 3 1 0 0",
        "pattern a b grid 32768 32768 1 1",
        "pattern a b line 1 0 1 0",
        "pattern a b path 4 0,0,0",
        "pattern a b path 4 1,1,1 1,1,1",
        "pattern a b ring 4 nan",
        "pattern a b line 2 inf 0 0",
        "taper c 0,1,1 1,0,1",
        "taper c 0,1,1 0,1,1",
        "taper c 0,1,1 1,1,1,1",
        "sphere ball 1 128 128;pattern ball c line 256 3 0 0",
    ] {
        assert!(s.batch(cmd, Path::new(".")).is_err(), "{cmd}");
        assert_eq!(s.items().len(), 3);
    }
    // A linked part can lead a pattern. Copies link to its source.
    let s = s
        .batch("pattern follower row ring 2", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert_eq!(s.items().len(), 4);
    assert!(Arc::ptr_eq(&s.items()[3].mesh, &s.items()[0].mesh));
}
#[test]
fn grids_climb_and_free_text_cameras_and_thin_strips_are_read() {
    let s = scene("box slot .1 .01 .004;pattern slot vent grid 2 3 .11 0 .02");
    at(&s, "vent.1", [0.11, 0., 0.]);
    at(&s, "vent.5", [0.11, 0., 0.04]);
    let error = |code: &str| {
        s.batch(code, Path::new("."))
            .err()
            .unwrap_or_else(|| panic!("{code}"))
    };
    assert!(error("pattern slot v2 grid 2 3 .11 0").contains("nonzero spacing"));
    // Lettering with plain spaces equals the underscore form.
    let s = scene("text a .3 .1 .01 FM MHz;text b .3 .1 .01 FM_MHz;require");
    let mesh = |id| s.selected(id).unwrap()[0].1.mesh.clone();
    assert_eq!(mesh("a").positions, mesh("b").positions);
    let s = apply(
        &s,
        "camera p auto a view=front;camera q a view=front;camera r auto * lens=50;camera t auto lens=50",
    );
    let camera = |id| s.batch(&format!("cameras {id}"), Path::new(".")).unwrap().1;
    assert_eq!(
        camera("p").replace("\"p\"", ""),
        camera("q").replace("\"q\"", "")
    );
    assert_eq!(
        camera("r").replace("\"r\"", ""),
        camera("t").replace("\"t\"", "")
    );
    // Awning cloth: long strips whose corners almost line up.
    scene(
        "extrude a .3 -1,2.098 -.62,2.233 -.24,2.355 .14,2.455 .52,2.533 .9,2.598 .9,2.62 .52,2.555 .14,2.477 -.24,2.377 -.62,2.255 -1.0,2.12;extrude b .3 .8,2.637 .4,2.482 0,2.338 -.4,2.204 -.75,2.094 -1,2.02 -1,2.006 -.75,2.08 -.4,2.19 0,2.324 .4,2.468 .8,2.623;require",
    );
}
