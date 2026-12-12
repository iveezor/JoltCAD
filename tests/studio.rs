use glam::DVec3;
use joltcad::{Mesh, Scene, delivery, studio::Prepared};
use serde_json::Value;
use std::{fs, path::Path, sync::Arc};

fn scene(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}
fn json(glb: &[u8]) -> Value {
    assert_eq!(&glb[..4], b"glTF");
    let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&glb[20..20 + len]).unwrap()
}
fn volume(mesh: &Mesh) -> f64 {
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let [a, b, c] =
                tri.map(|i| DVec3::from_array(mesh.positions[i as usize].map(f64::from)));
            (a.dot(b.cross(c))) / 6.
        })
        .sum()
}
#[test]
fn capped_cuts_retain_volume_attributes_and_alignment() {
    for (shape, limit) in [
        ("sphere s 1 160 96", 20000),
        ("torus s 1 .25 180 90", 20000),
        ("sphere s 1 192 96", 11000),
    ] {
        let s = scene(&format!(
            "mat t ABABAB .5 .2 linen;{shape} :t @2,3,4 ^18,40,92;scale s -1 3 2"
        ));
        let master = &s.items()[0];
        let plan = Prepared::new(&s, limit).unwrap();
        assert!(plan.draws.len() > 1);
        let total: f64 = plan
            .draws
            .iter()
            .map(|(_, d)| {
                assert_eq!(master.matrix, d.matrix);
                assert!(d.mesh.indices.len() / 3 <= limit);
                assert!(
                    d.mesh
                        .normals
                        .iter()
                        .all(|&v| (glam::Vec3::from(v).length() - 1.).abs() < 1e-4)
                );
                assert!(Arc::ptr_eq(
                    master.mat.texture.as_ref().unwrap(),
                    d.mat.texture.as_ref().unwrap()
                ));
                assert!(volume(&d.mesh) > 0.);
                volume(&d.mesh)
            })
            .sum();
        let before = volume(&master.mesh);
        assert!(
            ((total - before) / before).abs() < 1e-6,
            "{shape}: {total} vs {before}"
        );
        let bytes = plan.glb(&s, None).unwrap();
        let doc = json(&bytes);
        assert_eq!(doc["nodes"].as_array().unwrap().len(), plan.draws.len());
        assert_eq!(doc["images"].as_array().unwrap().len(), 1);
        assert_eq!(s.items().len(), 1);
    }
}
#[test]
fn one_budget_per_mesh_and_exact_boundary() {
    let s = scene("sphere s 1 125 81;copy s q @3,1,0");
    let p = Prepared::new(&s, 20000).unwrap();
    assert_eq!(p.before, 40000);
    assert_eq!(p.after, 40000);
    assert_eq!(p.draws.len(), 2);
    assert!(Arc::ptr_eq(&p.draws[0].1.mesh, &p.draws[1].1.mesh));
    assert!(Prepared::new(&s, 20001).is_err());
    assert!(Prepared::new(&s, 0).is_err());
    assert!(Prepared::new(&scene("box a 1 1 1;uv a 0 1"), 20000).is_err());
    assert!(Prepared::new(&scene("box a 600 2 1"), 20000).is_err());
}
#[test]
fn rotated_geometry_still_obeys_local_size_limits() {
    let s = scene("box beam 325 1 1 ^0,0,45;scale beam -2 1 1");
    let error = Prepared::new(&s, 20000).err().unwrap();
    assert!(error.contains("2048 studs"), "{error}");
    let edge = scene("box beam 286.72 1 1 ^0,0,45;scale beam -2 1 1");
    Prepared::new(&edge, 20000).unwrap();
}
#[test]
fn preflight_checks_bound_triangles_after_splitting() {
    let s = scene(
        "sphere coin 1 160 96 @100000,0,0; joint Root - 0 0 0; joint Pivot Root 100000 0 0; bind coin Pivot",
    );
    // The original survives the world-space bake. Thin new triangles near the cut do not.
    s.glb(None).unwrap();
    let error = Prepared::new(&s, 20000).err().unwrap();
    assert!(
        error.contains("coin") && error.contains("collapsed"),
        "{error}"
    );
}
#[test]
fn default_budget_survives_query_and_unqualified_bundle() {
    let s = scene("sphere edge 1 125 81;copy edge second @3,0,0");
    let (_, _, result) = s.batch("studio_check", Path::new(".")).unwrap();
    assert!(result.contains("2 parts, 40000 -> 40000 tris incl cuts, max 20000/20000"));
    let folder = std::env::temp_dir().join(format!("joltcad-default-{}", std::process::id()));
    delivery::studio_bundle(&s, &folder, &[]).unwrap();
    let manifest: Value =
        serde_json::from_slice(&fs::read(folder.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["maxTriangles"], 20000);
    assert_eq!(manifest["parts"].as_array().unwrap().len(), 2);
    assert!(folder.join("Model.glb").is_file());
    fs::remove_dir_all(folder).unwrap();
}
#[test]
fn skinned_chunks_share_rig_and_one_clip_per_glb() {
    let s = scene(
        "sphere shell 1 160 96;joint Root - 0 0 0;joint low Root 0 0 -.7;joint hi low 0 0 .3;skin shell .5;clip nod 1;key nod hi .5 15 0 0;clip turn 1;key turn low 0 0 0 20;pack pair nod turn",
    );
    let p = Prepared::new(&s, 20000).unwrap();
    assert_eq!(p.draws.len(), 2);
    let folder = std::env::temp_dir().join(format!("joltcad-animated-pack-{}", std::process::id()));
    delivery::studio_bundle(&s, &folder, &["20000", "@pair"]).unwrap();
    assert!(delivery::studio_bundle(&s, &folder, &[]).is_err());
    for file in ["01_nod.glb", "02_turn.glb"] {
        let doc = json(&fs::read(folder.join(file)).unwrap());
        assert_eq!(doc["animations"].as_array().unwrap().len(), 1);
        assert_eq!(doc["skins"].as_array().unwrap().len(), 1);
        for i in 0..2 {
            assert_eq!(doc["nodes"][i]["skin"], 0);
            let attr = &doc["meshes"][i]["primitives"][0]["attributes"];
            for k in ["POSITION", "NORMAL", "TEXCOORD_0", "JOINTS_0", "WEIGHTS_0"] {
                assert!(attr[k].is_number())
            }
        }
    }
    fs::remove_dir_all(folder).unwrap();
}
#[test]
fn display_state_does_not_bake_over_bind_pose() {
    let s = scene(
        "box arm 1 .1 .1 @.5,0,0;joint Root - 0 0 0;joint H Root 0 0 0;bind arm H;clip turn 1;key turn H 0 0 0 0;key turn H 1 0 0 90;play turn",
    );
    let a = s.display(0.).unwrap()[0].matrix;
    let b = s.display(1.).unwrap()[0].matrix;
    assert_ne!(a, b);
    assert_eq!(s.items()[0].matrix, a);
    let t = s.batch("pose turn 1", Path::new(".")).unwrap().0.unwrap();
    assert_eq!(t.display(0.).unwrap()[0].matrix, b);
    assert_eq!(t.glb(None).unwrap(), s.glb(None).unwrap());
    assert_eq!(
        t.batch("rest", Path::new("."))
            .unwrap()
            .0
            .unwrap()
            .display(1.)
            .unwrap()[0]
            .matrix,
        a
    );
}
