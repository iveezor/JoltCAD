use joltcad::{Scene, studio::Prepared, studio_bridge};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

fn scene(commands: &str) -> Scene {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    Scene::default().batch(commands, &dir).unwrap().0.unwrap()
}

fn files(scene: &Scene) -> BTreeMap<String, Vec<u8>> {
    let plan = Prepared::new(scene, 20_000).unwrap();
    let result = studio_bridge::files(scene, &plan).unwrap();
    let count = result.len();
    let files: BTreeMap<_, _> = result.into_iter().collect();
    assert_eq!(files.len(), count, "duplicate output name");
    files
}
fn read(scene: &Scene) -> Value {
    serde_json::from_slice(&files(scene)["Effects.json"]).unwrap()
}

fn near(actual: &Value, expected: f64) {
    assert!(
        (actual.as_f64().unwrap() - expected).abs() < 0.0001,
        "{actual} does not match {expected}"
    )
}

#[test]
fn legacy_geometry_bundles_stay_unchanged() {
    assert!(files(&scene("box wall 1 1 1")).is_empty());
    assert!(files(&scene("box wall 1 1 1;lighting solid")).is_empty());
    let doc = read(&scene("box wall 1 1 1;lighting studio 12 1.25 785420"));
    assert_eq!(doc["lighting"]["ambient"], serde_json::json!([120, 84, 32]));
    assert_eq!(doc["lighting"]["clock"], 12.);
    assert_eq!(doc["lighting"]["brightness"], 1.25);
    assert_eq!(doc["lighting"]["enabled"], true);
    assert_eq!(doc["items"].as_array().unwrap().len(), 0);
}

#[test]
fn all_six_panels_have_outward_facing_orthonormal_frames() {
    let doc = read(&scene(
        "box wall 1.12 .56 1.68;panel a wall front parcel.png;panel b wall back parcel.png;panel c wall right parcel.png;panel d wall left parcel.png;panel e wall top parcel.png;panel f wall bottom parcel.png",
    ));
    let expected = [
        ([0., 0., 1.], 1., 4., 6.),
        ([0., 0., -1.], 1., 4., 6.),
        ([1., 0., 0.], 2., 2., 6.),
        ([-1., 0., 0.], 2., 2., 6.),
        ([0., 1., 0.], 3., 4., 2.),
        ([0., -1., 0.], 3., 4., 2.),
    ];
    for (fx, (normal, d, w, h)) in doc["items"].as_array().unwrap().iter().zip(expected) {
        let surface = &fx["surface"];
        let frame = &surface["frame"];
        for (i, value) in normal.into_iter().enumerate() {
            near(&frame[i], value * d);
            near(&frame[5 + 3 * i], value);
        }
        let axis = |i: usize| {
            glam::DVec3::from_array([i, i + 3, i + 6].map(|j| frame[j].as_f64().unwrap()))
        };
        assert!((axis(3).cross(axis(4)) - axis(5)).length() < 1e-6);
        near(&surface["width"], w);
        near(&surface["height"], h);
    }
}

#[test]
fn panel_frame_uses_mesh_center_instead_of_custom_pivot() {
    let doc = read(&scene(
        "box wall 1.12 .56 1.68 @2.8,5.6,8.4 ^0,0,90;scale wall 2 1 1;origin wall 0 0 0;panel a wall front parcel.png",
    ));
    let target = &doc["items"][0];
    let host = &target["host"];
    for (i, n) in [10., 30., -20.].into_iter().enumerate() {
        near(&host["frame"][i], n)
    }
    near(&target["surface"]["frame"][0], 11.);
    near(&target["surface"]["width"], 8.);
    near(&target["surface"]["height"], 6.);
    near(&target["surface"]["frame"][5], 1.);
}

#[test]
fn split_target_receives_a_single_full_size_panel() {
    let doc = read(&scene(
        "torus loop 1 .25 180 90;panel sign loop top parcel.png",
    ));
    assert_eq!(doc["items"].as_array().unwrap().len(), 1);
    let p = &doc["items"][0];
    assert_eq!(p["host"]["name"], "loop_Part001");
    assert_eq!(p["target"], "loop");
    assert!(p["surface"]["width"].as_f64().unwrap() > 8.9);
}

#[test]
fn stable_sidecars_deduplicate_png_and_preserve_asset_id_precision() {
    let code = concat!(
        "box wall 1.12 .56 1.68 @2.8,5.6,8.4;lighting studio 17 2.4 12213F;",
        "panel sign wall front parcel.png .8 2 2 8;hologram holo parcel.png 0 .28 .56 .84 1.12 50AAFF;",
        "light bulb .28 .56 .84 FF5511 2.8 2;particles fire fire 0 0 0;particles smoke smoke 0 0 0;",
        "particles sparks sparks 0 0 0 12 .6 2.8 .14 AABBCC parcel.png;",
        "beam tube .28 .56 .84 1.4 .56 .84 .28 CC5500 .14 1166FF .56 -2 .8;",
        "wave tide .84 .56 .28 1.4 55EECC .14 1 .125 2 .75"
    );
    let base = scene(code);
    let pending = read(&base);
    assert_eq!(pending["assets"][0]["id"], "");
    let s = scene(&format!("{code};asset parcel.png 9007199254740991"));
    let bundle = files(&s);
    assert_eq!(bundle, files(&s));
    assert_eq!(bundle.len(), 3);
    assert_eq!(
        bundle["Effect001.png"],
        fs::read("examples/parcel.png").unwrap()
    );
    let doc: Value = serde_json::from_slice(&bundle["Effects.json"]).unwrap();
    assert_eq!(doc["schema"], "joltcad.effects.v1");
    assert_eq!(doc["assets"][0]["id"], "9007199254740991");
    assert_eq!(doc["items"].as_array().unwrap().len(), 8);
    let bulb = &doc["items"][0];
    assert_eq!(bulb["name"], "bulb");
    near(&bulb["range"], 10.);
    for (i, n) in [1., 3., -2.].into_iter().enumerate() {
        near(&bulb["position"][i], n)
    }
    let wave = &doc["items"][6];
    assert_eq!(wave["kind"], "wave");
    near(&wave["radius"], 5.);
    near(&wave["width"], 0.5);
    near(&wave["delay"], 0.125);
    near(&wave["duration"], 1.);
    near(&wave["period"], 2.);
    let beam = &doc["items"][7];
    assert_eq!(beam["kind"], "beam");
    near(&beam["width"], 1.);
    near(&beam["end_width"], 0.5);
    near(&beam["bend"], 2.);
    near(&beam["speed"], -2.);
    assert_eq!(beam["end_color"], serde_json::json!([17, 102, 255]));
    for (i, n) in [5., 3., -2.].into_iter().enumerate() {
        near(&beam["to"][i], n);
    }
    let script = String::from_utf8(bundle["ApplyEffects.luau"].clone()).unwrap();
    assert!(script.contains(include_str!("../scripts/StudioEffects.luau")));
    assert_eq!(
        script
            .matches(include_str!("../scripts/StudioMotion.luau"))
            .count(),
        2
    );
    assert!(!script.contains("loadstring") && !script.contains("GetAsync("));
    if let Some(dir) = std::env::var_os("JOLTCAD_BRIDGE_FIXTURE") {
        let dir = Path::new(&dir);
        fs::create_dir_all(dir).unwrap();
        for (name, bytes) in bundle {
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join(name))
                .and_then(|mut file| std::io::Write::write_all(&mut file, &bytes))
                .unwrap();
        }
    }
}

#[test]
fn studio_camera_matches_world_axes_and_effect_extents() {
    let doc = read(&scene("box base 2.8 1.12 .56 @2.8,0,0;lighting studio"));
    let camera = &doc["camera"];
    near(&camera["verticalFov"], 50.);
    near(&camera["fit"], 0.81);
    for (i, n) in [10., 0., 0.].into_iter().enumerate() {
        near(&camera["center"][i], n);
    }
    for (i, n) in [5., 1., 2.].into_iter().enumerate() {
        near(&camera["half"][i], n);
    }
    let fx = read(&scene(
        "box base .56 .56 .56;lighting studio;hologram sign parcel.png 0 0 2.8 1.12 1.12",
    ));
    near(&fx["camera"]["half"][0], 2.);
    near(&fx["camera"]["half"][1], 6.61);
    near(&fx["camera"]["center"][1], 5.61);
}
