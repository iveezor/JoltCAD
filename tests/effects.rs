//! Exercise the public command language, rollback and replay.
use joltcad::{
    Scene,
    session::{Request, Session},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "joltcad-effects-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn png(&self, name: &str, width: u32, height: u32, kind: png::ColorType, bytes: &[u8]) {
        let file = fs::File::create(self.0.join(name)).unwrap();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(kind);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(bytes).unwrap();
        writer.finish().unwrap();
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn scene(commands: &str) -> Scene {
    Scene::default()
        .batch(commands, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}

#[test]
fn commands_round_trip_and_keep_geometry_unchanged() {
    use joltcad::effects::{Effect, Kind, Mode};
    let d = Scratch::new();
    d.png(
        "sign.png",
        2,
        1,
        png::ColorType::Rgba,
        &[255, 20, 30, 37, 90, 90, 90, 0],
    );
    let base = scene("box wall 2 .2 1");
    assert_eq!(base.effects.mode, Mode::Classic);
    let code = "lighting studio 18 1.5 64587D;panel sign wall front sign.png .8 2 1 8;hologram holo sign.png 0 -1 2 2 1;particles sparks sparks 0 0 2 16 1 3 .1 FFAA22 sign.png;light rim 1 0 4 FF3322 10 1.2;asset sign.png 123456;effects;assets";
    let (next, log, detail) = base.batch(code, &d.0).unwrap();
    assert!(
        detail
            .contains("lighting=studio clock=18 brightness=1.5 ambient=64587D effects=4 assets=1")
    );
    assert!(detail.contains("sign.png=123456"));
    assert!(!log.contains("effects") && !log.contains("assets"));
    let s = next.unwrap();
    assert!(s.effects.animated());
    assert_eq!(s.effects.mode, Mode::Studio);
    assert_eq!(base.glb(None).unwrap(), s.glb(None).unwrap());
    let fx = &s.effects.items;
    let pixels = fx["sign"].image().unwrap();
    assert_eq!(pixels.rgba, [255, 20, 30, 37, 90, 90, 90, 0]);
    assert_eq!(pixels.png, fs::read(d.0.join("sign.png")).unwrap());
    assert!(std::sync::Arc::ptr_eq(pixels, fx["holo"].image().unwrap()));
    assert!(std::sync::Arc::ptr_eq(
        pixels,
        fx["sparks"].image().unwrap()
    ));
    assert_eq!(s.effects.images().len(), 1);
    assert!(matches!(
        fx["sparks"],
        Effect::Particles {
            kind: Kind::Sparks,
            ..
        }
    ));
    for name in fx.keys() {
        let (unchanged, empty, replay) = s.batch(&format!("effects {name}"), &d.0).unwrap();
        assert!(unchanged.is_none() && empty.is_empty());
        let edit = format!("{replay};effects {name}");
        assert_eq!(s.batch(&edit, &d.0).unwrap().2, replay);
    }
    for mode in ["solid", "classic", "studio"] {
        let edit = format!("lighting {mode};effects");
        let (next, _, reply) = s.batch(&edit, &d.0).unwrap();
        assert!(reply.starts_with(&format!("lighting={mode} ")));
        assert_eq!(next.unwrap().effects.items.len(), 4)
    }
    let (next, _, reply) = s
        .batch("unfx *;assets;asset sign.png -;assets", &d.0)
        .unwrap();
    assert_eq!(reply, "sign.png=123456\n(empty)");
    let e = next.unwrap().effects;
    assert!(e.images().is_empty() && !e.animated());
}

#[test]
fn panel_lifetime_follows_only_its_target() {
    let d = Scratch::new();
    d.png("logo.png", 1, 1, png::ColorType::Rgb, &[1, 2, 3]);
    let (s,_,_) = Scene::default().batch("box sign 2 1 1;panel face sign front logo.png;copy sign dup;mirror sign mir x;array sign 2 5 0 0;move sign 0 0 2;reshape sign box 1 1 1;joint root - 0 0 0;joint arm root 0 0 1",&d.0).unwrap();
    let s = s.unwrap();
    assert_eq!(s.effects.items.len(), 1);
    assert!(!s.effects.animated());
    assert_eq!(
        s.effects.items["face"].image().unwrap().rgba,
        [1, 2, 3, 255]
    );
    assert!(s.batch("bind * arm", &d.0).is_err());
    assert!(s.batch("skin sign 1", &d.0).is_err());
    assert!(
        s.batch("bind dup arm;panel face dup bottom logo.png", &d.0)
            .is_err()
    );
    assert!(s.batch("unfx face;bind sign arm", &d.0).is_ok());
    assert!(
        s.batch("delete dup;delete sign*", &d.0)
            .unwrap()
            .0
            .unwrap()
            .effects
            .items
            .is_empty()
    );
    let (next, _, _) = s
        .batch("panel face dup left logo.png;delete sign", &d.0)
        .unwrap();
    assert_eq!(next.unwrap().effects.items.len(), 1);
    let (next, _, _) = s
        .batch("box base 4 3 2 @0,0,1;boolean base difference sign", &d.0)
        .unwrap();
    assert!(next.unwrap().effects.items.is_empty());
}

#[test]
fn rejection_keeps_prior_effects_and_file() {
    let d = Scratch::new();
    d.png(
        "gray.png",
        2,
        2,
        png::ColorType::GrayscaleAlpha,
        &[100, 10, 120, 20, 140, 30, 160, 40],
    );
    let path = d.0.join("session.forge");
    let mut s = Session::open(&path).unwrap();
    s.apply(Request {
        code: "box wall 2 .25 1;panel first wall top gray.png",
        ..Default::default()
    })
    .unwrap();
    let original = fs::read(&path).unwrap();
    let rev = s.revision().to_owned();
    assert_eq!(
        s.scene().effects.images()["gray.png"].rgba[..4],
        [100, 100, 100, 10]
    );
    for bad in [
        "lighting bogus",
        "lighting solid 10",
        "lighting studio NaN",
        "lighting studio -2",
        "lighting studio 14 inf",
        "lighting studio 14 1 bad",
        "lighting studio 14 1 GG0000",
        "panel fx wall front gray.png 1 3 1 9",
        "panel fx wall front gray.png .5 1 1 8",
        "panel fx wall front gray.png .5 2 2 0",
        "panel fx wall front gray.png .5 2 2 61",
        "panel fx wall front gray.png 1 2 3",
        "panel fx wall front gray.png 2",
        "panel fx wall west gray.png",
        "panel fx missing front gray.png",
        "panel / wall front gray.png",
        "hologram holo gray.png 0 0 inf 1 1",
        "hologram holo gray.png 1 0 0 1 0",
        "light lit 0 0 0 123456 16.9",
        "light lit 0 0 0 ABCDEF 1 -1",
        "light bad 0 1 1 ❄❄ 1",
        "particles p unknown 0 1 2",
        "particles p fire 1 2 3 401",
        "particles p fire 1 2 3 3 21",
        "particles p smoke 1 2 3 3 2 -1",
        "particles p sparks 1 2 3 3 2 1 0",
        "particles p smoke 1 2 3 400 20",
        "particles p fire NaN 0 0",
        "asset ../x.png 123",
        "asset x.png 0",
        "asset x.png 9007199254740992",
        "asset x.png -",
        "unfx missing",
        "effects missing",
        "effects xx yy",
        "assets xx",
    ] {
        let msg = format!("lighting studio;unfx first;particles fire fire 0 0 0;{bad}");
        assert!(
            s.apply(Request {
                code: &msg,
                ..Default::default()
            })
            .is_err(),
            "{bad}"
        );
        assert_eq!(s.revision(), rev);
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    s.apply(Request {
        code: "asset gray.png 123;unfx first;particles smoke smoke 1 2 3",
        ..Default::default()
    })
    .unwrap();
    let mut reopened = Session::open(&path).unwrap();
    assert!(reopened.scene().effects.animated());
    let at = reopened.revision().to_string();
    reopened
        .apply(Request {
            code: "undo",
            revision: Some(&at),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(reopened.revision(), rev);
    assert!(reopened.scene().effects.items.contains_key("first"));
    assert!(reopened.scene().effects.assets.is_empty());
}

#[test]
fn effects_png_loading_rejects_unsupported_and_damaged_inputs() {
    let d = Scratch::new();
    d.png("wide.png", 4097, 1, png::ColorType::Grayscale, &[77; 4097]);
    d.png("valid.png", 1, 1, png::ColorType::Grayscale, &[72]);
    let file = d.0.join("valid.png");
    let bytes = fs::read(&file).unwrap();
    fs::write(d.0.join("broken.png"), &bytes[..bytes.len() - 8]).unwrap();
    fs::create_dir(d.0.join("folder.png")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(file, d.0.join("link.png")).unwrap();
    let s = scene("box wall 1 1 1");
    for file in [
        "wide.png",
        "broken.png",
        "folder.png",
        "link.png",
        ".png",
        "./valid.png",
        "../valid.png",
        "/tmp/file.png",
        "stage.JPG",
        "gone.png",
    ] {
        assert!(
            s.batch(&format!("panel face wall front {file}"), &d.0)
                .is_err(),
            "{file}"
        );
    }
    let (s, _, _) = s
        .batch("panel sign wall front valid.png;assets", &d.0)
        .unwrap();
    assert_eq!(
        s.unwrap().effects.images()["valid.png"].rgba,
        [72, 72, 72, 255]
    );
}

#[test]
fn scene_budgets_are_inclusive_and_upserts_do_not_double_count() {
    let d = Path::new(".");
    let row = |count, cmd: &str| {
        (0..count)
            .map(|i| cmd.replace('?', &i.to_string()))
            .collect::<Vec<_>>()
            .join(";")
    };
    let limited = scene(&row(16, "light glow? 0 0 0 FFEECC 16.8 10"));
    assert!(limited.batch("light glow16 0 0 0 111111 1", d).is_err());
    assert!(limited.batch("light glow0 1 1 1 111111 10", d).is_ok());
    let s = scene(&row(128, "particles p? fire 0 1 1 16 1"));
    assert_eq!(s.effects.items.len(), 128);
    assert!(s.batch("particles p0 sparks 0 1 1 16 1", d).is_ok());
    assert!(s.batch("particles p0 fire 0 1 1 17 1", d).is_err());
    assert!(s.batch("light extra 0 0 0 FFFFFF 4", d).is_err());
    assert!(s.batch("unfx p1;light extra 0 0 0 FFFFFF 4", d).is_ok());
    let mapped = scene(&row(128, "asset logo?.png 9"));
    assert!(mapped.batch("asset extra.png 1", d).is_err());
    assert!(mapped.batch("assets", d).unwrap().2.ends_with(" ..."));
    assert!(!mapped.batch("assets 96", d).unwrap().2.ends_with(" ..."));
    assert_eq!(mapped.batch("assets 128", d).unwrap().2, "(empty)");
    assert!(mapped.batch("asset logo0.png 9007199254740991", d).is_ok());
}

#[test]
fn prism_example_exports_both_original_images_and_all_layers() {
    let d = Scratch::new();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/prism");
    let s = Session::open(&path.join("Station.forge")).unwrap();
    let scene = s.scene();
    assert!(scene.effects.animated());
    assert_eq!(scene.effects.items.len(), 12);
    assert!(scene.items().len() < 200);
    scene.batch("require;studio_check", &path).unwrap();
    let out = d.0.join("Prism");
    joltcad::delivery::studio_bundle(scene, &out, &[]).unwrap();
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("Effects.json")).unwrap()).unwrap();
    assert_eq!(
        json["items"].as_array().unwrap().len(),
        scene.effects.items.len()
    );
    let assets = json["assets"].as_array().unwrap();
    assert_eq!(assets.len(), 2);
    for asset in assets {
        let name = asset["file"].as_str().unwrap();
        let exported = asset["png"].as_str().unwrap();
        assert_eq!(
            fs::read(path.join(name)).unwrap(),
            fs::read(out.join(exported)).unwrap()
        );
    }
    let panel = json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "departures")
        .unwrap();
    assert_eq!(panel["sheet"]["cols"], 4);
    assert_eq!(panel["sheet"]["rows"], 4);
    assert_eq!(panel["sheet"]["fps"], 6.0);
}

#[test]
fn portable_panels_preserve_rgba_frame_uv_material_and_rig() {
    let d = Scratch::new();
    d.png(
        "cells.png",
        2,
        2,
        png::ColorType::Rgba,
        &[1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 33, 10, 11, 12, 255],
    );
    let code = "mat cloth FFFFFF 0 .5 linen;box a 2 .2 1 :cloth;mirror a b x;box arm .5 .5 1;joint Root - 0 0 0;joint J Root 0 0 0;bind arm J;clip nod 1 loop;track nod J 0,0,0,0 .5,0,0,10;panel left a front cells.png .8 2 2 4;panel right b back cells.png 1 2 2 4;particles fire fire 0 0 0";
    let s = Scene::default().batch(code, &d.0).unwrap().0.unwrap();
    let check = s.glb_check(&[]).unwrap();
    assert!(
        check.contains("snapshot.flipbooks=2 left right")
            && check.contains("omitted.particles=1 fire")
    );
    assert_eq!(
        s.export_glb(&["nod", "panels=off"]).unwrap(),
        s.glb(Some("nod")).unwrap()
    );
    for bad in [
        "panels=-1",
        "panels=nan",
        "panels=inf",
        "panels=",
        "other=3",
    ] {
        assert!(s.export_glb(&[bad]).is_err())
    }
    let glb = s.export_glb(&["nod", "panels=0.5"]).unwrap();
    assert_eq!(glb, s.export_glb(&["panels=1.5"]).unwrap());
    assert_ne!(glb, s.export_glb(&[]).unwrap());
    let size = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + size]).unwrap();
    assert_eq!(doc["images"].as_array().unwrap().len(), 2);
    assert_eq!(doc["skins"][0]["skeleton"], 5);
    assert_eq!(doc["animations"][0]["channels"][0]["target"]["node"], 6);
    assert_eq!(doc["nodes"][3]["name"], "panel:left");
    assert_eq!(doc["textures"][1]["sampler"], 0);
    assert_eq!(doc["samplers"][0]["wrapS"], 33071);
    assert!(doc["textures"][0]["sampler"].is_null());
    let view = |id: &serde_json::Value| {
        let v = &doc["bufferViews"][id.as_u64().unwrap() as usize];
        let start = 28 + size + v["byteOffset"].as_u64().unwrap() as usize;
        assert_eq!(start % 4, 0);
        &glb[start..start + v["byteLength"].as_u64().unwrap() as usize]
    };
    let mut reader = png::Decoder::new(view(&doc["images"][1]["bufferView"]))
        .read_info()
        .unwrap();
    let mut pixel = [0; 4];
    reader.next_frame(&mut pixel).unwrap();
    assert_eq!(pixel, [7, 8, 9, 33]);
    for i in [3, 4] {
        let mesh = doc["nodes"][i]["mesh"].as_u64().unwrap() as usize;
        let prim = &doc["meshes"][mesh]["primitives"][0];
        let mat = &doc["materials"][prim["material"].as_u64().unwrap() as usize];
        assert_eq!(mat["alphaMode"], "BLEND");
        assert!(mat["extensions"]["KHR_materials_unlit"].is_object());
        assert_eq!(mat["pbrMetallicRoughness"]["baseColorTexture"]["index"], 1);
        let data = |name: &str| {
            let id = prim["attributes"][name].as_u64().unwrap() as usize;
            view(&doc["accessors"][id]["bufferView"])
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect::<Vec<_>>()
        };
        assert_eq!(data("TEXCOORD_0"), [0., 1., 1., 1., 1., 0., 0., 0.]);
        let pos = data("POSITION");
        let p = |i: usize| glam::Vec3::from_slice(&pos[3 * i..]);
        let normal = glam::Vec3::from_slice(&data("NORMAL"));
        assert!((p(1) - p(0)).cross(p(2) - p(0)).dot(normal) > 0.);
    }
}
