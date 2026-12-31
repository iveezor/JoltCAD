use joltcad::Scene;
use joltcad::session::{Request, Session};
use std::collections::BTreeSet;
use std::path::PathBuf;

const CRATE: &str = "mat wood 9A6B3F;mat iron 50545A 1 .4;mat lamp FFE0A0;emission lamp FFC060 2;box crate 1 1 1 @0,0,.5 :wood;box band 1.04 1.04 .1 @0,0,.5 :iron;sphere bulb .15 24 16 @0,0,1.1 :lamp";
const GATE: &str = "mat stone 8A8A84;box left 1 1 3 @-1.5,0,1.5 :stone;box right 1 1 3 @1.5,0,1.5 :stone;box top 4 1 1 @0,0,3.5 :stone";
const FOX: &str = "sphere body .3 24 16 @0,0,.55;scale body .8 1.35 .85;sphere head .22 24 16 @0,-.42,.9;cone earl .08 .02 .2 16 @-.12,-.4,1.12;cone earr .08 .02 .2 16 @.12,-.4,1.12;sphere muzzle .12 16 12 @0,-.56,.84;cylinder l1 .07 .4 16 @-.14,-.24,.2;cylinder l2 .07 .4 16 @.14,-.24,.2;cylinder l3 .07 .4 16 @-.14,.24,.2;cylinder l4 .07 .4 16 @.14,.24,.2;tube tail .05 12 0,.38,.6 0,.55,.75 0,.62,.95";

struct Out(PathBuf);
impl Out {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("joltcad-ship-{}-{name}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn files(&self) -> BTreeSet<String> {
        std::fs::read_dir(self.0.join("Crate"))
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect()
    }
    fn json(&self, file: &str) -> serde_json::Value {
        let b = std::fs::read(self.0.join("Crate").join(file)).unwrap();
        let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
        serde_json::from_slice(&b[20..20 + n]).unwrap()
    }
    fn nodes(&self, file: &str) -> Vec<String> {
        let j = self.json(file);
        let named = |n: &serde_json::Value| n["mesh"].is_u64().then(|| n["name"].to_string());
        let mut list: Vec<_> = j["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(named)
            .collect();
        list.iter_mut()
            .for_each(|s| *s = s.trim_matches('"').to_owned());
        list.sort();
        list
    }
    fn import(&self, file: &str) -> (Scene, String) {
        let (s, _, text) = Scene::default()
            .batch(
                &format!("import m {file} place=keep join=off"),
                &self.0.join("Crate"),
            )
            .unwrap();
        (s.unwrap(), text)
    }
}
impl Drop for Out {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// Through a document, as an AI client does it.
fn ship(s: &str, out: &Out, options: &str) -> Result<String, String> {
    let file = out.0.join("scene.forge");
    let blank = !file.exists();
    let mut doc = Session::open(&file)?;
    if blank {
        ask(&mut doc, s)?;
    }
    ask(&mut doc, &format!("ship Crate {options}"))
}
fn ask(doc: &mut Session, code: &str) -> Result<String, String> {
    let request = Request {
        code,
        ..Default::default()
    };
    doc.apply(request).map(|r| r.text)
}
fn bounds(s: &Scene) -> [glam::Vec3; 2] {
    let all = s.selected("*").unwrap();
    let points = all.iter().flat_map(|(_, d)| {
        d.mesh
            .positions
            .iter()
            .map(|p| d.matrix.transform_point3((*p).into()))
    });
    points.fold([glam::Vec3::MAX, glam::Vec3::MIN], |a, p| {
        [a[0].min(p), a[1].max(p)]
    })
}

#[test]
fn plain_colors_become_one_mesh_one_material_and_tiny_pictures() {
    let (s, out) = (CRATE, Out::new("any"));
    let text = ship(s, &out, "").unwrap();
    assert!(
        text.contains("3 parts with 3 materials became 1 meshes with 1 materials"),
        "{text}"
    );
    let files = out.files();
    for f in [
        "Crate.glb",
        "Crate.fbx",
        "Crate_LOD1.glb",
        "Crate_collision.glb",
        "Crate_color.png",
        "Crate_glow.png",
        "Crate_metallic.png",
        "Crate_roughness.png",
        "README.txt",
    ] {
        assert!(files.contains(f), "{f} in {files:?}");
    }
    let j = out.json("Crate.glb");
    assert_eq!(j["materials"].as_array().unwrap().len(), 1);
    assert_eq!(j["materials"][0]["name"], "Crate");
    assert!(j["materials"][0]["emissiveTexture"].is_object());
    let notes = std::fs::read_to_string(out.0.join("Crate/README.txt")).unwrap();
    assert!(
        files
            .iter()
            .filter(|f| *f != "README.txt")
            .all(|f| notes.contains(f)),
        "{notes}"
    );
    // Never over an existing folder.
    assert!(ship(s, &out, "").is_err());
}

#[test]
fn each_engine_gets_its_own_names() {
    let s = CRATE;
    let out = Out::new("unity");
    ship(s, &out, "engine=unity format=both name=Box").unwrap();
    assert_eq!(out.nodes("Box.glb"), ["Box_LOD0", "Box_LOD1", "Box_LOD2"]);
    assert!(out.files().contains("Box_metallic_smoothness.png"));
    assert!(!out.files().contains("Box_LOD1.fbx"));
    // An FBX names no picture that is not there.
    let fbx = std::fs::read(out.0.join("Crate/Box.fbx")).unwrap();
    let names = |what: &str| fbx.windows(what.len()).any(|w| w == what.as_bytes());
    assert!(names("Box_color.png") && !names("Box_roughness.png"));

    let out = Out::new("unreal");
    ship(s, &out, "engine=unreal format=both name=Box").unwrap();
    let nodes = out.nodes("Box.glb");
    assert!(nodes.contains(&"UCX_Box_01".to_owned()), "{nodes:?}");
    assert!(
        out.files()
            .is_superset(&["Box_LOD1.fbx", "Box_orm.png"].map(String::from).into())
    );

    let out = Out::new("godot");
    ship(s, &out, "engine=godot name=Box").unwrap();
    let nodes = out.nodes("Box.glb");
    assert!(nodes.contains(&"Box_1-convcolonly".to_owned()), "{nodes:?}");
    assert_eq!(
        out.files(),
        ["Box.glb", "README.txt"].map(String::from).into()
    );

    let out = Out::new("roblox");
    ship(s, &out, "engine=roblox").unwrap();
    assert_eq!(
        out.files(),
        ["Crate.glb", "README.txt"].map(String::from).into()
    );
}

#[test]
fn collision_follows_the_gate_and_leaves_it_open() {
    let (s, out) = (GATE, Out::new("gate"));
    let text = ship(s, &out, "format=glb").unwrap();
    assert!(text.contains("3 convex shapes"), "{text}");
    let (c, _) = out.import("Crate_collision.glb");
    let [lo, hi] = bounds(&c);
    assert!(lo.distance(glam::vec3(-2., -0.5, 0.)) < 0.01, "{lo}");
    assert!(hi.distance(glam::vec3(2., 0.5, 4.)) < 0.01, "{hi}");
    // Nothing between the posts below the top.
    let crosses = c.selected("*").unwrap().iter().any(|(_, d)| {
        let xs = d.mesh.indices.as_chunks::<3>().0.iter().map(|t| {
            let p = [t[0], t[1], t[2]].map(|i| {
                d.matrix
                    .transform_point3(d.mesh.positions[i as usize].into())
            });
            let x = p.map(|p| p.x);
            let z = p.map(|p| p.z).into_iter().fold(f32::MAX, f32::min);
            (
                x.into_iter().fold(f32::MAX, f32::min),
                x.into_iter().fold(f32::MIN, f32::max),
                z,
            )
        });
        xs.into_iter()
            .any(|(a, b, z)| a < -0.9 && b > 0.9 && z < 2.9)
    });
    assert!(!crosses);
    let out = Out::new("gatebox");
    assert!(
        ship(s, &out, "collision=box")
            .unwrap()
            .contains("1 convex shapes")
    );
}

#[test]
fn a_rigged_fox_keeps_skeleton_and_clips_on_every_level() {
    let s = &format!("{FOX};autorig *;moves Walk,Idle");
    let out = Out::new("fox");
    let text = ship(s, &out, "lods=1,.4").unwrap();
    assert!(text.contains("became 1 meshes"), "{text}");
    assert!(text.contains("skeleton with 2 clips"), "{text}");
    let faces = |j: &serde_json::Value| {
        let k = j["meshes"][0]["primitives"][0]["indices"].as_u64().unwrap() as usize;
        j["accessors"][k]["count"].as_u64().unwrap() / 3
    };
    let (near, far) = (out.json("Crate.glb"), out.json("Crate_LOD1.glb"));
    assert!(
        faces(&far) * 2 < faces(&near),
        "{} {}",
        faces(&far),
        faces(&near)
    );
    for j in [&near, &far] {
        assert_eq!(j["skins"].as_array().unwrap().len(), 1);
        assert_eq!(j["animations"].as_array().unwrap().len(), 2);
    }
    assert!(!out.files().contains("Crate_collision.glb"));
}

#[test]
fn fbx_and_glb_hold_the_same_model() {
    let (s, out) = (GATE, Out::new("same"));
    ship(s, &out, "lods=1 collision=none").unwrap();
    let ([a, b], [c, d]) = (
        bounds(&out.import("Crate.glb").0),
        bounds(&out.import("Crate.fbx").0),
    );
    assert!(
        a.distance(c) < 1e-3 && b.distance(d) < 1e-3,
        "{a} {b} {c} {d}"
    );
}

#[test]
fn the_pivot_and_the_limit_are_kept() {
    let s = "sphere far .5 96 64 @20,5,3";
    let out = Out::new("pivot");
    assert!(ship(s, &out, "").unwrap().contains("pivot=base"));
    let out = Out::new("pivot2");
    let text = ship(s, &out, "pivot=base limit=2000 format=glb").unwrap();
    assert!(text.contains("reduced to limit=2000"), "{text}");
    let [lo, hi] = bounds(&out.import("Crate.glb").0);
    assert!(
        lo.z.abs() < 0.01 && (lo + hi).truncate().length() < 0.02,
        "{lo} {hi}"
    );
    let out = Out::new("wrong");
    for bad in [
        "engine=source",
        "lods=9",
        "lods=.5,1",
        "atlas=300",
        "name=../x",
        "colour=1",
    ] {
        assert!(ship(s, &out, bad).is_err(), "{bad}");
    }
    assert!(!out.0.join("Crate").exists());
}

#[test]
fn a_tree_stops_players_at_its_trunk() {
    let out = Out::new("tree");
    let file = out.0.join("t.forge");
    let mut s = Session::open(&file).unwrap();
    for code in ["style semi;tree t oak height=6", "ship Crate"] {
        let request = Request {
            code,
            ..Default::default()
        };
        s.apply(request).unwrap();
    }
    assert!(out.files().contains("Crate_color.png"));
    let (s, _) = out.import("Crate_collision.glb");
    let parts = s.selected("*").unwrap();
    assert!((1..=4).contains(&parts.len()), "{}", parts.len());
    // The crown is several times wider than the roots.
    for (id, d) in parts {
        for p in &d.mesh.positions {
            let p = d.matrix.transform_point3((*p).into());
            assert!(p.truncate().length() < 1.3, "{id} {p}");
        }
    }
}

/// What the model file of a map says, as the builder in Studio reads it.
fn plan(out: &Out, name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(out.0.join("Crate").join(format!("{name}.rbxmx"))).unwrap();
    let data: String = text
        .split("<string name=\"Value\">")
        .skip(1)
        .map(|t| t.split("</string>").next().unwrap())
        .collect();
    serde_json::from_str(&data).unwrap()
}
const TOWN: &str = "style realistic;terrain land hills size=70 height=3 path=-30,-8/30,-8:4 pond=8,18,6;building hut cottage;tree oak oak height=6 tris=1500;rock stone boulder size=1.2;scatter hut.* homes on=land count=4 along=-30,-8/30,-8:4 gap=3;scatter oak trees on=land count=14 gap=2;scatter stone stones on=land count=12;box bench 1.6 .5 .45 @0,-3.6,2";

#[test]
fn a_map_stores_everything_once_and_places_it() {
    let out = Out::new("map");
    let text = ship(TOWN, &out, "engine=roblox name=Oakham").unwrap();
    let files: Vec<String> = out.files().into_iter().collect();
    assert_eq!(
        files,
        ["Oakham.glb", "Oakham.rbxmx", "README.txt"],
        "{text}"
    );
    let data = plan(&out, "Oakham");
    let kits = data["kits"].as_array().unwrap();
    let kit = |n: &str| {
        kits.iter()
            .find(|k| k["n"] == n)
            .unwrap_or_else(|| panic!("{n} in {text}"))
    };
    for (name, count) in [("hut", 4), ("oak", 14), ("stone", 12), ("bench", 1)] {
        assert_eq!(kit(name)["at"].as_array().unwrap().len(), count, "{name}");
    }
    // Every mesh in the plan is in the file, under the limit, and no other.
    let mut told: Vec<String> = data["ground"]
        .as_array()
        .unwrap()
        .iter()
        .chain(kits.iter().flat_map(|k| k["p"].as_array().unwrap()))
        .map(|p| p["n"].as_str().unwrap().to_owned())
        .collect();
    told.sort();
    assert_eq!(told, out.nodes("Oakham.glb"));
    let j = out.json("Oakham.glb");
    for m in j["meshes"].as_array().unwrap() {
        let i = m["primitives"][0]["indices"].as_u64().unwrap() as usize;
        assert!(j["accessors"][i]["count"].as_u64().unwrap() <= 60_000);
    }
    // The door is open to walk through and swings, the wall beside it is not.
    let hut = kit("hut");
    assert!(hut["hinge"].is_array() && hut["p"].as_array().unwrap().iter().any(|p| p["door"] == 1));
    let list = |v: &serde_json::Value| -> Vec<f32> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap() as f32)
            .collect()
    };
    let blocks: Vec<Vec<f32>> = hut["b"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| list(&b[1]))
        .collect();
    let solid = |p: [f32; 3]| {
        blocks
            .iter()
            .filter(|b| b.len() == 6)
            .any(|b| (0..3).all(|k| (p[k] - b[k]).abs() < 0.5 * b[k + 3]))
    };
    let pin = list(&hut["hinge"][0]);
    let (x, y, z) = (pin[0] + 1.9, pin[1] + 3., pin[2]);
    // Front is +Z in Roblox: from the street through the door into the room.
    for step in 0..12 {
        for side in [-1., 0., 1.] {
            let p = [x + side, y, z + 3. - step as f32];
            assert!(!solid(p), "{p:?} is blocked");
        }
    }
    assert!(
        (0..8).any(|k| solid([x - 4., y, z + 1. - k as f32 * 0.3])),
        "no wall beside the door"
    );
    // Trees have a trunk, rocks bump as they are, the ground has a floor.
    assert!(!kit("oak")["b"].as_array().unwrap().is_empty());
    assert!(kit("stone")["p"][0]["k"].is_string());
    assert!(data["floors"][0]["faces"].as_array().unwrap().len() >= 4 * 50);
    assert_eq!(data["edge"].as_array().unwrap().len(), 6);
    assert_eq!(data["water"].as_array().unwrap().len(), 1);
    let spawn = list(&data["spawn"][0]);
    assert!(
        (spawn[2] - 8. / 0.28).abs() < 6.,
        "the spawn is beside the road: {spawn:?}"
    );
}

#[test]
fn a_map_is_asked_for_or_found_out() {
    let out = Out::new("mapoff");
    let text = ship(TOWN, &out, "engine=roblox map=off").unwrap();
    assert!(!out.files().contains("Crate.rbxmx"), "{text}");
    let out = Out::new("mapon");
    ship(CRATE, &out, "engine=roblox map=on").unwrap();
    let data = plan(&out, "Crate");
    assert!(data["edge"].is_null() && data["spawn"].is_null());
    assert!(ship(CRATE, &Out::new("mapunity"), "engine=unity map=on").is_err());
    assert!(ship(CRATE, &Out::new("mapspawn"), "engine=roblox spawn=0,0").is_err());
    let out = Out::new("mapstart");
    let text = ship(TOWN, &out, "engine=roblox spawn=20,-20").unwrap();
    assert!(text.contains("Spawn at 20.0,-20.0"), "{text}");
    assert!(ship(TOWN, &Out::new("mapfar"), "engine=roblox spawn=90,0").is_err());
}
