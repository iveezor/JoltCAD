use joltcad::{Scene, studio, view};
use serde_json::Value;
use std::{fs, io::Cursor, path::PathBuf};

struct Test(PathBuf);
impl Test {
    fn new(name: &str) -> Self {
        let t = Self(std::env::temp_dir().join(format!("jolt-pbr-{}-{name}", std::process::id())));
        fs::create_dir(&t.0).unwrap();
        for (file, rgb) in [
            ("r.png", [64; 3]),
            ("m.png", [176; 3]),
            ("n.png", [220, 128, 215]),
            ("bad.png", [16; 3]),
            ("flat.png", [128, 128, 255]),
        ] {
            t.write(file, rgb, 2);
        }
        t
    }
    fn write(&self, file: &str, rgb: [u8; 3], w: u32) {
        let mut enc = png::Encoder::new(fs::File::create(self.0.join(file)).unwrap(), w, 2);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&rgb.repeat(w as usize * 2))
            .unwrap();
    }
    fn build(&self, code: &str) -> Scene {
        Scene::default().batch(code, &self.0).unwrap().0.unwrap()
    }
}
impl Drop for Test {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn glb(raw: &[u8]) -> (Value, &[u8]) {
    let len = u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&raw[20..20 + len]).unwrap(),
        &raw[28 + len..],
    )
}
fn image(doc: &Value, bin: &[u8], i: usize) -> Vec<u8> {
    let view = &doc["bufferViews"][doc["images"][i]["bufferView"].as_u64().unwrap() as usize];
    let begin = view["byteOffset"].as_u64().unwrap() as usize;
    let mut reader = png::Decoder::new(Cursor::new(&bin[begin..]))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut pixels).unwrap();
    pixels
}
#[test]
fn data_pixels_survive_glb_and_studio_sidecars_in_mixed_scenes() {
    let t = Test::new("mixed");
    let s=t.build("mat ice FAFAFA .05 .9;box a 1 2 3 :ice;pbr ice r.png m.png n.png;link a b @3,0,0;mat sign FFFFFF 0 .7 flat.png;box c 1 1 1 :sign;require;pbrcheck * strict");
    let plan = studio::Prepared::new(&s, 20000).unwrap();
    assert_eq!(plan.textures().len(), 4);
    let file = plan.glb(&s, None).unwrap();
    let (doc, bin) = glb(&file);
    assert_eq!(doc["materials"].as_array().unwrap().len(), 2);
    assert_eq!(doc["images"].as_array().unwrap().len(), 3);
    let mat = &doc["materials"][0];
    assert_eq!(doc["extras"]["joltTextureCount"], 4);
    assert_eq!(mat["extras"]["joltMaps"]["normal"], 3);
    assert_eq!(doc["materials"][1]["extras"]["joltMaps"]["color"], 4);
    let pbr = &mat["pbrMetallicRoughness"];
    assert_eq!(pbr["roughnessFactor"], 1.);
    assert_eq!(pbr["metallicFactor"], 1.);
    assert_eq!(pbr["metallicRoughnessTexture"]["index"], 0);
    assert_eq!(mat["normalTexture"]["index"], 1);
    assert_eq!(image(&doc, bin, 0), [255, 64, 176].repeat(4));
    assert_eq!(image(&doc, bin, 1), [220, 128, 215].repeat(4));
    let manifest: Value =
        serde_json::from_slice(&plan.manifest(&["Model.glb".into()]).unwrap()).unwrap();
    assert_eq!(manifest["parts"][0]["maps"]["metalness"], "Texture002.png");
    assert_eq!(manifest["parts"][2]["texture"], "Texture004.png");
}
#[test]
fn overrides_preserve_atlas_and_scalar_defaults_and_reject_bad_data() {
    let t = Test::new("atlas");
    let s=t.build("box a 1 1 1;copy a b @2,0,0;unwrap * 128 4;pbr @a r.png - n.png;pbr @b m.png - flat.png;pbrcheck * strict");
    let kit = joltcad::atlas::kit(&s.draws(), 128, 4).unwrap();
    fs::write(
        t.0.join("base.png"),
        &kit.iter().find(|i| i.0 == "base.png").unwrap().1,
    )
    .unwrap();
    let (painted, _, msg) = s
        .batch("paintmap * base.png 4 128;pbrcheck * strict", &t.0)
        .unwrap();
    assert!(
        msg.contains("rough8=64..176") && msg.contains("normal_maps=2"),
        "{msg}"
    );
    let painted = painted.unwrap();
    let file = painted.glb(None).unwrap();
    let (doc, bin) = glb(&file);
    assert_eq!(
        doc["materials"][0]["pbrMetallicRoughness"]["metallicFactor"],
        0.
    );
    assert_eq!(image(&doc, bin, 1), [255, 64, 255].repeat(4));
    let cleared = painted.batch("pbr @a - - -", &t.0).unwrap().0.unwrap();
    assert!(cleared.items()[0].mat.maps.normal.is_none());
    assert!(cleared.items()[1].mat.maps.normal.is_some());
    t.write("big.png", [32; 3], 4);
    for cmd in [
        "pbr default n.png - -",
        "pbr default r.png big.png -",
        "pbr @missing - - -",
        "pbr @b - - bad.png;pbrcheck b strict",
        "pbr @b - - ../n.png",
        "pbrcheck a bad",
        "unwrap * 128 4",
    ] {
        assert!(s.batch(cmd, &t.0).is_err(), "{cmd}");
    }
}
#[test]
fn mapped_normals_and_surface_response_change_shading_and_preserve_solid() {
    let t = Test::new("light");
    let s = t.build("mat shell 778899 .2 .6;box a 2 1 3 :shell;lighting studio 17");
    let render = |x: &Scene| view::render_scene(x, 0., 128, 100, 10., 15.).unwrap();
    let apply = |x: &Scene, q: &str| x.batch(q, &t.0).unwrap().0.unwrap();
    let solid = render(&apply(&s, "lighting solid"));
    for q in [
        "pbr shell r.png - -",
        "pbr shell - m.png -",
        "pbr shell - - n.png",
    ] {
        let changed = apply(&s, q);
        assert_ne!(render(&s), render(&changed), "{q}");
        assert_eq!(render(&apply(&changed, "lighting solid")), solid);
    }
}
