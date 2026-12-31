use glam::Vec3;
use joltcad::{
    Scene,
    session::{Request, Session},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "joltcad-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn scene(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}
fn req(code: &str) -> Request<'_> {
    Request {
        code,
        ..Default::default()
    }
}

#[test]
fn staging_and_replay() {
    let temp = Temp::new();
    let path = temp.0.join("d.forge");
    let mut a = Session::open(&path).unwrap();
    let mut b = Session::open(&path).unwrap();
    assert!(a.apply(req("sphere a 1; sphere a 1")).is_err());
    assert!(!path.exists());
    let orig = a.revision().to_string();
    a.apply(req(
        "mat m FF0000; box a 1 2 3 :m; // discard ; \ncopy a b;require 24",
    ))
    .unwrap();
    let first = a.revision().to_string();
    assert!(
        b.apply(Request {
            revision: Some(&orig),
            ..req("delete *")
        })
        .is_err()
    );
    assert_eq!(b.revision(), first);
    assert!(b.apply(req("array a 10 0 0 1; require 24")).is_err());
    assert!(b.apply(req("array b 32769 0 0 1")).is_err());
    assert!(b.apply(req("scale * 0 1 1")).is_err());
    assert_eq!(b.scene().items().len(), 2);
    b.apply(req("move a 2 3 4; delete b")).unwrap();
    assert!(a.apply(req("undo")).is_err());
    let r = b.revision().to_string();
    a.apply(Request {
        revision: Some(&r),
        ..req("undo")
    })
    .unwrap();
    assert_eq!(a.revision(), first);
    assert_eq!(a.scene().items().len(), 2);
    let raw = fs::read_to_string(path).unwrap();
    assert!(!raw.contains("discard") && !raw.contains("require"));
}

#[test]
fn relative_position_absolute_orientation_and_pivot() {
    let a = scene("box a 1 2 3 @1,2,3 ^25,45,70;scale a -2 3 4;move a 2 0 0;mirror a b y");
    let d = a.items();
    let b = a
        .batch("origin a 0 1 -4", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    for &p in &d[0].mesh.positions {
        let w = d[0].matrix.transform_point3(p.into());
        assert!(
            (w * Vec3::new(1., -1., 1.)).abs_diff_eq(d[1].matrix.transform_point3(p.into()), 1e-5)
        )
    }
    let m = b.items();
    for (&x, &y) in d[0].mesh.positions.iter().zip(&m[0].mesh.positions) {
        assert!(
            d[0].matrix
                .transform_point3(x.into())
                .abs_diff_eq(m[0].matrix.transform_point3(y.into()), 1e-5)
        )
    }
    let a = scene("box post 1 1 1 @2,0,0;radial post 4;rotate post* 0 0 90");
    assert!(
        a.items()[1]
            .matrix
            .transform_point3(Vec3::X)
            .abs_diff_eq(Vec3::Y * 3., 1e-5)
    )
}

#[test]
fn pivot_that_would_flatten_a_panel_rolls_back() {
    let s = scene("box panel 1 1 .00001; require");
    let err = s
        .batch("move panel 2 0 0; origin panel 0 0 1000", Path::new("."))
        .unwrap_err();
    assert!(err.contains("pivot"), "{err}");
    assert_eq!(s.items()[0].matrix, glam::Mat4::IDENTITY);
    s.batch("origin panel 0 0 .001; require", Path::new("."))
        .unwrap();
}

#[test]
fn under_budget_copies_stay_shared_and_validated() {
    let s = scene("box peg 1 1 1;copy peg a;copy peg b;character a;decimate b 12");
    let d = s.items();
    assert!(d.iter().all(|o| Arc::ptr_eq(&o.mesh, &d[0].mesh)));
    assert!(s.batch("uv a 0 1;character a", Path::new(".")).is_err());
}

#[test]
fn subdivision_accounts_for_other_objects_before_refining() {
    // 2,083 copies of 960 triangles leave room for 320 more triangles.
    let s = scene("sphere bead 1 32 16;array bead 2083 3 0 0");
    for op in ["subdivide bead", "catmull bead"] {
        let err = s.batch(op, Path::new(".")).unwrap_err();
        assert!(err.contains("reduce levels"), "{err}");
    }
    // With 3,920 triangles available, Loop (3,840) fits. Catmull-Clark
    // (3,968) exceeds the budget once the triangular pole faces are counted.
    let s = s
        .batch(
            "delete bead.1;delete bead.2;delete bead.3;box peg 1 1 1;array peg 20 0 1 0",
            Path::new("."),
        )
        .unwrap()
        .0
        .unwrap();
    let err = s.batch("catmull bead", Path::new(".")).unwrap_err();
    assert!(err.contains("Catmull-Clark"), "{err}");
    s.batch("subdivide bead", Path::new(".")).unwrap();
}

#[test]
fn copy_on_write_and_query_pagination() {
    let a = scene(
        "mat a 808080;box tile 1 1 1 :a;array tile 36 1 0 0;mat a FF0000 .6 .7;copy tile x;uv x 2 3 .2 .4",
    );
    let items = a.items();
    assert!(Arc::ptr_eq(&items[0].mesh, &items[1].mesh));
    assert!(!Arc::ptr_eq(&items[0].mesh, &items[36].mesh));
    assert_eq!(items[35].mat.color, [1., 0., 0.]);
    assert!(
        a.batch("list tile", Path::new("."))
            .unwrap()
            .2
            .ends_with(" ...")
    );
    assert_eq!(
        a.batch("list tile 32", Path::new("."))
            .unwrap()
            .2
            .split_whitespace()
            .count(),
        4
    );
    assert!(a.batch("uv x 0 1;require", Path::new(".")).is_err());
    assert!(
        a.batch(
            "shade x 30; reshape x sphere .5;paint tile* default;bounds;check",
            Path::new(".")
        )
        .unwrap()
        .2
        .contains("flagged=0")
    )
}

#[test]
fn one_boolean_takes_many_tools() {
    let one = scene(
        "box a 1 1 1;cylinder h.1 .1 2 @.2,.2,0;cylinder h.2 .1 2 @-.2,.2,0;cylinder k .1 2 @0,-.2,0;boolean a difference h.* k;require",
    );
    let each = scene(
        "box a 1 1 1;cylinder h.1 .1 2 @.2,.2,0;cylinder h.2 .1 2 @-.2,.2,0;cylinder k .1 2 @0,-.2,0;boolean a difference h.1;boolean a difference h.2;boolean a difference k;require",
    );
    assert_eq!(one.items().len(), 1);
    assert_eq!(
        one.items()[0].mesh.positions,
        each.items()[0].mesh.positions
    );
    let fail = |code: &str| {
        joltcad::Scene::default()
            .batch(code, std::path::Path::new("."))
            .is_err()
    };
    assert!(fail("box a 1 1 1;boolean a difference a*"));
    assert!(fail("box a 1 1 1;boolean a difference none.*"));
}

/// Cuts leave slivers that vanish on a texture page. They must not block a
/// later reduction.
#[test]
fn painted_cut_parts_can_be_reduced() {
    let s = scene(
        "sheet v .003 -.11,.004,.2/-.07,-.09,.22/0,-.12,.23/.07,-.09,.22/.11,.004,.2 -.11,0,.14/-.075,-.12,.15/0,-.16,.16/.075,-.12,.15/.11,0,.14 -.09,-.02,.09/-.06,-.12,.09/0,-.17,.09/.06,-.12,.09/.09,-.02,.09;box h.1 .05 .2 .008 @.04,-.15,.19;cylinder h.2 .003 .3 12 @-.05,-.13,.13 ^90,0,0;cylinder h.3 .003 .3 12 @-.04,-.13,.12 ^90,0,0;cylinder h.4 .003 .3 12 @-.03,-.13,.13 ^90,0,0;boolean v difference h.*;coat v battle-steel res=512;decimate v 1200;require",
    );
    assert!(s.items()[0].mesh.indices.len() / 3 <= 1200);
}

#[test]
fn boolean_operators_preserve_volume_and_seams() {
    for (op, expected) in [("difference", 6.), ("union", 10.), ("intersect", 2.)] {
        let src = format!("box a 2 2 2; box b 1 1 4 @.15,.1,0;boolean a {op} b;require");
        let s = scene(&src);
        let d = s.items();
        assert_eq!(d.len(), 1);
        let m = &d[0].mesh;
        let v: f32 = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [p, q, r] = t.map(|i| Vec3::from(m.positions[i as usize]));
                p.dot(q.cross(r)) / 6.
            })
            .sum();
        assert!((v - expected).abs() < 0.0001, "{op} {v}");
    }
}

#[test]
fn sibling_png_and_bad_names() {
    let tmp = Temp::new();
    let bytes = joltcad::view::render(&[], 8, 8, 0., 0.).unwrap();
    fs::write(tmp.0.join("tile.png"), bytes).unwrap();
    let mut s = Session::open(&tmp.0.join("s.forge")).unwrap();
    s.apply(req(
        "mat wallpaper FFFFFF 0 .5 tile.png;box x 1 1 1 :wallpaper",
    ))
    .unwrap();
    assert_eq!(
        s.scene().items()[0].mat.texture.as_ref().unwrap().rgb.len(),
        192
    );
    for code in [
        "mat xl FFFFFF 0 1 ../tile.png",
        "box dé 1 1 1",
        "move x NaN 0 0",
        "scale x 0 0 1",
        "mat red DF0000 1.2",
        "sphere q 1 ^0,0,1 ^0,0,0",
    ] {
        assert!(s.apply(req(code)).is_err(), "{code}")
    }
}

#[test]
fn radio_replay_and_glb() {
    let s = scene(include_str!("../examples/radio.forge"));
    assert!(
        s.check(23000)
            .contains("126 objects 22056 tris 12 mats flagged=0 over_budget=0")
    );
    assert_eq!(&joltcad::exchange::glb(&s.draws()).unwrap()[..4], b"glTF");
}

#[test]
fn api_document_tracks_help_and_executable_examples() {
    let doc = include_str!("../API.md");
    assert!(doc.contains(&joltcad::help(None).unwrap()));
    let tmp = Temp::new();
    let mut s = Session::open(&tmp.0.join("demo.forge")).unwrap();
    for (index, block) in doc.split("```json\n").skip(1).take(2).enumerate() {
        let message: serde_json::Value =
            serde_json::from_str(block.split("\n```").next().unwrap()).unwrap();
        let res = s.apply(req(message["code"].as_str().unwrap())).unwrap();
        assert!(res.text.contains("4 objects 624 tris"));
        if index == 1 {
            assert!(res.text.contains("tile.2"))
        }
    }
    for (section, expected) in [
        ("### Linked components and sockets", "3 objects 36 tris"),
        ("### Boolean behavior", "1 objects 548 tris"),
        ("## Inspect and correct a cuff", "1 objects 60 tris"),
    ] {
        let code = doc
            .split_once(section)
            .unwrap()
            .1
            .split_once("```text\n")
            .unwrap()
            .1
            .split_once("\n```")
            .unwrap()
            .0;
        assert!(scene(code).check(2000).contains(expected));
    }
}

#[test]
fn independent_agent_fixture() {
    let s = scene(include_str!("../examples/lamp.forge"));
    assert!(
        s.check(34000)
            .contains("68 objects 33284 tris 9 mats flagged=0 over_budget=0")
    );
}

#[test]
fn version_02_sessions_keep_undo_history() {
    let tmp = Temp::new();
    let path = tmp.0.join("legacy.forge");
    let first = "box keep 15 7 40\n";
    fs::write(&path, format!("{first}// forge:batch\nmove keep 2 3 4\n")).unwrap();
    let mut session = Session::open(&path).unwrap();
    let last = session.revision().to_string();
    session
        .apply(Request {
            revision: Some(&last),
            ..req("undo")
        })
        .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), first);
}

#[test]
fn large_scene_caps_are_inclusive_and_independent() {
    // A compact source hits the material and object boundaries with one shared mesh.
    let mut source = String::from("box block 1 1 1;array block 32768 1 0 0;");
    for i in 1..512 {
        source.push_str(&format!("mat m{i} BB7733;"));
    }
    let city = scene(&source);
    assert_eq!(city.stats(), "32768 objects 393216 tris 512 mats");
    let apply = |s: &str| city.batch(s, Path::new("."));
    assert!(apply("mat m511 FFFFFF").is_ok());
    assert!(apply("mat extra FFFFFF").is_err());
    assert!(apply("copy block overflow").is_err());
    assert!(
        Scene::default()
            .batch("sphere dome 1 512 256;array dome 8 0 2 0", Path::new("."))
            .is_err()
    );
}

#[test]
fn large_source_replay_respects_the_command_limit() {
    let tmp = Temp::new();
    let path = tmp.0.join("history.forge");
    let mut text = String::from("box base 2 1 1\n");
    text.push_str(&"move base 0 1 0\n".repeat(65534));
    fs::write(&path, text).unwrap();
    let mut history = Session::open(&path).unwrap();
    history.apply(req("move base 0 1 0")).unwrap();
    let valid = fs::read_to_string(&path).unwrap();
    assert!(history.apply(req("move base 0 1 0")).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), valid);
    assert!(Session::open(&path).is_ok());
    fs::write(&path, valid + "move base 0 1 0\n").unwrap();
    assert!(Session::open(&path).is_err());
}

#[test]
fn full_size_document_loads_but_cannot_grow() {
    let tmp = Temp::new();
    let path = tmp.0.join("full.forge");
    let mut text = b"box arch 1 2 3\n//".to_vec();
    text.resize(4 * 1024 * 1024, b'x');
    fs::write(&path, &text).unwrap();
    let mut history = Session::open(&path).unwrap();
    assert!(history.apply(req("move arch 0 0 1")).is_err());
    assert_eq!(fs::metadata(&path).unwrap().len(), text.len() as u64);
    text.push(b'\n');
    fs::write(&path, text).unwrap();
    assert!(Session::open(&path).is_err());
}

#[test]
fn named_rim_survives_replay_and_atomic_undo() {
    let temp = Temp::new();
    let path = temp.0.join("rim.forge");
    let mut s = Session::open(&path).unwrap();
    s.apply(req(
        "cylinder hood .4 .5 16;box trim .3 .01 .1;region rim hood z max",
    ))
    .unwrap();
    let saved = fs::read(&path).unwrap();
    let before = s.scene().glb(None).unwrap();
    let original = s.scene().selected("hood").unwrap()[0].1.mesh.clone();
    let code = "offset rim 0 0 .002;reshape trim box .4 .01 .1;region_info rim;require";
    let first = s.revision().to_owned();
    let preview = s
        .apply(Request {
            code: &format!("trial {code}"),
            revision: Some(&first),
            preview: Some((128, 128, 25., 20.)),
            replace: false,
        })
        .unwrap();
    assert!(preview.png.is_some() && preview.text.contains("points=16"));
    assert!(preview.text.contains("0.252"));
    assert_eq!(s.revision(), first);
    assert_eq!(fs::read(&path).unwrap(), saved);
    for bad in [
        "trial export leak.glb",
        "trial undo",
        "offset rim 0 0 -.5",
        "offset rim 0 0 -1",
        "offset rim 0 0 .002;delete hood",
        "reshape hood box 1 1 1",
        "shade hood 60",
        "region new hood z .04",
    ] {
        assert!(s.apply(req(bad)).is_err(), "{bad}");
        assert_eq!(fs::read(&path).unwrap(), saved);
    }
    assert!(!temp.0.join("leak.glb").exists());
    s.apply(req(code)).unwrap();
    let mut reopened = Session::open(&path).unwrap();
    let mesh = reopened.scene().selected("hood").unwrap()[0].1.mesh.clone();
    assert_eq!(original.indices, mesh.indices);
    assert_eq!(original.uvs, mesh.uvs);
    assert_eq!(original.normals, mesh.normals);
    for (&p, &q) in original.positions.iter().zip(&mesh.positions) {
        let mut expected = p;
        if p[2] > 0. {
            expected[2] += 0.002;
        }
        assert_eq!(expected, q)
    }
    assert_eq!(
        reopened.scene().glb(None).unwrap(),
        s.scene().glb(None).unwrap()
    );
    let rev = reopened.revision().to_owned();
    reopened
        .apply(Request {
            code: "undo",
            revision: Some(&rev),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(
        Session::open(&path).unwrap().scene().glb(None).unwrap(),
        before
    );
}

#[test]
fn hollow_rim_needs_a_seed_and_lateral_edits_keep_split_normals() {
    let base = scene("box wall 3 3 1;box cut 1 1 2;boolean wall difference cut");
    let dir = Path::new(".");
    let list = base.batch("loops wall z max", dir).unwrap().2;
    assert_eq!(list.lines().count(), 2);
    assert!(
        base.batch("region edge wall z max", dir)
            .unwrap_err()
            .contains("2 matching")
    );
    assert!(base.batch("region edge wall z max 0,0,0", dir).is_err());
    let seed = list.lines().next().unwrap().split("seed=").nth(1).unwrap();
    let edit = format!("region edge wall z max {seed};offset edge 0 0 .002;require");
    assert!(base.batch(&edit, dir).is_ok());
    let box_side = scene("box b 2 2 2;region top b z max;offset top .3 0 0;require");
    let m = &box_side.items()[0].mesh;
    for face in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = face.map(|i| Vec3::from(m.positions[i as usize]));
        let normal = (b - a).cross(c - a).normalize();
        for &i in face {
            assert!(normal.dot(m.normals[i as usize].into()) > 0.99999)
        }
    }
}

#[test]
fn linked_kits_resolve_sockets_and_keep_materials_and_independent_copies() {
    let temp = Temp::new();
    let path = temp.0.join("kit.forge");
    let mut s = Session::open(&path).unwrap();
    s.apply(req("mat red FF0000;box bay 2 .2 3;socket bay L wall 0 .5 .5;socket bay R wall 1 .5 .5;link bay bay_l :red;link bay bay_r;snap bay_l R bay L;snap bay_r L bay R;copy bay free @0,4,0;socket free top roof .5 .5 1")).unwrap();
    let before = s.scene().glb(None).unwrap();
    assert!(
        s.apply(req("bounds bay*"))
            .unwrap()
            .text
            .contains("size=[6.0")
    );
    for bad in [
        "delete bay",
        "reshape bay_l box 1 1 1",
        "snap bay L bay_l R",
        "snap bay R free top",
        "link bay_r deeper",
        "move bay_r 1 0 0",
        "origin bay 1 0 0",
        "unwrap bay 64",
        "link bay extra;delete bay",
    ] {
        assert!(s.apply(req(bad)).is_err(), "{bad}")
    }
    let reply=s.apply(req("link bay bay_ll;link bay bay_rr;snap bay_ll R bay_l L;snap bay_rr L bay_r R;reshape bay box 3 .2 3;bounds bay*;bounds free;links bay_l;sockets bay_rr;inspect bay_l;require 72")).unwrap().text;
    for expected in [
        "size=[15.0",
        "size=[2.0",
        "source=bay instances=4",
        "L:wall@[4.5",
        "bay_l :red",
    ] {
        assert!(reply.contains(expected), "{reply}")
    }
    let mut reopened = Session::open(&path).unwrap();
    let rev = reopened.revision().to_owned();
    reopened
        .apply(Request {
            code: "undo",
            revision: Some(&rev),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(reopened.scene().glb(None).unwrap(), before);
    let reply=reopened.apply(req("unsnap bay_l;unlink bay_l;rotate bay 0 0 90;scale bay 2 1 1;reshape bay cylinder 1 3 16;bounds bay_l;stats;inspect bay_r")).unwrap().text;
    assert!(
        reply.contains("size=[2.0")
            && reply.contains("144 tris")
            && reply.contains("bay_r :default 60 tris"),
        "{reply}"
    );
    reopened.apply(req("delete bay*;require 12")).unwrap();
}

#[test]
fn build_is_atomic_bounded_and_leaves_the_active_scene_alone() {
    let temp = Temp::new();
    let dst = temp.0.join("scene.forge");
    let input = temp.0.join("input.jolt");
    let mut active = Session::open(&temp.0.join("keep.forge")).unwrap();
    let rev = active.revision().to_owned();
    fs::write(&input, "box a 1 1 1;missing").unwrap();
    assert!(active.apply(req("build scene.forge input.jolt")).is_err());
    assert!(!dst.exists());
    let code = format!(
        "{}box a 1 1 1;require",
        "// generator output\n".repeat(5000)
    );
    fs::write(&input, &code).unwrap();
    for bad in [
        "build keep.forge input.jolt",
        "build scene.forge ../input.jolt",
        "trial build scene.forge input.jolt",
        "build scene.forge keep.forge",
    ] {
        assert!(active.apply(req(bad)).is_err());
    }
    assert!(
        active
            .apply(req("build scene.forge input.jolt"))
            .unwrap()
            .text
            .contains("flagged=0")
    );
    assert_eq!(active.revision(), rev);
    let saved = fs::read(&dst).unwrap();
    assert_eq!(saved, b"box a 1 1 1");
    assert!(active.apply(req("build scene.forge input.jolt")).is_err());
    assert_eq!(saved, fs::read(&dst).unwrap());
    let fail = temp.0.join("bad.forge");
    assert!(joltcad::session::build(&fail, vec![b'x'; 4 * 1024 * 1024 + 1].as_slice()).is_err());
    assert!(!fail.exists());
}

#[test]
fn appended_revisions_match_full_replay_after_history_changes() {
    let tmp = Temp::new();
    let path = tmp.0.join("edit.forge");
    fs::write(&path, "box base 1 1 1 // no newline").unwrap();
    let mut s = Session::open(&path).unwrap();
    for code in [
        "move base 0 0 1;require",
        "move base 0 0 2",
        "undo",
        "undo",
        "mat sky 759ACF",
        "box post 1 1 2",
        "clear",
        "box post 2 1 1",
    ] {
        let revision = s.revision().to_owned();
        s.apply(Request {
            revision: Some(&revision),
            replace: code == "box post 1 1 2",
            ..req(code)
        })
        .unwrap();
        assert_eq!(s.revision(), Session::open(&path).unwrap().revision());
    }
    fs::write(&path, "box other 1 2 3\n").unwrap();
    s.apply(req("move other 0 0 1")).unwrap();
    assert_eq!(s.revision(), Session::open(&path).unwrap().revision());
}
