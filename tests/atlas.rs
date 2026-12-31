use joltcad::{Draw, Mesh, Scene, Texture, atlas};
use serde_json::Value;
use std::{io::Cursor, path::Path, sync::Arc, time::Instant};

fn scene(code: &str) -> Vec<(String, Draw)> {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
        .draws()
}
fn apply(items: &[(String, Draw)], meshes: &[Mesh], t: Texture) -> Vec<(String, Draw)> {
    let t = Arc::new(t);
    items
        .iter()
        .cloned()
        .zip(meshes)
        .map(|((name, mut d), m)| {
            d.mesh = Arc::new(m.clone());
            d.mat.texture = Some(t.clone());
            d.mat.color = [1.; 3];
            (name, d)
        })
        .collect()
}
fn image(kit: &[(String, Vec<u8>)], name: &str) -> Vec<u8> {
    let bytes = &kit.iter().find(|(n, _)| n == name).unwrap().1;
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    let mut raw = vec![0u8; reader.output_buffer_size()];
    reader.next_frame(&mut raw).unwrap();
    raw
}
#[test]
fn preserves_every_corner_and_shared_texture() {
    let items = scene(
        "mat red FF0000;mat blue 0000FF;box a 1 1 1 :red;copy a b @2,0,0 :blue;scale b -1 2 1",
    );
    assert!(
        atlas::kit(&items, 256, 4)
            .unwrap_err()
            .contains("overlapping")
    );
    let packed = atlas::unwrap(&items, 256, 4).unwrap();
    let again = atlas::unwrap(&items, 256, 4).unwrap();
    for ((source, m), m2) in items.iter().zip(&packed).zip(&again) {
        let before = &source.1.mesh;
        assert_eq!(m.uvs, m2.uvs);
        assert_eq!(m.indices.len(), before.indices.len());
        for (&a, &b) in m.indices.iter().zip(&before.indices) {
            assert_eq!(m.positions[a as usize], before.positions[b as usize]);
            assert_eq!(m.normals[a as usize], before.normals[b as usize]);
            assert!(m.uvs[a as usize].iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }
    let t = atlas::bake(&items, &packed, 256, 4).unwrap();
    let items = apply(&items, &packed, t);
    let kit = atlas::kit(&items, 256, 4).unwrap();
    assert_eq!(kit.len(), 7);
    let manifest: Value =
        serde_json::from_slice(&kit.iter().find(|(n, _)| n == "manifest.json").unwrap().1).unwrap();
    assert_eq!(manifest["objects"][0]["part"], "a");
    assert_eq!(manifest["objects"][1]["part"], "b");
    assert_eq!(manifest["unsampled_islands"], 0);
    let a = manifest["objects"][0]["pixels"].as_u64().unwrap();
    let b = manifest["objects"][1]["pixels"].as_u64().unwrap();
    assert!(b > a, "expanded geometry must get more texels");
    let rendered = image(&kit, "base.png");
    let mask = image(&kit, "mask.png");
    let mut red = 0;
    let mut blue = 0;
    for (rgb, &v) in rendered.as_chunks::<3>().0.iter().zip(&mask) {
        if v == 255 {
            if *rgb == [255, 0, 0] {
                red += 1
            }
            if *rgb == [0, 0, 255] {
                blue += 1
            }
        }
    }
    assert_eq!((red, blue), (a, b));
    assert_eq!(mask.iter().filter(|&&v| v == 255).count(), (a + b) as usize);
    for name in ["guide.png", "parts.png", "normals.png"] {
        assert_eq!(image(&kit, name).len(), 256 * 256 * 3)
    }
    let mut texture = Texture {
        width: 256,
        height: 256,
        rgb: vec![0; 256 * 256 * 3],
    };
    for (px, &v) in texture.rgb.as_chunks_mut::<3>().0.iter_mut().zip(&mask) {
        *px = if v == 255 {
            [23, 92, 203]
        } else {
            [255, 0, 255]
        };
    }
    let painted = atlas::paint(&items, &texture, 4).unwrap();
    assert!(!painted.rgb.as_chunks::<3>().0.contains(&[255, 0, 255]));
    assert!(
        painted
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|v| **v == [23, 92, 203])
            .count()
            > (a + b) as usize
    );
    let clipped = atlas::paint(&items, &texture, 0).unwrap();
    assert_eq!(
        clipped
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|v| **v == [23, 92, 203])
            .count(),
        (a + b) as usize
    );
}

#[test]
fn identity_transfer_samples_original_png_and_tint() {
    let mut items = scene("box card 1 1 1");
    let d = &mut items[0].1;
    d.mat.color = [1., 1., 0.];
    let mut tex = Texture {
        width: 64,
        height: 64,
        rgb: vec![0; 64 * 64 * 3],
    };
    for (i, px) in tex.rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        *px = [(i % 64 * 4) as u8, (i / 64 * 4) as u8, 255];
    }
    d.mat.texture = Some(Arc::new(tex.clone()));
    // The six planar charts cover the whole UV square.
    let target = vec![(*d.mesh).clone()];
    let baked = atlas::bake(&items, &target, 64, 0).unwrap();
    for (actual, expected) in baked
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .zip(tex.rgb.as_chunks::<3>().0)
    {
        assert_eq!(*actual, [expected[0], expected[1], 0]);
    }
}

#[test]
fn rejects_bad_map_inputs() {
    let tiled = scene("box panel 1 2 3;uv panel 2 3");
    let collapsed = scene("box panel 1 2 3;uv panel 0 1");
    assert!(atlas::kit(&tiled, 64, 4).is_err());
    assert!(atlas::kit(&collapsed, 64, 4).is_err());
    assert!(atlas::unwrap(&tiled, 16, 0).is_err());
    assert!(atlas::unwrap(&tiled, 4097, 0).is_err());
    assert!(atlas::unwrap(&tiled, 64, 32).is_err());
    assert!(atlas::unwrap(&[], 256, 4).is_err());
    assert!(
        atlas::paint(
            &tiled,
            &Texture {
                width: 256,
                height: 128,
                rgb: vec![0; 256 * 128 * 3]
            },
            3
        )
        .is_err()
    );
    assert!(atlas::bake(&tiled, &[], 512, 4).is_err());
}

#[test]
fn paint_all_generators() {
    let items = scene(
        "mat t FFFFFF 0 .4 checker;box base 1 2 3 .04;cylinder post .5 1;cone tip .5 0 1;sphere orb 1;torus cut 1 .2;extrude E 1 0,0 1,0 1,1 0,1;lathe vase 12 .5,0 .3,1 .4,1.2;tube cable .2 12 0,0,0 0,0,1 1,0,2;loft taper 0:-1,-1:1,-1:1,1:-1,1 2:-.5,-.5:.5,-.5:.5,.5:-.5,.5;paint * t",
    );
    let packed = atlas::unwrap(&items, 512, 3).unwrap();
    let t = atlas::bake(&items, &packed, 512, 3).unwrap();
    let items = apply(&items, &packed, t);
    let kit = atlas::kit(&items, 512, 3).unwrap();
    assert_eq!(image(&kit, "base.png").len(), 512 * 512 * 3);
}

#[test]
fn assembly_texture_transfer() {
    let size: u32 = std::env::var("JOLTCAD_ATLAS_SIZE")
        .ok()
        .map(|s| s.parse().unwrap())
        .unwrap_or(1024);
    for (name, src) in [
        ("radio", include_str!("../examples/radio.forge")),
        ("lamp", include_str!("../examples/lamp.forge")),
    ] {
        let items = scene(src);
        let time = Instant::now();
        let packed = atlas::unwrap(&items, size, 4).unwrap();
        eprintln!("{name}: unwrap {:?}", time.elapsed());
        let t = atlas::bake(&items, &packed, size, 4).unwrap();
        let items = apply(&items, &packed, t);
        let kit = atlas::kit(&items, size, 4).unwrap();
        eprintln!("{name}: total {:?}", time.elapsed());
        let meta: Value =
            serde_json::from_slice(&kit.iter().find(|(n, _)| n == "manifest.json").unwrap().1)
                .unwrap();
        assert_eq!(meta["unsampled_islands"], 0);
        assert_eq!(meta["objects"][0]["islands"][0]["index"], 0);
        let base = Texture {
            width: size,
            height: size,
            rgb: image(&kit, "base.png"),
        };
        let stable = atlas::paint(&items, &base, 4).unwrap();
        assert_eq!(items[0].1.mat.texture.as_ref().unwrap().rgb, stable.rgb);
        if let Ok(dir) = std::env::var("JOLTCAD_ATLAS_OUT") {
            let path = Path::new(&dir).join(name);
            std::fs::create_dir_all(&path).unwrap();
            for (key, data) in kit {
                std::fs::write(path.join(key), data).unwrap()
            }
            let preview = joltcad::view::render(
                &items.into_iter().map(|(_, d)| d).collect::<Vec<_>>(),
                850,
                720,
                29.,
                17.,
            )
            .unwrap();
            std::fs::write(path.join("preview.png"), preview).unwrap();
        }
    }
}

#[test]
fn example_session_preserves_texels_and_reflectivity() {
    use joltcad::session::{Request, Session};
    let root = std::env::temp_dir().join(format!(
        "joltcad-atlas-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("sample.forge");
    let mut session = Session::open(&path).unwrap();
    let doc = include_str!("../docs/atlas.md");
    let commands: Vec<_> = doc
        .lines()
        .filter(|line| line.starts_with("{\"code\""))
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect();
    assert_eq!(commands.len(), 4);
    let run = |s: &mut Session, code: &str| {
        s.apply(Request {
            code,
            ..Default::default()
        })
        .unwrap()
    };
    for command in &commands[..2] {
        run(&mut session, command["code"].as_str().unwrap());
    }
    let original = session.scene().items();
    std::fs::copy(root.join("PaintKit/base.png"), root.join("paint-v1.png")).unwrap();
    for command in &commands[2..] {
        run(&mut session, command["code"].as_str().unwrap());
    }
    let reopened = Session::open(&path).unwrap();
    let result = reopened.scene().items();
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].mat.metallic, 0.12);
    assert_eq!(result[0].mat.roughness, 0.46);
    assert!(Arc::ptr_eq(
        result[0].mat.texture.as_ref().unwrap(),
        result[1].mat.texture.as_ref().unwrap()
    ));
    assert_eq!(
        original[0].mat.texture.as_ref().unwrap().rgb,
        result[0].mat.texture.as_ref().unwrap().rgb
    );
    run(&mut session, "uvflip body v 0");
    let changed = session.scene().items();
    assert_ne!(changed[0].mesh.uvs, result[0].mesh.uvs);
    assert_eq!(changed[1].mesh.uvs, result[1].mesh.uvs);
    run(&mut session, "uvflip body v 0");
    let restored = session.scene().items();
    for (&before, &after) in original[0].mesh.uvs.iter().zip(&restored[0].mesh.uvs) {
        assert!(
            (before[0] - after[0])
                .abs()
                .max((before[1] - after[1]).abs())
                < 1e-6
        )
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn thin_folded_plates_unwrap_without_a_flat_triangle() {
    let items = scene(
        "mesh plate 0,-0.10282,-.004 0.07,-0.02056,-.012 0,0.12339,0.0338 -0.07,-0.02056,-.012 0,-0.01028,0.026 0,0.02056,-.03 / 0,1,4 1,2,4 2,3,4 3,0,4 1,0,5 2,1,5 3,2,5 0,3,5 @0.1,-0.59,2.28121 ^0,30,0;unwrap plate",
    );
    let m = &items[0].1.mesh;
    for t in m.indices.as_chunks::<3>().0 {
        let [p, q, r] = t.map(|i| glam::Vec2::from(m.uvs[i as usize]));
        assert!((q - p).perp_dot(r - p).abs() > 1e-6, "{t:?}");
    }
}

#[test]
fn a_small_wing_nut_unwraps() {
    let items = scene(
        "limb ear 6 -0.00275,0.00119,0.006,0.0024,0.0032 -0.00872,0.00377,0.0105,0.0017,0.0042 -0.01515,0.00654,0.0165,0.0015,0.0045 @-0.10424,-0.14986,0.0211 ^0.25419,0.04996,0;unwrap ear",
    );
    let m = &items[0].1.mesh;
    assert_eq!(m.indices.len(), 180);
    let area = |t: &[u32; 3]| {
        let [p, q, r] = t.map(|i| glam::Vec2::from(m.uvs[i as usize]));
        (q - p).perp_dot(r - p).abs()
    };
    let flat = (m.indices.as_chunks::<3>().0.iter()).filter(|t| area(t) == 0.);
    assert_eq!(flat.count(), 0);
}
