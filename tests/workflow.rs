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
    let code = doc
        .split("```text\n")
        .nth(2)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap();
    assert!(scene(code).check(2000).contains("1 objects 548 tris"));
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
