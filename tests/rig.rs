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

#[test]
fn reduction_keeps_contacts_source_and_loop_endpoint_and_measures_in_world_space() {
    let dir = Path::new(".");
    let base = build(
        "joint Root - 0 0 0;joint bone Root 0 0 0;box tip 1 1 1 @5,0,0;bind tip bone;clip idle 1 loop;track idle Root 0,0,0,0 .25,0,0,0 .5,0,0,.05 .75,0,0,0 1,0,0,0",
    );
    let original = base.glb(Some("idle")).unwrap();
    let reply = base
        .batch("reduce idle thin;drift idle thin 48", dir)
        .unwrap()
        .2;
    assert!(
        reply.contains("keys=5->2") && reply.contains("t=0.5 ") && reply.contains("samples=49"),
        "{reply}"
    );
    assert!(
        base.batch("reduce idle thin;drift idle thin 48 1", dir)
            .unwrap_err()
            .contains("object=tip")
    );
    for bad in [
        "reduce idle idle",
        "reduce idle new 0",
        "reduce idle new 1 -1",
        "reduce idle new .1 1 1.1",
        "drift idle idle 0",
    ] {
        assert!(base.batch(bad, dir).is_err());
    }
    // Protecting the midpoint still permits visible error at the quarter points.
    assert!(
        base.batch("reduce idle keep .08 .2 .5;drift idle keep 24 1", dir)
            .is_err()
    );
    let (next, _, text) = base
        .batch(
            "reduce idle keep .08 .2 .5;drift idle keep 24;\
         reduce idle bracket .08 .2 .3;drift idle bracket 24",
            dir,
        )
        .unwrap();
    assert!(
        text.contains("keys=5->3") && text.contains("keys=5->4"),
        "{text}"
    );
    let next = next.unwrap();
    assert_eq!(next.glb(Some("idle")).unwrap(), original);
    let endpoint = next
        .batch(
            "clip end 1 loop;key end Root 0 0 0 0;key end Root 1 0 0 0 .1 0 0;drift idle end 24",
            dir,
        )
        .unwrap()
        .2;
    assert!(endpoint.contains("t=1 "), "{endpoint}");
}

#[test]
fn pinned_weights_follow_split_vertices_and_survive_reskin_and_export() {
    let dir = Path::new(".");
    let base = build(
        "joint root - 0 0 0;joint upper root 0 0 .5;joint lower root 0 0 -.5;cylinder cuff 1 1 8;skin cuff .5;region rim cuff z max",
    );
    for bad in [
        "pin rim root=1",
        "pin rim upper=0",
        "pin rim upper=1 upper=2",
        "pin rim upper=1 lower=-1",
        "pin rim upper=NaN",
    ] {
        assert!(base.batch(bad, dir).is_err())
    }
    let (next, _, text) = base
        .batch(
            "pin rim upper=3 lower=1;offset rim 0 0 .002;skin cuff .6;weights rim;\
         clip test 1;track test upper 0,0,0,0 .5,0,0,0,.001,0,0 1,0,0,0;\
         reduce test copy .08 2;drift test copy 48 1",
            dir,
        )
        .unwrap();
    let drift: f32 = text
        .split_whitespace()
        .find_map(|t| t.strip_prefix("max_mm="))
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        text.contains("pinned=8")
            && text.contains("upper=0.750000 lower=0.250000")
            && (drift - 0.75).abs() < 0.001,
        "{text}"
    );
    let next = next.unwrap();
    let glb = next.glb(Some("test")).unwrap();
    let (doc, buf) = unpack(&glb);
    let attr = &doc["meshes"][0]["primitives"][0]["attributes"];
    let weights = data(&doc, buf, &attr["WEIGHTS_0"]);
    let ids = data(&doc, buf, &attr["JOINTS_0"]);
    let d = next.items();
    for (i, p) in d[0].mesh.positions.iter().enumerate() {
        let w = [0, 1, 2, 3].map(|j| {
            let k = 16 * i + 4 * j;
            f32::from_le_bytes(weights[k..k + 4].try_into().unwrap())
        });
        assert!((w.iter().sum::<f32>() - 1.).abs() < 1e-6);
        if p[2] > 0. {
            assert_eq!(w, [0.75, 0.25, 0., 0.]);
            assert_eq!(&ids[i * 4..i * 4 + 2], &[1, 2]);
        }
    }
    // Another shape takes the weights over where the old one had them.
    let (_, _, text) = next
        .batch(
            "unregion rim;reshape cuff box 1 1 1;region rim cuff z max;weights rim",
            dir,
        )
        .unwrap();
    assert!(
        text.contains("pinned=4") && text.contains("upper=0.750000 lower=0.250000"),
        "{text}"
    );
    assert!(
        next.batch(
            "unpin rim;weights rim;unregion rim;reshape cuff box 1 1 1",
            dir
        )
        .unwrap()
        .2
        .contains("pinned=0")
    );
}

#[test]
fn delivery_sampling_keeps_original_keys_and_does_not_edit_the_action() {
    let s = build(&format!("{CLIP};key turn Arm .427 0 0 57"));
    let raw = s.glb(Some("turn")).unwrap();
    let bytes = s.export_glb(&["turn", "panels=off", "fps=60"]).unwrap();
    let (doc, bin) = unpack(&bytes);
    let sampler = &doc["animations"][0]["samplers"][0];
    let t: Vec<_> = data(&doc, bin, &sampler["input"])
        .as_chunks::<4>()
        .0
        .iter()
        .map(|x| f32::from_le_bytes(*x))
        .collect();
    assert!(t.windows(2).all(|p| p[1] > p[0] && p[1] - p[0] < 0.016668));
    assert_eq!(t.last(), Some(&2.));
    assert!(t.contains(&0.427));
    assert_eq!(s.glb(Some("turn")).unwrap(), raw);
    assert_eq!(s.export_glb(&["turn", "panels=off"]).unwrap(), raw);
    for bad in [
        &["turn", "fps=0"][..],
        &["turn", "fps=241"],
        &["turn", "fps=60", "fps=20"],
    ] {
        assert!(s.export_glb(bad).is_err());
    }
}

#[test]
fn bind_takes_a_list_of_parts() {
    let s = build(
        "box a 1 1 1;box b1 1 1 1 @2,0,0;box b2 1 1 1 @4,0,0;box c 1 1 1 @6,0,0;\
         joint Root - 0 0 0;joint Rest Root 0 0 1;joint Tip Root 0 0 2;bind * Rest;bind a,b* Tip",
    );
    let tell = |joint: &str| s.batch(joint, Path::new(".")).unwrap().2;
    let (tip, rest) = (tell("rig Tip"), tell("rig Rest"));
    assert!(tip.contains("a b1 b2") && !tip.contains(" c"), "{tip}");
    assert!(rest.contains('c') && !rest.contains("b1"), "{rest}");
    let mut code = String::from("clip long 30");
    for i in 0..=250 {
        code += &format!(";key long Tip {} 0 0 {i}", i as f32 / 10.);
    }
    let s = s.batch(&code, Path::new(".")).unwrap().0.unwrap();
    let ask = |code: &str| s.batch(code, Path::new(".")).unwrap().2;
    assert!(ask("keys long").contains("Tip 251 keys 0..25 s"));
    // Baked motion: a few of the keys show the course.
    let one = ask("keys long Tip");
    assert!(one.starts_with("one in 11 of 251 keys"), "{one}");
    assert_eq!(one.lines().count(), 24);
}
