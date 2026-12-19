use joltcad::Scene;
use std::{path::Path, sync::Arc};

fn build(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}

#[test]
fn fitted_outlines_preserve_counters_and_can_cut_solids() {
    let s = build("text letters .75 .18 .025 BO8;box sign 1 .3 .05;move letters 0 0 .018;require");
    let edited = s
        .batch("boolean sign difference letters;require", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert_eq!(edited.items().len(), 1);
    assert!(edited.items()[0].mesh.indices.len() > 100);
    assert!(
        s.batch("reshape letters text .75 .18 .025 ___", Path::new("."))
            .is_err()
    );
}

#[test]
fn indexed_faces_are_checked_before_any_scene_write() {
    let base = "mesh gem 0,0,0,0,0 1,0,0,1,0 0,1,0,0,1 0,0,1,1,1 / 0,2,1 0,1,3 0,3,2 ";
    let s = build(&format!("{base}1,2,3;require"));
    assert_eq!(s.items()[0].mesh.indices.len(), 12);
    for invalid in ["1,3,2", "-1,2,3", "0,0,0", "1,2,4", "1,2,3,0"] {
        assert!(
            Scene::default()
                .batch(&format!("{base}{invalid}"), Path::new("."))
                .is_err()
        );
    }
}

#[test]
fn local_edits_preserve_links_uvs_and_unchanged_assets() {
    let a = build("leaf f .8 .16 .03 .2;link f g @1,0,0;box sign 1 .3 .02;require");
    let b = a
        .batch("deform f bend 30;require", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let (before, after) = (a.items(), b.items());
    assert_eq!(before[0].mesh.uvs, after[0].mesh.uvs);
    assert_ne!(before[0].mesh.positions, after[0].mesh.positions);
    assert!(Arc::ptr_eq(&after[0].mesh, &after[1].mesh));
    assert!(Arc::ptr_eq(&before[2].mesh, &after[2].mesh));
    assert_eq!(before[1].matrix, after[1].matrix);
    assert!(a.batch("deform f twist 361", Path::new(".")).is_err());
}

#[test]
fn packed_channels_survive_atlas_reprojection() {
    let code = "mat steel 514234 .96 .28;wear steel 17 128 .8;box plate 1 .3 .01 :steel;unwrap plate 128 4;require";
    let scene = build(code);
    let mat = &scene.items()[0].mat;
    assert!(mat.maps.normal.is_some());
    let map = mat.maps.roughness.as_ref().unwrap();
    let metal = mat.maps.metallic.as_ref().unwrap();
    assert_eq!(map.rgb.len(), 128 * 128);
    assert_eq!(metal.rgb.len(), 128 * 128);
    assert!(
        map.rgb
            .iter()
            .zip(&metal.rgb)
            .any(|(&r, &m)| m > 150 && r < 120)
    );
    assert_eq!(scene.glb(None).unwrap(), build(code).glb(None).unwrap());
    assert_ne!(
        scene.glb(None).unwrap(),
        build(&code.replace("17 128", "18 128")).glb(None).unwrap()
    );
}

#[test]
fn saved_camera_does_not_reframe_and_rejects_invalid_inputs() {
    let s = build("camera fixed 0 -4 1 0 0 0 36 36 160 90;box a 1 1 1;lighting solid");
    let image = |scene: &Scene| joltcad::view::render_saved(scene, "fixed").unwrap();
    let expanded = s
        .batch("box far .1 .1 .1 @100,0,0", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert_eq!(image(&s), image(&expanded));
    for invalid in [
        "camera test 0 0 0 0 0 0 30 36 100 100",
        "camera test 0 0 1 0 0 0 30 36 4096 4096",
        "camera test 0 -3 0 0 0 0 NaN 36 100 100",
    ] {
        assert!(s.batch(invalid, Path::new(".")).is_err());
    }
}
