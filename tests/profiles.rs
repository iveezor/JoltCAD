//! Standalone export profiles exercised through the public session boundary.
use joltcad::operation;
use joltcad::session::{Request, Session};
const MAX_TRIS: usize = 2_000_000;
const MAX_OBJECTS: usize = 32_768;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Project {
    dir: PathBuf,
    session: Session,
}
impl Project {
    fn new(code: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "jolt-profiles-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let session = Session::open(&dir.join("Source.forge")).unwrap();
        let mut p = Self { dir, session };
        p.run(code).unwrap();
        p
    }
    fn run(&mut self, code: &str) -> Result<String, String> {
        self.session
            .apply(Request {
                code,
                ..Request::default()
            })
            .map(|r| r.text)
    }
    fn bytes(&self, file: &str) -> Vec<u8> {
        fs::read(self.dir.join(file)).unwrap()
    }
    fn json(&self, file: &str) -> Value {
        serde_json::from_slice(&self.bytes(file)).unwrap()
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).unwrap();
    }
}
#[test]
fn delivery_is_read_only_and_atomic() {
    let mut p = Project::new("box hub 1 1 1");
    let original = p.bytes("Source.forge");
    p.run("deliver View edit").unwrap();
    assert!(p.bytes("View/Model.glb").starts_with(b"glTF"));
    let report = p.json("View/manifest.json");
    assert_eq!(report["profile"], "edit");
    assert_eq!(p.json("View/ranges.json")["hub"]["triangles"], 12);
    assert!(p.run("deliver View playback").is_err());
    assert_eq!(p.json("View/manifest.json"), report);
    assert_eq!(p.bytes("Source.forge"), original);
}

// Exercise accessor layouts that the native exporter does not emit yet (e.g.
// morph deltas) without adding an arbitrary-file import path to the product.
#[path = "../src/profiles.rs"]
mod profiles;

struct File<'a> {
    doc: Value,
    bin: &'a [u8],
}
fn num(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}
impl<'a> File<'a> {
    fn read(bytes: &'a [u8]) -> Self {
        assert_eq!(&bytes[..4], b"glTF");
        let word = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(word(4), 2);
        assert_eq!(word(8), bytes.len());
        assert_eq!(&bytes[16..20], b"JSON");
        let end = word(12) + 20;
        assert_eq!(&bytes[end + 4..end + 8], b"BIN\0");
        assert_eq!(word(end) + end + 8, bytes.len());
        let doc: Value = serde_json::from_slice(&bytes[20..end]).unwrap();
        let bin = &bytes[end + 8..];
        let length = num(&doc["buffers"][0]["byteLength"]);
        assert_eq!(length.next_multiple_of(4), bin.len());
        assert!(bin[length..].iter().all(|&b| b == 0));
        for view in doc["bufferViews"].as_array().unwrap() {
            let begin = num(&view["byteOffset"]);
            assert_eq!(begin % 4, 0);
            let b = &doc["buffers"][num(&view["buffer"])];
            assert!(begin + num(&view["byteLength"]) <= num(&b["byteLength"]));
        }
        Self { doc, bin }
    }
    fn view(&self, id: &Value) -> &[u8] {
        let view = &self.doc["bufferViews"][num(id)];
        let start = num(&view["byteOffset"]);
        assert_eq!(view["buffer"], 0);
        &self.bin[start..start + num(&view["byteLength"])]
    }
    fn attr(&self, id: &Value) -> Vec<&[u8]> {
        let a = &self.doc["accessors"][num(id)];
        let bytes = self.view(&a["bufferView"]);
        let width = match num(&a["componentType"]) {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => panic!(),
        } * match a["type"].as_str().unwrap() {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            _ => panic!(),
        };
        let v = &self.doc["bufferViews"][num(&a["bufferView"])];
        let stride = v.get("byteStride").map_or(width, num);
        let start = a.get("byteOffset").map_or(0, num);
        (0..num(&a["count"]))
            .map(|i| &bytes[start + i * stride..start + i * stride + width])
            .collect()
    }
    fn indices(&self, p: &Value) -> Vec<usize> {
        self.attr(&p["indices"])
            .iter()
            .map(|b| match b.len() {
                2 => usize::from(u16::from_le_bytes((*b).try_into().unwrap())),
                4 => u32::from_le_bytes((*b).try_into().unwrap()) as usize,
                _ => panic!(),
            })
            .collect()
    }
    fn node(&self, id: &Value) -> &Value {
        &self.doc["nodes"][num(id)]
    }
    fn joint_names(&self, skin: &Value) -> Vec<&str> {
        skin["joints"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| self.node(i)["name"].as_str().unwrap())
            .collect()
    }
}

fn compare(original: &[u8], emitted: &[u8], map: &Value) {
    let a = File::read(original);
    let b = File::read(emitted);
    for key in ["materials", "textures", "samplers", "extras"] {
        assert_eq!(a.doc[key], b.doc[key]);
    }
    if let Some(images) = a.doc["images"].as_array() {
        assert_eq!(images.len(), b.doc["images"].as_array().unwrap().len());
        for (i, img) in images.iter().enumerate() {
            assert_eq!(
                a.view(&img["bufferView"]),
                b.view(&b.doc["images"][i]["bufferView"])
            );
        }
    }
    if let Some(skins) = a.doc["skins"].as_array() {
        assert_eq!(skins.len(), b.doc["skins"].as_array().unwrap().len());
        for (i, s) in skins.iter().enumerate() {
            let t = &b.doc["skins"][i];
            assert_eq!(a.joint_names(s), b.joint_names(t));
            assert_eq!(
                a.node(&s["skeleton"])["name"],
                b.node(&t["skeleton"])["name"]
            );
            assert_eq!(
                a.attr(&s["inverseBindMatrices"]),
                b.attr(&t["inverseBindMatrices"])
            );
            for (old, new) in s["joints"]
                .as_array()
                .unwrap()
                .iter()
                .zip(t["joints"].as_array().unwrap())
            {
                let old = a.node(old);
                let new = b.node(new);
                for key in ["name", "translation", "rotation", "scale", "matrix"] {
                    assert_eq!(old[key], new[key]);
                }
                let children = |f: &File<'_>, n: &Value| -> Vec<Value> {
                    n["children"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|i| f.node(i)["name"].clone())
                        .collect()
                };
                assert_eq!(children(&a, old), children(&b, new));
            }
        }
    }
    for (i, clip) in a.doc["animations"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let new = &b.doc["animations"][i];
        for k in ["name", "extras"] {
            assert_eq!(clip[k], new[k]);
        }
        for (j, s) in clip["samplers"].as_array().unwrap().iter().enumerate() {
            let t = &new["samplers"][j];
            for k in ["input", "output"] {
                assert_eq!(a.attr(&s[k]), b.attr(&t[k]));
            }
            assert_eq!(s["interpolation"], t["interpolation"]);
        }
        for (j, c) in clip["channels"].as_array().unwrap().iter().enumerate() {
            let d = &new["channels"][j];
            assert_eq!(c["sampler"], d["sampler"]);
            assert_eq!(c["target"]["path"], d["target"]["path"]);
            assert_eq!(
                a.node(&c["target"]["node"])["name"],
                b.node(&d["target"]["node"])["name"]
            );
        }
    }
    let mut objects = 0;
    let mut lookup = std::collections::HashMap::new();
    let mut new_indices = std::collections::HashMap::new();
    for n in a.doc["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n.get("mesh").is_some())
    {
        objects += 1;
        let id = n["name"].as_str().unwrap();
        let entry = &map[id];
        let target = b.node(&entry["node"]);
        assert_eq!(target["mesh"], entry["mesh_index"]);
        assert_eq!(target["skin"], n["skin"]);
        if entry.get("instance").is_none() {
            for k in ["matrix", "translation", "scale", "rotation"] {
                assert_eq!(n[k], target[k]);
            }
        }
        for (prim, old) in a.doc["meshes"][num(&n["mesh"])]["primitives"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            let span = entry.get("primitives").map_or(entry, |p| &p[prim]);
            let p = &b.doc["meshes"][num(&target["mesh"])]["primitives"][num(&span["primitive"])];
            assert_eq!(old["material"], p["material"]);
            let oi = a.indices(old);
            let ni = new_indices
                .entry(num(&p["indices"]))
                .or_insert_with(|| b.indices(p));
            let start = num(&span["first_tri"]) * 3;
            assert_eq!(num(&span["triangles"]) * 3, oi.len());
            let mut order: Vec<_> = (0..oi.len() / 3).collect();
            if let Some(perm) = span["source_triangles"].as_array() {
                order = perm.iter().map(num).collect();
                let mut sorted = order.clone();
                sorted.sort_unstable();
                assert!(sorted.into_iter().eq(0..oi.len() / 3));
            }
            let ni = &ni[start..start + oi.len()];
            let mut fields = vec![(&old["attributes"], &p["attributes"])];
            if let Some(targets) = old["targets"].as_array() {
                for (k, t) in targets.iter().enumerate() {
                    fields.push((t, &p["targets"][k]));
                }
            }
            for (source, dest) in fields {
                assert_eq!(
                    source.as_object().unwrap().len(),
                    dest.as_object().unwrap().len()
                );
                for (key, index) in source.as_object().unwrap() {
                    let old = a.attr(index);
                    let new = lookup
                        .entry(num(&dest[key]))
                        .or_insert_with(|| b.attr(&dest[key]));
                    for (i, &v) in ni.iter().enumerate() {
                        assert_eq!(
                            old[oi[order[i / 3] * 3 + i % 3]],
                            new[v],
                            "{id} {key}, corner {i}"
                        );
                    }
                }
            }
        }
    }
    assert_eq!(objects, map.as_object().unwrap().len());
}

#[test]
fn rigid_joint_batches_preserve_independent_motion_and_smooth_pieces() {
    let mut p=Project::new("joint Root - 0 0 0;joint Chassis Root 0 0 .1;joint Mount Chassis 1 0 .4;joint Spin Mount 1 0 .4;joint Other Chassis -1 0 .4;
      box Hub 1 1 1 @1,0,.4; cylinder Rotor .4 .1 16 @1,0,.4;box Caliper .2 .2 .2 @1,0,.6;box Pad .2 .2 .1 @1,0,.7;
      box Hood 2 2 .2;box Floor 2 2 .1;box Wheel .1 .1 .1 @-1,0,.4;box FlexA .2 .1 .1;box FlexB .1 .1 .1;
      bind Hub Spin;bind Rotor Spin;bind Caliper Mount;bind Pad Mount;bind Hood Chassis;bind Floor Chassis;bind Wheel Other;
      skin Flex* 1 Chassis Mount;clip Stand 1 once;track Stand Spin 0,0,0,0 1,90,0,0;clip Steer 1 once;track Steer Mount 0,0,0,0 1,0,0,20;pack Drive Stand Steer");
    let native = p.session.scene().export_glb(&["@Drive"]).unwrap();
    p.run("deliver Motion joint @Drive").unwrap();
    let ranges = p.json("Motion/ranges.json");
    let manifest = p.json("Motion/manifest.json");
    assert_eq!(manifest["joints"], 5);
    assert_eq!(manifest["groups"], 6);
    assert_eq!(manifest["skinned_nodes"], 9);
    assert_eq!(manifest["rigid_nodes"], 7);
    let cost = p
        .run("export_cost joint @Drive by=object filter=Flex*")
        .unwrap();
    assert_eq!(cost.matches("skinned=1 rigid=0").count(), 2);
    assert_eq!(ranges["Hub"]["node"], ranges["Rotor"]["node"]);
    assert_eq!(ranges["Pad"]["node"], ranges["Caliper"]["node"]);
    assert_ne!(ranges["Hub"]["node"], ranges["Caliper"]["node"]);
    assert_ne!(ranges["Hub"]["node"], ranges["Wheel"]["node"]);
    assert_ne!(ranges["FlexA"]["node"], ranges["FlexB"]["node"]);
    assert_eq!(ranges["Pad"]["joint"], "Mount");
    assert_eq!(ranges["Rotor"]["joint"], "Spin");
    assert_eq!(ranges["Hood"]["joint"], "Chassis");
    assert_eq!(ranges["Wheel"]["joint"], "Other");
    compare(&native, &p.bytes("Motion/Model.glb"), &ranges);
    p.run("deliver Combined playback @Drive").unwrap();
    let ranges = p.json("Combined/ranges.json");
    assert_eq!(p.json("Combined/manifest.json")["groups"], 1);
    compare(&native, &p.bytes("Combined/Model.glb"), &ranges);
    p.run("deliver Solo joint Stand keep=Rotor,Caliper")
        .unwrap();
    let ranges = p.json("Solo/ranges.json");
    assert_ne!(ranges["Hub"]["node"], ranges["Rotor"]["node"]);
    assert_ne!(ranges["Caliper"]["node"], ranges["Pad"]["node"]);
    assert_eq!(ranges["Rotor"]["kept"], "kept");
    compare(
        &p.session.scene().export_glb(&["Stand"]).unwrap(),
        &p.bytes("Solo/Model.glb"),
        &ranges,
    );

    // A single multi-slot host may have rigid slots on different joints.
    // Never label that host with the first slot's joint.
    let file = File::read(&native);
    let mut doc = file.doc;
    let mesh = |name: &str| {
        num(&doc["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == name)
            .unwrap()["mesh"])
    };
    let (hub, pad) = (mesh("Hub"), mesh("Pad"));
    let second = doc["meshes"][pad]["primitives"][0].clone();
    doc["meshes"][hub]["primitives"]
        .as_array_mut()
        .unwrap()
        .push(second);
    let mixed = glb(doc, file.bin.to_vec());
    let built = profile(&mixed, &["joint"]).unwrap();
    let ranges: Value = serde_json::from_slice(&built.ranges).unwrap();
    let manifest: Value = serde_json::from_slice(&built.manifest).unwrap();
    compare(&mixed, &built.glb, &ranges);
    assert_eq!(ranges["Hub"]["primitives"].as_array().unwrap().len(), 2);
    assert!(ranges["Hub"].get("joint").is_none());
    assert_eq!(manifest["rigid_nodes"], 6);
}

#[test]
fn gpu_instances_share_buffers_keep_fallback_and_obey_cells_and_opt_out() {
    let mut p = Project::new(
        "box slat .1 .1 .1 @.1,.1,.1;array slat 6 .2 0 0;scale slat.4 -1 1 1;mat other 005533;copy slat dark :other",
    );
    let native = p.session.scene().export_glb(&[]).unwrap();
    p.run("deliver GPU gpu cell=.5 keep=slat.5").unwrap();
    let ranges = p.json("GPU/ranges.json");
    let bytes = p.bytes("GPU/Model.glb");
    let file = File::read(&bytes);
    assert_eq!(p.bytes("GPU/Fallback.glb"), native);
    compare(&native, &bytes, &ranges);
    assert_eq!(ranges["slat"]["node"], ranges["slat.1"]["node"]);
    assert_ne!(ranges["slat"]["node"], ranges["slat.2"]["node"]);
    assert_eq!(ranges["slat.2"]["node"], ranges["slat.3"]["node"]);
    for id in ["slat.4", "slat.5", "dark"] {
        assert!(ranges[id].get("instance").is_none());
    }
    assert_eq!(ranges["slat.5"]["kept"], "kept");
    let def = &file.doc["meshes"][num(&ranges["slat"]["mesh_index"])]["primitives"][0];
    let dark = &file.doc["meshes"][num(&ranges["dark"]["mesh_index"])]["primitives"][0];
    assert_ne!(def["material"], dark["material"]);
    assert_eq!(def["attributes"], dark["attributes"]);
    assert_eq!(def["indices"], dark["indices"]);
    let n = file.node(&ranges["slat"]["node"]);
    assert!(n.get("matrix").is_none());
    let attrs = &n["extensions"]["EXT_mesh_gpu_instancing"]["attributes"];
    let read = |key: &str, instance: usize| {
        file.attr(&attrs[key])[instance]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| f32::from_le_bytes(b))
            .collect::<Vec<_>>()
    };
    for id in ["slat", "slat.1"] {
        let instance = num(&ranges[id]["instance"]);
        assert_eq!(
            read("_SOURCE_ID", instance),
            [num(&ranges[id]["source_node"]) as f32]
        );
        assert_eq!(read("SCALE", instance), [1., 1., 1.]);
        assert_eq!(read("ROTATION", instance), [0., 0., 0., 1.]);
        assert_eq!(
            read("TRANSLATION", instance),
            [0.1 + instance as f32 * 0.2, 0.1, -0.1]
        );
    }
    let before = p.bytes("GPU/Model.glb");
    p.run("reshape slat.1 box .15 .1 .1").unwrap();
    p.run("deliver Changed gpu cell=.5 keep=slat.5").unwrap();
    let changed = p.json("Changed/ranges.json");
    assert_ne!(
        changed["slat"]["mesh_index"],
        changed["slat.1"]["mesh_index"]
    );
    assert_eq!(before, p.bytes("GPU/Model.glb"));
    assert_ne!(p.bytes("Changed/Fallback.glb"), native);
}

#[test]
fn material_slots_limits_and_replay_are_stable() {
    let mut p = Project::new(
        "mat amber e3af20;mat dark 444444;box a 1 1 1 :amber;box b 1 .5 1 :amber;box c 1 1 .5 :amber;box d 1 .5 .5 :dark;box e 1 1 1 @2,0,0 :amber",
    );
    let native = p.session.scene().export_glb(&[]).unwrap();
    p.run("deliver A playback limit=24").unwrap();
    let map = p.json("A/ranges.json");
    assert_eq!(map["a"]["node"], map["b"]["node"]);
    for (x, y) in [("b", "c"), ("c", "d"), ("c", "e")] {
        assert_ne!(map[x]["node"], map[y]["node"]);
    }
    compare(&native, &p.bytes("A/Model.glb"), &map);
    p.session = Session::open(&p.dir.join("Source.forge")).unwrap();
    p.run("deliver B playback limit=24").unwrap();
    for f in ["Model.glb", "ranges.json", "manifest.json"] {
        assert_eq!(p.bytes(&format!("A/{f}")), p.bytes(&format!("B/{f}")));
    }
    p.run("deliver Edit edit weld=off").unwrap();
    let written = p.bytes("Edit/Model.glb");
    let original = File::read(&native);
    let edited = File::read(&written);
    assert_eq!(edited.doc["nodes"], original.doc["nodes"]);
    for (i, m) in original.doc["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let old = &m["primitives"][0];
        let new = &edited.doc["meshes"][i]["primitives"][0];
        assert_eq!(original.indices(old), edited.indices(new));
        for (name, id) in old["attributes"].as_object().unwrap() {
            assert_eq!(original.attr(id), edited.attr(&new["attributes"][name]));
        }
    }
}

#[test]
fn bad_requests_and_stale_or_trial_output_have_no_side_effects() {
    let mut p = Project::new("box a 1 1 1");
    let before = p.bytes("Source.forge");
    for cmd in [
        "deliver",
        "deliver Bad",
        "deliver ../Bad edit",
        "deliver .Bad edit",
        "deliver Bad.forge edit",
        "deliver Bad fast",
        "deliver Bad playback limit=11",
        "deliver Bad playback cell=NaN",
        "deliver Bad joint cell=-1",
        "deliver Bad gpu panels=inf",
        "deliver Bad joint keep=no_match",
        "deliver Bad edit cache=on weld=off",
        "deliver Bad playback cache=on cache=off",
        "deliver Bad playback clipA clipB",
        "deliver Bad gpu quant=snorm8",
        "deliver Bad edit compression=meshopt",
        "deliver Bad joint textures=dds",
        "deliver Bad gpu textures=ktx2",
        "deliver Bad gpu compression=draco",
        "deliver Bad gpu limit=0",
        "deliver Bad gpu limit=2000001",
        "deliver Bad edit offset=2",
        "trial deliver Bad edit",
        "deliver Bad edit;move a 1 0 0",
        "export_cost gpu filter=Nope*",
        "export_cost gpu offset=2",
        "export_cost playback by=scene",
    ] {
        assert!(p.run(cmd).is_err(), "{cmd}");
    }
    assert!(
        p.session
            .apply(Request {
                code: "deliver Bad edit",
                revision: Some("wrong"),
                ..Default::default()
            })
            .is_err()
    );
    assert_eq!(p.bytes("Source.forge"), before);
    assert!(!p.dir.join("Bad").exists());
    assert!(fs::read_dir(&p.dir).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".forge-bundle-")
    }));
}

#[test]
fn cost_reports_actual_bytes_separately_from_draw_estimates() {
    let mut p = Project::new(
        "mat checker FFFFFF 0 .5 checker;box slat.a 1 1 1 :checker;array slat.a 5 1 0 0;box fixed 2 2 2",
    );
    let before = p.bytes("Source.forge");
    let report = p.run("export_cost gpu").unwrap();
    assert_eq!(before, p.bytes("Source.forge"));
    assert!(report.contains("slat objects=5 triangles=60"), "{report}");
    assert!(report.contains("actual_draws=unmeasured import_ms=unmeasured"));
    assert!(report.contains("estimated_draws edit=6"));
    assert!(report.contains("instances=4") && report.contains("textures=1"));
    p.run("deliver Game gpu").unwrap();
    assert!(report.contains(&format!("model_bytes={}", p.bytes("Game/Model.glb").len())));
    let size: usize = ["Model.glb", "Fallback.glb", "ranges.json", "manifest.json"]
        .iter()
        .map(|f| p.bytes(&format!("Game/{f}")).len())
        .sum();
    assert!(report.contains(&format!("bundle_bytes={size}")));
    let by = p
        .run("export_cost gpu by=object filter=slat.a* offset=1")
        .unwrap();
    assert!(by.contains("rows=2-5 of 5"));
    assert!(!by.contains("fixed objects="));
}

fn glb(mut doc: Value, mut bin: Vec<u8>) -> Vec<u8> {
    use serde_json::json;
    bin.resize(bin.len().next_multiple_of(4), 0);
    doc["buffers"] = json!([{"byteLength":bin.len()}]);
    let mut header = serde_json::to_vec(&doc).unwrap();
    header.resize(header.len().next_multiple_of(4), b' ');
    let mut bytes = b"glTF".to_vec();
    for n in [2, header.len() + bin.len() + 28, header.len()] {
        bytes.extend_from_slice(&(n as u32).to_le_bytes());
    }
    bytes.extend_from_slice(b"JSON");
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    bytes.extend_from_slice(b"BIN\0");
    bytes.extend_from_slice(&bin);
    bytes
}

fn fixture(count: usize) -> (Value, Vec<u8>) {
    use serde_json::json;
    let mut bin = Vec::new();
    for i in 0..count {
        for p in [(i % 2) as f32, (i / 2) as f32, 0.] {
            bin.extend_from_slice(&p.to_le_bytes());
        }
    }
    let size = bin.len();
    for i in 0..count.next_multiple_of(3) {
        bin.extend_from_slice(&((i % count) as u32).to_le_bytes());
    }
    let doc = json!({
        "asset":{"version":"2.0","generator":"JoltCAD"},
        "scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0,"name":"Probe"}],
        "materials":[{"name":"blue","emissiveFactor":[0.1,0.2,0.7],"extensions":{"KHR_materials_emissive_strength":{"emissiveStrength":8}}}],
        "extensionsUsed":["KHR_materials_emissive_strength"],
        "meshes":[{"name":"Probe","primitives":[{"attributes":{"POSITION":0},"material":0,"indices":1}]}],
        "accessors":[{"componentType":5126,"count":count,"type":"VEC3","bufferView":0},
                     {"componentType":5125,"count":count.next_multiple_of(3),"type":"SCALAR","bufferView":1}],
        "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":size,"target":34962},
                       {"buffer":0,"byteOffset":size,"byteLength":bin.len()-size,"target":34963}],
    });
    (doc, bin)
}
fn profile(input: &[u8], args: &[&str]) -> Result<profiles::Delivery, String> {
    let opt = profiles::Options::parse(args, false)?;
    profiles::process(input, &opt)
}

#[test]
fn complete_record_includes_interleaved_masks_morphs_and_signed_zero() {
    use serde_json::json;
    let (mut doc, mut bin) = fixture(15);
    let template = bin[..36].to_vec();
    for i in 1..5 {
        bin[i * 36..(i + 1) * 36].copy_from_slice(&template);
    }
    // Five coincident triangles. The first two match. The third differs by
    // one mask byte, the fourth by a morph and the fifth by signed zero.
    let start = bin.len();
    for i in 0..15 {
        bin.extend_from_slice(&[0, 0, 0, 0, u8::from(i == 6), 0, 0, 0]);
        let x = match i {
            9 => 1.0f32,
            12 => -0.0,
            _ => 0.,
        };
        for n in [x, 0., 0.] {
            bin.extend_from_slice(&n.to_le_bytes());
        }
    }
    doc["bufferViews"].as_array_mut().unwrap().push(
        json!({"buffer":0,"byteOffset":start,"byteLength":300,"byteStride":20,"target":34962}),
    );
    doc["accessors"].as_array_mut().unwrap().extend([
        json!({"componentType":5121,"count":15,"type":"SCALAR","normalized":true,"bufferView":2,"byteOffset":4}),
        json!({"componentType":5126,"count":15,"type":"VEC3","bufferView":2,"byteOffset":8}),
    ]);
    let p = &mut doc["meshes"][0]["primitives"][0];
    p["attributes"]["_MASK"] = json!(2);
    p["targets"] = json!([{"POSITION":3}]);
    doc["meshes"][0]["weights"] = json!([0.5]);
    let input = glb(doc, bin);
    let out = profile(&input, &["edit"]).unwrap();
    let ranges: Value = serde_json::from_slice(&out.ranges).unwrap();
    compare(&input, &out.glb, &ranges);
    assert_eq!(ranges["Probe"]["vertices"], 6);
    let f = File::read(&out.glb);
    assert_eq!(f.doc["meshes"][0]["weights"][0], 0.5);
    let m = &f.doc["meshes"][0]["primitives"][0]["attributes"]["_MASK"];
    assert_eq!(f.doc["accessors"][num(m)]["normalized"], true);
    assert!(
        out.textures.is_empty() && out.report.is_empty() && out.summary.contains("records=15->6")
    );
    let manifest: Value = serde_json::from_slice(&out.manifest).unwrap();
    assert_eq!(manifest["vertex_splits"], 3);
}

#[test]
fn index_width_reserves_restart_after_welding_and_after_merging() {
    for n in [65535, 65536] {
        let (doc, mut data) = fixture(n);
        let input = glb(doc.clone(), data.clone());
        let packed = profile(&input, &["edit"]).unwrap();
        let f = File::read(&packed.glb);
        let idx = &f.doc["meshes"][0]["primitives"][0]["indices"];
        assert_eq!(
            f.doc["accessors"][num(idx)]["componentType"],
            if n == 65535 { 5123 } else { 5125 }
        );
        compare(
            &input,
            &packed.glb,
            &serde_json::from_slice(&packed.ranges).unwrap(),
        );
        if n == 65536 {
            data.copy_within(..12, (n - 1) * 12);
            let input = glb(doc, data);
            let packed = profile(&input, &["edit"]).unwrap();
            let f = File::read(&packed.glb);
            let idx = &f.doc["meshes"][0]["primitives"][0]["indices"];
            assert_eq!(f.doc["accessors"][num(idx)]["componentType"], 5123);
            compare(
                &input,
                &packed.glb,
                &serde_json::from_slice(&packed.ranges).unwrap(),
            );
        }
    }
    let mut p =
        Project::new("sphere a 1 192 100;sphere b 2 192 100;sphere c 3 192 100;sphere d 4 192 100");
    p.run("deliver Large playback").unwrap();
    let bytes = p.bytes("Large/Model.glb");
    let f = File::read(&bytes);
    assert_eq!(f.doc["meshes"].as_array().unwrap().len(), 1);
    let idx = &f.doc["meshes"][0]["primitives"][0]["indices"];
    assert_eq!(f.doc["accessors"][num(idx)]["componentType"], 5125);
    compare(
        &p.session.scene().export_glb(&[]).unwrap(),
        &bytes,
        &p.json("Large/ranges.json"),
    );
}

#[test]
fn unsupported_and_malformed_glbs_fail_closed() {
    use serde_json::json;
    let (doc, bin) = fixture(3);
    for n in [0, 4, 19, 28, 33] {
        assert!(profile(&vec![0; n], &["edit"]).is_err());
    }
    for (path, value) in [
        ("/accessors/0/count", json!(u64::MAX)),
        ("/accessors/1/bufferView", json!(18)),
        ("/bufferViews/0/byteLength", json!(4)),
        ("/meshes/0/primitives/0/material", json!(-1)),
        ("/meshes/0/primitives/0/indices", json!(7)),
        ("/nodes/0/mesh", json!(6)),
    ] {
        let mut d = doc.clone();
        *d.pointer_mut(path).unwrap() = value;
        assert!(
            profile(&glb(d, bin.clone()), &["playback"]).is_err(),
            "{path}"
        );
    }
    let mut d = doc.clone();
    d["meshes"][0]["primitives"][0]["extensions"] = json!({"KHR_draco_mesh_compression":{}});
    assert!(profile(&glb(d, bin.clone()), &["gpu"]).is_err());
    let mut d = doc.clone();
    d["accessors"][0]["sparse"] = json!({});
    assert!(profile(&glb(d, bin.clone()), &["edit"]).is_err());
    let mut invalid = bin.clone();
    invalid[..4].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(profile(&glb(doc.clone(), invalid), &["edit"]).is_err());
    let mut invalid = bin;
    invalid[36..40].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(profile(&glb(doc, invalid), &["edit"]).is_err());
}

// Set JOLT_PROFILE_AUDIT to a fresh output directory to run the local
// full-record study, including its actual PBR and emission attachments.
#[test]
fn compact_retains_node_identity_and_all_indexed_corners() {
    let mut p = Project::new(
        "mat paint 428FC0 0.1 0.4 oak;box side 1 1 1 .1 :paint;box flat 1 1 1;copy side copy @2,0,0;scale copy -1 2 .5;torus ring 1 .1 30 20",
    );
    let original = p.session.scene().export_glb(&[]).unwrap();
    p.run("deliver Compact edit").unwrap();
    let bytes = p.bytes("Compact/Model.glb");
    compare(&original, &bytes, &p.json("Compact/ranges.json"));
    assert_eq!(
        File::read(&bytes).doc["nodes"],
        File::read(&original).doc["nodes"]
    );
    let Some(output) = std::env::var_os("JOLT_PROFILE_AUDIT") else {
        return;
    };
    let output = Path::new(&output);
    fs::create_dir(output).unwrap();
    for (name, objects, raw, packed) in [
        ("sword", 1605, 267173, 129394),
        ("car", 1480, 254013, 109735),
        ("dragon", 1750, 734477, 217385),
    ] {
        let src = fs::read(format!("dist/Showdown/{name}/joltcad/finished.glb")).unwrap();
        for mode in if name == "dragon" {
            vec!["edit", "playback"]
        } else {
            vec!["edit"]
        } {
            let built = profile(&src, &[mode]).unwrap();
            let out = output.join(format!("{name}-{mode}"));
            fs::create_dir(&out).unwrap();
            fs::write(out.join("Model.glb"), &built.glb).unwrap();
            fs::write(out.join("ranges.json"), &built.ranges).unwrap();
            fs::write(out.join("manifest.json"), &built.manifest).unwrap();
            let bytes = fs::read(out.join("Model.glb")).unwrap();
            let map: Value =
                serde_json::from_slice(&fs::read(out.join("ranges.json")).unwrap()).unwrap();
            compare(&src, &bytes, &map);
            let stats: Value = serde_json::from_slice(&built.manifest).unwrap();
            assert_eq!(stats["records_before"], raw);
            assert_eq!(stats["records_after"], packed);
            assert_eq!(stats["objects"], objects);
            if mode == "edit" {
                assert_eq!(
                    File::read(&bytes).doc["nodes"],
                    File::read(&src).doc["nodes"]
                );
                assert_eq!(stats["groups"], objects);
            } else {
                assert_eq!(stats["groups"], 26);
                assert_eq!(stats["joints"], 59);
                assert_eq!(stats["triangles"], 270336);
            }
            println!("{name}: {}", built.summary);
        }
    }
}

#[test]
fn cancellation_during_packing_removes_staging_and_keeps_document() {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Instant,
    };
    let mut p = Project::new("sphere bead 1 16 12;array bead 8 3 0 0");
    let before = p.bytes("Source.forge");
    let flag = Arc::new(AtomicBool::new(false));
    let trip = flag.clone();
    let job = operation::begin(
        Instant::now(),
        flag,
        None,
        None,
        Some(Box::new(move |_, stage| {
            if stage == "profile-pack" {
                trip.store(true, Ordering::Relaxed);
            }
        })),
    );
    let reason = p.run("deliver Cancelled gpu").unwrap_err();
    drop(job);
    assert!(reason.contains("cancelled"), "{reason}");
    assert_eq!(p.bytes("Source.forge"), before);
    assert!(!p.dir.join("Cancelled").exists());
    assert!(fs::read_dir(&p.dir).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".forge-bundle-")
    }));
    p.run("deliver Cancelled gpu").unwrap();
}

#[test]
fn dds_has_exact_level_zero_srgb_linear_and_vector_mips_and_keeps_panel_pngs() {
    let mut p = Project::new("box tile 1 1 1");
    for (name, pixel) in [
        ("blue.png", [48, 100, 199]),
        ("normal.png", [128, 128, 255]),
        ("rough.png", [37, 37, 37]),
    ] {
        let mut png = png::Encoder::new(fs::File::create(p.dir.join(name)).unwrap(), 5, 3);
        png.set_depth(png::BitDepth::Eight);
        png.set_color(png::ColorType::Rgb);
        let mut out = png.write_header().unwrap();
        out.write_image_data(&pixel.repeat(15)).unwrap();
    }
    p.run("mat glaze FFFFFF 0 .45 blue.png;paint tile glaze;pbr glaze rough.png - normal.png;panel sign tile front blue.png .5").unwrap();
    p.run("deliver Engine gpu textures=dds panels=.2").unwrap();
    let manifest = p.json("Engine/manifest.json");
    let maps = manifest["dds"].as_array().unwrap();
    assert_eq!(maps.len(), 4);
    let ranges = p.json("Engine/ranges.json");
    assert_eq!(ranges["panel:sign"]["kept"], "layered_surface");
    let native = p.session.scene().export_glb(&["panels=.2"]).unwrap();
    compare(&native, &p.bytes("Engine/Model.glb"), &ranges);
    let glb = File::read(&native);
    for map in maps {
        let bytes = p.bytes(&format!("Engine/{}", map["file"].as_str().unwrap()));
        let word = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        let role = map["role"].as_str().unwrap();
        assert_eq!(&bytes[..4], b"DDS ");
        assert_eq!(word(4), 124);
        assert_eq!(word(12), 3);
        assert_eq!(word(16), 5);
        assert_eq!(word(28), 3);
        assert_eq!(&bytes[84..88], b"DX10");
        assert_eq!(word(128), if role == "srgb" { 29 } else { 28 });
        assert_eq!(bytes.len(), 148 + (15 + 2 + 1) * 4);
        assert_eq!(bytes.len(), num(&map["bytes"]));
        let view = &glb.doc["images"][num(&map["image"])]["bufferView"];
        let mut reader = png::Decoder::new(glb.view(view)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        let rgba: Vec<u8> = pixels
            .chunks_exact(frame.color_type.samples())
            .flat_map(|px| [px[0], px[1], px[2], px.get(3).copied().unwrap_or(255)])
            .collect();
        assert_eq!(&bytes[148..148 + 60], rgba);
        assert_eq!(&bytes[bytes.len() - 4..], &rgba[..4]);
    }
    p.run("deliver NoSign playback panels=off").unwrap();
    assert!(p.json("NoSign/ranges.json").get("panel:sign").is_none());
}

// Independent reader of the two EXT_meshopt_compression modes emitted here.
// A byte-wise comparison catches padding, group boundaries, zigzag sign and
// sentinel order errors without a production decoder or an extra dependency.
fn decode(view: &Value, input: &[u8]) -> Vec<u8> {
    let stride = num(&view["byteStride"]);
    let count = num(&view["count"]);
    let mut result = Vec::new();
    let mut i = 1;
    if view["mode"] == "INDICES" {
        assert_eq!(input[0], 0xd1);
        let mut last = [0i32; 2];
        for _ in 0..count {
            let mut code = 0u32;
            for offset in (0..32).step_by(7) {
                let b = input[i];
                i += 1;
                code |= u32::from(b & 127) << offset;
                if b < 128 {
                    break;
                }
            }
            let sel = (code & 1) as usize;
            let value = (code >> 2) as i32;
            last[sel] += if code & 2 == 0 { value } else { !value };
            result.extend_from_slice(&last[sel].to_le_bytes()[..stride]);
        }
        assert_eq!(&input[i..], &[0; 4]);
    } else {
        assert_eq!(view["mode"], "ATTRIBUTES");
        assert_eq!(input[0], 0xa0);
        result.resize(count * stride, 0);
        let mut prev = input[input.len() - stride..].to_vec();
        let block = (8192 / stride / 16 * 16).min(256);
        for start in (0..count).step_by(block) {
            let n = block.min(count - start);
            for lane in 0..stride {
                let header = i;
                i += n.div_ceil(64);
                for g in 0..n.div_ceil(16) {
                    let mode = (input[header + g / 4] >> (2 * (g % 4))) & 3;
                    let bits = [0, 2, 4, 8][mode as usize];
                    let base = i;
                    i += bits * 2;
                    for j in 0..16 {
                        let value = match bits {
                            0 => 0,
                            8 => input[base + j],
                            bits => {
                                let mask = (1u8 << bits) - 1;
                                let packed = (input[base + j * bits / 8]
                                    >> (8 - bits - j * bits % 8))
                                    & mask;
                                if packed == mask {
                                    i += 1;
                                    input[i - 1]
                                } else {
                                    packed
                                }
                            }
                        };
                        let row = g * 16 + j;
                        if row < n {
                            let delta = if value & 1 == 1 {
                                !(value >> 1)
                            } else {
                                value >> 1
                            };
                            prev[lane] = prev[lane].wrapping_add(delta);
                            result[(start + row) * stride + lane] = prev[lane];
                        }
                    }
                }
            }
        }
        assert_eq!(input.len() - i, 32.max(stride));
    }
    result
}

#[test]
fn cache_preserves_triangle_map_and_compression_decodes_to_exact_quantized_streams() {
    let mut p = Project::new("sphere ball 1 64 32;array ball 3 2.5 0 0");
    let native = p.session.scene().export_glb(&[]).unwrap();
    p.run("deliver Cache gpu cache=on").unwrap();
    let ranges = p.json("Cache/ranges.json");
    let manifest = p.json("Cache/manifest.json");
    assert!(num(&manifest["fifo16_misses_after"]) < num(&manifest["fifo16_misses_before"]));
    assert!(ranges["ball"]["source_triangles"].is_array());
    let raw = p.bytes("Cache/Model.glb");
    compare(&native, &raw, &ranges);
    p.run("deliver Normals gpu cache=on quant=snorm16").unwrap();
    p.run("deliver Compressed gpu cache=on quant=snorm16 compression=meshopt")
        .unwrap();
    let plain = p.bytes("Normals/Model.glb");
    let packed = p.bytes("Compressed/Model.glb");
    assert!(packed.len() < plain.len() && plain.len() < raw.len());
    let a = File::read(&raw);
    let b = File::read(&plain);
    let c = File::read(&packed);
    assert_eq!(c.doc["accessors"], b.doc["accessors"]);
    assert_eq!(c.doc["meshes"], b.doc["meshes"]);
    for e in [
        "EXT_mesh_gpu_instancing",
        "KHR_mesh_quantization",
        "EXT_meshopt_compression",
    ] {
        assert!(
            c.doc["extensionsRequired"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == e)
        );
    }
    let attrs = &b.doc["meshes"][0]["primitives"][0]["attributes"];
    let n = &attrs["NORMAL"];
    assert_eq!(b.doc["accessors"][num(n)]["componentType"], 5122);
    assert_eq!(b.doc["accessors"][num(n)]["normalized"], true);
    assert_eq!(a.attr(&attrs["POSITION"]), b.attr(&attrs["POSITION"]));
    assert_eq!(a.attr(&attrs["TEXCOORD_0"]), b.attr(&attrs["TEXCOORD_0"]));
    for (old, new) in a.attr(n).iter().zip(b.attr(n)) {
        for (u, v) in old.as_chunks::<4>().0.iter().zip(new.as_chunks::<2>().0) {
            let f = f64::from(f32::from_le_bytes(*u));
            let q = f64::from(i16::from_le_bytes(*v)) / 32767.;
            assert!((f - q).abs() <= 0.5 / 32767. + f64::EPSILON);
        }
    }
    let mut modes = std::collections::HashSet::new();
    for (i, view) in c.doc["bufferViews"].as_array().unwrap().iter().enumerate() {
        let id = Value::from(i);
        let v = &view["extensions"]["EXT_meshopt_compression"];
        if v.is_null() {
            assert_eq!(c.view(&id), b.view(&id));
            continue;
        }
        assert_eq!(view["buffer"], 1);
        modes.insert(v["mode"].as_str().unwrap());
        let start = num(&v["byteOffset"]);
        let data = &c.bin[start..start + num(&v["byteLength"])];
        assert_eq!(decode(v, data), b.view(&id));
    }
    assert_eq!(modes.len(), 2);
    assert_eq!(native, p.bytes("Compressed/Fallback.glb"));

    // Metadata attached to one user of a shared source can refer to face
    // order. Preserve the shared stream for all users of that geometry.
    let mut file = File::read(&native);
    file.doc["nodes"][1]["extras"] = serde_json::json!({"paintedTriangle":12});
    let tagged = glb(file.doc, file.bin.to_vec());
    let output = profile(&tagged, &["gpu", "cache=on"]).unwrap();
    let map: Value = serde_json::from_slice(&output.ranges).unwrap();
    assert!(
        map.as_object()
            .unwrap()
            .values()
            .all(|e| e.get("source_triangles").is_none())
    );
    compare(&tagged, &output.glb, &map);
}

#[test]
fn slot_face_ids_and_corner_channels_follow_the_rig_across_profiles() {
    let mut p=Project::new("mat body D379A2;mat dark 112233;mat bright FFEEDD;
        box cover 1 2 1 :body;cage cover;slot cover z:max bright;slot cover z:min dark;
        corner_attr cover f0 v0 mask .7;corner_attr cover f0 v0 weights .1 .2 .3 .4;corner_attr cover f0 v0 color .2 .4 .7;
        joint root - 0 0 0;joint hinge root 0 .5 .25;bind cover hinge;clip open 1 once;track open hinge 0,0,0,0 1,35,0,0");
    let native = p.session.scene().export_glb(&[]).unwrap();
    let before = File::read(&native);
    for mode in ["edit", "joint", "playback", "gpu"] {
        p.run(&format!("deliver {mode} {mode} cache=on")).unwrap();
        let bytes = p.bytes(&format!("{mode}/Model.glb"));
        let after = File::read(&bytes);
        let map = p.json(&format!("{mode}/ranges.json"));
        compare(&native, &bytes, &map);
        let spans = map["cover"]["primitives"].as_array().unwrap();
        assert_eq!(spans.len(), 3);
        assert_eq!(
            p.json(&format!("{mode}/manifest.json"))["estimated_draws"],
            3
        );
        let mut channels = std::collections::HashSet::new();
        for (i, span) in spans.iter().enumerate() {
            assert_eq!(span["first_tri"], 0);
            assert!(span.get("source_triangles").is_none());
            let a = &before.doc["meshes"][0]["primitives"][i];
            let b = &after.doc["meshes"][0]["primitives"][i];
            assert_eq!(a["extras"], b["extras"]);
            assert_eq!(
                b["extras"]["joltFaceIds"].as_array().unwrap().len(),
                num(&span["triangles"])
            );
            channels.extend(
                b["attributes"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .map(|s| s.as_str()),
            );
        }
        for k in [
            "_JOLT_MASK",
            "_JOLT_WEIGHTS",
            "COLOR_0",
            "JOINTS_0",
            "WEIGHTS_0",
        ] {
            assert!(channels.contains(k), "{k}");
        }
    }
}

#[test]
fn transparent_nodes_independent_animations_parents_and_sockets_do_not_batch() {
    use serde_json::json;
    let p = Project::new("box a 1 1 1;box b 2 1 1;box c 3 2 1;box d 3 3 1;box e 3 4 1;box f 3 4 2");
    let native = p.session.scene().export_glb(&[]).unwrap();
    let file = File::read(&native);
    let mut doc = file.doc.clone();
    doc["materials"]
        .as_array_mut()
        .unwrap()
        .push(json!({"alphaMode":"BLEND"}));
    doc["meshes"][0]["primitives"][0]["material"] = json!(1);
    doc["meshes"][1]["primitives"][0]["material"] = json!(1);
    doc["nodes"][2]["children"] = json!([3]);
    doc["scenes"][0]["nodes"] = json!([0, 1, 2, 4, 5]);
    let mut bin = file.bin.to_vec();
    let mut add = |values: &[f32], kind: &str| {
        let views = doc["bufferViews"].as_array_mut().unwrap();
        let view = views.len();
        views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":4*values.len()}));
        for n in values {
            bin.extend_from_slice(&n.to_le_bytes());
        }
        let accessors = doc["accessors"].as_array_mut().unwrap();
        accessors.push(json!({"type":kind,"componentType":5126,"bufferView":view,"count":2}));
        accessors.len() - 1
    };
    let time = add(&[0., 1.], "SCALAR");
    let output = add(&[0., 0., 0., 0., 0., 1.], "VEC3");
    doc["animations"] = json!([{"name":"lift","channels":[{"sampler":0,"target":{"node":4,"path":"translation"}}],"samplers":[{"input":time,"output":output,"interpolation":"LINEAR"}]}]);
    let source = glb(doc, bin);
    let built = profile(&source, &["playback", "cache=on"]).unwrap();
    compare(
        &source,
        &built.glb,
        &serde_json::from_slice(&built.ranges).unwrap(),
    );
    let result = File::read(&built.glb);
    assert_eq!(result.doc["nodes"].as_array().unwrap().len(), 6);
    assert_eq!(result.doc["nodes"][2]["children"][0], 3);
    let mut p = Project::new("box mount 1 1 1;box spare 2 1 1;socket mount pivot hinge .5 .5 .5");
    p.run("deliver Kept playback").unwrap();
    assert_eq!(p.json("Kept/ranges.json")["mount"]["kept"], "kept");
    assert_eq!(p.json("Kept/manifest.json")["groups"], 2);
}

#[test]
fn shared_optional_tangents_emission_and_transmission_survive_named_materials() {
    let mut p = Project::new(
        "mat plain 446688;mat lit 446688;mat glass 446688;box a 1 1 1 :plain;copy a b @1,0,0 :lit;copy a c @2,0,0 :glass;copy a d @3,0,0 :glass",
    );
    for (name, pixel) in [("normal.png", [128, 128, 255]), ("glow.png", [240, 20, 65])] {
        let mut png = png::Encoder::new(fs::File::create(p.dir.join(name)).unwrap(), 2, 2);
        png.set_depth(png::BitDepth::Eight);
        png.set_color(png::ColorType::Rgb);
        let mut out = png.write_header().unwrap();
        out.write_image_data(&pixel.repeat(4)).unwrap();
    }
    p.run("pbr lit - - normal.png;emission lit EE3366 3 glow.png;finish lit coat=.3;finish glass transmission=.6 thickness=.01").unwrap();
    let source = p.session.scene().export_glb(&[]).unwrap();
    p.run("deliver Game gpu").unwrap();
    let bytes = p.bytes("Game/Model.glb");
    let map = p.json("Game/ranges.json");
    compare(&source, &bytes, &map);
    let glb = File::read(&bytes);
    let a = &glb.doc["meshes"][num(&map["a"]["mesh_index"])]["primitives"][0];
    let b = &glb.doc["meshes"][num(&map["b"]["mesh_index"])]["primitives"][0];
    for field in ["POSITION", "NORMAL", "TEXCOORD_0"] {
        assert_eq!(a["attributes"][field], b["attributes"][field]);
    }
    assert_eq!(a["indices"], b["indices"]);
    assert!(a["attributes"].get("TANGENT").is_none());
    assert!(b["attributes"]["TANGENT"].is_number());
    let mat = &glb.doc["materials"][num(&b["material"])];
    assert_eq!(mat["name"], "lit");
    assert_eq!(
        mat["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        3.
    );
    assert!(mat["emissiveTexture"]["index"].is_number());
    assert_eq!(map["c"]["kept"], "layered_surface");
    assert_ne!(map["c"]["node"], map["d"]["node"]);
    let cost = p.json("Game/manifest.json");
    assert_eq!(cost["sampled_images"], 2);
    assert_eq!(cost["geometry_bytes_after"], 24 * 48 + 36 * 2);
}

#[test]
#[ignore = "requires the optional full comparison fixture generated by benchmarks/design/wheel.py"]
fn full_vehicle_profile_compares_every_corner() {
    let root =
        PathBuf::from(std::env::var_os("JOLTCAD_VEHICLE_AUDIT").expect("vehicle test folder"));
    let ranges: Value =
        serde_json::from_slice(&fs::read(root.join("Wheel/ranges.json")).unwrap()).unwrap();
    assert_eq!(ranges.as_object().unwrap().len(), 1480);
    for (tag, suffix) in [("FP", ""), ("FN", ".L"), ("RP", ".rear"), ("RN", ".rear.L")] {
        for name in ["ABS", "ABSpad"] {
            assert_eq!(
                ranges[format!("{name}{suffix}")]["joint"],
                format!("Mount{tag}")
            );
        }
        for name in ["Brake", "RotorGroove0"] {
            assert_eq!(
                ranges[format!("{name}{suffix}")]["joint"],
                format!("Roll{tag}")
            );
        }
    }
    compare(
        &fs::read(root.join("Raw.glb")).unwrap(),
        &fs::read(root.join("Wheel/Model.glb")).unwrap(),
        &ranges,
    );
}
