use glam::{Quat, Vec3};
use joltcad::{Scene, view};
use serde_json::Value;
use std::path::Path;

fn edit(scene: &Scene, code: &str) -> Scene {
    scene.batch(code, Path::new("examples")).unwrap().0.unwrap()
}
fn scene(code: &str) -> Scene {
    edit(&Scene::default(), code)
}
fn query(scene: &Scene, code: &str) -> String {
    let (next, log, out) = scene.batch(code, Path::new("examples")).unwrap();
    assert!(next.is_none() && log.is_empty());
    out
}
fn sample(scene: &Scene, code: &str) -> Value {
    serde_json::from_str(&query(scene, code)).unwrap()
}
fn p(v: &Value) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|i| v[i].as_f64().unwrap() as f32))
}
fn near(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 0.00005, "{a:?} vs {b:?}");
}

const SWORD: &str = "box blade .3 .2 2 @0,0,1;socket blade tip point .5 .5 1;
    joint Root - 0 0 0;joint Grip Root 0 0 0;bind blade Grip;
    clip slash 1 once;track slash Grip 0,0,0,0 1,0,90,0,1,0,0;play slash;
    beam arc 0 0 0 0 0 .7 .06 45AEFF .01 AAFFFF .07 2;
    light lamp 0 0 0 45AEFF 2 3;particles sparks sparks 0 0 2;
    fxbind arc socket blade tip;fxbind lamp socket blade tip;fxbind sparks bone Grip;
    fxpulse * 175 3 .06 .3 .25 .5 1.4";

#[test]
fn sword_anchors_share_clock_and_follow_exact_pose_through_48_frames() {
    let s = scene(SWORD);
    let tinted = edit(&s, "fxedit * tint 44EEAA");
    for frame in 0..48 {
        let t = frame as f32 / 48.;
        let q = Quat::from_rotation_y(t * std::f32::consts::FRAC_PI_2);
        let tip = q * (Vec3::Z * 2.) + Vec3::X * t;
        let sample_command = format!("fxsample * {t}");
        let data = sample(&s, &sample_command);
        for name in ["arc", "lamp", "sparks"] {
            near(p(&data[name]["position"]), tip);
            assert_eq!(data[name]["gain"], data["arc"]["gain"]);
        }
        near(p(&data["arc"]["to"]), tip + q * (Vec3::Z * 0.7));
        let path_command = format!("fxpath arc {t}");
        let path = sample(&s, &path_command);
        assert_eq!(path, sample(&tinted, &path_command));
        assert_eq!(path["branches"].as_array().unwrap().len(), 4);
        near(p(&path["branches"][0][0]["point"]), tip);
        assert_eq!(data, sample(&s, &sample_command));
    }
    let fixed = edit(&s, "pose slash .5");
    near(
        p(&sample(&fixed, "fxsample arc 0")["arc"]["position"]),
        p(&sample(&s, "fxsample arc .5")["arc"]["position"]),
    );
    let replay = scene(&format!("{SWORD};fxedit * tint 44EEAA"));
    assert_eq!(
        query(&replay, "fxpath arc .31"),
        query(&tinted, "fxpath arc .31")
    );
    assert_ne!(
        query(&replay, "fxpath arc .31"),
        query(&replay, "fxpath arc .32")
    );
}

#[test]
fn attachment_lifetime_and_validation_are_transactional() {
    let s = scene("box beam 2 .2 1 @1,2,3;light tip 0 0 0 FFFFFF 2;fxbind tip object beam");
    near(
        p(&sample(&s, "fxsample tip")["tip"]["position"]),
        Vec3::new(1., 2., 3.),
    );
    let moved = edit(&s, "move beam 1 0 0");
    near(
        p(&sample(&moved, "fxsample tip")["tip"]["position"]),
        Vec3::new(2., 2., 3.),
    );
    for bad in [
        "delete beam",
        "fxbind tip object missing",
        "fxbind tip bone absent",
        "fxbind tip socket beam missing",
        "fxbind tip surface beam 9999999999999999999 .1 .2",
        "fxbind tip surface beam 0 .7 .4",
        "fxbind tip surface beam 0 nan .2",
        "fxglow tip nan 1 1",
        "fxglow tip 1 1 1 0",
        "fxpulse tip 42 7",
        "fxpulse tip 42 3 .01 inf",
        "fxpulse tip 42 3 .01 .3 .2 .000001",
        "fxpulse absent 123",
        "fxmap tip glb ribbon",
        "fxsample tip nan",
        "fxexposure tip inf",
        "fxmap * unavailable native",
    ] {
        assert!(
            s.batch(&format!("move beam 9 0 0;{bad}"), Path::new("."))
                .is_err(),
            "{bad}"
        );
    }
    near(
        p(&sample(&s, "fxsample tip")["tip"]["position"]),
        Vec3::new(1., 2., 3.),
    );
    let unbound = edit(&s, "fxunbind tip;delete beam");
    near(
        p(&sample(&unbound, "fxsample tip")["tip"]["position"]),
        Vec3::ZERO,
    );
    let removed = edit(&s, "unfx *;delete beam;light tip 1 0 0 DDDDDD 1");
    near(
        p(&sample(&removed, "fxsample tip")["tip"]["position"]),
        Vec3::X,
    );
}

#[test]
fn viewport_changes_when_a_bound_light_or_seeded_path_moves() {
    let source = scene(SWORD);
    let render = |s: &Scene, t| view::render_scene(s, t, 160, 120, 0., 10.).unwrap();
    assert_eq!(render(&source, 0.25), render(&source, 0.25));
    assert_ne!(
        render(&source, 0.25),
        render(&edit(&source, "fxpulse * 254"), 0.25)
    );
    let s = scene(
        "box floor 4 2 .2;box moving .1 .1 .1 @-1,0,.5;light lamp 0 0 0 FF2222 2 4;fxbind lamp object moving",
    );
    let moved = edit(&s, "move moving 2 0 0");
    let manual = edit(
        &s,
        "fxunbind lamp;move moving 2 0 0;light lamp 1 0 .5 FF2222 2 4",
    );
    assert_eq!(render(&moved, 0.), render(&manual, 0.));
    assert_ne!(
        render(&moved, 0.),
        render(&edit(&moved, "fxunbind lamp"), 0.)
    );
}

#[test]
fn hdr_focus_is_independent_of_spill_and_reports_actual_core_and_halo() {
    let source = scene(
        "box slate 3 .1 2;beam rune -.75 -.08 0 .75 -.08 0 .09 80BFFF;fxglow rune 3 .2 1.7 9 .65 1 1.5",
    );
    let m = sample(&source, "fxexposure rune 0 0 0 0");
    for condition in ["bright", "dark"] {
        let dark = &m[condition]["bloom_off"];
        let lit = &m[condition]["bloom_on"];
        assert!(dark["core_px"].as_u64().unwrap() > 0, "{m}");
        assert_eq!(dark["core_px"], lit["core_px"]);
        assert!(dark["raw_clipped_px"].as_u64().unwrap() > 0, "{m}");
        assert_eq!(lit["clipped_px"], 0, "{m}");
        assert!(lit["peak_linear"].as_f64().unwrap() > dark["peak_linear"].as_f64().unwrap());
        assert!(
            dark["contrast"].as_f64().unwrap() > lit["contrast"].as_f64().unwrap(),
            "{m}"
        );
        assert!(lit["contrast"].as_f64().unwrap() > 1.2, "{m}");
    }
    let render = |s: &Scene| view::render_scene(s, 0., 160, 120, 0., 0.).unwrap();
    let off = edit(&source, "fxlens 0 off");
    let mask = edit(&source, "fxglow rune 3 .2 1.7 9 .65 0 1.5");
    assert_eq!(render(&off), render(&mask));
    assert_ne!(render(&source), render(&off));
    assert_ne!(
        render(&source),
        render(&edit(&source, "fxglow rune 3 0 1.7 9 .65 1 1.5"))
    );
    assert_ne!(render(&off), render(&edit(&off, "fxlens -2 off")));
    assert_eq!(
        sample(&source, "fxexposure rune 0 -6 0 0")["bright"]["bloom_off"]["raw_clipped_px"],
        0
    );
}

#[test]
fn surface_attachment_tracks_skinned_vertices_and_keep_preserves_world_pose() {
    let s = scene(
        "box cloth 2 .1 3;light point 0 0 0 3366FF 2;fxbind point surface cloth 2 .2 .3;
        joint Root - 0 0 0;joint A Root 0 0 -1;joint B Root 0 0 1;skin cloth .5 A B;
        clip flap 1 once;track flap B 0,0,0,0 1,36,0,0,0,.5,0;play flap",
    );
    for t in [0., 0.25, 0.5, 0.75, 1.] {
        let draw = &s.display(t).unwrap()[0];
        let [a, b, c] = draw.mesh.indices.as_chunks::<3>().0[2]
            .map(|i| Vec3::from(draw.mesh.positions[i as usize]));
        let expected = draw.matrix.transform_point3(a * 0.5 + b * 0.2 + c * 0.3);
        near(
            p(&sample(&s, &format!("fxsample point {t}"))["point"]["position"]),
            expected,
        );
    }
    assert!(s.batch("reshape cloth sphere 2", Path::new(".")).is_err());
    let kept = scene(
        "box blade 1 1 2 @2,0,3;light lamp 2 0 4 777777 2;fxbind lamp object blade keep;move blade 2 1 0",
    );
    near(
        p(&sample(&kept, "fxsample lamp")["lamp"]["position"]),
        Vec3::new(4., 1., 4.),
    );
}

fn verify_inventory(source: &str) {
    let s = scene(source);
    let check = query(&s, "glb_check");
    assert!(check.contains("omitted.beams=31 "));
    assert!(check.contains("omitted.lights=14 "));
    assert!(check.contains("omitted.particles=14 "));
    assert_eq!(check.matches("action=omit playback=none").count(), 59);
    let static_target = query(&s, "glb_check target=static");
    assert_eq!(static_target.matches("playback=none").count(), 59);
    let studio = query(&s, "glb_check target=studio");
    assert_eq!(studio.matches("action=Beam ").count(), 31);
    assert_eq!(studio.matches("action=PointLight ").count(), 14);
    assert_eq!(studio.matches("action=ParticleEmitter ").count(), 14);
    for id in s.effects.items.keys() {
        let term = format!(" {id} action=");
        for report in [&check, &static_target, &studio] {
            assert_eq!(report.matches(&term).count(), 1, "{id}");
        }
        assert!(check.contains(&format!("try=fxmap {id} glb ")));
    }
    assert_eq!(query(&s, "fxreport studio"), studio);
    assert!(s.glb_check(&["target=studio", "panels=1"]).is_err());
    assert!(s.glb_check(&["target=studio", "target=trace"]).is_err());
}
#[test]
fn inventory_accounts_for_the_entire_sword_effect_budget() {
    let source = (0..31)
        .map(|i| format!("beam arc{i} 0 0 0 1 0 1 .02 FFFFCC"))
        .chain((0..14).map(|i| format!("light spark{i} 1 2 3 33EEFF 2")))
        .chain((0..14).map(|i| format!("particles dust{i} sparks 0 1 0")))
        .collect::<Vec<_>>()
        .join(";");
    verify_inventory(&source);
}
#[test]
#[ignore = "requires the local ModelingAudit comparison files"]
fn original_moonsteel_sword_inventory() {
    let source = std::fs::read_to_string("dist/Showdown/sword/joltcad/source.jolt").unwrap();
    verify_inventory(&source);
    let scene = scene(&source);
    let report = query(&scene, "glb_check");
    let recipes = report
        .lines()
        .filter_map(|l| l.split_once(" try=").map(|(_, command)| command))
        .collect::<Vec<_>>();
    assert_eq!(recipes.len(), 59);
    let mapped = edit(&scene, &recipes.join(";"));
    let report = query(&mapped, "glb_check");
    assert!(report.contains("samples=734/1024 tracks=720/8192"));
    assert!(
        report.contains("animated.ribbons=31 ")
            && report.contains("native.lights=14 ")
            && report.contains("animated.sequences=14 ")
    );
    assert!(!report.contains("blocked="));
    let bytes = mapped.export_glb(&[]).unwrap();
    fixture("moonsteel.glb", &bytes);
    let file = Glb::read(&bytes);
    assert_eq!(
        file.doc["extensions"]["KHR_lights_punctual"]["lights"]
            .as_array()
            .unwrap()
            .len(),
        14
    );
    for frame in 0..16 {
        assert_eq!(file.visible(0, "fx:", frame as f32 / 16.).len(), 45);
    }
}

struct Temp(std::path::PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "jolt-lighting-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn sheet(&self) {
        let mut png =
            png::Encoder::new(std::fs::File::create(self.0.join("two.png")).unwrap(), 4, 2);
        png.set_color(png::ColorType::Rgba);
        let mut out = png.write_header().unwrap();
        out.write_image_data(
            &[
                255, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255,
            ]
            .repeat(2),
        )
        .unwrap();
        out.finish().unwrap();
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn fixture(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("JOLTCAD_LIGHTING_FIXTURE") {
        let dir = Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name))
            .unwrap();
        std::io::Write::write_all(&mut f, bytes).unwrap();
    }
}

// Independent minimal GLB consumer. Decode the actual accessors and evaluate
// STEP on each target node without using the exporter's sampling code.
struct Glb<'a> {
    doc: Value,
    bin: &'a [u8],
}
impl<'a> Glb<'a> {
    fn read(bytes: &'a [u8]) -> Self {
        assert_eq!(&bytes[..4], b"glTF");
        let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        Self {
            doc: serde_json::from_slice(&bytes[20..20 + size]).unwrap(),
            bin: &bytes[28 + size..],
        }
    }
    fn bytes(&self, index: &Value) -> &[u8] {
        let v = &self.doc["bufferViews"][index.as_u64().unwrap() as usize];
        let start = v["byteOffset"].as_u64().unwrap_or(0) as usize;
        &self.bin[start..start + v["byteLength"].as_u64().unwrap() as usize]
    }
    fn floats(&self, index: &Value) -> Vec<f32> {
        let a = &self.doc["accessors"][index.as_u64().unwrap() as usize];
        assert_eq!(a["componentType"], 5126);
        self.bytes(&a["bufferView"])
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| f32::from_le_bytes(*v))
            .collect()
    }
    fn visible(&self, clip: usize, prefix: &str, t: f32) -> Vec<usize> {
        let action = &self.doc["animations"][clip];
        let mut result = Vec::new();
        for c in action["channels"].as_array().unwrap() {
            if c["target"]["path"] != "scale" {
                continue;
            }
            let node = c["target"]["node"].as_u64().unwrap() as usize;
            if !self.doc["nodes"][node]["name"]
                .as_str()
                .unwrap()
                .starts_with(prefix)
            {
                continue;
            }
            let sampler = &action["samplers"][c["sampler"].as_u64().unwrap() as usize];
            assert_eq!(sampler["interpolation"], "STEP");
            let times = self.floats(&sampler["input"]);
            let values = self.floats(&sampler["output"]);
            assert!(times.windows(2).all(|w| w[0] < w[1]));
            assert_eq!(times.len() * 3, values.len());
            let k = times.partition_point(|s| *s <= t) - 1;
            if values[k * 3] > 0.5 {
                result.push(node);
            }
        }
        result
    }
    fn primitive(&self, node: usize) -> &Value {
        &self.doc["meshes"][self.doc["nodes"][node]["mesh"].as_u64().unwrap() as usize]["primitives"]
            [0]
    }
    fn picture(&self, node: usize) -> Vec<u8> {
        let mat =
            &self.doc["materials"][self.primitive(node)["material"].as_u64().unwrap() as usize];
        let texture =
            &self.doc["textures"][mat["emissiveTexture"]["index"].as_u64().unwrap() as usize];
        let img = &self.doc["images"][texture["source"].as_u64().unwrap() as usize];
        let mut r = png::Decoder::new(self.bytes(&img["bufferView"]))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; r.output_buffer_size()];
        r.next_frame(&mut pixels).unwrap();
        pixels
    }
}

#[test]
fn glb_samples_real_ribbons_and_sprite_frames_and_parents_punctual_lights() {
    let s = scene(&format!(
        "{SWORD};fxmap arc glb ribbon 8 1;fxmap sparks glb sequence 8 1;fxmap lamp glb native"
    ));
    let report = query(&s, "glb_check");
    assert!(report.contains("animated.ribbons=1 arc") && report.contains("native.lights=1 lamp"));
    assert!(report.contains("loss=intensity-motion"));
    let bytes = s.export_glb(&["slash"]).unwrap();
    fixture("sword.glb", &bytes);
    assert_eq!(bytes, s.export_glb(&["slash", "panels=off"]).unwrap());
    let glb = Glb::read(&bytes);
    assert_eq!(glb.doc["animations"][0]["name"], "slash");
    let names = glb.doc["nodes"].as_array().unwrap();
    let bone = names.iter().position(|v| v["name"] == "Grip").unwrap();
    let lamp = names.iter().position(|v| v["name"] == "fx:lamp").unwrap();
    assert!(
        names[bone]["children"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!(lamp))
    );
    near(p(&names[lamp]["translation"]), Vec3::new(0., 2., 0.));
    assert_eq!(names[lamp]["extensions"]["KHR_lights_punctual"]["light"], 0);
    assert_eq!(
        glb.doc["extensions"]["KHR_lights_punctual"]["lights"][0]["type"],
        "point"
    );
    let mut previous = None;
    for i in 0..8 {
        let t = (i as f32 + 0.5) / 8.;
        let beams = glb.visible(0, "fx:arc:", t);
        let sprites = glb.visible(0, "fx:sparks:", t);
        assert_eq!((beams.len(), sprites.len()), (1, 1));
        assert!(
            names[bone]["children"]
                .as_array()
                .unwrap()
                .contains(&serde_json::json!(beams[0]))
        );
        let points = glb.floats(&glb.primitive(beams[0])["attributes"]["POSITION"]);
        let sprite = glb.picture(sprites[0]);
        assert!(sprite.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
        assert!(sprite.as_chunks::<4>().0.iter().any(|px| px[3] == 0));
        if let Some((last, image)) = previous {
            assert!(last != points && image != sprite);
        }
        previous = Some((points, sprite));
    }
    assert_eq!(
        glb.visible(0, "fx:arc:", 0.12499),
        glb.visible(0, "fx:arc:", 0.)
    );
    assert_ne!(
        glb.visible(0, "fx:arc:", 0.125),
        glb.visible(0, "fx:arc:", 0.)
    );
}

#[test]
fn glb_flipbook_and_emissive_sequence_play_then_stills_stay_frozen() {
    let d = Temp::new();
    d.sheet();
    let code = "box wall 3 .2 2;panel sign wall front two.png 1 2 1 2;panel secondary wall back two.png 1 2 1 2;fxmap sign glb flipbook;fxmap secondary glb sequence 2 1";
    let s = Scene::default().batch(code, &d.0).unwrap().0.unwrap();
    let bytes = s.export_glb(&[]).unwrap();
    fixture("cards.glb", &bytes);
    let file = Glb::read(&bytes);
    assert_eq!(file.doc["animations"][0]["name"], "JoltFX");
    for (t, expected) in [(0.1, [255, 0, 0, 255]), (0.8, [0, 255, 0, 255])] {
        let signs = file.visible(0, "fx:sign:", t);
        assert_eq!(signs.len(), 1);
        let uv = file.floats(&file.primitive(signs[0])["attributes"]["TEXCOORD_0"]);
        let atlas = file.picture(signs[0]);
        let index = ((uv[1] * 2.) as usize * 4 + (uv[0] * 4.) as usize) * 4;
        assert_eq!(&atlas[index..index + 4], &expected);
        let separate = file.visible(0, "fx:secondary:", t);
        assert_eq!(separate.len(), 1);
        let cell = file.picture(separate[0]);
        assert_eq!(cell, expected.repeat(4));
    }
    assert_eq!(s.export_glb(&["panels=off"]).unwrap(), s.glb(None).unwrap());
    let frozen = edit(&s, "fxmap sign glb still .75;fxmap secondary glb omit");
    let bytes = frozen.export_glb(&[]).unwrap();
    fixture("still.glb", &bytes);
    let file = Glb::read(&bytes);
    assert!(file.doc["animations"].is_null());
    assert_eq!(file.picture(1), [0, 255, 0, 255].repeat(4));
    assert!(query(&frozen, "glb_check").contains("action=bake@0.75 playback=still"));
    assert_eq!(
        edit(&frozen, "fxmap * glb auto").export_glb(&[]).unwrap(),
        Scene::default()
            .batch(code.split(";fxmap").next().unwrap(), &d.0)
            .unwrap()
            .0
            .unwrap()
            .export_glb(&[])
            .unwrap()
    );
}

#[test]
fn frames_respect_target_choices_without_changing_preview_or_other_formats() {
    let d = Temp::new();
    let s = scene("box base 2 1 .25;beam glow 0 -.8 0 1 -.8 0 .09 FF0000;fxmap glow frames omit");
    let without = edit(&s, "unfx *");
    joltcad::delivery::frames(&s, "fx:1", &d.0.join("selected"), &["1", "128", "96"]).unwrap();
    joltcad::delivery::frames(&without, "fx:1", &d.0.join("plain"), &["1", "128", "96"]).unwrap();
    assert_eq!(
        std::fs::read(d.0.join("selected/0000.png")).unwrap(),
        std::fs::read(d.0.join("plain/0000.png")).unwrap()
    );
    assert_ne!(
        view::render_scene(&s, 0., 128, 96, 0., 0.).unwrap(),
        view::render_scene(&without, 0., 128, 96, 0., 0.).unwrap()
    );
    assert!(query(&s, "glb_check target=studio").contains("action=Beam"));
    assert!(query(&s, "glb_check target=frames").contains("action=omit"));
}

#[test]
fn studio_sidecar_preserves_target_bindings_unpulsed_values_and_masks() {
    let s = scene(&format!(
        "{SWORD}; box base 3 3 .2;box handle .28 .28 .28 @1,0,0;
        light local 0 0 .28 FFBBAA 1;fxbind local object handle;
        light omitted 2 1 0 FFFFAA 2;fxmap omitted studio omit;fxglow arc 2 .4 1"
    ));
    let plan = joltcad::studio::Prepared::new(&s, 20_000).unwrap();
    let files: std::collections::BTreeMap<_, _> = joltcad::studio_bridge::files(&s, &plan)
        .unwrap()
        .into_iter()
        .collect();
    let sidecar: Value = serde_json::from_slice(&files["Effects.json"]).unwrap();
    let items: std::collections::BTreeMap<_, _> = sidecar["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| (item["name"].as_str().unwrap(), item))
        .collect();
    assert_eq!(items.len(), 4);
    assert!(!items.contains_key("omitted"));
    assert!(s.effects.items.contains_key("omitted"));
    assert_eq!(sidecar["anchor"]["name"], "base");
    assert_eq!(items["local"]["follow"]["host"]["name"], "handle");
    assert_eq!(items["lamp"]["brightness"], 3.0);
    assert_eq!(items["arc"]["core"], 2.0);
    assert!((items["arc"]["spill"]["brightness"].as_f64().unwrap() - 0.4).abs() < 1e-6);
    for id in ["arc", "sparks", "lamp"] {
        let item = items[id];
        assert_eq!(item["follow"]["host"]["name"], "blade");
        assert_eq!(item["follow"]["bone"]["name"], "Grip");
        assert_eq!(item["pulse"], items["arc"]["pulse"]);
    }
    let frames = (0..48)
        .map(|i| sample(&s, &format!("fxsample * {}", i as f32 / 48.)))
        .collect::<Vec<_>>();
    fixture("samples.json", &serde_json::to_vec(&frames).unwrap());
    if std::env::var_os("JOLTCAD_LIGHTING_FIXTURE").is_some() {
        let paths = (0..48)
            .map(|i| sample(&s, &format!("fxpath arc {}", i as f32 / 48.)))
            .collect::<Vec<_>>();
        fixture("paths.json", &serde_json::to_vec(&paths).unwrap());
    }
    for key in ["ApplyEffects.luau", "Effects.json"] {
        fixture(key, &files[key]);
    }
    let empty = edit(&s, "fxmap * studio omit;lighting solid");
    assert!(
        joltcad::studio_bridge::files(&empty, &plan)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn reports_show_actual_playback_and_preflight_failures() {
    let s = scene(
        "box base 2 2 2;light bulb 0 1 0 AAFFBB 2;joint Root - 0 0 0;joint Grip Root 0 0 0;bind base Grip;clip empty 1",
    );
    let report = query(&s, "glb_check");
    assert!(report.contains("blocked=empty-clip") && report.contains("loss=no-keys"));
    assert!(s.export_glb(&[]).is_err());
    assert!(query(&s, "glb_check target=trace").contains("action=point@0 playback=still"));
    let both = edit(&s, "beam arc 0 0 0 1 1 1 .02 FFFFFF;fxglow arc 1 .4 1");
    let report = query(&both, "glb_check target=trace");
    assert_eq!(report.matches("action=blocked playback=none").count(), 2);
    let studio = query(&both, "glb_check target=studio");
    assert!(studio.contains("action=PointLight playback=still"));
    assert!(studio.contains("loss=lens") && !studio.contains("loss=lens,spill"));
    let s = scene(
        "box base 1 1 1;beam b1 0 0 0 1 1 1 .01 FFFFFF;beam b2 0 0 0 1 1 1 .01 FFFFFF;
       beam b3 0 0 0 1 1 1 .01 FFFFFF;beam b4 0 0 0 1 1 1 .01 FFFFFF;beam b5 0 0 0 1 1 1 .01 FFFFFF;
       fxmap * glb ribbon 50 5",
    );
    assert!(query(&s, "glb_check").contains("blocked=GLB FX limit"));
    assert!(s.export_glb(&[]).unwrap_err().contains("GLB FX limit"));
    let s=scene("box blade 1 1 2;joint Root - 0 0 0;joint Grip Root 0 0 0;bind blade Grip;clip twitch .1;key twitch Grip 0 0 0 0;
         beam arc 0 0 0 0 0 1 .1 112233;fxmap arc glb ribbon 2 1");
    assert!(query(&s, "glb_check").contains("clip shorter"));
    assert!(s.export_glb(&[]).is_err());
    let mut text = "box base 2 2 2;".to_string();
    for i in 0..128 {
        text.push_str(&format!("particles particle_{i:049} sparks 0 0 0 1 .1;"));
    }
    let large = scene(&text);
    let page = query(&large, "glb_check");
    assert!(page.len() < 32768);
    let next = page.lines().find_map(|l| l.strip_prefix("next=")).unwrap();
    let last = query(&large, next);
    assert_eq!(
        page.matches("action=omit").count() + last.matches("action=omit").count(),
        128
    );
}

#[test]
fn oriented_joints_and_legacy_joints_keep_the_same_world_anchor() {
    for frame in ["", "jointframe Grip y z 20;"] {
        let src = SWORD.replace("bind blade Grip", &format!("{frame}bind blade Grip"));
        let scene = scene(&format!(
            "{src};fxmap lamp glb native;fxmap arc glb ribbon 8 1"
        ));
        let bytes = scene.export_glb(&[]).unwrap();
        if !frame.is_empty() {
            fixture("oriented.glb", &bytes);
        }
        let doc = Glb::read(&bytes);
        let nodes = doc.doc["nodes"].as_array().unwrap();
        let node = |name: &str| nodes.iter().find(|n| n["name"] == name).unwrap();
        let mut point = p(&node("fx:lamp")["translation"]);
        for id in ["Grip", "Root"] {
            let parent = node(id);
            if let Some(rotation) = parent["rotation"].as_array() {
                let q = Quat::from_array(std::array::from_fn(|i| {
                    rotation[i].as_f64().unwrap() as f32
                }));
                point = q * point;
            }
            point += p(&parent["translation"]);
        }
        near(point, Vec3::new(0., 2., 0.));
    }
}

#[test]
fn motion_delivery_preserves_the_projection_of_a_stationary_landmark() {
    let dir = Temp::new();
    let s = scene(
        "mat green 00FF10; box mark .55 .4 .55 :green @-1,0,.4;
        box actor .2 .2 .2; joint Root - 0 0 0; joint Grip Root 0 0 0; bind actor Grip;
        clip swing 1 once;track swing Grip 0,0,0,0 1,0,95,0;
        beam arc 0 0 0 0 0 3 .1 FF0044;fxbind arc bone Grip;fxpulse arc 101 3 .08",
    );
    let path = dir.0.join("frames");
    joltcad::delivery::frames(&s, "swing", &path, &["8", "160", "120", "0", "0"]).unwrap();
    let mut centers = Vec::new();
    let mut changed = false;
    let mut last = None;
    for i in 0..8 {
        let bytes = std::fs::read(path.join(format!("{i:04}.png"))).unwrap();
        let mut decoder = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
        let mut pixels = vec![0; decoder.output_buffer_size()];
        decoder.next_frame(&mut pixels).unwrap();
        let marker = pixels
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| p[1] > p[0].saturating_add(55) && p[1] > p[2].saturating_add(55))
            .map(|(i, _)| Vec3::new((i % 160) as f32, (i / 160) as f32, 0.))
            .collect::<Vec<_>>();
        assert!(marker.len() >= 24, "missing green marker, frame {i}");
        centers.push(marker.iter().copied().sum::<Vec3>() / marker.len() as f32);
        if let Some(previous) = last {
            changed |= previous != bytes;
        }
        last = Some(bytes);
    }
    assert!(changed);
    assert!(
        centers.iter().all(|p| p.distance(centers[0]) < 1.),
        "projected marker moves {centers:?}"
    );
}

#[test]
fn angular_rune_retains_contrast_in_both_exposure_plates() {
    let s = scene(
        "mat stone 344050;box tablet 2.5 .2 2.3 :stone;
        beam runeStem -.32 -.13 -.8 -.32 -.13 .8 .084 80BFFF;
        beam runeCrown -.32 -.13 .8 .44 -.13 .37 .084 80BFFF;
        beam runeArm .44 -.13 .37 -.32 -.13 0 .084 80BFFF;
        beam runeFoot -.32 -.13 0 .44 -.13 -.8 .084 80BFFF;
        fxglow rune* 2.7 .06 1.3 8 .65 1 1.2",
    );
    let plates = sample(&s, "fxexposure rune* 0 0 0 0");
    fixture("rune.json", &serde_json::to_vec_pretty(&plates).unwrap());
    for (light, env) in [("bright", "14 2 808292"), ("dark", "0 2 0C0E19")] {
        for state in ["on", "off"] {
            let data = &plates[light][format!("bloom_{state}")];
            assert!(data["core_px"].as_u64().unwrap() > 300, "{plates}");
            assert!(data["clipped_area"].as_f64().unwrap() < 0.01, "{plates}");
            assert!(data["contrast"].as_f64().unwrap() > 1.25, "{plates}");
            if std::env::var_os("JOLTCAD_LIGHTING_FIXTURE").is_some() {
                let scene = edit(&s, &format!("lighting studio {env};fxlens 0 {state}"));
                fixture(
                    &format!("rune-{light}-{state}.png"),
                    &view::render_scene(&scene, 0., 256, 192, 0., 0.).unwrap(),
                );
            }
        }
    }
}

#[test]
fn mapped_attachments_reopen_and_undo_as_one_normal_authoring_revision() {
    use joltcad::session::{Request, Session};
    let dir = Temp::new();
    let file = dir.0.join("storm.forge");
    let mut project = Session::open(&file).unwrap();
    let apply = |p: &mut Session, code: &str| {
        let rev = p.revision().to_owned();
        p.apply(Request {
            code,
            revision: Some(&rev),
            ..Request::default()
        })
    };
    assert!(apply(&mut project, SWORD).unwrap().saved);
    let raw = project.scene().export_glb(&[]).unwrap();
    let code = "fxmap arc glb ribbon 8 1;fxmap lamp glb native;fxmap sparks studio omit;fxglow lamp 3 .5 2 6 .62 1 .8;fxlens -1";
    assert!(apply(&mut project, code).unwrap().saved);
    {
        let _scope = joltcad::operation::begin(
            std::time::Instant::now(),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
            None,
            None,
            None,
        );
        assert!(
            project
                .scene()
                .export_glb(&[])
                .unwrap_err()
                .contains("cancelled")
        );
    }
    let delivered = project.scene().export_glb(&[]).unwrap();
    let path = query(project.scene(), "fxpath arc .25");
    let check = query(project.scene(), "glb_check");
    let saved = std::fs::read(&file).unwrap();
    assert_ne!(raw, delivered);
    assert!(apply(&mut project, "fxunbind lamp;fxmap lamp glb flipbook").is_err());
    assert_eq!(saved, std::fs::read(&file).unwrap());
    assert!(apply(&mut project, "undo").unwrap().saved);
    assert_eq!(project.scene().export_glb(&[]).unwrap(), raw);
    assert!(apply(&mut project, "redo").unwrap().saved);
    drop(project);
    let reopened = Session::open(&file).unwrap();
    assert_eq!(query(reopened.scene(), "fxpath arc .25"), path);
    assert_eq!(query(reopened.scene(), "glb_check"), check);
    assert_eq!(reopened.scene().export_glb(&[]).unwrap(), delivered);
    let lamp = sample(reopened.scene(), "fxsample lamp .25");
    assert!((lamp["lamp"]["range"].as_f64().unwrap() - 0.8).abs() < 1e-6);
    let glb = Glb::read(&delivered);
    let native = &glb.doc["extensions"]["KHR_lights_punctual"]["lights"][0];
    assert!((native["range"].as_f64().unwrap() - 0.8).abs() < 1e-6);
}

#[test]
fn one_shot_wave_has_no_visible_geometry_outside_its_active_interval() {
    let s =
        scene("box base .1 .1 .1;wave ring 0 0 .1 .5 77EEFF .05 .5 .25;fxmap ring glb ribbon 8 1");
    let bytes = s.export_glb(&[]).unwrap();
    let glb = Glb::read(&bytes);
    for t in [0., 0.125, 0.25, 0.75, 0.875, 1.] {
        assert!(glb.visible(0, "fx:ring:", t).is_empty());
    }
    for t in [0.375, 0.5, 0.625] {
        assert_eq!(glb.visible(0, "fx:ring:", t).len(), 1);
    }
    assert!(edit(&s, "fxmap ring glb still .1").export_glb(&[]).is_err());
    assert!(edit(&s, "fxmap ring glb still .4").export_glb(&[]).is_ok());
}

#[test]
fn a_horizontal_seeded_arc_never_flips_its_fork_axes_during_rotation() {
    let rig = scene(&SWORD.replace("0 0 .7 .06", ".7 0 0 .06"));
    let local = edit(&rig, "fxunbind arc");
    for i in 0..48 {
        let t = i as f32 / 48.;
        let cmd = format!("fxpath arc {t}");
        let a = sample(&rig, &cmd);
        let b = sample(&local, &cmd);
        let q = Quat::from_rotation_y(t * std::f32::consts::FRAC_PI_2);
        let origin = q * (Vec3::Z * 2.) + Vec3::X * t;
        for (branch, row) in b["branches"].as_array().unwrap().iter().enumerate() {
            for (k, knot) in row.as_array().unwrap().iter().enumerate() {
                let world = p(&a["branches"][branch][k]["point"]);
                let expected = origin + q * p(&knot["point"]);
                assert!(
                    world.distance(expected) < 5e-5,
                    "frame {i} branch {branch} knot {k}: {world:?} vs {expected:?}"
                );
            }
        }
    }
}

#[test]
fn smooth_surface_ribbons_sample_the_selected_clip_and_explain_single_clip_limits() {
    let s = scene(
        "box cloth 2 .1 3;beam flash 0 0 0 .4 0 .2 .06 AAEEFF;
        fxbind flash surface cloth 2 .2 .3;fxpulse flash 9;
        joint Root - 0 0 0;joint A Root 0 0 -1;joint B Root 0 0 1;skin cloth .5 A B;
        clip flap 1 once;track flap B 0,0,0,0 1,36,0,0,0,.5,0;
        clip rest 1 once;key rest B 0 0 0 0;fxmap flash glb ribbon 4 1",
    );
    assert!(s.export_glb(&[]).is_err());
    assert!(query(&s, "glb_check").contains("single-clip-only"));
    assert!(query(&s, "fxreport studio").contains("loss=skinned-anchor"));
    let bytes = s.export_glb(&["flap"]).unwrap();
    let glb = Glb::read(&bytes);
    for i in 0..4 {
        let t = i as f32 / 4.;
        let shown = glb.visible(0, "fx:flash:", t);
        assert_eq!(shown.len(), 1);
        let points = glb.floats(&glb.primitive(shown[0])["attributes"]["POSITION"]);
        let start = Vec3::from_slice(&points[0..3]).lerp(Vec3::from_slice(&points[3..6]), 0.5);
        let expected = p(&sample(&s, &format!("fxsample flash {t} flap"))["flash"]["position"]);
        near(start, Vec3::new(expected.x, expected.z, -expected.y));
    }
}

#[test]
fn rigs_repeat_flipbooks_and_hold_short_nonlooping_samples_per_selected_clip() {
    let dir = Temp::new();
    dir.sheet();
    let code = format!(
        "{SWORD};box wall 1 1 1;panel sign wall front two.png 1 2 1 2;
        clip slow 2 once;track slow Grip 0,0,0,0 2,0,80,0;pack choices slow slash;
        fxmap sign glb flipbook;fxmap arc glb ribbon 4 1"
    );
    let s = Scene::default().batch(&code, &dir.0).unwrap().0.unwrap();
    let bytes = s.export_glb(&["@choices"]).unwrap();
    let file = Glb::read(&bytes);
    assert_eq!(file.doc["animations"][0]["name"], "slow");
    assert_eq!(file.doc["animations"][1]["name"], "slash");
    assert_eq!(
        file.visible(0, "fx:sign:", 0.),
        file.visible(0, "fx:sign:", 1.)
    );
    assert_eq!(
        file.visible(0, "fx:sign:", 0.5),
        file.visible(0, "fx:sign:", 1.5)
    );
    assert_eq!(
        file.visible(0, "fx:arc:", 0.75),
        file.visible(0, "fx:arc:", 1.9)
    );
    assert_eq!(
        file.visible(0, "fx:arc:", 0.75),
        file.visible(1, "fx:arc:", 0.75)
    );
    assert!(
        query(&s, "glb_check target=studio")
            .contains("playback=needs-asset loss=asset-id try=asset two.png IMAGE_ID")
    );
    let timed = query(&s, "glb_check panels=off");
    assert!(timed.contains("omitted.panels=1 sign") && timed.contains("loss=panels-off"));
}

#[test]
fn changed_socket_mesh_and_repeating_clock_do_not_reuse_stale_data() {
    let s = scene(
        "box host .3 .2 2;socket host tip point .5 .5 1;
        beam arc 0 0 0 .5 0 0 .03 FFEE00;fxbind arc socket host tip;
        fxpulse arc 4294967295 6 .05 .2 .25 .5 2;fxglow arc 2 .2 1",
    );
    let changed = edit(&s, "reshape host box .3 .2 4");
    for (doc, z) in [(&s, 1.), (&changed, 2.), (&s, 1.)] {
        near(
            p(&sample(doc, "fxsample arc")["arc"]["position"]),
            Vec3::Z * z,
        );
    }
    let start = sample(&s, "fxpath arc 0");
    let end = sample(&s, "fxpath arc .5");
    assert_eq!(start["branches"], end["branches"]);
    let tip = sample(&s, "fxsample arc .5");
    near(
        p(&tip["arc"]["spill_position"]),
        p(&end["branches"][0][8]["point"]),
    );
    let mut code = String::new();
    for i in 0..16 {
        code.push_str(&format!("light l{i} 0 0 0 FFFFFF 1;"));
    }
    assert!(s.batch(&code, Path::new(".")).is_err());
    let all = edit(&s, &format!("fxglow arc 2 0 1;{code}"));
    assert!(all.batch("fxglow arc 2 .01 1", Path::new(".")).is_err());
    let delayed = scene("box base .1 .1 .1;wave late 0 0 0 .4 AABBCC .02 .4 4");
    let recommendation = query(&delayed, "glb_check");
    let recipe = recommendation
        .lines()
        .find_map(|l| l.split_once(" try=").map(|(_, r)| r))
        .unwrap();
    assert!(recipe.contains("glb still"));
    assert!(edit(&delayed, recipe).export_glb(&[]).is_ok());
    assert!(
        query(&edit(&delayed, "fxmap late glb sequence 4 1"), "glb_check")
            .contains("blocked=late has no visible samples")
    );
}
