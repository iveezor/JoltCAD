use glam::Vec3;
use joltcad::{Scene, studio::Prepared};
use serde_json::Value;
use std::path::Path;

fn edit(base: &Scene, code: &str) -> Scene {
    base.batch(code, Path::new(".")).unwrap().0.unwrap()
}

fn query(s: &Scene, code: &str) -> String {
    let (next, log, answer) = s.batch(code, Path::new(".")).unwrap();
    assert!(next.is_none() && log.is_empty());
    answer
}

fn doc(glb: &[u8]) -> Value {
    let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&glb[20..20 + len]).unwrap()
}

#[test]
fn shares_rig_keys_and_pack_when_swapping_visuals() {
    let fresh = Scene::default();
    let (s, log, _) = fresh
        .batch("mascot Moss color=C33961;require 20000", Path::new("."))
        .unwrap();
    assert_eq!(log, "mascot Moss color=C33961");
    let s = s.unwrap();
    assert_eq!(
        s.glb(Some("@Moss")).unwrap(),
        edit(&fresh, &log).glb(Some("@Moss")).unwrap()
    );
    let s = edit(
        &s,
        "key Moss.idle Moss.Head .41 11 22 33;clip yawn 1;key yawn Moss.Body 0 0 12 0;pose Moss.idle .41",
    );
    let base = s.glb(Some("@Moss")).unwrap();
    let dark = edit(
        &s,
        "mascot Moss restyle look=eerie head=1.2 tuft=1.5;require 20000",
    );
    for q in [
        "rig",
        "clips",
        "packs",
        "rig Moss.Head",
        "keys Moss.idle",
        "keys yawn",
    ] {
        assert_eq!(query(&s, q), query(&dark, q));
    }
    let out = dark.glb(Some("@Moss")).unwrap();
    assert_ne!(base, out);
    let (a, b) = (doc(&base), doc(&out));
    assert_eq!(a["skins"], b["skins"]);
    assert_eq!(a["animations"], b["animations"]);
    assert_eq!(b["skins"][0]["joints"].as_array().unwrap().len(), 13);
    assert_eq!(b["animations"][0]["name"], "Moss.idle");
    assert_eq!(b["animations"][1]["name"], "Moss.reach");
    assert!(
        b["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n.get("mesh").is_some())
            .all(|n| n["skin"] == 0)
    );
    let restored = edit(&dark, "mascot Moss restyle look=bright head=1 tuft=1");
    assert_eq!(base, restored.glb(Some("@Moss")).unwrap());
    let pack = Prepared::new(&dark, 20000).unwrap();
    assert_eq!(pack.before, pack.after);
    let studio = doc(&pack.glb(&dark, Some("Moss.reach")).unwrap());
    assert_eq!(studio["animations"][0]["name"], "Moss.reach");
}

#[test]
fn independent_actors_have_separate_hand_pivots_and_clips() {
    let s = edit(
        &Scene::default(),
        "mascot A at=-1,0,0 reach=1.3 scale=.8;mascot B at=1,0,0 look=eerie tuft=.35 head=1.35 reach=.75;require",
    );
    assert!(query(&s, "rig").starts_with("25 joints"));
    let objects = s.draws();
    let rest = s.pose("A.reach", 0.).unwrap();
    let reach = s.pose("A.reach", 1.).unwrap();
    let center = |i: usize| rest[i].matrix.transform_point3(Vec3::ZERO);
    let pose = |i: usize| reach[i].matrix.transform_point3(Vec3::ZERO);
    for (i, (id, _)) in objects.iter().enumerate() {
        if id.starts_with("B.") || id.starts_with("A.Boot") {
            assert!(pose(i).abs_diff_eq(center(i), 1e-5), "{id}");
        }
    }
    let hand = objects
        .iter()
        .position(|(id, _)| id == "A.HandL.palm")
        .unwrap();
    assert!(pose(hand).y < center(hand).y - 0.35);
    let b = edit(&s, "mascot B restyle look=bright;require");
    assert_eq!(query(&s, "bounds A.*"), query(&b, "bounds A.*"));
    assert_eq!(query(&b, "keys A.reach"), query(&s, "keys A.reach"));
}

#[test]
fn refuses_collisions_invalid_options_and_destructive_restyles() {
    let blank = Scene::default();
    for q in [
        "mascot",
        "mascot -",
        "mascot bad*",
        "mascot A at=1,2",
        "mascot A at=nan,0,0",
        "mascot A scale=11",
        "mascot A reach=1.5",
        "mascot A look=fake",
        "mascot A tuft=0",
        "mascot A color=xyz",
        "mascot A head=.7",
        "mascot A head=1 head=1",
        "mascot A restyle look=bright",
        "box A.coat 2 2 2;mascot A",
        "mat A.mask 123456;mascot A",
        "joint unrelated - 0 0 0;mascot A",
    ] {
        assert!(blank.batch(q, Path::new(".")).is_err(), "{q}");
    }
    let s = edit(&blank, "mascot A");
    let before = s.glb(None).unwrap();
    for q in [
        "mascot A",
        "mascot A restyle",
        "mascot A restyle at=2,0,0",
        "mascot A restyle reach=.92",
        "clip B.idle 1;mascot B",
        "pack B A.idle;mascot B",
        "joint B.Body Root 0 0 0;mascot B",
        "paint A.Head.face default;mascot A restyle look=eerie",
        "move A.Head.face 1 0 0;mascot A restyle head=1.2",
        "delete A.Head.face;mascot A restyle head=1.1",
        "reshape A.Head.face sphere 1;mascot A restyle look=eerie",
        "unbind A.*;mascot A restyle look=eerie",
    ] {
        assert!(s.batch(q, Path::new(".")).is_err(), "{q}");
    }
    assert_eq!(before, s.glb(None).unwrap());
}

#[test]
fn six_embedded_textures_and_a_readable_pass_follow_the_actor() {
    let scene = edit(&Scene::default(), "mascot Moss;require 20000");
    let draws = scene.draws();
    let index = |name: &str| draws.iter().position(|(key, _)| key == name).unwrap();
    let ticket = index("Moss.HandL.pass");
    let mesh = &draws[ticket].1.mesh;
    // Both faces of the die-cut ticket get the entire print, right side up.
    for ((n, uv), p) in mesh.normals.iter().zip(&mesh.uvs).zip(&mesh.positions) {
        if n[2] != 0. {
            assert!((2. * uv[0] - 1. - n[2] * p[0]).abs() < 1e-5);
            assert!((1. - 2. * uv[1] - p[1]).abs() < 1e-5);
        }
    }
    let palm = index("Moss.HandL.palm");
    let grip = |t: f32| {
        let pose = scene.pose("Moss.reach", t).unwrap();
        pose[palm].matrix.inverse() * pose[ticket].matrix
    };
    assert!(grip(0.).abs_diff_eq(grip(1.), 1e-4));
    let glb = doc(&scene.glb(Some("@Moss")).unwrap());
    let images = glb["images"].as_array().unwrap();
    assert_eq!(images.len(), 6);
    assert!(
        images
            .iter()
            .all(|img| img["mimeType"] == "image/png" && img["bufferView"].is_number())
    );
    let texture = |part: &str| {
        let mesh = glb["meshes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["name"] == part)
            .unwrap();
        let mat = mesh["primitives"][0]["material"].as_u64().unwrap() as usize;
        glb["materials"][mat]["pbrMetallicRoughness"]["baseColorTexture"]["index"]
            .as_u64()
            .unwrap()
    };
    let maps = [
        "Moss.Head.hood",
        "Moss.Head.crown",
        "Moss.Body.scarf",
        "Moss.Body.bell",
        "Moss.BootR.shoe",
        "Moss.HandL.pass",
    ]
    .map(texture);
    assert_eq!(std::collections::BTreeSet::from(maps).len(), 6);
    assert_eq!(texture("Moss.Head.face"), texture("Moss.Head.hood"));
}
