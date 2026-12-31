use glam::{Mat4, Vec3};
use joltcad::{
    Draw, Mesh, Scene, atlas,
    session::{Request, Session},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

fn make(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}
fn query(s: &Scene, code: &str) -> String {
    s.batch(code, Path::new(".")).unwrap().2
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        // Clocks can be too coarse to tell two tests apart.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "jolt-texture-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

// An intentionally split open test coupon. Faces share physical positions
// across the cut, while their UVs are separated by a gap.
fn coupon(mirror: bool) -> Draw {
    let mut d = make("box strip 1 1 1").items().remove(0);
    let profile = [
        (-0.5, 0.),
        (-0.125, 0.),
        (0., -0.125),
        (0.125, 0.),
        (0.20, 0.),
        (0.25, 0.05),
        (0.275, 0.06),
        (0.30, 0.05),
        (0.35, 0.),
        (0.50, 0.),
    ];
    let mut m = Mesh::default();
    for w in profile.windows(2) {
        let (a, b) = (w[0], w[1]);
        let first = m.positions.len() as u32;
        for ((x, z), y) in [(a, 0.), (b, 0.), (b, 1.), (a, 1.)] {
            m.positions.push([x, y, z]);
            m.uvs.push([
                0.5 + x * 0.875 + if a.0 < 0. { -0.03125 } else { 0.03125 },
                y,
            ]);
            m.normals.push([0., 0., 1.]);
        }
        m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    d.mesh = Arc::new(m);
    if mirror {
        d.matrix = Mat4::from_scale(Vec3::new(-1., 1., 1.))
    }
    d
}
#[test]
fn physical_masks_separate_flat_groove_and_rounded_ridge_across_seams() {
    for (size, mirror) in [(1024, false), (2048, true)] {
        let mask = atlas::cavity(&[("strip".into(), coupon(mirror))], size, 4, 25., 1.).unwrap();
        let side = size as usize;
        let sample = |x: usize| mask.rgb.as_chunks::<3>().0[side / 2 * side + x];
        assert_eq!(sample(side / 4), [0, 0, 255]);
        let left = side * 15 / 32;
        let right = side * 17 / 32;
        let groove = sample(left - 1);
        assert!(
            groove[0] > 220 && groove[1] == 0 && groove[2] == 255,
            "groove {groove:?}"
        );
        assert_eq!(groove, sample(right));
        assert_eq!(sample(left + 3), [groove[0], 0, 0]);
        assert_eq!(sample(left + 4), [0; 3]);
        let crest = sample(right + (side as f32 * 0.875 * 0.275) as usize);
        assert!(
            crest[0] == 0 && crest[1] > 90 && crest[2] == 255,
            "crest {crest:?}"
        );
    }
}
#[test]
fn cavity_replaces_composite_preserves_source_and_stages_outputs() {
    let code = "mat iron 777777 .7 .4 brushed;box plate 1 .5 .1 :iron;unwrap plate 128 5";
    let s = make(code);
    let base = s.items()[0].mat.texture.clone().unwrap();
    let cmd = "cavity plate 128 50 ridge=.6 padding=4";
    let t = s.batch(cmd, Path::new(".")).unwrap().0.unwrap();
    let baked = t.items()[0].mat.texture.clone().unwrap();
    assert_ne!(baked.rgb, base.rgb);
    let again = t.batch(cmd, Path::new(".")).unwrap().0.unwrap();
    assert_eq!(
        again.items()[0].mat.texture.as_ref().unwrap().rgb,
        baked.rgb
    );
    let restored = again
        .batch("cavity plate off", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert_eq!(
        restored.items()[0].mat.texture.as_ref().unwrap().rgb,
        base.rgb
    );
    let raw = t.glb(None).unwrap();
    assert!(raw.windows(8).any(|p| p == b"\x89PNG\r\n\x1a\n"));
    let temp = Temp::new();
    let args = [
        "texkit",
        "cavity",
        "plate",
        "bakes",
        "128",
        "50",
        "ridge=.6",
        "composite=on",
    ];
    let mut session = Session::open(&temp.0.join("test.forge")).unwrap();
    session
        .apply(Request {
            code: &format!("{code};{cmd}"),
            ..Default::default()
        })
        .unwrap();
    session
        .apply(Request {
            code: &args.join(" "),
            ..Default::default()
        })
        .unwrap();
    for file in [
        "base.png",
        "recess.png",
        "ridge.png",
        "coverage.png",
        "composite.png",
        "manifest.json",
    ] {
        assert!(temp.0.join("bakes").join(file).is_file(), "{file}");
    }
    assert!(
        session
            .apply(Request {
                code: &args.join(" "),
                ..Default::default()
            })
            .is_err()
    );
    for args in [
        "0 50",
        "128 NaN",
        "128 1 falloff=inf",
        "128 1 padding=33",
        "128 1 ridge=1.1",
        "128 1 radius=1",
        "128 50 ridge=.1 ridge=.2",
    ] {
        assert!(
            s.batch(&format!("cavity plate {args}"), &temp.0).is_err(),
            "{args}"
        );
    }
    assert_eq!(s.items()[0].mat.texture.as_ref().unwrap().rgb, base.rgb);
}

fn metric(report: &str, key: &str) -> f64 {
    report
        .split_whitespace()
        .find_map(|part| part.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("missing {key} in {report}"))
        .parse()
        .unwrap()
}

#[test]
fn density_and_stretch_are_independent_and_physical() {
    let s = make("box steel .2 .4 .1;tilemap steel 64,320");
    let r = query(&s, "uvcheck steel size=512");
    assert!(
        r.contains("stretch=warn") && r.contains("density=pass") && r.contains("collapsed=0"),
        "{r}"
    );
    assert!((metric(&r, "p95") - 5.).abs() < 0.001);
    assert!(
        s.batch("uvcheck steel size=512 strict", Path::new("."))
            .is_err()
    );
    let report = query(&s, "uvcheck steel size=512 grain=u,5 strict");
    assert!(report.contains("stretch=pass") && report.contains("major_xyz="));
    assert!(query(&s, "uvcheck steel size=64 grain=u,5").contains("density=low"));
    let r = query(
        &s,
        "uvcheck steel size=512 grain=u,5 normal=x,.99 band=z,0,.025 strict",
    );
    assert!((metric(&r, "area_cm2") - 200.).abs() < 0.01, "{r}");
}

fn glb(bytes: &[u8]) -> (serde_json::Value, &[u8]) {
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&bytes[20..20 + n]).unwrap(),
        &bytes[28 + n..],
    )
}
fn attr<const N: usize>(doc: &serde_json::Value, bin: &[u8], m: usize, key: &str) -> Vec<[f32; N]> {
    let a = doc["meshes"][m]["primitives"][0]["attributes"][key]
        .as_u64()
        .unwrap() as usize;
    let accessor = &doc["accessors"][a];
    let view = &doc["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let size = accessor["count"].as_u64().unwrap() as usize * 4 * N;
    bin[start..start + size]
        .chunks_exact(4 * N)
        .map(|v| {
            std::array::from_fn(|i| f32::from_le_bytes(v[4 * i..4 * i + 4].try_into().unwrap()))
        })
        .collect()
}

#[test]
fn physical_mapping_survives_link_scales_export_and_keeps_other_uvs() {
    let s = make(
        "mat steel FFFFFF .8 .4 brushed;box part 1 .4 .1 :steel;copy part badge;tilemap part 64 frame=surface angle=23;link part part2;scale part2 3 2 .5;mirror part part3 x;scale part3 -2 .2 .1;tilemap part3 64 offset=.25,.75;require",
    );
    let raw = s.glb(None).unwrap();
    let (doc, bin) = glb(&raw);
    let draws = s.draws();
    assert_eq!(
        draws[0].1.mesh.uvs,
        make("box badge 1 .4 .1").items()[0].mesh.uvs
    );
    for (name, d) in draws.iter().skip(1) {
        let node = doc["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == *name)
            .unwrap();
        let mesh = node["mesh"].as_u64().unwrap() as usize;
        let uv = attr::<2>(&doc, bin, mesh, "TEXCOORD_0");
        let xyz = attr::<3>(&doc, bin, mesh, "POSITION");
        for t in d.mesh.indices.as_chunks::<3>().0 {
            let [a, b, _] = t.map(|i| glam::Vec2::from(uv[i as usize]));
            let [p, q, _] = t.map(|i| {
                let [x, z, y] = xyz[i as usize];
                d.matrix.transform_point3(Vec3::new(x, -y, z))
            });
            let period = p.distance(q) * 1000. / a.distance(b);
            assert!((period - 64.).abs() < 0.001, "{name}: repeat={period}");
        }
    }
    let t = s
        .batch(
            "tilemap badge 64 set=2;uvset badge save 1;uvset badge use 2;uvset badge use 1",
            Path::new("."),
        )
        .unwrap()
        .0
        .unwrap();
    assert_eq!(s.items()[0].mesh.uvs, t.items()[0].mesh.uvs);
}

#[test]
fn strip_scale_ignores_station_count_and_length() {
    let s = make(
        "taper grip 0,.03,.01 .02,.03,.01 .5,.03,.01;stripmap grip 64 seam=2 anchor=1 angle=90",
    );
    let cmd = "uvcheck grip size=512 normal=y,.95 strict";
    for report in [
        query(&s, cmd),
        s.batch(
            &format!(
                "reshape grip taper 0,.03,.01 .01,.03,.01 .1,.03,.01 .8,.03,.01 1.2,.03,.01;{cmd}"
            ),
            Path::new("."),
        )
        .unwrap()
        .2,
    ] {
        assert!(
            (metric(&report, "texels/mm") - 8.).abs() < 0.0001,
            "{report}"
        );
        assert!(metric(&report, "p95") < 1.001);
    }
}

#[test]
#[ignore = "local ModelingAudit original source under dist/Showdown"]
fn moonsteel_original_and_distance_mapping() {
    let text = fs::read_to_string("dist/Showdown/sword/joltcad/source.jolt").unwrap();
    let code = text
        .lines()
        .filter(|line| {
            line.starts_with("mat Moonsteel ")
                || line.split_whitespace().nth(1) == Some("Blade.Whet")
        })
        .collect::<Vec<_>>()
        .join(";");
    let s = make(&code);
    let cmd = "uvcheck Blade.Whet* size=1024 scale=1.2 band=z,.61,1.01 normal=y,.65";
    let old = query(&s, cmd);
    println!("Moonsteel original {old}");
    assert!(
        old.contains("stretch=warn") && old.contains("collapsed=0") && old.contains("density=low")
    );
    assert!((metric(&old, "p95") - 95.81171).abs() < 0.001);
    for density in [1.788906, 8., 16.] {
        let result = s
            .batch(
                &format!(
                    "stripmap Blade.Whet* {} anchor=1 offset=.5,0;{cmd} strict",
                    1228.8 / density
                ),
                Path::new("."),
            )
            .unwrap()
            .2;
        println!("Moonsteel {density} {result}");
        assert!(metric(&result, "p95") < 1.25);
        assert!((metric(&result, "texels/mm") / density - 1.).abs() < 0.05);
    }
}

#[test]
fn mirrored_tangent_basis_and_green_conversion_round_trip() {
    let s = make(
        "mat brushed FFFFFF .8 .4;wear brushed 177 64 .4;sphere ball .3 16 8 :brushed;mirror ball reverse x;uvflip ball u;box seam 1 .2 .2 :brushed;tangentcheck * strict",
    );
    let raw = s.glb(None).unwrap();
    let (doc, bin) = glb(&raw);
    for (index, mesh) in doc["meshes"].as_array().unwrap().iter().enumerate() {
        let normals = attr::<3>(&doc, bin, index, "NORMAL");
        let tangents = attr::<4>(&doc, bin, index, "TANGENT");
        assert_eq!(normals.len(), tangents.len(), "{mesh}");
        for ([x, y, z, sign], n) in tangents.into_iter().zip(normals) {
            let t = Vec3::new(x, y, z);
            assert!(t.dot(Vec3::from(n)).abs() < 1e-5 && (t.length() - 1.).abs() < 1e-5);
            assert!(sign == 1. || sign == -1.);
        }
    }
    let orig = s.items()[0].mat.maps.normal.clone().unwrap();
    let converted = s
        .batch("normaly ball flip", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let normal = converted.items()[0].mat.maps.normal.clone().unwrap();
    for (a, b) in orig
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .zip(normal.rgb.as_chunks::<3>().0)
    {
        assert_eq!([a[0], 255 - a[1], a[2]], *b);
    }
    assert_eq!(
        converted.items()[1].mat.maps.normal.as_ref().unwrap().rgb,
        orig.rgb
    );
    let restored = converted
        .batch("normaly ball flip", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert_eq!(
        restored.items()[0].mat.maps.normal.as_ref().unwrap().rgb,
        orig.rgb
    );
}

#[test]
fn local_seams_names_pins_and_unrelated_guard_edit() {
    let code = "mat leather C28054 0 .6 linen;cylinder grip .05 .35 16 :leather;stripmap grip 100 seam=4;uvname grip 0 hide;box guard .1 .4 .1;uvname guard 1 edge;uvseam guard 0,2";
    let s = make(code);
    let t = s
        .batch("uvcut guard;uvislands guard", Path::new("."))
        .unwrap();
    let split = t.0.unwrap();
    let n = metric(&query(&s, "uvislands guard"), "islands");
    assert_eq!(metric(&t.2, "islands"), n + 1.);
    assert!(t.2.contains("guard#edge"));
    let t=split.batch("uvstitch guard 0,2;uvedit guard edge align v 2,0;uvedit guard edge mirror u;uvpin guard 4;uvedit guard edge relax 5;require",Path::new(".")).unwrap().0.unwrap();
    assert_eq!(metric(&query(&t, "uvislands guard"), "islands"), n);
    assert!(query(&t, "uvislands grip").contains("grip#hide"));
    let old = s.selected("grip").unwrap().remove(0).1.mesh;
    let new = t.selected("grip").unwrap().remove(0).1.mesh;
    assert_eq!(old.uvs, new.uvs);
    assert!(Arc::ptr_eq(&old, &new));
    assert!(
        t.batch("uvedit guard edge straighten 0 1 2", Path::new("."))
            .is_err()
    );
    assert!(s.batch("uvseam guard 10000,1", Path::new(".")).is_err());
}

#[test]
fn paged_packing_reserves_unchanged_islands_and_writes_tiles() {
    let temp = Temp::new();
    let mut session = Session::open(&temp.0.join("test.forge")).unwrap();
    let code = "box a .02 .02 .02;box b .02 .02 .02;uvdensity b secondary .9;uvpack * 128 2 mip=3 pages=8 tiles=on;uvreserve a 0 on";
    session
        .apply(Request {
            code,
            ..Default::default()
        })
        .unwrap();
    let original = session
        .scene()
        .batch("uvset a use 1", &temp.0)
        .unwrap()
        .0
        .unwrap()
        .items()[0]
        .mesh
        .clone();
    let code = "scale b 1.05 1 1;uvbudget * 128 2 mip=3 pages=8 tiles=on;uvpack * 128 2 mip=3 pages=8 tiles=on";
    let report = session
        .apply(Request {
            code,
            ..Default::default()
        })
        .unwrap()
        .text;
    assert!(
        report.contains("pages=2")
            && report.contains("gutter=8")
            && report.contains("reserved_or_kept=2"),
        "{report}"
    );
    let packed = session
        .scene()
        .batch("uvset a use 1", &temp.0)
        .unwrap()
        .0
        .unwrap()
        .items()[0]
        .mesh
        .clone();
    assert_eq!(original.uvs, packed.uvs);
    session
        .apply(Request {
            code: "texkit pages * pages",
            ..Default::default()
        })
        .unwrap();
    for id in [1001, 1002] {
        assert!(temp.0.join(format!("pages/Base.{id}.png")).is_file())
    }
    let meta: serde_json::Value =
        serde_json::from_slice(&fs::read(temp.0.join("pages/manifest.json")).unwrap()).unwrap();
    let pixels = (0..2)
        .map(|i| {
            read_png(&temp.0.join(format!("pages/mask_{i}.png")))
                .iter()
                .filter(|&&v| v != 0)
                .count()
        })
        .sum::<usize>();
    assert_eq!(pixels, metric(&report, "visible_pixels") as usize);
    assert_eq!(meta["visible_pixels"], pixels);
    assert_eq!(meta["page_by_face"]["a"].as_array().unwrap().len(), 12);
    assert_eq!(meta["page_by_face"]["b"].as_array().unwrap().len(), 12);
    for code in [
        "uvpack * 128 2 mip=3",
        "uvpack * 128 2 mip=3 pages=8 tiles=on set=2",
        "uvpack * 64 1e6",
    ] {
        assert!(session.scene().batch(code, &temp.0).is_err(), "{code}");
    }
    let stack = make("box a .02 .02 .02;copy a b;uvpack * 128 2 overlap=identical");
    assert!(query(&stack, "uvbudget * 128 2 overlap=identical").contains("stacked=2"));
}

#[test]
fn paired_projection_filters_neighbors_writes_review_maps_and_rejects_small_cage() {
    let temp = Temp::new();
    let mut sess = Session::open(&temp.0.join("projection.forge")).unwrap();
    let code = "mat red FF0000 .7 .25;mat blue 0000FF .3 .75;box low1 .02 .02 .002;box high1 .021 .021 .0022 :red;copy low1 low2 @0,0,.003;copy high1 high2 @0,0,.003 :blue;copy low1 cage;scale cage 1.001 1.001 1.001;bakepair a low1 high1 group=wings;bakepair b low2 high2 group=wings;bakepair tiny low1 high1 cage=cage";
    sess.apply(Request {
        code,
        ..Default::default()
    })
    .unwrap();
    let s = sess.scene();
    let check = query(
        s,
        "projectioncheck @wings 64 5 channels=normal,color,roughness,metallic samples=4",
    );
    assert!(metric(&check, "filtered_neighbors") > 0., "{check}");
    assert_eq!(metric(&check, "missed"), 0., "{check}");
    let baked = s
        .batch("multibake @wings 64 5 samples=4;require", &temp.0)
        .unwrap()
        .0
        .unwrap();
    for (name, color) in [("low1", [255, 0, 0]), ("low2", [0, 0, 255])] {
        let material = baked.selected(name).unwrap().remove(0).1.mat;
        assert!(
            material
                .texture
                .unwrap()
                .rgb
                .as_chunks::<3>()
                .0
                .iter()
                .all(|&px| px == color)
        );
        assert!(material.maps.roughness.unwrap().is_grayscale());
        assert!(material.maps.metallic.unwrap().is_grayscale());
        assert_eq!(material.maps.normal.unwrap().width, 64);
    }
    let report = query(s, "projectioncheck tiny 64 5 channels=color");
    assert!(
        metric(&report, "missed") > 0. && report.contains("expand cage locally"),
        "{report}"
    );
    let err = s
        .batch("multibake tiny 64 5 channels=color", &temp.0)
        .unwrap_err();
    assert!(
        err.contains("face=") && err.contains("expand cage"),
        "{err}"
    );
    assert!(s.selected("low1").unwrap()[0].1.mat.texture.is_none());
    sess.apply(Request {
        code: "texkit projection @wings detailed 64 5 range=30 rays=4 samples=4",
        ..Default::default()
    })
    .unwrap();
    let folder = temp.0.join("detailed");
    for kind in [
        "color",
        "normal",
        "roughness",
        "metallic",
        "bent",
        "occlusion",
        "height",
        "curvature",
        "id",
        "thickness",
    ] {
        assert!(folder.join(format!("a.{kind}.png")).is_file());
        assert!(folder.join(format!("a.{kind}.miss.png")).is_file());
    }
    for kind in ["padding", "wrong_surface", "filtered_neighbors", "coverage"] {
        assert!(folder.join(format!("b.{kind}.png")).is_file());
    }
    assert!(
        sess.apply(Request {
            code: "texkit projection @wings invalid 4096 5 samples=9",
            ..Default::default()
        })
        .is_err()
    );
    assert!(!temp.0.join("invalid").exists());
}

fn write_png(path: &Path, size: u32, rgb: &[u8]) {
    let mut enc = png::Encoder::new(fs::File::create(path).unwrap(), size, size);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgb).unwrap();
}

#[test]
fn reversible_local_layers_keep_every_other_pixel_identical() {
    let temp = Temp::new();
    let mut session = Session::open(&temp.0.join("art.forge")).unwrap();
    session
        .apply(Request {
            code: "mat shell 737373;box a .1 .1 .1 :shell;stroke a base fill 737373 size=64",
            ..Default::default()
        })
        .unwrap();
    let image = |s: &Scene| s.items()[0].mat.texture.clone().unwrap();
    let blank = image(session.scene());
    let mut stencil = vec![0; 64 * 64 * 3];
    for y in 10..17 {
        for x in 4..15 {
            stencil.as_chunks_mut::<3>().0[y * 64 + x] = [255; 3]
        }
    }
    write_png(&temp.0.join("stencil.png"), 64, &stencil);
    session
        .apply(Request {
            code: "stroke a badge path FF3300 3 2,14 17,14 stencil=stencil.png",
            ..Default::default()
        })
        .unwrap();
    let original = image(session.scene());
    assert_ne!(original.rgb, blank.rgb);
    for ((&a, &b), &mask) in original.rgb.iter().zip(&blank.rgb).zip(&stencil) {
        if mask == 0 {
            assert_eq!(a, b)
        }
    }
    session
        .apply(Request {
            code: "stroke a badge fill 5588EE stencil=stencil.png;stroke a badge opacity .4",
            ..Default::default()
        })
        .unwrap();
    let replacement = image(session.scene());
    assert_ne!(replacement.rgb, original.rgb);
    let revision = session.revision().to_owned();
    session
        .apply(Request {
            code: "undo",
            revision: Some(&revision),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(image(session.scene()).rgb, original.rgb);
    session
        .apply(Request {
            code: "stroke a badge hide",
            ..Default::default()
        })
        .unwrap();
    assert_eq!(image(session.scene()).rgb, blank.rgb);
    session.apply(Request{code:"stroke a badge show;stroke a clone clone -20,0 4 29,13;stroke a tint vertex 4,44FFFF 5,FFFFFF faces=2,3;stroke a icon project stencil.png 0,-.05,0 0,-1,0 0,0,1 90 90;stroke a tint remove",..Default::default()}).unwrap();
    assert!(query(session.scene(), "strokes a").contains("layers=4"));
}
#[test]
fn repair_catches_shift_and_never_changes_protected_pixels() {
    let temp = Temp::new();
    let mut source = vec![80; 128 * 128 * 3];
    for y in 20..35 {
        for x in 19..31 {
            if x < 22 || y < 22 || y == 26 {
                source.as_chunks_mut::<3>().0[y * 128 + x] = [244, 224, 116];
            }
        }
    }
    write_png(&temp.0.join("rune.png"), 128, &source);
    let mut session = Session::open(&temp.0.join("repair.forge")).unwrap();
    session
        .apply(Request {
            code: "mat artwork FFFFFF 0 .5 rune.png;box badge .1 .1 .1 :artwork",
            ..Default::default()
        })
        .unwrap();
    session
        .apply(Request {
            code: "texkit repair badge kit rect=65,20,8,6 landmarks=24,26,10",
            ..Default::default()
        })
        .unwrap();
    for file in [
        "base",
        "uv",
        "guide",
        "parts",
        "depth",
        "normals",
        "front",
        "profile",
        "oblique",
        "allowed",
        "protected",
    ] {
        assert!(temp.0.join("kit").join(format!("{file}.png")).is_file())
    }
    fs::copy(temp.0.join("kit/allowed.png"), temp.0.join("allow.png")).unwrap();
    let mut moved = source.clone();
    for row in moved.as_chunks_mut::<{ 128 * 3 }>().0 {
        row.rotate_right(9)
    }
    write_png(&temp.0.join("moved.png"), 128, &moved);
    let failed = session
        .apply(Request {
            code: "texrepair badge moved.png allow.png landmarks=24,26,10",
            ..Default::default()
        })
        .err()
        .unwrap();
    assert!(
        failed.contains("landmark") && failed.contains("dx=3"),
        "{failed}"
    );
    let mut edit = source.clone();
    for y in 10..40 {
        for x in 60..100 {
            edit.as_chunks_mut::<3>().0[y * 128 + x] = [200, 10, 10]
        }
    }
    write_png(&temp.0.join("edit.png"), 128, &edit);
    session
        .apply(Request {
            code: "texrepair badge edit.png allow.png landmarks=24,26,10 seam=0",
            ..Default::default()
        })
        .unwrap();
    let result = session.scene().items()[0].mat.texture.clone().unwrap();
    for (i, &px) in result.rgb.as_chunks::<3>().0.iter().enumerate() {
        let ok = (65..73).contains(&(i % 128)) && (20..26).contains(&(i / 128));
        assert_eq!(
            px,
            if ok {
                [200, 10, 10]
            } else {
                source.as_chunks::<3>().0[i]
            }
        );
    }
}

fn read_png(path: &Path) -> Vec<u8> {
    let mut reader = png::Decoder::new(fs::File::open(path).unwrap())
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut bytes).unwrap();
    bytes
}

#[test]
fn mip_filtering_integrates_linear_light_normals_roughness_and_coverage() {
    let dir = Temp::new();
    let mut base = Vec::new();
    let mut normal = Vec::new();
    let mut alpha = Vec::new();
    for i in 0..64 * 64 {
        base.extend(if i % 2 == 0 { [255; 3] } else { [0; 3] });
        normal.extend(if i % 2 == 0 {
            [230, 128, 204]
        } else {
            [25, 128, 204]
        });
        alpha.extend(if i % 64 < 32 { [255; 3] } else { [0; 3] });
    }
    for (name, pixels) in [("base", base), ("normal", normal), ("alpha", alpha)] {
        write_png(&dir.0.join(format!("{name}.png")), 64, &pixels);
    }
    let mut session = Session::open(&dir.0.join("filter.forge")).unwrap();
    session
        .apply(Request {
            code: "mat tile FFFFFF 0 .1 base.png;maps tile normal.png - -;box part 1 1 1 :tile",
            ..Default::default()
        })
        .unwrap();
    session
        .apply(Request {
            code: "texkit mips part chain alpha=alpha.png aniso=8",
            ..Default::default()
        })
        .unwrap();
    let root = dir.0.join("chain");
    let doc: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(doc["levels"].as_array().unwrap().len(), 7);
    for i in 0..6 {
        assert_eq!(doc["levels"][i]["alpha_coverage"], 0.5);
    }
    assert_eq!(read_png(&root.join("base_1.png"))[..3], [188; 3]);
    assert!(read_png(&root.join("roughness_1.png"))[0] > 90);
    let n = read_png(&root.join("normal_1.png"));
    assert!(n[2] >= 254 && n[0].abs_diff(128) <= 1 && n[1].abs_diff(128) <= 2);
    assert!(root.join("pullback_6.png").is_file());
    assert!(
        session
            .apply(Request {
                code: "texkit mips part invalid aniso=17",
                ..Default::default()
            })
            .is_err()
    );
}

#[test]
fn calibrated_review_keeps_source_and_renders_each_face_and_tip() {
    let temp = Temp::new();
    let mut session = Session::open(&temp.0.join("study.forge")).unwrap();
    session.apply(Request{code:"mat steel 8BAAC3 .8 .25 brushed;taper blade 0,.04,.008 .02,.04,.008 .4,.04,.008 :steel;box guard .1 .02 .02;uv blade 1.2 1.2",..Default::default()}).unwrap();
    let original = session.revision().to_owned();
    session
        .apply(Request {
            code: "texkit review blade kit ppi=127 anchor=1 normal=y,.9 equal=2 angle=45",
            ..Default::default()
        })
        .unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(temp.0.join("kit/manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["pixels_per_meter"], 5000.);
    for (i, target) in [2., 8., 16.].into_iter().enumerate() {
        let variant = &manifest["variants"][i];
        assert!((variant["measured_texels_mm"].as_f64().unwrap() / target - 1.).abs() < 0.001);
        for view in variant["views"].as_array().unwrap() {
            let path = temp.0.join("kit").join(view["file"].as_str().unwrap());
            let reader = png::Decoder::new(fs::File::open(path).unwrap())
                .read_info()
                .unwrap();
            assert_eq!(reader.info().pixel_dims.unwrap().xppu, 5000);
            assert_eq!((reader.info().width, reader.info().height), (376, 218));
        }
    }
    assert!(temp.0.join("kit/review.png").exists());
    session
        .apply(Request {
            code: "texkit flat blade unlit size=128",
            ..Default::default()
        })
        .unwrap();
    assert!(temp.0.join("unlit/oblique.png").exists());
    assert_eq!(original, session.revision());
}

#[test]
fn gltf_basis_points_up_in_a_top_origin_uv_image() {
    // UV coordinates increase down the image. A +Y tangent-space normal
    // therefore points along *decreasing* V after glTF import.
    for flip in [false, true] {
        let u = if flip { -1. } else { 1. };
        let triangle = Mesh {
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            normals: vec![[0., 0., 1.]; 3],
            uvs: vec![[0., 0.], [u, 0.], [0., 1.]],
            indices: vec![0, 1, 2],
        };
        for [x, y, z, sign] in atlas::tangents(&triangle).unwrap() {
            let tangent = Vec3::new(x, y, z);
            assert_eq!(tangent, Vec3::X * u);
            assert_eq!(Vec3::Z.cross(tangent) * sign, -Vec3::Y);
        }
    }
}

#[test]
fn simultaneous_uv_channels_preserve_painted_primary_and_mesh_topology() {
    let root = Temp::new();
    let path = root.0.join("channels.forge");
    let mut session = Session::open(&path).unwrap();
    let setup = "mat iron C3BDD2 .8 .25 brushed;box plate .1 .04 .02 :iron;unwrap plate 128 4;tilemap plate 12 frame=surface angle=31 set=2;uvpack plate 256 .65 set=1";
    session
        .apply(Request {
            code: setup,
            ..Default::default()
        })
        .unwrap();
    let mesh = session.scene().items()[0].mesh.clone();
    let output = "texkit channels plate UVs sets=2,1";
    session
        .apply(Request {
            code: output,
            ..Default::default()
        })
        .unwrap();
    let bytes = fs::read(root.0.join("UVs/channels.glb")).unwrap();
    let (doc, bin) = glb(&bytes);
    let primitive = &doc["meshes"][0]["primitives"][0];
    let accessor = &doc["accessors"][primitive["indices"].as_u64().unwrap() as usize];
    let view = &doc["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
    assert_eq!(accessor["componentType"], 5123);
    let start = view["byteOffset"].as_u64().unwrap() as usize;
    let indices = bin[start..start + 2 * mesh.indices.len()]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair) as usize)
        .collect::<Vec<_>>();
    for (output_id, source_id) in [0, 2, 1].into_iter().enumerate() {
        let coords = attr::<2>(&doc, bin, 0, &format!("TEXCOORD_{output_id}"));
        let expected = if source_id == 0 {
            mesh.clone()
        } else {
            session
                .scene()
                .batch(&format!("uvset plate use {source_id}"), &root.0)
                .unwrap()
                .0
                .unwrap()
                .items()[0]
                .mesh
                .clone()
        };
        for (&v, &i) in expected.indices.iter().zip(&indices) {
            assert_eq!(expected.uvs[v as usize], coords[i]);
        }
    }
    assert!(Arc::ptr_eq(&mesh, &session.scene().items()[0].mesh));
    drop(session);
    let mut reopened = Session::open(&path).unwrap();
    reopened
        .apply(Request {
            code: "texkit channels plate Replay sets=2,1",
            ..Default::default()
        })
        .unwrap();
    assert_eq!(fs::read(root.0.join("Replay/channels.glb")).unwrap(), bytes);
    for opts in ["sets=1,1", "sets=8", "sets=3", "sets=1,0"] {
        assert!(
            reopened
                .apply(Request {
                    code: &format!("texkit channels plate invalid {opts}"),
                    ..Default::default()
                })
                .is_err()
        );
        assert!(!root.0.join("invalid").exists());
    }
}

#[test]
fn cavity_composite_survives_gltf_and_flat_review_mirrored_uvs() {
    let root = Temp::new();
    let mut session = Session::open(&root.0.join("lip.forge")).unwrap();
    let setup = "mat rail 888888;box lip .12 .04 .025 .005 6 :rail;unwrap lip 256 4;uvflip lip u;scale lip -1 1 1;cavity lip 256 2 ridge=.3 padding=4";
    session
        .apply(Request {
            code: setup,
            ..Default::default()
        })
        .unwrap();
    let bytes = session.scene().glb(None).unwrap();
    let (doc, bin) = glb(&bytes);
    let primitive = &doc["meshes"][0]["primitives"][0];
    let mat = &doc["materials"][primitive["material"].as_u64().unwrap() as usize];
    let tex = mat["pbrMetallicRoughness"]["baseColorTexture"]["index"]
        .as_u64()
        .unwrap() as usize;
    let img = doc["textures"][tex]["source"].as_u64().unwrap() as usize;
    let view = &doc["bufferViews"][doc["images"][img]["bufferView"].as_u64().unwrap() as usize];
    let start = view["byteOffset"].as_u64().unwrap() as usize;
    let size = view["byteLength"].as_u64().unwrap() as usize;
    let mut reader = png::Decoder::new(&bin[start..start + size])
        .read_info()
        .unwrap();
    let mut rgb = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut rgb).unwrap();
    let d = session.scene().items().remove(0);
    assert_eq!(rgb, d.mat.texture.unwrap().rgb);
    assert_eq!(attr::<2>(&doc, bin, 0, "TEXCOORD_0"), d.mesh.uvs);
    session
        .apply(Request {
            code: "texkit flat lip audit size=256",
            ..Default::default()
        })
        .unwrap();
    let frame = read_png(&root.0.join("audit/front.png"));
    assert!(frame.iter().any(|&c| c > 145));
    assert!(frame.iter().any(|&c| c.abs_diff(136) <= 1));
}

#[test]
fn cancelled_passes_leave_no_output_or_revision() {
    let root = Temp::new();
    let mut session = Session::open(&root.0.join("cancel.forge")).unwrap();
    session
        .apply(Request {
            code: "box a 1 1 1",
            ..Default::default()
        })
        .unwrap();
    let original = session.revision().to_owned();
    let data = coupon(false);
    let _scope = joltcad::operation::begin(
        std::time::Instant::now(),
        Arc::new(std::sync::atomic::AtomicBool::new(true)),
        None,
        None,
        None,
    );
    let error = atlas::cavity(&[("strip".into(), data)], 1024, 4, 25., 1.).unwrap_err();
    assert!(error.contains("cancelled"), "{error}");
    for cmd in ["texkit cavity a cancelled 128 1", "cavity a 128 1"] {
        assert!(
            session
                .apply(Request {
                    code: cmd,
                    ..Default::default()
                })
                .is_err()
        );
        assert!(!root.0.join("cancelled").exists());
        assert_eq!(session.revision(), original);
    }
}

#[test]
fn carved_handle_transfers_detail_and_reports_insufficient_thickness_range() {
    let root = Temp::new();
    let mut session = Session::open(&root.0.join("handle.forge")).unwrap();
    let code = "mat gilded FED86D .8 .3 brushed;cylinder proxy .025 .09 12;lathe handle 64 .026,-.046 .026,-.043 .029,-.041 .029,-.04 .026,-.038 .026,-.035 .027,-.034 .027,-.032 .025,-.031 .025,-.028 .027,-.026 .027,-.024 .025,-.022 .025,-.02 .026,-.018 .026,-.016 .025,-.014 .025,.014 .026,.016 .026,.018 .025,.02 .025,.022 .027,.024 .027,.026 .025,.028 .025,.031 .027,.032 .027,.034 .026,.035 .026,.038 .029,.04 .029,.041 .026,.043 .026,.046 :gilded;bakepair handleToProxy proxy handle";
    session
        .apply(Request {
            code,
            ..Default::default()
        })
        .unwrap();
    let scene = session.scene();
    let high = scene.selected("handle").unwrap().remove(0).1;
    let low = scene.selected("proxy").unwrap().remove(0).1;
    assert!(high.mesh.indices.len() > 90 * low.mesh.indices.len());
    let query_short = query(
        scene,
        "projectioncheck handleToProxy 64 7 channels=normal,thickness range=10",
    );
    assert_eq!(metric(&query_short, "normal_miss"), 0.);
    assert!(
        metric(&query_short, "thickness_miss") > 0. && query_short.contains("increase range"),
        "{query_short}"
    );
    session
        .apply(Request {
            code: "texkit projection handleToProxy channels 64 7 range=130 rays=4",
            ..Default::default()
        })
        .unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(root.0.join("channels/manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["channels"].as_array().unwrap().len(), 10);
    assert_eq!(manifest["pairs"][0]["approved"], true, "{manifest}");
    let normals = read_png(&root.0.join("channels/handleToProxy.normal.png"));
    assert!(
        normals
            .as_chunks::<3>()
            .0
            .iter()
            .any(|&[x, y, z]| x.abs_diff(128).max(y.abs_diff(128)) > 40 && z > 128)
    );
    session
        .apply(Request {
            code: "multibake handleToProxy 64 7 samples=4;require",
            ..Default::default()
        })
        .unwrap();
    let baked = session.scene().selected("proxy").unwrap().remove(0).1;
    assert!(Arc::ptr_eq(&low.mesh, &baked.mesh));
    assert!(
        baked.mat.maps.normal.is_some()
            && baked.mat.maps.metallic.is_some()
            && baked.mat.maps.roughness.is_some()
            && baked.mat.texture.is_some()
    );
}

#[test]
fn cancellation_after_curvature_index_aborts_bake_and_transaction() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let root = Temp::new();
    let path = root.0.join("active.forge");
    let mut session = Session::open(&path).unwrap();
    session
        .apply(Request {
            code: "box target .15 .2 .02",
            ..Default::default()
        })
        .unwrap();
    let saved = fs::read(&path).unwrap();
    let revision = session.revision().to_owned();
    for code in ["cavity target 1024 3", "texkit cavity target Output 1024 3"] {
        let stop = Arc::new(AtomicBool::new(false));
        let signal = stop.clone();
        let _scope = joltcad::operation::begin(
            std::time::Instant::now(),
            stop.clone(),
            None,
            None,
            Some(Box::new(move |_, stage| {
                if stage == "cavity_masks" {
                    signal.store(true, Ordering::Release)
                }
            })),
        );
        let error = session
            .apply(Request {
                code,
                ..Default::default()
            })
            .err()
            .unwrap();
        assert!(
            stop.load(Ordering::Acquire) && error.contains("cancelled"),
            "{error}"
        );
        assert_eq!(session.revision(), revision);
        assert_eq!(fs::read(&path).unwrap(), saved);
        assert!(!root.0.join("Output").exists());
        assert!(session.scene().items()[0].mat.texture.is_none());
    }
}

#[test]
fn cavity_off_reuses_unchanged_material_or_original_snapshot() {
    let scene = make("mat etched 804020 .8 .5;box a .1 .1 .1 :etched;copy a b;cavity a 64 5");
    let undo = scene
        .batch("cavity a off", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let a = undo.selected("a").unwrap().remove(0).1.mat;
    let b = undo.selected("b").unwrap().remove(0).1.mat;
    assert_eq!(a.name.as_deref(), Some("etched"));
    assert_eq!(a.name, b.name);
    assert_eq!(a.color, b.color);
    let changed = scene
        .batch("mat etched FFFFFF .8 .5;cavity a off", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let restored = changed.selected("a").unwrap().remove(0).1.mat;
    assert_eq!(a.color, restored.color);
    assert_ne!(restored.name, b.name);
}

#[test]
fn cavity_and_stroke_restore_generated_material_ids_across_replay() {
    let source = "mat iron 777777 .7 .4 brushed;box plate 1 .5 .1 :iron;unwrap plate 128 5";
    let bake = "cavity plate 128 50 ridge=.6 padding=4";
    let base = make(source);
    let baked = make(&format!("{source};{bake}"));
    let name = |s: &Scene| s.items()[0].mat.name.clone();
    let same = |a: &Scene, b: &Scene| {
        assert_eq!(name(a), name(b));
        assert!(a.glb(None).unwrap() == b.glb(None).unwrap());
    };
    let step = |s: &Scene, code: &str| s.batch(code, Path::new(".")).unwrap().0.unwrap();
    same(&baked, &step(&baked, bake));
    let clean = step(&baked, "cavity plate off");
    same(&base, &clean);
    same(&baked, &step(&clean, bake));
    let painted = step(&base, "stroke plate stamp fill 112233");
    same(&base, &step(&painted, "stroke plate stamp remove"));
    let hidden = step(&painted, "stroke plate stamp hide");
    assert_eq!(name(&painted), name(&hidden));
    same(&painted, &step(&hidden, "stroke plate stamp show"));
    let split = step(&painted, "copy plate other;stroke plate stamp hide");
    let copy = &split.selected("other").unwrap()[0].1.mat;
    assert_eq!(copy.name, name(&painted));
    assert_ne!(copy.name, split.selected("plate").unwrap()[0].1.mat.name);
    assert!(Arc::ptr_eq(
        copy.texture.as_ref().unwrap(),
        painted.items()[0].mat.texture.as_ref().unwrap()
    ));
    same(
        &painted,
        &step(&painted, &format!("{bake};cavity plate off")),
    );
    same(
        &baked,
        &make(&format!("{source};{bake};cavity plate off;{bake}")),
    );
}

#[test]
fn restoring_a_bake_keeps_other_generated_bindings_intact() {
    let source = "box panel 1 .5 .1;unwrap panel 64;cavity panel 64 10;copy panel twin";
    let mut s = make(source);
    let item = |s: &Scene, id: &str| s.selected(id).unwrap().remove(0).1.mat;
    let twin = item(&s, "twin");
    s = s
        .batch("cavity panel 64 5 ridge=.95", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert_ne!(item(&s, "panel").name, twin.name);
    let kept = item(&s, "twin");
    assert_eq!(kept.name, twin.name);
    assert!(Arc::ptr_eq(
        kept.texture.as_ref().unwrap(),
        twin.texture.as_ref().unwrap()
    ));

    // A different object can claim a pruned atlas ID between bake and restoration.
    let s = make(
        "box panel 1 .5 .1;unwrap panel 64;cavity panel 64 10;box other .2 .3 .4;unwrap other 64",
    );
    let other = item(&s, "other");
    assert_eq!(other.name.as_deref(), Some("atlas_1"));
    let restored = s
        .batch("cavity panel off", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let kept = item(&restored, "other");
    assert_eq!(kept.name, other.name);
    assert_ne!(kept.name, item(&restored, "panel").name);
    assert!(Arc::ptr_eq(
        kept.texture.as_ref().unwrap(),
        other.texture.as_ref().unwrap()
    ));
}

#[test]
fn changed_stacked_material_never_silently_overlaps_another_page() {
    let root = Temp::new();
    let mut session = Session::open(&root.0.join("stacked.forge")).unwrap();
    let setup =
        "mat plum 783058;box a .02 .02 .02;copy a b;copy a c;uvpack * 128 2 overlap=identical";
    session
        .apply(Request {
            code: setup,
            ..Default::default()
        })
        .unwrap();
    session
        .apply(Request {
            code: "texkit pages * initial",
            ..Default::default()
        })
        .unwrap();
    let meta: serde_json::Value =
        serde_json::from_slice(&fs::read(root.0.join("initial/manifest.json")).unwrap()).unwrap();
    assert_eq!(meta["stacked_from"]["b"], "a");
    assert_eq!(meta["stacked_from"]["c"], "a");
    session
        .apply(Request {
            code: "paint b plum",
            ..Default::default()
        })
        .unwrap();
    let error = session
        .apply(Request {
            code: "texkit pages * stale",
            ..Default::default()
        })
        .err()
        .unwrap();
    assert!(error.contains("repack first"), "{error}");
    assert!(!root.0.join("stale").exists());
}

#[test]
fn projected_decals_replay_at_the_authored_pose_after_transform_and_island_rename() {
    let root = Temp::new();
    write_png(
        &root.0.join("badge.png"),
        64,
        &[33, 155, 220].repeat(64 * 64),
    );
    let setup = "mat clay FFFFFF;box cover .1 .1 .1 :clay;uvname cover 0 hidden;stroke cover tint fill EDD9B7 island=hidden size=64;stroke cover badge project badge.png 0,-.05,0 0,-1,0 0,0,1 60 60 depth=1";
    let mut session = Session::open(&root.0.join("decal.forge")).unwrap();
    session
        .apply(Request {
            code: setup,
            ..Default::default()
        })
        .unwrap();
    let base = session.scene().items()[0].mat.texture.clone().unwrap();
    session.apply(Request{code:"move cover 3 2 1;scale cover 2 .5 3;rotate cover 75 0 0;uvname cover hidden left;stroke cover badge hide;stroke cover badge show",..Default::default()}).unwrap();
    assert_eq!(
        session.scene().items()[0].mat.texture.as_ref().unwrap().rgb,
        base.rgb
    );
}

#[test]
fn mirrored_cavity_inherits_source_and_does_not_reapply_on_top() {
    let scene =
        make("mat metal 909090;box a .1 .1 .1 :metal;cavity a 128 5;mirror a b x;cavity b 128 5");
    let a = scene
        .selected("a")
        .unwrap()
        .remove(0)
        .1
        .mat
        .texture
        .unwrap();
    let b = scene
        .selected("b")
        .unwrap()
        .remove(0)
        .1
        .mat
        .texture
        .unwrap();
    assert_eq!(a.rgb, b.rgb);
    assert!(
        scene
            .batch("stroke a badge fill FF3300", Path::new("."))
            .is_err()
    );
    let changed=scene.batch("cavity * off;stroke a badge fill FF3300 size=128;cavity a 128 5;cavity a off;stroke a badge remove",Path::new(".")).unwrap().0.unwrap();
    assert!(
        changed
            .items()
            .iter()
            .all(|d| d.mat.texture.is_none() && d.mat.name.as_deref() == Some("metal"))
    );
}

#[test]
fn quarter_octave_pullback_resolves_single_pixel_grain_to_constant_linear_mean() {
    let root = Temp::new();
    let stripes = [255, 255, 255, 0, 0, 0].repeat(64 * 64 / 2);
    write_png(&root.0.join("lines.png"), 64, &stripes);
    let mut session = Session::open(&root.0.join("lines.forge")).unwrap();
    session
        .apply(Request {
            code: "mat linen FFFFFF 0 .9 lines.png;box swatch .1 .1 .01 :linen",
            ..Default::default()
        })
        .unwrap();
    session
        .apply(Request {
            code: "texkit mips swatch Pullback",
            ..Default::default()
        })
        .unwrap();
    let meta: serde_json::Value =
        serde_json::from_slice(&fs::read(root.0.join("Pullback/manifest.json")).unwrap()).unwrap();
    let frames = meta["pullback"].as_array().unwrap();
    assert_eq!(frames.len(), 25);
    for (i, info) in frames.iter().enumerate().skip(5) {
        assert_eq!(info["octave"], i as f64 / 4.);
        let pixels = read_png(&root.0.join("Pullback").join(info["file"].as_str().unwrap()));
        assert!(
            pixels.into_iter().all(|v| v.abs_diff(188) <= 1),
            "shimmer in frame {i}"
        );
    }
}

#[test]
fn geometry_replacement_clears_only_local_topology_indices() {
    let scene = make(
        "box a .2 .1 .04;copy a b;uvname a 0 front;uvname b 0 back;uvpin a 0;uvpin b 0;uvseam a 0,2;uvset a save 1;reshape a cylinder .1 .2 12",
    );
    let changed = query(&scene, "uvislands a");
    let stable = query(&scene, "uvislands b");
    assert!(
        !changed.contains("#front") && changed.contains("pinned=0 marked_edges=0"),
        "{changed}"
    );
    assert!(
        stable.contains("#back") && stable.contains("pinned=1"),
        "{stable}"
    );
    let err = scene.batch("uvset a use 1", Path::new(".")).unwrap_err();
    assert!(err.contains("geometry changed"), "{err}");
}

#[test]
fn saved_channel_diagnostics_do_not_touch_active_artwork() {
    let scene = make("box part .2 .4 .1;tilemap part 64,320;tilemap part 64 set=2");
    let original = scene.items()[0].mesh.clone();
    let active = query(&scene, "uvcheck part size=512");
    assert!(active.contains("stretch=warn") && metric(&active, "p95") == 5.);
    let review = query(&scene, "uvcheck part size=512 set=2 strict");
    assert_eq!(metric(&review, "p95"), 1.);
    assert_eq!(metric(&review, "texels/mm"), 8.);
    assert!(Arc::ptr_eq(&scene.items()[0].mesh, &original));
    assert_eq!(query(&scene, "uvcheck part size=512"), active);
}

#[test]
fn pinned_straightening_and_physical_relaxation_improve_chart_shape() {
    let base = make(
        "taper handle 0,.02,.01 .02,.03,.01 .04,.02,.01;stripmap handle 64 anchor=1;uvname handle 2 strip;uvpin handle 8 34",
    );
    let before = base.items()[0].mesh.clone();
    let stage = base
        .batch("uvedit handle strip straighten 8 10 34", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let after = stage.items()[0].mesh.clone();
    assert_eq!(before.uvs[8], after.uvs[8]);
    assert_eq!(before.uvs[34], after.uvs[34]);
    assert_ne!(before.uvs[10][0], after.uvs[10][0]);
    for i in [10, 13, 32] {
        assert_eq!(after.uvs[i][0], after.uvs[8][0]);
    }
    let block = make("box grip .02 .03 .04;uvname grip 0 broad");
    let cmd = "uvcheck grip size=512 island=broad";
    let before = query(&block, cmd);
    let after = block
        .batch(
            &format!("uvedit grip broad relax 30;{cmd} strict"),
            Path::new("."),
        )
        .unwrap()
        .2;
    assert!(
        metric(&before, "p95") > 1.3 && metric(&after, "p95") < 1.04,
        "{before} → {after}"
    );
}

#[test]
fn group_multiplier_updates_every_member_and_avoids_multi_slot_material_loss() {
    let packed = make(
        "box a .01 .01 .01;copy a b;uvdensity a trim 1;uvdensity b trim 2;uvpack * 128 1 pages=2",
    );
    for name in ["a", "b"] {
        let report = query(&packed, &format!("uvcheck {name} size=128 set=1"));
        assert!(
            (metric(&report, "texels/mm") - 2.).abs() < 0.001,
            "{report}"
        );
    }
    let badge =
        make("mat gold DDAA33;box badge .1 .04 .01;cage badge triangles;slot badge f0 gold");
    for command in [
        "cavity badge 64 1",
        "tilemap badge 100",
        "stroke badge fill fill 551100 size=64",
    ] {
        let error = badge.batch(command, Path::new(".")).unwrap_err();
        assert!(error.contains("slot overrides"), "{error}");
    }
}

#[test]
fn plain_scalar_materials_survive_page_fusion() {
    let root = Temp::new();
    let mut session = Session::open(&root.0.join("fusion.forge")).unwrap();
    for code in [
        "mat pale FFFFFF .2 .8;mat dark 333333 .8 .2;box a .01 .01 .01 :pale;copy a b :dark;uvpack * 128 1",
        "texkit pages * maps",
    ] {
        session
            .apply(Request {
                code,
                ..Default::default()
            })
            .unwrap();
    }
    let dir = root.0.join("maps");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    let maps = &manifest["pages"][0]["maps"];
    let rough = read_png(&dir.join(maps["roughness"].as_str().unwrap()));
    let metal = read_png(&dir.join(maps["metallic"].as_str().unwrap()));
    let mask = read_png(&dir.join("mask_0.png"));
    let mut values = std::collections::BTreeSet::new();
    for (i, &v) in mask.iter().enumerate() {
        if v != 0 {
            values.insert((rough[i], metal[i]));
        }
    }
    assert_eq!(values, [(51, 204), (204, 51)].into());
}

#[test]
fn malformed_mesh_never_reaches_tangent_or_mask_bake() {
    let mut d = coupon(false);
    Arc::make_mut(&mut d.mesh).positions[0][0] = f32::NAN;
    assert!(atlas::tangents(&d.mesh).is_err());
    assert!(atlas::cavity(&[("strip".into(), d)], 64, 4, 25., 1.).is_err());
}
