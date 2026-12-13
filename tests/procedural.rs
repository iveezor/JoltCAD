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
        "pattern follower b ring 2",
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
}
