use joltcad::{Scene, atlas};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

struct Fixture(PathBuf);
impl Fixture {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("joltcad-paintcraft-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn png(&self, name: &str, w: u32, h: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) {
        let mut raw = Vec::new();
        for y in 0..h {
            for x in 0..w {
                raw.extend_from_slice(&pixel(x, y));
            }
        }
        let mut image = png::Encoder::new(fs::File::create(self.0.join(name)).unwrap(), w, h);
        image.set_color(png::ColorType::Rgb);
        image.set_depth(png::BitDepth::Eight);
        image
            .write_header()
            .unwrap()
            .write_image_data(&raw)
            .unwrap();
    }
    fn make(&self, src: &str) -> Scene {
        Scene::default().batch(src, &self.0).unwrap().0.unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn fixed_layout_reimport_and_localized_seam_guard() {
    let f = Fixture::new("atlas");
    let base = f.make("box parcel 2 1 1;unwrap parcel 128 4;require");
    let kit = atlas::kit(&base.draws(), 128, 4).unwrap();
    let file = |name: &str| &kit.iter().find(|(n, _)| n == name).unwrap().1;
    fs::write(f.0.join("plain.png"), file("base.png")).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(file("manifest.json")).unwrap();
    let island = &manifest["objects"][0]["islands"][0]["bounds_inclusive"];
    let [x0, y0, x1, y1]: [u32; 4] = serde_json::from_value(island.clone()).unwrap();
    f.png("split.png", 128, 128, |x, y| {
        if (x0..=x1).contains(&x) && (y0..=y1).contains(&y) {
            [0, 0, 0]
        } else {
            [255, 255, 255]
        }
    });
    let (plain, log, check) = base
        .batch("paintmap parcel plain.png 4 128;seamcheck parcel 0", &f.0)
        .unwrap();
    let plain = plain.unwrap();
    assert!(
        check.contains("seams=12 ") && check.contains("peak=0 mean=0.00"),
        "{check}"
    );
    assert_eq!(log, "paintmap parcel plain.png 4 128");
    assert_eq!(plain.items()[0].mesh.uvs, base.items()[0].mesh.uvs);
    let baseline = plain.glb(None).unwrap();
    let (edit, log, query) = plain.batch("seamcheck *", &f.0).unwrap();
    assert!(edit.is_none() && log.is_empty() && query == check);
    let guard = plain
        .batch("paintmap parcel split.png 4 128;seamcheck parcel 254", &f.0)
        .unwrap_err();
    assert!(
        guard.contains("peak=255")
            && guard.contains("object=parcel islands=")
            && guard.contains("px="),
        "{guard}"
    );
    for bad in [
        "seamcheck * -1",
        "seamcheck * 256",
        "seamcheck * nan",
        "seamcheck * 1 2",
        "paintmap parcel plain.png 4 256",
        "uv parcel 1 0;seamcheck parcel",
    ] {
        assert!(plain.batch(bad, &f.0).is_err(), "{bad}");
    }
    assert_eq!(baseline, plain.glb(None).unwrap());
    assert!(
        plain
            .batch("paintmap parcel split.png 4 128;seamcheck parcel 255", &f.0)
            .unwrap()
            .2
            .contains("peak=255")
    );
}
#[test]
fn shared_trim_rows_keep_geometry_and_allow_worn_variants() {
    let f = Fixture::new("trim");
    f.png("clean.png", 128, 64, |_, y| {
        if y < 32 { [255, 0, 0] } else { [0, 255, 0] }
    });
    f.png("worn.png", 128, 64, |_, y| {
        if y < 32 { [128, 0, 0] } else { [0, 128, 0] }
    });
    f.png(
        "rough.png",
        64,
        32,
        |_, y| if y < 16 { [83; 3] } else { [124; 3] },
    );
    let src = "mat clean FFFFFF 0 .38 clean.png;pbr clean rough.png - -;mat worn FFFFFF 0 .87 worn.png;box wall 3 .25 1;link wall wall.1 @3,0,0;copy wall spare @6,0,0";
    let scene = f.make(src);
    let (mapped, log, _) = scene
        .batch("trim wall* clean 1 2 3 2;paint wall.1 worn;require", &f.0)
        .unwrap();
    let mapped = mapped.unwrap();
    let (base, children) = (scene.items(), mapped.items());
    for (old, new) in base.iter().zip(&children) {
        assert_eq!(old.mesh.positions, new.mesh.positions);
        assert_eq!(old.mesh.normals, new.mesh.normals);
        assert_eq!(old.mesh.indices, new.mesh.indices);
        assert_eq!(old.matrix, new.matrix);
    }
    assert!(Arc::ptr_eq(&children[1].mesh, &children[2].mesh));
    assert_eq!(children[0].mesh.uvs, base[0].mesh.uvs);
    assert_ne!(children[1].mesh.uvs, base[1].mesh.uvs);
    let uvs = &children[1].mesh.uvs;
    assert!(
        uvs.iter()
            .all(|[u, v]| (0.0..=3.).contains(u) && (34.5 / 64.0..=61.5 / 64.0).contains(v))
    );
    assert!(uvs.iter().any(|p| p[0] == 3.));
    assert_eq!(children[1].mat.roughness, 0.38);
    assert_eq!(children[2].mat.roughness, 0.87);
    assert_eq!(children[1].mat.maps.roughness.as_ref().unwrap().width, 64);
    assert!(children[2].mat.maps.roughness.is_none());
    assert_eq!(
        children[1].mat.texture.as_ref().unwrap().rgb[128 * 3 * 40 + 1],
        255
    );
    assert_eq!(
        children[2].mat.texture.as_ref().unwrap().rgb[128 * 3 * 40 + 1],
        128
    );
    assert!(
        mapped
            .batch("seamcheck wall* 0", &f.0)
            .unwrap()
            .2
            .contains("peak=0 ")
    );
    let replay = f.make(&format!("{src};{log}"));
    assert_eq!(mapped.glb(None).unwrap(), replay.glb(None).unwrap());
    let updated = mapped
        .batch("trim wall* clean 0 2;seamcheck wall* 0", &f.0)
        .unwrap()
        .0
        .unwrap();
    assert!(updated.items()[1].mesh.uvs.iter().all(|uv| uv[1] < 0.5));
}
#[test]
fn trim_validates_sheets_limits_and_selection_closure() {
    let src = Scene::default()
        .batch(
            "mat sheet FFFFFF 0 .8 checker;box bay 1 1 1;link bay bay.1 @1,0,0",
            Path::new("."),
        )
        .unwrap()
        .0
        .unwrap();
    for bad in [
        "seamcheck bay",
        "trim bay sheet 0 1",
        "trim bay.1 sheet 0 1",
        "trim * default 0 1",
        "trim * absent 0 1",
        "trim * sheet 0 0",
        "trim * sheet 2 2",
        "trim * sheet 0 3",
        "trim * sheet 0 1 NaN",
        "trim * sheet 0 2 0",
        "trim * sheet 0 1 3 4294967295",
        "trim * sheet 0 1 1 256",
        "uv bay 1 0;trim * sheet 0 1",
        "trim * sheet 0 1 1 2 3",
    ] {
        assert!(src.batch(bad, Path::new(".")).is_err(), "{bad}");
    }
    let after = src
        .batch("trim bay* sheet 0 2;links bay;require", Path::new("."))
        .unwrap();
    assert!(after.2.contains("instances=1"));
    assert!(
        joltcad::help(Some("trim"))
            .unwrap()
            .contains("trim @H.b0.left.panel clean 1 2")
    );
    assert!(
        joltcad::help(Some("texture"))
            .unwrap()
            .contains("seamcheck")
    );
}

#[test]
fn hall_trim_resolves_either_end_of_a_link_without_touching_independent_copies() {
    let f = Fixture::new("hall");
    f.png("clean.png", 96, 64, |_, y| {
        if y < 32 { [255, 0, 0] } else { [0, 255, 0] }
    });
    f.png("worn.png", 96, 64, |_, y| {
        if y < 32 { [128, 0, 0] } else { [0, 128, 0] }
    });
    let src = f.make("kit H hall;mat clean FFFFFF 0 .6 clean.png;mat worn FFFFFF 0 .7 worn.png;copy H.b0.left.panel spare @10,0,0");
    for bad in [
        "trim @H* clean 1 2",
        "trim @unknown clean 1 2",
        "trim @ clean 1 2",
        "trim H.b0.left.panel clean 1 2",
    ] {
        assert!(src.batch(bad, &f.0).is_err(), "{bad}");
    }
    let code =
        "trim @H.b0.left.panel clean 1 2;paint H.b1.left.panel worn;links H.b2.right.panel;require";
    let (mapped, log, report) = src.batch(code, &f.0).unwrap();
    let mapped = mapped.unwrap();
    assert_eq!(
        log,
        "trim @H.b0.left.panel clean 1 2;paint H.b1.left.panel worn"
    );
    assert!(report.contains("source=H.b0.left.panel instances=5"));
    let source = mapped.selected("H.b0.left.panel").unwrap().remove(0).1;
    let mut count = 0;
    for (id, d) in mapped.draws() {
        if !id.ends_with(".panel") {
            assert!(d.mat.texture.is_none(), "{id}");
            continue;
        }
        count += 1;
        assert!(Arc::ptr_eq(&d.mesh, &source.mesh));
        assert!(d.mesh.uvs.iter().all(|p| p[1] > 0.5));
        let expected = if id == "H.b1.left.panel" { 0.7 } else { 0.6 };
        assert_eq!(d.mat.roughness, expected);
    }
    assert_eq!(count, 6);
    let alias = src
        .batch(&code.replace("@H.b0.left.panel", "@H.b2.right.panel"), &f.0)
        .unwrap()
        .0
        .unwrap();
    assert_eq!(mapped.glb(None).unwrap(), alias.glb(None).unwrap());
}
