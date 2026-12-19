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

#[test]
fn layer_limits_and_canonical_replay() {
    let dir = Path::new(".");
    for code in [
        "beam dot 1 2 3 1 2 3 .2 FFFFFF",
        "beam dot 1 2 3 3 4 5 .2 FFFFFF 2 FF0000 0 NaN",
        "beam dot 1 2 3 3 4 5 .2 FFFFFF 2 FF0000 281",
        "beam dot 1 2 3 3 4 5 .2 FFFFFF 2 FF0000 0 11",
        "wave bloom 0 0 0 1 222222 2",
        "wave bloom 0 0 0 1 222222 .2 3 0 2",
        "wave bloom 0 0 0 1 222222 .2 1 -1",
        "wave bloom 0 0 0 1 222222 .2 .01",
        "fx broken fountain 0 0 0 5",
        "fx broken halo 0 0 0 1 FFF",
        "fx a gate 0 0 0;fx a beacon 0 0 0",
        "fx a beacon 0 0 0;fxedit a.* move 0 0 1000000",
        "fx a beacon 0 0 0;fxedit a.* speed 0",
        "fx a beacon 0 0 0;fxedit b.* tint FF00AA",
    ] {
        assert!(Scene::default().batch(code, dir).is_err(), "{code}")
    }
    let build = (0..32)
        .map(|i| format!("beam a{i} 0 0 0 1 0 0 .12 FFBB00"))
        .chain((0..16).map(|i| format!("wave w{i} 0 0 0 2 1144FF")))
        .collect::<Vec<_>>()
        .join(";");
    let s = scene(&build);
    assert!(s.effects.animated());
    assert!(s.batch("wave extra 0 0 0 1 112233", dir).is_err());
    assert!(s.batch("beam extra 0 0 0 2 0 0 1 334455", dir).is_err());
    let (next, _, report) = s
        .batch(
            "wave w1 1 2 3 1 AA00CC;beam a0 0 0 0 1 2 3 .1 FF5500 0 00FF00 -1 -2 .43;glb_check",
            dir,
        )
        .unwrap();
    assert!(
        report.contains("omitted.beams=32") && report.contains("omitted.waves=16"),
        "{report}"
    );
    let (next, _, text) = next.unwrap().batch("unfx w*;effects a0", dir).unwrap();
    assert_eq!(next.unwrap().effects.items.len(), 32);
    assert_eq!(text, "beam a0 0 0 0 1 2 3 0.1 FF5500 0 00FF00 -1 -2 0.43");
    assert!(!scene("beam a 0 0 0 1 0 0 .1 123456").effects.animated());
}

#[test]
fn named_layers_can_be_retimed_moved_recolored_and_replayed() {
    use joltcad::effects::Effect;
    for recipe in ["fountain", "beacon", "gate", "halo"] {
        let s = scene(&format!(
            "fx star {recipe} 0 0 0;fxedit star.* tint A0B0C0;fxedit star.* move 2 1 0;fxedit star.* speed 2"
        ));
        let dir = Path::new(".");
        let Effect::Wave {
            position,
            delay,
            color,
            ..
        } = s.effects.items["star.echo"]
        else {
            panic!()
        };
        assert_eq!(position.to_array(), [2., 1., 0.045]);
        assert_eq!(delay, 0.09);
        assert_eq!(color, [160, 176, 192]);
        let commands = s
            .effects
            .items
            .keys()
            .map(|k| format!("effects {k}"))
            .collect::<Vec<_>>()
            .join(";");
        let (_, _, source) = s.batch(&commands, dir).unwrap();
        assert_eq!(scene(&source).batch(&commands, dir).unwrap().2, source);
        let emptied = s.batch("unfx star.*", dir).unwrap().0.unwrap();
        assert!(emptied.effects.items.is_empty());
    }
}

#[test]
fn timing_sheet_samples_motion_and_cannot_publish_an_invalid_preview() {
    let d = Scratch::new();
    let path = d.0.join("timed.forge");
    let mut s = Session::open(&path).unwrap();
    let code = "start kit arch portal;lighting studio 18;fx light gate 0 0 0";
    let req = || Request {
        code,
        preview: Some((640, 512, 18., 20.)),
        ..Default::default()
    };
    for end in [0., -1., f32::NAN] {
        assert!(s.apply_mcp(req(), 0., false, Some(end)).is_err());
        assert!(!path.exists());
    }
    let res = s.apply_mcp(req(), 0., false, Some(1.5)).unwrap();
    assert!(res.saved);
    let png = res.png.unwrap();
    let mut decode = png::Decoder::new(&png[..]).read_info().unwrap();
    let mut bytes = vec![0; decode.output_buffer_size()];
    let info = decode.next_frame(&mut bytes).unwrap();
    assert_eq!((info.width, info.height), (640, 512));
    for (i, t) in [0., 0.5, 1., 1.5].into_iter().enumerate() {
        let one = joltcad::view::render_scene(s.scene(), t, 320, 256, 18., 20.).unwrap();
        let mut decode = png::Decoder::new(&one[..]).read_info().unwrap();
        let mut frame = vec![0; decode.output_buffer_size()];
        decode.next_frame(&mut frame).unwrap();
        for (y, row) in frame.as_chunks::<{ 320 * 3 }>().0.iter().enumerate() {
            let off = ((i / 2 * 256 + y) * 640 + i % 2 * 320) * 3;
            assert!(row == &bytes[off..off + row.len()], "sample {i} row {y}");
        }
    }
}

#[test]
fn accepting_a_draft_rejects_changed_panel_or_texture() {
    let d = Scratch::new();
    let path = d.0.join("img.forge");
    let mut s = Session::open(&path).unwrap();
    for code in [
        "trial box tile 1 .1 1;panel poster tile front art.png",
        "trial mat paint FFFFFF 0 .5 art.png;box tile 1 .1 1 :paint",
    ] {
        d.png("art.png", 1, 1, png::ColorType::Rgb, &[255, 0, 0]);
        let reply = s
            .apply_mcp(
                Request {
                    code,
                    ..Default::default()
                },
                0.,
                false,
                None,
            )
            .unwrap();
        let id = reply
            .text
            .split(" accept ")
            .nth(1)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        d.png("art.png", 1, 1, png::ColorType::Rgb, &[0, 0, 255]);
        let err = s
            .apply_mcp(
                Request {
                    code: &format!("accept {id}"),
                    ..Default::default()
                },
                0.,
                false,
                None,
            )
            .err()
            .unwrap();
        assert!(err.contains("artwork changed"), "{err}");
        assert!(!path.exists());
    }
}

#[test]
fn accepting_rechecks_existing_images_even_for_a_geometry_only_draft() {
    let d = Scratch::new();
    let path = d.0.join("existing.forge");
    let mut session = Session::open(&path).unwrap();
    let map = |byte| d.png("rough.png", 1, 1, png::ColorType::Rgb, &[byte; 3]);
    let call = |s: &mut Session, code: &str| {
        s.apply_mcp(
            Request {
                code,
                ..Default::default()
            },
            0.,
            true,
            None,
        )
    };
    let trial = |s: &mut Session| {
        let reply = call(s, "trial move wall 1 0 0;pbrcheck wall").unwrap();
        let (_, tail) = reply.text.split_once(" accept ").unwrap();
        format!("accept {}", tail.split_whitespace().next().unwrap())
    };
    map(100);
    call(&mut session, "start box wall 1 2 3;pbr @wall rough.png - -").unwrap();
    let original = fs::read(&path).unwrap();
    let revision = session.revision().to_owned();
    for missing in [false, true] {
        let accept = trial(&mut session);
        if missing {
            fs::remove_file(d.0.join("rough.png")).unwrap();
        } else {
            map(255);
        }
        let err = call(&mut session, &accept).err().unwrap();
        assert!(err.contains("artwork changed"), "{err}");
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(session.revision(), revision);
        map(255);
        assert!(call(&mut session, &accept).is_err(), "stale token survived");
    }
    let accept = trial(&mut session);
    let reply = call(&mut session, &accept).unwrap();
    assert!(reply.saved && reply.text.contains("rough8=255..255"));
    let reopened = Session::open(&path).unwrap();
    assert_eq!(
        session.scene().glb(None).unwrap(),
        reopened.scene().glb(None).unwrap()
    );
}

#[test]
fn timing_sheet_keeps_fast_motion_in_frame() {
    let d = Scratch::new();
    let mut s = Session::open(&d.0.join("play.forge")).unwrap();
    let req = Request {
        code: "trial mat red FF0000;box cube 1 1 1 :red;joint Root - 0 0 0;joint B Root 0 0 0;bind cube B;clip turn 1 once;track turn B 0,0,0,0,0,0,0 .03,0,0,0,3,0,0 .06,0,0,0,0,0,0;play turn",
        preview: Some((640, 512, 0., 0.)),
        ..Default::default()
    };
    let png = s.apply_mcp(req, 0., true, Some(0.09)).unwrap().png.unwrap();
    let mut decode = png::Decoder::new(&png[..]).read_info().unwrap();
    let mut bytes = vec![0; decode.output_buffer_size()];
    decode.next_frame(&mut bytes).unwrap();
    for i in 0..4 {
        let count = bytes
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .filter(|(j, rgb)| {
                j % 640 / 320 == i % 2
                    && j / 640 / 256 == i / 2
                    && rgb[0].saturating_sub(rgb[1]) > 60
            })
            .count();
        assert!(count > 100, "lost fast motion on frame {i}");
    }
}
