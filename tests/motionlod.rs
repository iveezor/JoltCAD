use joltcad::{
    Scene,
    session::{Request, Session},
};
use serde_json::Value;
use std::{fs, path::Path};
const SETUP: &str = "mat cloak 5B6871 .1 .8;sphere wing .2 32 18 :cloak;joint Anchor - 0 0 0;joint root Anchor 0 0 -.2;joint tip root 0 0 .12;skin wing .17 root tip;clip Beat 1;track Beat tip 0,0,0,0 .5,34,0,0 1,0,0,0;camera Front 0 -1 0 0 0 0 40 36 512 512;camera Side 1 0 0 0 0 0 40 36 512 512";
fn scene() -> Scene {
    Scene::default()
        .batch(SETUP, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}
#[test]
fn checks_poses_pixels_and_surface_instead_of_only_triangle_totals() {
    let s = scene();
    let original = s.glb(Some("Beat")).unwrap();
    let check = |opts: &str| {
        s.batch(
            &format!("lodcheck wing 800 Beat cameras=Front,Side samples=7 {opts}"),
            Path::new("."),
        )
    };
    let (update, code, text) = check("error_mm=80 pixels=60 pop_mm=80").unwrap();
    assert!(update.is_none() && code.is_empty());
    let r: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(r["cameras"], 2);
    assert_eq!(r["times"].as_array().unwrap().len(), 7);
    assert!(r["max_error_mm"].as_f64().unwrap() > 0.);
    assert!(r["max_error_px"].as_f64().unwrap() > 0.);
    assert!(r["max_pop_mm"].as_f64().unwrap() > 0.);
    assert!(r["locked_render_vertices"].as_u64().unwrap() > 0);
    assert!(r["triangles"].as_u64().unwrap() <= 800);
    assert!(
        check("error_mm=80 pixels=0 pop_mm=80")
            .unwrap_err()
            .contains("error_px")
    );
    assert!(
        check("error_mm=80 pixels=60 pop_mm=0")
            .unwrap_err()
            .contains("pop_mm")
    );
    assert!(
        check("error_mm=0 pixels=60 pop_mm=80")
            .unwrap_err()
            .contains("error_mm")
    );
    let glow = s
        .batch("emission cloak 44BFFF 5", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert!(
        glow.batch("lodcheck wing 800 Beat", Path::new("."))
            .unwrap_err()
            .contains("emitter")
    );
    let saved = glow
        .batch("lodcheck wing 800 Beat keep=wing", Path::new("."))
        .unwrap()
        .2;
    assert_eq!(serde_json::from_str::<Value>(&saved).unwrap()["reduced"], 0);
    assert_eq!(s.glb(Some("Beat")).unwrap(), original);
}
#[test]
fn publish_only_complete_certified_levels_and_keep_master() {
    let path = std::env::temp_dir().join(format!("Jolt motionlod-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    let doc = path.join("master.forge");
    fs::write(&doc, SETUP).unwrap();
    let mut session = Session::open(&doc).unwrap();
    let rev = session.revision().to_owned();
    let apply = |s: &mut Session, code: &str| {
        s.apply(Request {
            code,
            ..Default::default()
        })
    };
    assert!(
        apply(
            &mut session,
            "motionlod wing Broken 900,4 Beat samples=3 error_mm=80 pop_mm=80"
        )
        .is_err()
    );
    assert!(!path.join("Broken").exists());
    let result = apply(
        &mut session,
        "motionlod wing Bundle 900,800 Beat samples=3 error_mm=80 pop_mm=80",
    )
    .unwrap();
    assert!(!result.saved);
    let guide: Value =
        serde_json::from_slice(&fs::read(path.join("Bundle/levels.json")).unwrap()).unwrap();
    for (i, n) in [900, 800].into_iter().enumerate() {
        assert_eq!(guide["levels"][i]["target"], n);
        let raw = fs::read(path.join(format!("Bundle/Level{i}.glb"))).unwrap();
        let size = u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
        let data: Value = serde_json::from_slice(&raw[20..20 + size]).unwrap();
        let prim = &data["meshes"][0]["primitives"][0];
        assert!(prim["attributes"]["JOINTS_0"].is_number());
        assert!(prim["attributes"]["WEIGHTS_0"].is_number());
        assert_eq!(data["animations"][0]["name"], "Beat");
        let index = prim["indices"].as_u64().unwrap() as usize;
        assert!(data["accessors"][index]["count"].as_u64().unwrap() <= 3 * n);
    }
    assert_eq!(session.revision(), rev);
    assert_eq!(fs::read_to_string(&doc).unwrap(), SETUP);
    fs::remove_dir_all(path).unwrap();
}
