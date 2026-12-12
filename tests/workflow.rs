use forge_cad::{
    Scene,
    session::{Request, Session},
};
use glam::Vec3;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "forge-test-{}-{:?}",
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
    assert!(b.apply(req("array b 4097 0 0 1")).is_err());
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
    let bytes = forge_cad::view::render(&[], 8, 8, 0., 0.).unwrap();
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
        "array x 4096 1 0 0;copy x overflow",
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
    assert_eq!(&forge_cad::exchange::glb(&s.draws()).unwrap()[..4], b"glTF");
}

#[test]
fn api_document_tracks_help_and_executable_examples() {
    let doc = include_str!("../API.md");
    assert!(doc.contains(&forge_cad::help(None).unwrap()));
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
