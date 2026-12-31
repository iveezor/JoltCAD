use joltcad::Scene;
use std::path::Path;
fn edit(s: &Scene, code: &str) -> Scene {
    s.batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}: {e}"))
        .0
        .unwrap()
}
fn make(code: &str) -> Scene {
    edit(&Scene::default(), code)
}
fn query(s: &Scene, code: &str) -> String {
    let (next, _, r) = s
        .batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}: {e}"));
    assert!(next.is_none());
    r
}
fn fails(s: &Scene, code: &str) -> String {
    s.batch(code, Path::new("."))
        .expect_err("accepted invalid change")
}
fn check(s: &Scene, name: &str) {
    assert!(query(s, "require").contains("flagged=0"));
    assert!(query(s, &format!("intersections {name}")).contains("intersections=0"));
}

#[test]
fn editable_extrusion_rim_preserves_bottom_and_radius() {
    let src = "extrude g 2 -2,-2 2,-2 2,2 -2,2;cage g;pick g guard edge z:max";
    let s = make(src);
    assert!(query(&s, "cage_info g").contains("faces=6"));
    let before = query(&s, "picked g guard;cage_face g f0");
    let a = edit(&s, "fillet g .25 4 edges=@guard");
    check(&a, "g");
    let mesh = &a.draws()[0].1.mesh;
    for p in &mesh.positions {
        if p[2] > 0. {
            let r = ((p[2] - 0.75).powi(2) + (p[0].abs().max(p[1].abs()) - 1.75).powi(2)).sqrt();
            assert!((r - 0.25).abs() < 2e-6, "radius {p:?}: {r}");
        }
    }
    assert_eq!(query(&a, "picked g guard;cage_face g f0"), before);
    let b = edit(&a, "fillet g .25 6 edges=@guard");
    check(&b, "g");
    assert!(b.draws()[0].1.mesh.indices.len() > mesh.indices.len());
    assert_eq!(
        b.glb(None).unwrap(),
        make(&format!("{src};fillet g .25 6 edges=@guard"))
            .glb(None)
            .unwrap()
    );
    assert!(fails(&b, "fillet g 20 6 edges=@guard").contains("Safe"));
    assert!(query(&b, "fillet_info g").contains("segments=6"));
    assert_eq!(
        edit(&b, "fillet g off").glb(None).unwrap(),
        s.glb(None).unwrap()
    );
}

#[test]
fn fillet_loft_partial_import_and_five_way_junction() {
    for code in [
        "taper g 0,3,3 1,2.6,2.8,.1,.1 2,2,2,.2,0;fillet g .08 4 edges=z:max",
        "loft g 0:0,0:3,0:3,3:0,3 2:0.2,0.1:2.9,0.3:3,2.8:0.2,3;fillet g .03 3 edges=z:max",
        "box g 2 2 2;fillet g .1 4 edges=e0-1",
        "cone g 2 0 4 5;fillet g .08 4 edges=angle:2",
        "extrude g 1 0,0 3,0 3,1 1,1 1,3 0,3;fillet g .1 3 edges=z:max",
    ] {
        let s = make(code);
        check(&s, "g");
        if code.starts_with("cone") {
            assert!(query(&s, "fillet_info g").contains("junctions=6"));
        }
    }
}

#[test]
fn moving_pocket_recomputes_and_holds_slot_and_rim() {
    let initial =
        "mat iron 333333;box hood 6 5 2;box vent 2 2 1.5 @0,0,1;box far 1 1 1 @10,0,0;cage hood";
    let command = "cutlive hood seat difference vent slot=iron map=planar";
    let s = make(initial);
    assert!(query(&s, &command.replace("cutlive", "cut_preview")).contains("intersections=0"));
    let a = edit(&s, command);
    assert!(query(&a, "cage_info hood").contains("holes=1"));
    let b = edit(&a, "fillet hood .08 3 edges=rim:seat");
    check(&b, "hood");
    assert!(query(&b, "fillet_info hood").contains("selected=4"));
    let c = edit(&b, "move vent .15 -.1 0;fillet hood .08 5 edges=rim:seat");
    check(&c, "hood");
    assert!(std::sync::Arc::ptr_eq(
        &b.draws()[0].1.mesh,
        &c.draws()[0].1.mesh
    ));
    assert_ne!(b.draws()[1].1.mesh.positions, c.draws()[1].1.mesh.positions);
    assert!(fails(&c, "at vent 0 0 1.75").contains("tangent"));
    assert_eq!(query(&c, "cuts hood"), "0 seat difference vent slot=iron");
    assert_eq!(
        c.glb(None).unwrap(),
        make(&format!(
            "{initial};{command};move vent .15 -.1 0;fillet hood .08 5 edges=rim:seat"
        ))
        .glb(None)
        .unwrap()
    );
}

#[test]
fn concave_cut_and_boolean_corner_data() {
    let s = make(
        "box body 4 4 2;cage body;corner_attr body f0 v0 color .2 .4 .8;corner_attr body f0 v0 mask .25;corner_attr body f0 v0 weights 1 2e-1 .4 .4;box tool 2 2 1 @0,0,.75;cutlive body slotA difference tool",
    );
    let face = query(&s, "cage_face body f0");
    assert!(face.contains("color=[0.2, 0.4, 0.8] mask=0.25"), "{face}");
    let b = edit(&s, "fillet body .06 4 edges=curvature:-100:-80");
    check(&b, "body");
    assert!(query(&b, "fillet_info body").contains("concave=8"));
}

fn glb(s: &Scene) -> serde_json::Value {
    let b = s.export_glb(&[]).unwrap();
    let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&b[20..20 + n]).unwrap()
}
#[test]
fn three_slots_preserve_host_name_rig_and_metadata() {
    let s = make(
        "mat dark 111111;mat satin CC9999;mat gold EECC55;box feather 2 4 1 :satin;cage feather;slot feather z:max gold;slot feather z:min dark;corner_attr feather f0 v0 color .2 .4 .5;mirror feather left x;joint root - 0 0 0;joint tip root 1 0 0;bind feather tip;clip flex 1 once;key flex tip 0 0 0 0;key flex tip 1 15 0 0",
    );
    check(&s, "feather");
    let doc = glb(&s);
    if let Some(path) = std::env::var_os("JOLTCAD_TOPOLOGY_GLB") {
        std::fs::write(path, s.export_glb(&[]).unwrap()).unwrap();
    }
    assert_eq!(doc["nodes"].as_array().unwrap().len(), 4);
    assert_eq!(doc["nodes"][0]["name"], "feather");
    assert_eq!(doc["nodes"][1]["name"], "left");
    assert_eq!(doc["skins"][0]["joints"], serde_json::json!([2, 3]));
    assert_eq!(doc["animations"][0]["channels"][0]["target"]["node"], 3);
    for i in 0..2 {
        let parts = doc["meshes"][i]["primitives"].as_array().unwrap();
        assert_eq!(parts.len(), 3);
        for (p, label) in parts.iter().zip(["satin", "dark", "gold"]) {
            assert_eq!(p["extras"]["joltSlot"], label);
            assert_eq!(
                doc["materials"][p["material"].as_u64().unwrap() as usize]["name"],
                label
            );
            if i == 0 {
                assert!(p["attributes"]["JOINTS_0"].is_number());
            }
        }
        assert!(parts.iter().any(|p| p["attributes"]["COLOR_0"].is_number()));
    }
}

const SHEET: &str =
    "polycage wing sheet 0,0,0 6,0,0 6,6,0 0,6,0 2,2,0 2,4,0 4,4,0 4,2,0 / 0,1,2,3|4,5,6,7";
#[test]
fn sheet_holes_and_membrane_are_reversible() {
    let s = make(&format!(
        "{SHEET};corner_attr wing f0 v0 uv .25 .25;sharp wing e0-1 on;crease wing e0-1 .8"
    ));
    check(&s, "wing");
    let before = query(&s, "boundaries wing;cage_info wing edges;cage_face wing f0");
    assert!(before.contains("loop=1 edges=4") && before.contains("crease=0.8 sharp=true"));
    let doc = glb(&s);
    let m = doc["meshes"][0]["primitives"][0]["material"]
        .as_u64()
        .unwrap();
    assert_eq!(doc["materials"][m as usize]["doubleSided"], true);
    let b = edit(&s, "mat brass DD9911;membrane wing .1 outside rim=brass");
    check(&b, "wing");
    assert!(query(&b, "bounds wing").contains("size=[6.0, 6.0, 0.1]"));
    assert_eq!(
        glb(&b)["meshes"][0]["primitives"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        query(
            &edit(&b, "membrane wing off"),
            "boundaries wing;cage_info wing edges;cage_face wing f0"
        ),
        before
    );
    assert!(fails(&Scene::default(), &SHEET.replace("sheet", "solid")).contains("open"));
    assert!(fails(&Scene::default(), &SHEET.replace("4,5,6,7", "7,6,5,4")).contains("hole"));
}

#[test]
fn cage_levels_preview_and_export_are_independent() {
    let base = "box ball 2 2 2;cage ball;crease ball z:min .5;corner_crease ball v0 1";
    let a = make(&format!("{base};subsurf ball 0 2 2"));
    let b = edit(&a, "subsurf ball 1 2 2");
    let c = edit(&b, "cage_level ball sculpt");
    let d = make(&format!("{base};subsurf ball 2 2 2"));
    for s in [&a, &b, &c, &d] {
        check(s, "ball");
        assert_eq!(s.glb(None).unwrap(), d.glb(None).unwrap());
    }
    assert!(query(&b, "subsurf_info ball").contains("triangles=48 export_triangles=192"));
    assert_eq!(c.draws()[0].1.mesh.positions, d.draws()[0].1.mesh.positions);
    assert!(fails(&a, "subsurf ball 3 9 1").contains("0..5"));
}

#[test]
fn inset_recess_subdivision_and_bridge_are_local_and_closed() {
    let s = make("box hood 6 4 2;mat dark 222222;cage hood;pick hood lid face z:max");
    let before = s.glb(None).unwrap();
    assert!(
        query(&s, "edit_preview hood face recess @lid .5 .3 slot=dark")
            .contains("triangles=12->28")
    );
    assert_eq!(before, s.glb(None).unwrap());
    let a = edit(
        &s,
        "face_edit hood recess @lid .5 .3 slot=dark;face_edit hood inset @lid .2;face_edit hood extrude @lid .1;face_edit hood poke @lid .05",
    );
    check(&a, "hood");
    assert!(query(&a, "cage_info hood").contains("slots=2"));
    assert!(fails(&s, "face_edit hood recess @lid .3 3").contains("intersection"));
    let b = edit(&s, "face_edit hood subdivide @lid");
    check(&b, "hood");
    let b = edit(
        &b,
        "pick hood caps face z:max;face_edit hood inset @caps .1 individual",
    );
    check(&b, "hood");
    let c = make(
        "polycage gem solid -1,-1,0 1,-1,0 1,1,0 -1,1,0 -1,-1,1 1,-1,1 1,1,1 -1,1,1 / 0,3,2,1 4,5,6,7 0,1,5,4 1,2,6,5 2,3,7,6 3,0,4,7;face_edit gem inset f0,f1 .25;face_edit gem bridge f0,f1 0",
    );
    check(&c, "gem");
}

#[test]
fn ring_cut_and_vertex_edits_preserve_unaffected_corner_records() {
    let src = "polycage pipe solid -1,-1,0 1,-1,0 1,1,0 -1,1,0 -1,-1,1 1,-1,1 1,1,1 -1,1,1 / 0,3,2,1 4,5,6,7 0,1,5,4 1,2,6,5 2,3,7,6 3,0,4,7";
    let a = make(&format!("{src};pick pipe ribs edge ring:e0-4"));
    let before = query(&a, "cage_face pipe f0");
    assert!(query(&a, "picked pipe ribs").contains("count=4"));
    assert!(query(&a, "edit_preview pipe edge loopcut e0-4 .4").contains("faces_affected=count=8"));
    let b = edit(
        &a,
        "edge_edit pipe loopcut e0-4 .4;pick pipe band edge z:.4;pick pipe loop vertex of:band;vertex_edit pipe slide @loop +z .5;vertex_edit pipe constrain @loop -z .5",
    );
    check(&b, "pipe");
    assert!(fails(&b, "slot pipe @ribs default").contains("missing e0-4"));
    assert_eq!(before, query(&b, "cage_face pipe f0"));
    assert!(query(&b, "cage_info pipe vertices").contains("v8 [-1.0, -1.0, 0.5]"));
    let c = edit(
        &a,
        "edge_edit pipe knife f1 v4 v6;edge_edit pipe rotate e4-6;edge_edit pipe dissolve e5-7;edge_edit pipe bisect all z .45;edge_edit pipe split e0-1 .35",
    );
    check(&c, "pipe");
}

#[test]
fn curved_loop_cut_preserves_pin_and_region() {
    let s = make(
        "cylinder tube 2 4 12;cage tube;joint root - 0 0 0;joint low root 0 0 -2;joint high root 0 0 2;skin tube .5 low high;region rim tube z min;pin rim low=1",
    );
    let before = query(&s, "weights rim");
    let b = edit(&s, "edge_edit tube loopcut e0-2 .37");
    assert_eq!(query(&b, "weights rim"), before);
    assert!(query(&b, "region_info rim").contains("points=12"));
    check(&b, "tube");
}
#[test]
fn normals_transfer_preserves_mirrored_frames_and_distance_guard() {
    let s = make(
        "box a 2 2 2;box b 2 2 2;scale a 1 2 1;scale b 1 2 1;cage a;sharp a all off;face_strength a z:max 100;normals_weighted a 1 1;normal_transfer b a .01;mirror b c x",
    );
    let draws = s.draws();
    for (n, o) in draws[0].1.mesh.normals.iter().zip(&draws[1].1.mesh.normals) {
        assert!(glam::Vec3::from(*n).distance((*o).into()) < 2e-4);
    }
    assert_eq!(draws[1].1.mesh.normals, draws[2].1.mesh.normals);
    assert!(fails(&s, "move a 5 0 0;normal_transfer b a .01").contains("above"));
    assert_eq!(glb(&s)["nodes"].as_array().unwrap().len(), 3);
}
#[test]
fn repair_draft_never_replaces_healthy_geometry() {
    let src =
        "repair_stage test solid 0,0,0 1,0,0 0,1,0 0,0,1 1,0,0 / 0,2,1 0,1,3 1,2,3 2,0,3 0,1,3";
    let s = make(src);
    let report = query(&s, "diagnose test");
    for problem in [
        "duplicate_face",
        "duplicate_vertex",
        "loose v4",
        "nonmanifold",
        "coplanar_overlap",
    ] {
        assert!(report.contains(problem), "{report}");
    }
    assert!(query(&s, "repair_preview test drop f4").contains("removed duplicate_face"));
    repair_roundtrip(&s, "test", "drop f4");
    repair_roundtrip(&s, "test", "loose v4");
    assert_eq!(query(&s, "diagnose test"), report);
    let d = edit(&s, "repair test drop f4;repair_back test");
    assert_eq!(query(&d, "diagnose test"), report);
    let b = edit(
        &d,
        "repair test drop f4;repair test loose v4;repair_apply test",
    );
    check(&b, "test");
    assert!(s.draws().is_empty());
}
fn repair_roundtrip(s: &Scene, id: &str, action: &str) {
    let report = format!("diagnose {id}");
    let before = query(s, &report);
    let preview = query(s, &format!("repair_preview {id} {action}"));
    assert!(preview.contains("removed"), "{preview}");
    assert_eq!(before, query(s, &report));
    let changed = edit(s, &format!("repair {id} {action}"));
    assert_ne!(before, query(&changed, &report));
    let restored = edit(&changed, &format!("repair_back {id}"));
    assert_eq!(before, query(&restored, &report));
}
#[test]
fn repair_junction_hole_inversion_crossing_and_sliver() {
    let t = make("repair_stage t solid 0,0,0 1,0,0 0,1,0 0,0,1 .5,0,0 / 0,2,1 0,4,1,3 1,2,3 2,0,3");
    assert!(query(&t, "diagnose t").contains("t_junction e0-1 v4"));
    repair_roundtrip(&t, "t", "junction e0-1 v4");
    check(&edit(&t, "repair t junction e0-1 v4;repair_apply t"), "t");
    let hole = make("repair_stage h solid 0,0,0 1,0,0 0,1,0 0,0,1 / 0,2,1 0,1,3 1,2,3");
    assert!(query(&hole, "diagnose h").contains("hole"));
    repair_roundtrip(&hole, "h", "fill e0-2");
    check(&edit(&hole, "repair h fill e0-2;repair_apply h"), "h");
    let inv = make("repair_stage i solid 0,0,0 1,0,0 0,1,0 0,0,1 / 1,2,0 3,1,0 3,2,1 3,0,2");
    assert!(query(&inv, "diagnose i").contains("inverted_shell"));
    repair_roundtrip(&inv, "i", "orient f0");
    check(&edit(&inv, "repair i orient f0;repair_apply i"), "i");
    let x = make(
        "repair_stage x sheet 0,0,0 2,0,0 0,2,0 .5,.5,-1 .5,.5,1 1,.5,0 3,0,0 5,0,0 3,.0000001,0 / 0,1,2 3,4,5 6,7,8",
    );
    let r = query(&x, "diagnose x");
    repair_roundtrip(&x, "x", "move v3,v4,v5 0 0 2");
    repair_roundtrip(&x, "x", "move v8 0 1 0");
    assert!(
        r.contains("self_intersection") && r.contains("sliver f2"),
        "{r}"
    );
    check(
        &edit(
            &x,
            "repair x move v3,v4,v5 0 0 2;repair x move v8 0 1 0;repair_apply x",
        ),
        "x",
    );
}

#[test]
fn journal_reopen_and_undo_after_cut_motion() {
    use joltcad::session::{Request, Session};
    let dir = std::env::temp_dir().join(format!("jolt-topology-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("topology.forge");
    let mut last = Vec::new();
    let mut previous = Vec::new();
    for cmd in [
        "box h 8 6 2;cage h;mat seat 555566;box tool 2 2 1 @0,0,.75;cutlive h seat difference tool slot=seat;fillet h .06 3 edges=rim:seat",
        "move tool -.25 .2 0;fillet h .06 6 edges=rim:seat",
        "move tool .4 0 0;fillet h .09 4 edges=rim:seat",
    ] {
        let mut session = Session::open(&path).unwrap();
        let rev = session.revision().to_owned();
        session
            .apply(Request {
                code: cmd,
                revision: Some(&rev),
                ..Default::default()
            })
            .unwrap();
        previous = last;
        last = session.scene().glb(None).unwrap();
        let reopen = Session::open(&path).unwrap();
        assert_eq!(last, reopen.scene().glb(None).unwrap());
        assert_eq!(
            query(session.scene(), "cage_info h faces;fillet_info h"),
            query(reopen.scene(), "cage_info h faces;fillet_info h")
        );
    }
    let mut session = Session::open(&path).unwrap();
    let rev = session.revision().to_owned();
    assert!(
        session
            .apply(Request {
                code: "fillet h 99",
                revision: Some(&rev),
                ..Default::default()
            })
            .is_err()
    );
    assert_eq!(
        last,
        Session::open(&path).unwrap().scene().glb(None).unwrap()
    );
    session
        .apply(Request {
            code: "undo",
            revision: Some(&rev),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(previous, session.scene().glb(None).unwrap());
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn changing_loft_and_weighted_mask_then_repack() {
    let s = make(
        "mat edge EEEEEE;taper hood 0,4,3 1,3,2 2,2,1;cage hood;pick hood lip edge z:max;bevel_weight hood @lip .75;fillet hood .1 4 edges=weighted slot=edge;reshape hood taper 0,4,3 1,3.1,2.1 2,2.2,1.2;uv hood 2 3 .5 .25",
    );
    check(&s, "hood");
    assert!(query(&s, "fillet_info hood").contains("selected=4"));
    let m = edit(
        &s,
        "cage_apply hood;unpick hood lip;unwrap hood 256 2;mirror hood other x",
    );
    check(&m, "hood");
    let doc = glb(&m);
    assert!(
        doc["meshes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["primitives"].as_array().unwrap().len() == 2)
    );
    assert!(fails(&m, "cage_release hood").contains("flatten"));
}
#[test]
fn live_skin_and_multiple_cutters() {
    let s = make(
        "box plate 12 8 2;cage plate;box v 2 2 1 @-2,0,.8;box b 2 2 1 @2,0,.8;joint root - 0 0 0;joint low root 0 0 -2;joint high root 0 0 2;skin plate .8 low high;region lower plate z min;pin lower low=1;cutlive plate left difference v;cutlive plate right difference b;cutstack plate right up;move b .25 0 0;require",
    );
    check(&s, "plate");
    assert!(query(&s, "weights lower").contains("pinned=4"));
    assert!(query(&s, "cuts plate").starts_with("0 right"));
    let d = glb(&s);
    assert!(d["meshes"][0]["primitives"][0]["attributes"]["WEIGHTS_0"].is_number());
    assert!(fails(&s, "delete v").contains("still needs cutter"));
    let p = edit(
        &s,
        "cutstack plate right remove;cutstack plate apply;delete v;delete b",
    );
    check(&p, "plate");
}
#[test]
fn cylinder_pocket_render_and_imported_tetrahedron() {
    let s = make(
        "mat copper CC6622 .6 .2;mat face 14354A;box panel 6 5 1 :face;cylinder lamp 1.2 1 20 @0,0,.65;cutlive panel reveal difference lamp slot=copper;fillet panel .08 4 edges=rim:reveal;move lamp .25 .3 0",
    );
    check(&s, "panel");
    assert!(query(&s, "fillet_info panel").contains("selected=20"));
    let png = joltcad::view::render_scene(&s, 0., 320, 256, 38., 35.).unwrap();
    assert!(png.len() > 1000);
    if let Some(path) = std::env::var_os("JOLTCAD_TOPOLOGY_VIEW") {
        std::fs::write(path, png).unwrap();
    }
    let imported = make(
        "mesh t 0,0,0,0,0 2,0,0,1,0 0,2,0,0,1 0,0,2,1,1 / 0,2,1 0,1,3 1,2,3 2,0,3;fillet t .08 4 edges=angle:20",
    );
    check(&imported, "t");
}

#[test]
fn studio_slot_bake_is_a_sealed_derivative_and_hides_cutters() {
    use joltcad::studio::Prepared;
    let s = make(
        "mat soot 101010 .1 .8;mat brass EEBB55 .8 .2;box panel 4 4 2 :brass;box bore 1 1 2 @0,0,1;cutlive panel groove difference bore slot=soot map=planar;joint root - 0 0 0;joint pivot root 1 0 0;bind panel pivot",
    );
    assert!(fails(&s, "studio_check").contains("slot_bake"));
    let b = edit(&s, "slot_bake panel 128 3");
    assert_eq!(s.glb(None).unwrap(), b.glb(None).unwrap());
    let plan = Prepared::new(&b, 20000).unwrap();
    assert_eq!(plan.sources, ["panel"]);
    assert_eq!(plan.before, plan.after);
    let (name, d) = &plan.draws[0];
    assert_eq!(name, "panel");
    let rough = &d.mat.maps.roughness.as_ref().unwrap().rgb;
    let metal = &d.mat.maps.metallic.as_ref().unwrap().rgb;
    assert!(rough.contains(&51) && rough.contains(&204));
    assert!(metal.contains(&26) && metal.contains(&204));
    let t = d.mat.texture.as_ref().unwrap();
    assert_eq!(t.width, 128);
    for expected in [[16, 16, 16], [238, 187, 85]] {
        assert!(t.rgb.as_chunks::<3>().0.contains(&expected));
    }
    let glb = plan.glb(&b, None).unwrap();
    let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
    assert!(doc["meshes"][0]["primitives"][0]["attributes"]["JOINTS_0"].is_number());
    assert!(fails(&edit(&b, "slot_bake panel off"), "studio_check").contains("slot_bake"));
    assert!(fails(&make(SHEET), "studio_check").contains("membrane"));
    let ball = make("box ball 2 2 2;subsurf ball 0 1 2");
    assert_eq!(Prepared::new(&ball, 20000).unwrap().before, 192);
}

#[test]
fn adjust_fillet_keeps_mask_material_and_end_controls() {
    let s = make(
        "mat edge FFBBAA;box rail 2 3 4;pick rail lip edge e0-1;fillet rail .25 4 edges=@lip end=arc profile=.62 measure=width slot=edge",
    );
    let b = edit(&s, "fillet_edit rail segments=7");
    let expected = make(
        "mat edge FFBBAA;box rail 2 3 4;pick rail lip edge e0-1;fillet rail .25 7 edges=@lip end=arc profile=.62 measure=width slot=edge",
    );
    assert_eq!(b.glb(None).unwrap(), expected.glb(None).unwrap());
    check(&b, "rail");
    let c = edit(
        &b,
        "fillet_edit rail radius=.18 profile=.5 slot=- harden=off",
    );
    assert!(query(&c, "fillet_info rail").contains("radius=0.18 segments=7 selected=1"));
    assert!(fails(&c, "fillet_edit rail width=1 radius=1").contains("duplicate"));
    assert!(fails(&c, "fillet_edit rail segments=40").contains("1..32"));
    assert!(fails(&c, "fillet_edit rail width=20").contains("limit_m="));
}

#[test]
fn disconnected_vertex_fans_are_reported_by_id() {
    let bow = "solid 0,0,0 1,0,0 0,1,0 0,0,1 -1,0,0 0,-1,0 0,0,-1 / 0,2,1 0,1,3 1,2,3 2,0,3 0,4,5 0,6,4 4,6,5 5,6,0";
    let s = make(&format!("repair_stage twin {bow}"));
    assert!(query(&s, "diagnose twin").contains("nonmanifold_vertex v0"));
    assert!(
        fails(&Scene::default(), &format!("polycage twin {bow}")).contains("nonmanifold_vertex v0")
    );
    assert!(fails(&s, "repair_apply twin").contains("nonmanifold_vertex v0"));
}

#[test]
fn semantic_masks_combinations_and_cut_interpolation() {
    let s = make(
        "mat blue 0044FF;box panel 4 4 2;cage panel;pick panel caps face z:max or z:min;pick panel side face @caps invert;pick panel lid face @caps minus z:min;pick panel guard edge boundary:lid and angle:60:120;pick panel lip vertex of:guard;slot panel @lid blue;pick panel painted face material:blue",
    );
    for (name, n) in [
        ("caps", 2),
        ("side", 4),
        ("lid", 1),
        ("guard", 4),
        ("lip", 4),
        ("painted", 1),
    ] {
        assert!(query(&s, &format!("picked panel {name}")).contains(&format!("count={n}")));
    }
    let p = edit(&s, "pick panel allfaces face island:f0");
    assert!(std::sync::Arc::ptr_eq(
        &s.draws()[0].1.mesh,
        &p.draws()[0].1.mesh
    ));
    assert!(query(&p, "picked panel allfaces").contains("count=6"));
    let c = edit(
        &p,
        "box tool 1 1 1 @0,0,.75;cutlive panel reveal difference tool;pick panel lamps face owner:reveal;pick panel trim edge rim:reveal",
    );
    assert!(query(&c, "picked panel trim").contains("count=4"));
    assert!(query(&c, "picked panel lamps").contains("count=5"));
    assert!(fails(&s, "pick panel invalid edge e0-123,e5-124").contains("e0-123 e5-124"));
}

#[test]
fn sheets_rip_fill_and_merge_keep_distinct_corner_data() {
    let a = make("box b 4 2 1;cage b;face_edit b rip z:max 0 0 1");
    assert!(query(&a, "cage_info b").contains("sheet=true"));
    assert_eq!(query(&a, "boundaries b").lines().count(), 2);
    let t = make(
        "polycage t sheet 0,0,0 1,0,0 0,1,0 0,0,1 / 0,2,1 0,1,3 1,2,3;mat top FF0000;edge_edit t fill open top",
    );
    check(&t, "t");
    assert!(query(&t, "cage_info t").contains("slots=2"));
    let m = make(
        "polycage w sheet 0,0,0 1,0,0 0,1,0 1.01,0,0 1.01,1,0 .01,1,0 / 0,1,2 3,4,5;corner_attr w f1 v3 mask .5;vertex_edit w merge v1,v2,v3,v5 .02",
    );
    assert!(query(&m, "cage_face w f1").contains("mask=0.5"));
    assert!(query(&m, "cage_info w").contains("vertices=4"));
}

#[test]
fn union_intersection_and_knockout_are_live() {
    for (op, w) in [("union", "3.0"), ("intersect", "1.0")] {
        let a = make(&format!(
            "box a 2 2 2;box b 2 2 2 @1,.3,.4;cutlive a stage {op} b"
        ));
        assert!(query(&a, "bounds a").contains(&format!("size=[{w},")));
        assert!(fails(&a, "cutlive b cycle difference a").contains("cyclic"));
        check(&a, "a");
    }
}

#[test]
fn journal_hole_corner_sharpness_and_modifiers_survive_repeated_reopen() {
    use joltcad::session::{Request, Session};
    let dir = std::env::temp_dir().join(format!("jolt-hole-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("wing.forge");
    let mut signature = None;
    for command in [
        SHEET,
        "corner_attr wing f0 v0 uv .25 .25;sharp wing e0-1 on;crease wing e0-1 .75;pick wing hole edge loop:e4-5",
        "membrane wing .08 inside",
        "membrane wing .14 outside",
        "membrane wing off",
    ] {
        let mut session = Session::open(&path).unwrap();
        let rev = session.revision().to_owned();
        session
            .apply(Request {
                code: command,
                revision: Some(&rev),
                ..Default::default()
            })
            .unwrap();
        let again = Session::open(&path).unwrap();
        let layout = "cage_info wing edges;cage_face wing f0;boundaries wing";
        let actual = query(again.scene(), layout);
        assert_eq!(actual, query(session.scene(), layout));
        if command != SHEET {
            assert!(
                actual.contains("crease=0.75 sharp=true") && actual.contains("uv=[0.25, 0.25]")
            );
            assert!(query(again.scene(), "picked wing hole").contains("count=4"));
            assert_eq!(signature.get_or_insert(actual.clone()), &actual);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn painted_cut_interpolates_channels_and_keeps_valid_tangents() {
    let dir = std::env::temp_dir().join(format!("jolt-cut-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut png = png::Encoder::new(std::fs::File::create(dir.join("normal.png")).unwrap(), 2, 2);
    png.set_color(png::ColorType::Rgb);
    png.write_header()
        .unwrap()
        .write_image_data(&[128, 128, 255].repeat(4))
        .unwrap();
    let src = "mat dark 171717;pbr dark - - normal.png;polycage panel solid -2,-2,0 2,-2,0 2,2,0 -2,2,0 -2,-2,1 2,-2,1 2,2,1 -2,2,1 / 0,3,2,1 4:0:1,5:1:1,6:1:0,7:0:0 0,1,5,4 1,2,6,5 2,3,7,6 3,0,4,7;corner_attr panel f1 v5 mask 1;corner_attr panel f1 v6 mask 1;corner_attr panel f1 v5 weights 0 1 0 0;corner_attr panel f1 v6 weights 0 1 0 0;corner_attr panel f1 v5 color 0 0 0;corner_attr panel f1 v6 color 0 0 0;box hole 2 2 1 @0,0,1;cutlive panel reveal difference hole slot=dark map=planar";
    let s = Scene::default().batch(src, &dir).unwrap().0.unwrap();
    let q = query(&s, "cage_face panel f1");
    for attribute in [
        "loop=1",
        "mask=0.25",
        "mask=0.75",
        "weights=[0.25, 0.75, 0.0, 0.0]",
        "color=[0.75, 0.75, 0.75]",
    ] {
        assert!(q.contains(attribute), "missing {attribute} in {q}");
    }
    let g = glb(&s);
    let parts = g["meshes"][0]["primitives"].as_array().unwrap();
    assert!(parts[0]["attributes"]["_JOLT_MASK"].is_number());
    assert!(parts[0]["attributes"]["_JOLT_WEIGHTS"].is_number());
    assert_eq!(parts[1]["extras"]["joltSlot"], "dark");
    assert!(parts[1]["attributes"]["TANGENT"].is_number());
    let b = s.batch("slot_bake panel 128 3", &dir).unwrap().0.unwrap();
    let studio = joltcad::studio::Prepared::new(&b, 20000).unwrap();
    assert!(studio.draws[0].1.mat.maps.normal.is_some());
    let closed = edit(&s, "cutstack panel apply;delete hole");
    let before = closed.glb(None).unwrap();
    assert!(fails(&closed, "unwrap panel 128 3").contains("slot dark"));
    assert_eq!(closed.glb(None).unwrap(), before);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn classic_boolean_promotes_to_a_live_bevel() {
    let s = make(
        "box block 6 4 2;box tool 2 2 1 @.5,0,.75;boolean block difference tool;cage block;fillet block .04 4 edges=curvature:-100:-80",
    );
    check(&s, "block");
    let info = query(&s, "fillet_info block");
    assert!(!info.contains("concave=0"), "{info}");
}

#[test]
fn malformed_and_oversized_modifiers_roll_back() {
    let s = make("box b 2 2 2;cage b;pick b top face z:max");
    let before = s.glb(None).unwrap();
    for cmd in [
        "fillet b NaN",
        "fillet b .1 0",
        "fillet b .5 5 profile=.96",
        "fillet b 1.5 4",
        "edge_edit b split e0-1 1",
        "corner_attr b f0 v0 weights 0 0 0 0",
        "corner_attr b f0 v0 normal 0 0 0",
        "face_edit b recess @top .12 5",
        "subsurf b 999999999999999999999999999 4 0",
        "slot_bake b 2049",
        "membrane b .5",
    ] {
        assert!(!fails(&s, cmd).is_empty());
        assert_eq!(before, s.glb(None).unwrap());
    }
}

#[test]
fn cut_fragments_retain_original_sharpness_crease_and_weight() {
    let s = make(
        "polycage plate solid -2,-2,0 2,-2,0 2,2,0 -2,2,0 -2,-2,1 2,-2,1 2,2,1 -2,2,1 / 0,3,2,1 4,5,6,7 0,1,5,4 1,2,6,5 2,3,7,6 3,0,4,7;crease plate e4-5 .6;sharp plate e4-5 on;bevel_weight plate e4-5 .4;box saw 1 1 1 @0,-2,1;cutlive plate nick difference saw",
    );
    let expected = "crease=0.6 sharp=true weight=0.4";
    for stage in [&s, &edit(&s, "move saw .3 0 0")] {
        let q = query(stage, "cage_info plate edges");
        assert_eq!(q.matches(expected).count(), 2, "{q}");
        check(stage, "plate");
    }
}

#[test]
fn strip_light_crosses_hardened_broad_planes_without_warping_normals() {
    let s = make(
        "mat steel AEBECB .9 .17;box hood 4 3 .4 :steel;cage hood;fillet hood .1 5 harden=on;face_strength hood z:max 5;normals_weighted hood 0 1;scale hood 1.1 .8 1.2;at hood 2.5 0 0;mirror hood left x",
    );
    check(&s, "hood");
    let mut checked = 0;
    for (_, d) in s.draws() {
        for tri in d.mesh.indices.as_chunks::<3>().0 {
            if tri
                .iter()
                .all(|&i| (d.mesh.positions[i as usize][2] - 0.2).abs() < 1e-6)
            {
                for &index in tri {
                    let n = glam::Vec3::from(d.mesh.normals[index as usize]);
                    assert!(n.distance(glam::Vec3::Z) < 1e-6, "broad plane normal {n:?}");
                }
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 4);
    let mut frames = Vec::new();
    for (index, x) in [-2., 0., 2.].into_iter().enumerate() {
        let mut strip = vec![];
        for j in 0..7 {
            strip.push(format!(
                "light beam{j} {x} {} 1.8 FFFFFF 1.8 5",
                j as f32 * 0.45 - 1.35
            ));
        }
        let lit = edit(&s, &strip.join(";"));
        let png = joltcad::view::render_scene(&lit, 0., 384, 256, 24., 35.).unwrap();
        if let Some(dir) = std::env::var_os("JOLTCAD_TOPOLOGY_STRIP") {
            std::fs::write(Path::new(&dir).join(format!("strip-{index}.png")), &png).unwrap();
        }
        frames.push(png);
    }
    assert!(frames.windows(2).all(|w| w[0] != w[1]));
    if let Some(dir) = std::env::var_os("JOLTCAD_TOPOLOGY_STRIP") {
        std::fs::write(Path::new(&dir).join("strip.glb"), s.glb(None).unwrap()).unwrap();
    }
}

#[test]
fn repair_weld_is_local_and_preserves_both_uv_sides() {
    let src = "repair_stage weld solid 0,0,0 1,0,0 0,1,0 0,0,1 1,0,0 / 0:0:0,2:1:0,1:0:1 0:0:0,4:1:0,3:0:1 4,2,3 2,0,3";
    let s = make(src);
    repair_roundtrip(&s, "weld", "weld v1 v4");
    let b = edit(&s, "repair weld weld v1 v4;repair_apply weld");
    check(&b, "weld");
    assert!(query(&b, "cage_face weld f0").contains("v1 uv=[0.0, 1.0]"));
    assert!(query(&b, "cage_face weld f1").contains("v1 uv=[1.0, 0.0]"));
    let t =
        make("repair_stage detached solid 0,0,0 1,0,0 0,1,0 0,0,1 0,0,0 / 4,2,1 4,1,3 1,2,3 2,4,3");
    check(
        &edit(&t, "repair detached weld v0 v4;repair_apply detached"),
        "detached",
    );
}

#[test]
fn pin_changes_after_a_live_cut_survive_the_next_tool_move() {
    let src = "box hood 5 4 1;box cutter 1 1 1 @0,0,.5;joint root - 0 0 0;joint low root 0 0 -1;joint high root 0 0 1;skin hood 1 low high;cutlive hood seat difference cutter;region feet hood z min;pin feet high=1";
    let s = make(src);
    let expected = query(&s, "weights feet");
    assert!(expected.contains("high=1"), "{expected}");
    let moved = edit(&s, "move cutter .25 0 0");
    assert_eq!(expected, query(&moved, "weights feet"));
}

#[test]
fn protected_corner_seams_cannot_be_dissolved_or_rotated() {
    let s = make(
        "polycage tile sheet 0,0,0 2,0,0 2,1,0 0,1,0 / 0:0:1,1:1:1,2:1:0 0:0:1,2:1:0,3:0:0;corner_attr tile f0 v0 mask .5",
    );
    for op in ["rotate", "dissolve"] {
        assert!(fails(&s, &format!("edge_edit tile {op} e0-2")).contains("protected seam"));
    }
    let clean = edit(
        &s,
        "corner_attr tile f0 v0 mask 0;edge_edit tile dissolve e0-2",
    );
    assert!(query(&clean, "cage_info tile").contains("faces=1"));
}

#[test]
fn unlink_takes_selection_from_the_exact_source_when_mesh_data_is_shared() {
    let s = make(
        "mat trim B08A21;box z 3 2 1;cage z;copy z a;link z linked;pick z lid face z:max;unlink linked;slot linked @lid trim",
    );
    assert!(query(&s, "cage_info linked").contains("slots=2"));
    assert!(query(&s, "cage_info a").contains("slots=1"));
    assert!(query(&s, "cage_info z").contains("slots=1"));
    assert!(fails(&s, "picked a lid").contains("unknown selection"));
    let b = edit(&s, "link linked twin;subsurf linked 0 2 1");
    assert!(query(&b, "subsurf_info twin").contains("export_triangles=48"));
    assert!(fails(&b, "slot twin @lid trim").contains("unlink"));
}

#[test]
fn cut_preview_checks_region_constraints_and_release_unhides_last_cutter() {
    let s = make("box hood 3 3 2;box nib 2 2 2 @1.3,1,1;region lid hood z max");
    let prior = s.glb(None).unwrap();
    for op in ["cut_preview", "cutlive"] {
        let e = fails(&s, &format!("{op} hood bite difference nib"));
        assert!(e.contains("region lid"), "{e}");
    }
    assert_eq!(s.glb(None).unwrap(), prior);
    let b = edit(&s, "unregion lid;cutlive hood bite difference nib");
    assert_eq!(glb(&b)["nodes"].as_array().unwrap().len(), 1);
    let c = edit(&b, "cage_release hood flatten");
    assert_eq!(glb(&c)["nodes"].as_array().unwrap().len(), 2);
}

#[test]
fn immutable_multislot_instances_share_run_geometry_and_keep_names() {
    let s = make(
        "mat copper D88751;box a 1 1 1;slot a z:max copper;link a b @3,0,0;mirror a c x;array a 3 0 3 0",
    );
    let draws = s.items();
    assert_eq!(draws.len(), 10);
    for i in 1..5 {
        assert!(std::sync::Arc::ptr_eq(&draws[0].mesh, &draws[i].mesh));
        assert!(std::sync::Arc::ptr_eq(&draws[5].mesh, &draws[i + 5].mesh));
    }
    let doc = glb(&s);
    for (i, id) in ["a", "a.1", "a.2", "b", "c"].iter().enumerate() {
        let node = &doc["nodes"][i];
        assert_eq!(node["name"], *id);
        let mesh = node["mesh"].as_u64().unwrap() as usize;
        assert_eq!(
            doc["meshes"][mesh]["primitives"][1]["extras"]["joltSlot"],
            "copper"
        );
    }
}

#[test]
fn base_slot_identity_and_baked_normal_survive_atlas_delivery() {
    let s = make(
        "mat satin 818288;mat ridge C8C8B2;mat teal 156978;box low 3 2 1 :satin;slot low z:max ridge;paint low teal;box high 3 2 1;unwrap low 128 3;bake low high 128 .1 3;delete high",
    );
    let doc = glb(&s);
    let parts = doc["meshes"][0]["primitives"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    for (part, label) in parts.iter().zip(["teal", "ridge"]) {
        let m = &doc["materials"][part["material"].as_u64().unwrap() as usize];
        assert_eq!(m["name"], label);
        assert_eq!(part["extras"]["joltSlot"], label);
        assert!(m["normalTexture"]["index"].is_number());
        assert!(part["attributes"]["TANGENT"].is_number());
    }
    let b = edit(&s, "pick low body face material:teal");
    assert!(query(&b, "picked low body").contains("count=5"));
}

#[test]
fn knife_accepts_interpolated_edge_endpoints_and_stitches_adjacent_faces() {
    let a = make(
        "polycage panel solid -2,-2,0 2,-2,0 2,2,0 -2,2,0 -2,-2,1 2,-2,1 2,2,1 -2,2,1 / 0,3,2,1 4,5,6,7 0,1,5,4 1,2,6,5 2,3,7,6 3,0,4,7;corner_attr panel f1 v5 mask 1;crease panel e4-5 .8",
    );
    let q = query(&a, "edit_preview panel edge knife f1 e4-5:.25 e6-7:.65");
    assert!(q.contains("faces_affected=count=4"), "{q}");
    let b = edit(&a, "edge_edit panel knife f1 e4-5:.25 e6-7:.65");
    check(&b, "panel");
    assert!(query(&b, "cage_face panel f1").contains("mask=0.25"));
    assert_eq!(
        query(&b, "cage_info panel edges")
            .matches("crease=0.8")
            .count(),
        2
    );
    assert!(fails(&a, "edge_edit panel knife f1 e0-1:.25 v6").contains("f1"));
    assert!(fails(&a, "edge_edit panel knife f1 e4-5:.2 e4-5:.5").contains("distinct"));
}

#[test]
fn membranes_reject_intersections_across_separate_sheet_islands() {
    let s = make(
        "polycage fins sheet 0,0,0 3,0,0 3,2,0 0,2,0 .5,.5,.12 3.5,.5,.12 3.5,2.5,.12 .5,2.5,.12 / 0,1,2,3 4,7,6,5;membrane fins .02 outside",
    );
    check(&s, "fins");
    let before = s.glb(None).unwrap();
    let message = fails(&s, "membrane fins .15 outside");
    assert!(message.contains("intersection"), "{message}");
    assert_eq!(s.glb(None).unwrap(), before);
    let b = edit(&s, "membrane fins off");
    assert_eq!(query(&b, "boundaries fins").lines().count(), 2);
}
#[test]
fn rims_beside_a_corner_and_far_slivers_stay_clean() {
    // A wheel arch whose rim passes a few micrometers from the body's edge.
    let s = make(
        "loft b .45:.78,.14:.85,.30:.88,.60:.78,.78:.60,.80:-.60,.80:-.78,.78:-.88,.60:-.85,.30:-.78,.14 1.28:.80,.15:.88,.36:.93,.60:.82,.82:.56,.75:-.56,.75:-.82,.82:-.93,.60:-.88,.36:-.80,.15 1.80:.76,.17:.84,.34:.87,.50:.74,.64:.50,.60:-.50,.60:-.74,.64:-.87,.50:-.84,.34:-.76,.17;rotate b 90 0 0;cylinder c .39 .5 20;rotate c 0 90 0;at c .85 -1.28 .335;cutlive b arch difference c;require",
    );
    edit(&s, "move c 0 .01 0;require");
    // Slivers left by a keyhole keep an area in the texture.
    make(
        "style semi;extrude L .07 -.085,.435 -.085,.29 -.06,.235 0,.205 .06,.235 .085,.29 .085,.435;rotate L 90 0 0;at L 0 -.315 0;fillet L .01 segments=2 edges=angle:20;cage_apply L;cage_release L;cylinder kh .017 .05 16;rotate kh 90 0 0;at kh 0 -.35 .325;extrude kh2 .05 -.007,.325 -.014,.265 .014,.265 .007,.325;rotate kh2 90 0 0;at kh2 0 -.35 0;boolean L difference kh;boolean L difference kh2;dress L steel tint=E0A83C name=brass size=128;require",
    );
}
