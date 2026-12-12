use glam::Vec3;
use joltcad::{Scene, view};
use serde_json::Value;
use std::path::Path;
fn build(src: &str) -> Scene {
    Scene::default()
        .batch(src, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}
fn unpack(glb: &[u8]) -> (Value, &[u8]) {
    let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    assert_eq!(
        u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize,
        glb.len()
    );
    (
        serde_json::from_slice(&glb[20..20 + len]).unwrap(),
        &glb[28 + len..],
    )
}
fn data<'a>(doc: &Value, bytes: &'a [u8], acc: &Value) -> &'a [u8] {
    let a = &doc["accessors"][acc.as_u64().unwrap() as usize];
    let view = &doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
    let offset = view["byteOffset"].as_u64().unwrap() as usize;
    &bytes[offset..offset + view["byteLength"].as_u64().unwrap() as usize]
}
const CLIP: &str = "box piece 1 1 1 @2,0,0; joint Root - 0 0 0; joint Arm Root 1 0 0; bind piece Arm; clip turn 2 loop; key turn Arm 0 0 0 0; key turn Arm 1 0 0 90";
#[test]
fn pivot_interpolation_and_track_edits() {
    let scene = build(CLIP);
    for (t, angle) in [
        (0., 0f32),
        (0.5, 45.),
        (1., 90.),
        (1.5, 45.),
        (2., 0.),
        (3., 90.),
    ] {
        let d = scene.pose("turn", t).unwrap();
        let (s, c) = angle.to_radians().sin_cos();
        assert!(
            d[0].matrix
                .transform_point3(Vec3::ZERO)
                .abs_diff_eq(Vec3::new(1. + c, s, 0.), 1e-5)
        );
    }
    let edited = build(&format!(
        "{CLIP};key turn Arm 1 0 0 180;unkey turn Arm 1;clip turn 1 once;key turn Root 1 0 0 0 -2 7 1"
    ));
    let pose = edited.pose("turn", 7.).unwrap();
    assert!(
        pose[0]
            .matrix
            .transform_point3(Vec3::ZERO)
            .abs_diff_eq(Vec3::new(0., 7., 1.), 1e-5)
    );
    assert!(edited.pose("turn", -1.).is_err());
    assert!(edited.pose("turn", f32::NAN).is_err());
    assert!(edited.pose("nope", 0.).is_err());
}
#[test]
fn bound_export_detects_loss_of_rest_geometry_at_large_offsets() {
    let s = build(
        "box pin .01 .01 .01 @1000000,0,0; joint Root - 0 0 0; joint Tip Root 1000000 0 0; bind pin Tip",
    );
    let error = s.glb(None).unwrap_err();
    assert!(
        error.contains("pin") && error.contains("collapsed"),
        "{error}"
    );
    let near =
        build("box pin .01 .01 .01 @1,0,0; joint Root - 0 0 0; joint Tip Root 1 0 0; bind pin Tip");
    near.glb(None).unwrap();
}
#[test]
fn invalid_rig_requests_roll_back() {
    let scene = build(CLIP);
    for edit in [
        "joint B - 0 0 0",
        "joint C B 0 0 0",
        "joint Arm Root 0 0 1",
        "bind piece Root",
        "skin piece 0",
        "skin piece .1 Root",
        "clip turn 0",
        "clip turn .5",
        "key turn Arm 3 0 2 0",
        "key turn Root NaN 0 0 0",
        "unkey turn Arm .7",
        "pack abc turn missing",
        "pack abc turn turn",
        "bind missing Arm",
        "play missing",
        "pose turn -1",
    ] {
        assert!(scene.batch(edit, Path::new(".")).is_err(), "{edit}");
    }
    let regen = build(&format!("{CLIP};delete piece;box piece 1 1 1"));
    assert!(regen.glb(None).is_err());
    let d = regen.pose("turn", 1.).unwrap();
    assert_eq!(d[0].matrix, glam::Mat4::IDENTITY);
}
#[test]
fn smooth_skin_and_split_weights() {
    let scene = build(
        "box sleeve .1 .1 1 @0,0,1; joint Root - 0 0 0; joint start Root 0 0 0; joint mid start 0 0 1; joint tip mid 0 0 2; skin sleeve .3 start mid; clip bend 1; key bend mid 0 0 0 0; key bend mid 1 0 90 0",
    );
    let items = scene.draws();
    let mut split = items.clone();
    split[0].0 = "sleeve_a".into();
    split.push(("sleeve_b".into(), items[0].1.clone()));
    let glb = scene
        .rig()
        .glb(&split, &["sleeve".into(), "sleeve".into()], None)
        .unwrap();
    let (doc, bin) = unpack(&glb);
    assert_eq!(doc["skins"][0]["joints"].as_array().unwrap().len(), 4);
    let attrs = |i: usize| &doc["meshes"][i]["primitives"][0]["attributes"];
    let weights = data(&doc, bin, &attrs(0)["WEIGHTS_0"]);
    assert_eq!(weights, data(&doc, bin, &attrs(1)["WEIGHTS_0"]));
    let ids = data(&doc, bin, &attrs(0)["JOINTS_0"]);
    assert_eq!(ids, data(&doc, bin, &attrs(1)["JOINTS_0"]));
    let pose = scene.pose("bend", 1.).unwrap();
    for (i, w) in weights.as_chunks::<16>().0.iter().enumerate() {
        let values = [0, 1, 2, 3].map(|k| f32::from_le_bytes(w.as_chunks::<4>().0[k]));
        assert!((values.iter().sum::<f32>() - 1.).abs() < 1e-6);
        assert!(values[0] > 0.7 && values[1] > 0.1);
        let p = Vec3::from(items[0].1.mesh.positions[i]) + Vec3::Z;
        let rot = Vec3::new(p.z - 1., p.y, 1. - p.x);
        let k = if ids[i * 4] == 1 {
            values[1]
        } else {
            values[0]
        };
        assert!(
            p.lerp(rot, k)
                .abs_diff_eq(Vec3::from(pose[0].mesh.positions[i]), 1e-5)
        )
    }
}
#[test]
fn courier_import_and_clip_selection() {
    let s = build(include_str!("../examples/character.forge"));
    assert!(s.check(30000).contains("flagged=0 over_budget=0"));
    let r = s.rig();
    assert_eq!(
        r.selection(Some("@courier")).unwrap(),
        vec!["idle", "wave", "walk"]
    );
    let glb = s.glb(Some("@courier")).unwrap();
    let (doc, bin) = unpack(&glb);
    assert_eq!(doc["animations"].as_array().unwrap().len(), 3);
    assert_eq!(doc["skins"][0]["joints"].as_array().unwrap().len(), 17);
    let count = s.items().len();
    assert_eq!(doc["nodes"].as_array().unwrap().len(), count + 17);
    for node in &doc["nodes"].as_array().unwrap()[..count] {
        assert_eq!(node["skin"], 0);
        assert!(node["matrix"].is_null());
        let attrs =
            &doc["meshes"][node["mesh"].as_u64().unwrap() as usize]["primitives"][0]["attributes"];
        let weights = data(&doc, bin, &attrs["WEIGHTS_0"]);
        let ids = data(&doc, bin, &attrs["JOINTS_0"]);
        for (i, w) in weights.as_chunks::<4>().0.iter().enumerate() {
            let w = f32::from_le_bytes(*w);
            assert!(w.is_finite());
            if w > 0. {
                assert!(ids[i] > 0 && ids[i] < 17)
            }
        }
    }
    assert_eq!(glb, s.glb(Some("@courier")).unwrap());
    let one = s.glb(Some("wave")).unwrap();
    let (doc, _) = unpack(&one);
    assert_eq!(doc["animations"].as_array().unwrap().len(), 1);
    assert_eq!(doc["animations"][0]["name"], "wave");
    if let Some(dir) = std::env::var_os("JOLTCAD_RIG_FIXTURE") {
        let dir = Path::new(&dir);
        std::fs::write(dir.join("courier.glb"), glb).unwrap();
        std::fs::write(dir.join("wave.glb"), one).unwrap();
        let mut samples = Vec::new();
        for (name, t) in [
            ("idle", 0.),
            ("walk", 0.),
            ("walk", 0.25),
            ("wave", 0.8),
            ("wave", 1.06),
            ("wave", 1.32),
            ("wave", 1.83),
        ] {
            let pose = s.pose(name, t).unwrap();
            let mut bounds = serde_json::Map::new();
            for ((id, _), item) in s.draws().iter().zip(&pose) {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                for p in &item.mesh.positions {
                    let point = item.matrix.transform_point3((*p).into());
                    lo = lo.min(point);
                    hi = hi.max(point);
                }
                bounds.insert(
                    id.clone(),
                    serde_json::json!([lo.to_array(), hi.to_array()]),
                );
            }
            samples.push(serde_json::json!({"clip":name,"time":t,"bounds":bounds}));
            let png = view::render(&pose, 610, 680, 19., 10.).unwrap();
            std::fs::write(dir.join(format!("{name}{t}.png")), png).unwrap();
        }
        std::fs::write(
            dir.join("bounds.json"),
            serde_json::to_vec(&samples).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn compact_tracks_replace_ties_and_validate_atomically() {
    let scene = build(CLIP);
    let t = scene
        .batch(
            "track turn Arm 1,0,0,60 0,0,0,0 1,0,0,45,1,2,3",
            Path::new("."),
        )
        .unwrap()
        .0
        .unwrap();
    let keyed = build(&format!("{CLIP};key turn Arm 1 0 0 45 1 2 3"));
    assert_eq!(t.glb(None).unwrap(), keyed.glb(None).unwrap());
    assert!(
        t.batch("track turn Arm 1,0,0,80 3,0,0,2", Path::new("."))
            .is_err()
    );
    assert_eq!(t.glb(None).unwrap(), keyed.glb(None).unwrap());
}

#[test]
fn documented_lift_reaches_hinge_axis() {
    let demo = include_str!("../docs/rig.md")
        .split_once("```text\n")
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0;
    let scene = build(demo);
    let posed = scene.display(0.).unwrap();
    assert!(
        posed[1]
            .matrix
            .transform_point3(Vec3::ZERO)
            .abs_diff_eq(Vec3::new(0., 0., 1.6), 1e-5)
    );
    let rest = scene.batch("rest", Path::new(".")).unwrap().0.unwrap();
    assert!(
        rest.display(0.).unwrap()[1]
            .matrix
            .transform_point3(Vec3::ZERO)
            .abs_diff_eq(Vec3::new(1., 0., 0.6), 1e-5)
    );
}
