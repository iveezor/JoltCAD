use joltcad::{Scene, view};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn make(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}
fn json(s: &Scene) -> Value {
    let b = s.glb(None).unwrap();
    let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&b[20..20 + n]).unwrap()
}
struct Work(PathBuf);
impl Work {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "JoltMaps-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn png(&self, name: &str, color: [u8; 3]) {
        let out = fs::File::create(self.0.join(name)).unwrap();
        let mut enc = png::Encoder::new(out, 16, 16);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header()
            .unwrap()
            .write_image_data(&color.repeat(256))
            .unwrap();
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn named_identical_finishes_are_distinct_and_emit_in_native_preview() {
    let s = make(
        "mat Blade 425566 .9 .3;mat Edge 425566 .9 .3;mat Inlay 425566 .9 .3;box a .8 1 1 :Blade;link a b @1,0,0 :Edge;link a c @2,0,0 :Inlay",
    );
    let d = json(&s);
    assert_eq!(d["materials"].as_array().unwrap().len(), 3);
    assert!(d.get("extensionsUsed").is_none());
    let update = s
        .batch(
            "emission Inlay 00AAFF 8;emission Edge FF3300 .25;finish_info Inlay",
            Path::new("."),
        )
        .unwrap();
    let t = update.0.unwrap();
    assert!(update.2.contains("Inlay"));
    let d = json(&t);
    let palettes = d["materials"].as_array().unwrap();
    assert_eq!(palettes[0]["name"], "Blade");
    assert_eq!(palettes[1]["name"], "Edge");
    assert_eq!(palettes[2]["extras"]["joltMaterialId"], "Inlay");
    assert_eq!(palettes[1]["emissiveFactor"][0], 0.25);
    assert_eq!(palettes[2]["emissiveFactor"][2], 1.);
    assert_eq!(
        palettes[2]["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"],
        8.
    );
    assert!(
        d["extensionsUsed"]
            .as_array()
            .unwrap()
            .contains(&"KHR_materials_emissive_strength".into())
    );
    let preview = |scene: &Scene| view::render_scene(scene, 0., 180, 90, 0., 10.).unwrap();
    assert_ne!(preview(&s), preview(&t));
    let reset = t
        .batch("emission Edge off;emission Inlay off", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert_eq!(preview(&s), preview(&reset));
}

#[test]
fn independent_coating_and_brush_maps_preserve_identity_and_tangent() {
    let w = Work::new();
    w.png("coat.png", [180, 128, 239]);
    w.png("strength.png", [180; 3]);
    w.png("paint.png", [255, 85, 55]);
    let s=Scene::default().batch("mat Hood 1748A1 .72 .36;box hood 1 1 1 :Hood;finish Hood anisotropy=.65 angle=90 coat=.8 coat_rough=.06 coat_normal=coat.png coat_map=strength.png sheen=1A1B18 film_nm=480 iridescence=.6;emission Hood 6BAAFF 4 paint.png", &w.0).unwrap().0.unwrap();
    let d = json(&s);
    let m = &d["materials"][0];
    let layers = &m["extensions"];
    let a = &layers["KHR_materials_anisotropy"];
    assert!((a["anisotropyRotation"].as_f64().unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
    assert_ne!(
        layers["KHR_materials_clearcoat"]["clearcoatNormalTexture"],
        Value::Null
    );
    assert!(layers["KHR_materials_clearcoat"]["clearcoatTexture"]["index"].is_number());
    assert!(layers["KHR_materials_sheen"]["sheenColorFactor"].is_array());
    assert_eq!(
        layers["KHR_materials_iridescence"]["iridescenceThicknessMaximum"],
        480.
    );
    assert!(m["emissiveTexture"]["index"].is_number());
    assert!(d["meshes"][0]["primitives"][0]["attributes"]["TANGENT"].is_number());
    assert_eq!(d["images"].as_array().unwrap().len(), 3);
    let original = s.glb(None).unwrap();
    for code in [
        "finish Hood coat=nan",
        "finish Hood coat=3",
        "finish Hood coat=.3 coat=.7",
        "finish Hood coat_normal=../bad.png",
        "finish Hood transmission=.5 ior=.5",
        "emission Hood FFFFFF inf",
        "finish Hood memo=1",
    ] {
        assert!(s.batch(code, &w.0).is_err(), "{code}");
        assert_eq!(s.glb(None).unwrap(), original)
    }
}

#[test]
fn transparent_absorbing_material_preserves_medium_and_scattering() {
    let s = make(
        "mat Sapphire 4477CC 0 .07;box jewel 1 1 1 :Sapphire;finish Sapphire opacity=.75 transmission=.95 ior=1.77 thickness=.04 attenuation=1A72EF distance=.1 scatter=.01,.02,.03 membrane=.2;subsurface Sapphire .35 .03",
    );
    let doc = json(&s);
    let mat = &doc["materials"][0];
    assert_eq!(mat["alphaMode"], "BLEND");
    assert_eq!(mat["pbrMetallicRoughness"]["baseColorFactor"][3], 0.75);
    let ext = &mat["extensions"];
    for name in [
        "KHR_materials_transmission",
        "KHR_materials_ior",
        "KHR_materials_volume",
    ] {
        assert!(ext[name].is_object());
        assert!(
            doc["extensionsUsed"]
                .as_array()
                .unwrap()
                .contains(&name.into())
        )
    }
    assert!(
        ext["KHR_materials_volume"]["attenuationColor"][2]
            .as_f64()
            .unwrap()
            > 0.8
    );
    assert!(mat["extras"]["joltMedium"]["scatteringLengthsMeters"].is_array());
    assert!(mat["extras"]["joltSubsurface"]["weight"].as_f64().unwrap() > 0.);
}

#[test]
fn layers_share_masks_and_rebuild_only_changed_targets() {
    let dir = Path::new(".");
    let s = make(
        "mat raw 445566 .8 .65;mat gloss F0C290 1 .12;box a 1 1 1 :raw;unwrap a 128 3;link a b @2,0,0;layer wear raw gloss edge=2 radius_mm=80 noise=.4 seed=12;layerbake wear * 128 3",
    );
    let check = |s: &Scene, size: u32| -> Value {
        let r = s
            .batch(&format!("layercheck wear * {size} 3"), dir)
            .unwrap();
        assert!(r.0.is_none());
        serde_json::from_str(&r.2).unwrap()
    };
    let initial = check(&s, 128);
    assert_eq!(initial["output_bytes"], 2 * 128 * 128 * 5);
    assert_eq!(initial["dirty"], 0);
    let original = s.draws();
    let first = &original[0].1.mat.maps.roughness.as_ref().unwrap().rgb;
    assert!(first.iter().any(|&v| v < 140) && first.iter().any(|&v| v >= 165));
    let moved = s.batch("move a 0.025 0 0", dir).unwrap().0.unwrap();
    assert_eq!(check(&moved, 128)["dirty_ids"], serde_json::json!(["a"]));
    let updated = moved
        .batch("layerbake wear * 128 3", dir)
        .unwrap()
        .0
        .unwrap();
    let now = updated.draws();
    let same = |i: usize| {
        std::sync::Arc::ptr_eq(
            original[i].1.mat.texture.as_ref().unwrap(),
            now[i].1.mat.texture.as_ref().unwrap(),
        )
    };
    assert!(!same(0));
    assert!(same(1));
    assert_eq!(check(&updated, 128)["dirty"], 0);
    assert_eq!(check(&updated, 256)["dirty"], 2);
    let large = updated
        .batch("layerbake wear * 256 3", dir)
        .unwrap()
        .0
        .unwrap();
    assert_eq!(check(&large, 256)["dirty"], 0);
    let changed = large
        .batch("mat gloss DDEEFF 1 .19", dir)
        .unwrap()
        .0
        .unwrap();
    assert_eq!(check(&changed, 256)["dirty"], 2);
    // Four parts at this size are more than the pictures of a scene may take.
    let four = "link a c @4,0,0;link a d @6,0,0;layerbake wear * 4096";
    assert!(changed.batch(four, dir).is_err());
}

#[test]
fn triplanar_height_and_microdisplacement_are_baked_to_native_channels() {
    let w = Work::new();
    let file = fs::File::create(w.0.join("h.png")).unwrap();
    let mut enc = png::Encoder::new(file, 16, 16);
    enc.set_color(png::ColorType::Rgb);
    let image = (0..256)
        .flat_map(|i| [(i % 16 * 17) as u8; 3])
        .collect::<Vec<_>>();
    enc.write_header()
        .unwrap()
        .write_image_data(&image)
        .unwrap();
    let original=Scene::default().batch("mat steel 787A80 .94 .36 h.png;finish steel triplanar=4 flakes=.3;mat cord 633410 0 .8;box part 1 1 1 :steel;unwrap part 128 4;paint part steel;heightnormal steel h.png 1 clamp", &w.0).unwrap().0.unwrap();
    let d = original.items().pop().unwrap();
    assert!(d.mat.maps.normal.as_ref().unwrap().rgb[3] < 120);
    let t=original.batch("layer scratched steel cord noise=.9 height=-.5,.5 paint=h.png material=steel;layerbake scratched part 128;require",&w.0).unwrap().0.unwrap();
    let coated = t.items().pop().unwrap();
    assert_eq!(coated.mat.finish.as_ref().unwrap().triplanar, 0.);
    assert_eq!(coated.mat.texture.as_ref().unwrap().width, 128);
    assert_eq!(coated.mat.maps.normal.as_ref().unwrap().width, 128);
    let bumped = t
        .batch("microdisplace part h.png .02 2;require", &w.0)
        .unwrap()
        .0
        .unwrap();
    let m = &bumped.items()[0].mesh;
    assert_eq!(m.indices.len(), 16 * d.mesh.indices.len());
    assert!(m.positions.iter().flatten().any(|&x| x.abs() > 0.5001));
    assert_eq!(original.items()[0].mesh.positions, d.mesh.positions);
}

#[test]
fn masked_clearcoat_brush_and_transmission_change_native_shading() {
    let base = make(
        "mat base 8595A3 .8 .32;mat behind FD2020 .1 .35;box lens 1 .12 1 :base;box back .9 .2 .9 @0,.4,0 :behind;lighting studio 12",
    );
    let render = |s: &Scene| view::render_scene(s, 0., 144, 112, 18., 8.).unwrap();
    let results = [
        "anisotropy=.92 angle=0",
        "anisotropy=.92 angle=90",
        "coat=1 coat_rough=.04",
        "opacity=.05",
        "alpha=mask opacity=.1 cutoff=.7",
        "transmission=.9 ior=1.32 thickness=.06 attenuation=CCFFFF distance=.5",
        "sheen=F0BBDE iridescence=.8 flakes=.3",
    ]
    .map(|key| {
        let next = base
            .batch(&format!("finish base {key}"), Path::new("."))
            .unwrap()
            .0
            .unwrap();
        render(&next)
    });
    for (i, a) in results.iter().enumerate() {
        for b in results.iter().skip(i + 1) {
            assert!(a != b, "duplicate appearance in case {i}");
        }
    }
}

#[test]
fn polished_roughness_is_packed_and_remapped_on_reunwrap() {
    let w = Work::new();
    w.png("high.png", [255; 3]);
    w.png("low.png", [0; 3]);
    w.png("blue.png", [5, 113, 245]);
    let s=Scene::default().batch("mat Plate AABBCC 1 .5;mat Rim AABBCC 1 .5;finish Plate polish=high.png coat=.5 coat_map=high.png;emission Plate FFEEEE 4 blue.png;finish Rim polish=low.png;box edge .8 .5 .4 :Rim;box flat .7 .5 .4 :Plate @1,0,0;unwrap * 128 3;require",&w.0).unwrap().0.unwrap();
    let draws = s.draws();
    let f = draws[1].1.mat.finish.as_ref().unwrap();
    assert_eq!(f.polish.as_ref().unwrap().width, 128);
    assert_eq!(f.coat_map.as_ref().unwrap().width, 128);
    assert!(
        f.emitter
            .as_ref()
            .unwrap()
            .rgb
            .as_chunks::<3>()
            .0
            .contains(&[5, 113, 245])
    );
    let b = s.glb(None).unwrap();
    let data = json(&s);
    let j = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
    let packed = |i: usize| {
        let id = data["materials"][i]["pbrMetallicRoughness"]["metallicRoughnessTexture"]["index"]
            .as_u64()
            .unwrap() as usize;
        let image = data["textures"][id]["source"].as_u64().unwrap() as usize;
        let view = data["images"][image]["bufferView"].as_u64().unwrap() as usize;
        let off = data["bufferViews"][view]["byteOffset"].as_u64().unwrap() as usize + j + 28;
        let mut png = png::Decoder::new(&b[off..]).read_info().unwrap();
        let mut rgb = vec![0; png.output_buffer_size()];
        png.next_frame(&mut rgb).unwrap();
        rgb.as_chunks::<3>().0.iter().map(|v| v[1]).min().unwrap()
    };
    // White polish multiplies the factor by 0.1. The empty frame is shared
    // with the dark polish of the other material on this atlas.
    assert!((25..=26).contains(&packed(1)));
    assert_eq!(
        data["materials"][1]["pbrMetallicRoughness"]["roughnessFactor"],
        0.5
    );
}

#[test]
fn baked_output_is_dirty_when_its_surface_is_manually_changed() {
    let s = make(
        "mat raw 887766 .2 .6;mat patch E0B0C0 .8 .1;box one 1 1 1 :raw;unwrap one 128;layer Age raw patch amount=.5;layerbake Age one 128",
    );
    let key = s.draws()[0].1.mat.name.clone().unwrap();
    let (next, _, text) = s
        .batch(
            &format!("finish {key} coat=.4;layercheck Age one 128"),
            Path::new("."),
        )
        .unwrap();
    let report: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(report["dirty"], 1);
    let next = next
        .unwrap()
        .batch("layerbake Age one 128", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert!(next.draws()[0].1.mat.finish.is_none());
}

#[test]
fn leather_scale_and_metal_masks_are_local_at_both_resolutions() {
    let dir = Path::new(".");
    let base=make("mat hide 583423 .01 .76;finish hide sheen=BD8651 sheen_rough=.63;
        mat keratin 28593E .18 .45;finish keratin iridescence=.4 film_nm=520;
        mat steel 8797AA .97 .24;finish steel anisotropy=.8 angle=40;
        mat wax CDAC7D .01 .33;mat tip 4CBA99 .27 .22;mat oxide 98542F .15 .88;
        box grip .2 .14 .36 :hide;box plate .2 .14 .36 @.3,0,0 :keratin;box blade .2 .14 .36 @.6,0,0 :steel;
        unwrap grip 128 3;unwrap plate 128 3;unwrap blade 128 3;
        layer rubbed hide wax noise=.65 frequency=37 seed=3 edge=1.7 radius_mm=26;
        layer scales keratin tip height=-.11,.13 direction=0,0,1 noise=.24;
        layer tarnish steel oxide noise=.9 frequency=19 seed=6;require");
    let layers = [
        ("rubbed", "grip"),
        ("scales", "plate"),
        ("tarnish", "blade"),
    ];
    let status = |s: &Scene, r: &str, id: &str, n: u32| -> Value {
        let info = s
            .batch(&format!("layercheck {r} {id} {n} 3"), dir)
            .unwrap()
            .2;
        serde_json::from_str(&info).unwrap()
    };
    for n in [64u32, 128] {
        let mut log = String::new();
        for (r, id) in layers {
            assert_eq!(status(&base, r, id, n)["rebuild_bytes"], 5 * n * n);
            log.push_str(&format!("layerbake {r} {id} {n} 3;"));
        }
        let baked = base.batch(&log, dir).unwrap().0.unwrap();
        let baked_glb = baked.glb(None).unwrap();
        let replay = base.batch(&log, dir).unwrap().0.unwrap();
        assert_eq!(baked_glb, replay.glb(None).unwrap());
        let edited = baked
            .batch("mat oxide 70442F .22 .74", dir)
            .unwrap()
            .0
            .unwrap();
        for (r, id) in layers {
            let cached = status(&baked, r, id, n);
            assert_eq!(cached["output_bytes"], 5 * n * n);
            assert_eq!(cached["rebuild_bytes"], 0);
            assert_eq!(
                status(&edited, r, id, n)["rebuild_bytes"],
                if id == "blade" { 5 * n * n } else { 0 }
            );
        }
        let updated = edited.batch(&log, dir).unwrap().0.unwrap();
        for ((id, before), (new_id, after)) in baked.draws().iter().zip(updated.draws().iter()) {
            assert_eq!(id, new_id);
            let map = before.mat.maps.roughness.as_ref().unwrap();
            assert_eq!((map.width, map.height), (n, n));
            assert!(map.rgb.iter().max() > map.rgb.iter().min());
            assert!(std::sync::Arc::ptr_eq(&before.mesh, &after.mesh));
            assert_eq!(
                std::sync::Arc::ptr_eq(map, after.mat.maps.roughness.as_ref().unwrap()),
                id != "blade"
            );
        }
    }
}

#[test]
fn polished_cast_and_weathered_variants_separate_geometry_shading_and_cost() {
    let plain = make(
        "mat alloy A4A8AB .96 .18;box part .44 .12 .17 .01 3 :alloy;unwrap part 128 4;paint part alloy;require",
    );
    let variant = |cmd: &str| plain.batch(cmd, Path::new(".")).unwrap().0.unwrap();
    let polished = variant("finish alloy anisotropy=.76 angle=34");
    let cast = variant("mat alloy A4A8AB .96 .52;finish alloy flakes=.37 grain=48");
    let worn = variant(
        "mat rust 89543A .15 .84;layer aging alloy rust edge=1.6 radius_mm=14 noise=.8 frequency=45 seed=7;layerbake aging part 128 4;require",
    );
    let part = |s: &Scene| s.items().pop().unwrap();
    let [p, c, w] = [&polished, &cast, &worn].map(part);
    assert!(std::sync::Arc::ptr_eq(&p.mesh, &c.mesh) && std::sync::Arc::ptr_eq(&p.mesh, &w.mesh));
    assert_eq!(p.mat.metallic, c.mat.metallic);
    assert!(p.mat.roughness < c.mat.roughness);
    assert!(c.mat.finish.as_ref().unwrap().flakes > 0.);
    let metal = &w.mat.maps.metallic.as_ref().unwrap().rgb;
    assert!(metal.iter().any(|&v| v < 215) && metal.iter().any(|&v| v > 230));
    let render = |s: &Scene| view::render_scene(s, 0., 192, 112, 27., 24.).unwrap();
    let [p, c, w] = [&polished, &cast, &worn].map(render);
    assert!(p != c && p != w && c != w);
    assert!(worn.glb(None).unwrap().len() > cast.glb(None).unwrap().len());
    let doc = json(&worn);
    assert!(doc["materials"][0]["pbrMetallicRoughness"]["metallicRoughnessTexture"].is_object());
}

#[test]
fn looks_of_light_alone_need_no_pictures() {
    let s = make(
        "box a 1 1 1;box b 1 1 1 @2,0,0;box c 1 1 1 @4,0,0;dress a glass;dress b,c velvet tint=203060;dress c chrome rough=.1",
    );
    let v = json(&s);
    let mats = v["materials"].as_array().unwrap();
    let named = |k: &str| {
        mats.iter()
            .find(|m| m["name"].as_str().unwrap().starts_with(k))
            .unwrap_or_else(|| panic!("{k}: {mats:?}"))
    };
    let glass = &named("glass")["extensions"];
    assert_eq!(
        glass["KHR_materials_transmission"]["transmissionFactor"],
        1.
    );
    assert!(named("velvet")["extensions"]["KHR_materials_sheen"].is_object());
    assert_eq!(
        named("chrome")["pbrMetallicRoughness"]["metallicFactor"],
        1.
    );
    assert!(v["images"].as_array().is_none_or(Vec::is_empty));
}

#[test]
fn a_finish_on_parts_leaves_the_others() {
    let s = make(
        "mat paint AA2211 0 .5;box a 1 1 1 :paint;box b 1 1 1 @2,0,0 :paint;finish a coat=1 coat_rough=.05",
    );
    let v = json(&s);
    let coated = v["materials"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["extensions"]["KHR_materials_clearcoat"].is_object())
        .count();
    assert_eq!((coated, v["materials"].as_array().unwrap().len()), (1, 2));
    let (_, _, note) = s.batch("materials", Path::new(".")).unwrap();
    assert!(note.contains("paint"), "{note}");
}
