use joltcad::Scene;
use std::path::Path;

fn change(s: &Scene, code: &str) -> Scene {
    s.batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}: {e}"))
        .0
        .expect("expected edit")
}
fn scene(code: &str) -> Scene {
    change(&Scene::default(), code)
}
fn query(s: &Scene, code: &str) -> String {
    let (scene, log, result) = s
        .batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}: {e}"));
    assert!(scene.is_none() && log.is_empty());
    result
}
fn bad(s: &Scene, code: &str) {
    assert!(s.batch(code, Path::new(".")).is_err(), "accepted {code}");
}
fn field(text: &str, key: &str) -> f64 {
    text.split_whitespace()
        .find_map(|v| v.strip_prefix(key))
        .unwrap_or_else(|| panic!("missing {key} in {text}"))
        .parse()
        .unwrap()
}

#[test]
fn source_curves_are_editable_and_length_is_independent_of_parameterization() {
    let s = scene(
        "curve3d badge nurbs 1,0,0 1,1,0,.70710678 0,1,0 degree=2 knots=0,0,0,1,1,1;curve3d quarter arc 0,0,0 1,0,0 0,0,1 angle=90;curve3d spine bezier 0,0,0 0,0,0 0,0,0 0,0,8;curve3d fin bspline 0,0,0 1,2,0 2,2,0 3,0,0 4,2,0;curve3d tail line 0,0,3 1,1,1",
    );
    for name in ["badge", "quarter"] {
        let info = query(&s, &format!("curveinfo {name}"));
        assert!(
            (field(&info, "length_m=") - std::f64::consts::FRAC_PI_2).abs() < 1e-7,
            "{info}"
        );
        let mid = query(&s, &format!("curveinfo {name} fraction .5"));
        assert!(mid.contains("xyz=[0.707106"), "{mid}");
    }
    assert!(query(&s, "curveinfo spine distance 1").contains("xyz=[0.0, 0.0, 1.0]"));
    let c = change(
        &s,
        "curvejoin tail start spine end c1;curveknot fin 4 .63;curvept badge 1 1,1.2,0",
    );
    assert!(query(&c, "curveinfo tail point 0").contains("0.0, 0.0, 8.0"));
    assert!(query(&c, "curveinfo tail point 1").contains("0.0, 0.0, 32.0"));
    assert!(query(&c, "curveinfo fin span 0").contains("0.630000000"));
    assert_ne!(query(&c, "curveinfo badge"), query(&s, "curveinfo badge"));
    for code in [
        "curve3d a line 0,0,0 0,0,0",
        "curve3d a bezier 0,0,0 1,0,0",
        "curve3d a nurbs 0,0,0,0 1,0,0 degree=1",
        "curvept badge 1 nan,0,0",
        "curveknot fin 4 1",
        "curve3d q arc 0,0,0 1,0,0 1,0,0",
        "curveinfo badge fraction -1",
        "curvept tail 2 1,2,3",
        "curve3d q bspline 0,0,0 1,1,1 degree=1 knots=0,0,0,0",
    ] {
        bad(&s, code);
    }
}

#[test]
fn arbitrary_loft_matches_landmarks_holes_and_edits_without_touching_an_unrelated_mesh() {
    let code = "section3d a -1,-1:A 1,-1:B 1,1:C -1,1:D / -.2,-.2 -.2,.2 .2,.2 .2,-.2;section3d b 1,1:C -1,1:D -1,-1:A 0,-1.15 1,-1:B / -.15,-.15 -.15,.15 .15,.15 .15,-.15 origin=.15,0,1 normal=.1,0,1;section3d c 1,-1:B 1,1:C -1,1:D -1,-1:A / -.15,-.15 -.15,.15 .15,.15 .15,-.15 origin=.4,0,2 normal=.2,0,1;curve3d guide bezier 0,0,0 0,.03,.5 0,.03,1.5 0,0,2;skinloft body a b c rails=A:guide start=0,0,1 end=.2,0,1;box other 1 1 1;require";
    let s = scene(code);
    let info = query(&s, "pathinfo body");
    assert!(
        info.contains("columns=9 holes=1") && info.contains("rails=1"),
        "{info}"
    );
    assert!(query(&s, "sectioninfo b").contains("landmarks=C,D,A,B"));
    let modified = change(&s, "sectionpt b 0 3 0,-1.2;require");
    let mesh = |s: &Scene, k: &str| s.selected(k).unwrap()[0].1.mesh.clone();
    assert!(std::sync::Arc::ptr_eq(
        &mesh(&s, "other"),
        &mesh(&modified, "other")
    ));
    assert_ne!(
        mesh(&s, "body").positions,
        mesh(&modified, "body").positions
    );
    assert_eq!(s.glb(None).unwrap(), scene(code).glb(None).unwrap());
    for fail in [
        "section3d bad 0,0 1,1 0,1 1,0",
        "section3d bad 0,0 1,0 0,1 / 2,2 3,2 3,3",
        "sectionpt b 0 3 1,-1",
        "skinloft x a b rails=invalid:guide",
        "pathset body tension=nan",
        "skinloft x a a",
    ] {
        bad(&s, fail);
    }
}

#[test]
fn sweeps_have_metric_uvs_and_linked_tapers_rebuild_from_source() {
    let s = scene(
        "curve3d stem line 0,0,0 0,0,2;curve3d branch bezier 0,0,1 .2,.2,1 .5,.3,1.3 .5,.4,1.5;railform wire stem width=.02 height=.012 sides=12 repeat=.2;railform scroll stem,branch width=0:.03,.6:.025,1:.007 height=.012 start=round end=tip caplen=.02 branch=.55;link scroll mirrored;scale mirrored -1 1 1;require",
    );
    let wire = &s.selected("wire").unwrap()[0].1.mesh;
    assert_eq!(wire.indices.len() / 3, 44);
    let v = wire.uvs.iter().map(|uv| uv[1]).fold(0_f32, f32::min);
    assert!((v + 10.).abs() < 1e-5, "distance mapped as {v}");
    let m = change(
        &s,
        "pathset scroll width=0:.04,.75:.022,1:.006;curvept branch 1 .22,.23,1;require",
    );
    let obj = |s: &Scene, k: &str| s.selected(k).unwrap()[0].1.mesh.clone();
    assert!(std::sync::Arc::ptr_eq(
        &obj(&m, "scroll"),
        &obj(&m, "mirrored")
    ));
    assert!(std::sync::Arc::ptr_eq(&obj(&s, "wire"), &obj(&m, "wire")));
    assert_ne!(obj(&m, "scroll").positions, obj(&s, "scroll").positions);
    bad(&s, "pathset wire width=0:.2,.5:0,1:.2");
    bad(&s, "pathset wire width=NaN");
    bad(&s, "pathset wire sides=100000000");
    bad(&s, "curvept stem 1 0,0,0");
    bad(&s, "uv wire 2 1;pathset wire sides=10");
    change(&s, "pathdetach wire;uv wire 2 1;require");
}

#[test]
fn arbitrary_profiles_closed_loop_and_steep_bends_keep_seams_intact() {
    let s = scene(
        "curve3d loop arc 0,0,0 1,0,0 0,0,1;railform tube1 loop width=.04 height=.025 twist=360 sides=12;curve3d spine bezier 0,0,0 0,0,1 1,0,1 1,0,0;section3d base -.03,-.01 .03,-.01 .03,.01 -.03,.01;section3d mid 0,-.025 .04,0 0,.025 -.04,0;railform fancy spine profiles=0:base,.45:mid,1:base roll=0:0,.5:30,1:10 bank=8 end=tip;curve3d a line -.02,0,0 -.04,0,1;curve3d b line .02,0,0 .04,0,1;curve3d c line 0,0,0 0,0,1;railform guided c rails=a,b shape=ribbon height=.01;require",
    );
    let mesh = &s.selected("guided").unwrap()[0].1.mesh;
    assert!(mesh.positions.contains(&[0.04, 0.005, 1.]));
    assert!(mesh.positions.contains(&[-0.02, -0.005, 0.]));
    for code in [
        "pathset tube1 twist=30",
        "pathset guided rails=a,b,c",
        "railform nope loop end=tip",
        "curve3d cusp line 0,0,0 1,0,0 0,0,0;railform failed cusp",
        "railform bad c width=.02 sides=12 unknown=1",
    ] {
        bad(&s, code);
    }
}

#[test]
fn mounted_trim_refits_and_respects_back_wall_keepouts_and_patch_edges() {
    let s = scene(
        "sphere shell 1 48 24;curve3d guide line -.35,0,2 .35,0,2;inlaywire band guide shell width=.025 height=.015 embed=.004 clearance=.01 steps=12;require",
    );
    let m = change(
        &s,
        "reshape shell sphere 1.1 48 24;move shell 1.5 .25 0;require",
    );
    let band = &m.selected("band").unwrap()[0].1;
    assert_eq!(band.matrix, m.selected("shell").unwrap()[0].1.matrix);
    let high = band
        .mesh
        .positions
        .iter()
        .map(|p| p[2])
        .fold(0_f32, f32::max);
    assert!((1.108..1.114).contains(&high), "height {high}");
    for code in [
        "pathset band keepout=0,0,1,.1",
        "pathset band wall=3",
        "pathset band embed=.02",
        "pathset band faces=0",
        "move band 0 0 1",
        "delete shell",
        "reshape shell sphere .1",
        "pathset band clearance=1.5",
    ] {
        bad(&s, code);
    }
    change(&s, "pathdetach band;delete shell;require");
}

#[test]
fn continuous_grind_independent_fuller_edge_and_pole() {
    let s = scene(
        "mat polish FFF8DA 1 .08;mat dark 273240 .8 .6;bladegrind steel length=.94 width=.08 height=.012 style=hollow edge=.0003 fuller=.018 depth=.002 polish=polish floor=dark;require",
    );
    let root = query(&s, "grindslice steel 0");
    assert!((field(&root, "floor_thickness_m=") - 0.008).abs() < 1e-7);
    assert!(query(&s, "grindslice steel 1").contains("tip=true"));
    assert!(s.items().len() >= 3);
    let a = change(&s, "pathset steel fuller=.022;require");
    let b = change(&a, "pathset steel edge=.0004 style=convex;require");
    assert_eq!(
        field(&query(&a, "grindslice steel .2"), "edge_m="),
        field(&root, "edge_m=")
    );
    assert_eq!(field(&query(&b, "grindslice steel .2"), "fuller_m="), 0.022);
    let tip = b.selected("steel").unwrap()[0]
        .1
        .mesh
        .positions
        .iter()
        .copied()
        .filter(|p| p[2] == 0.94)
        .collect::<Vec<_>>();
    assert!(!tip.is_empty() && tip.iter().all(|p| p[0] == 0. && p[1] == 0.));
    for fail in [
        "pathset steel depth=.009",
        "pathset steel fuller=.06",
        "pathset steel edge=.007",
        "pathset steel style=rough",
    ] {
        bad(&s, fail);
    }
}
#[test]
fn six_asymmetric_feathers_share_three_finishes_and_retain_poles_at_lower_density() {
    let s = scene(include_str!("../benchmarks/design/feathers.jolt").trim());
    assert!(query(&s, "pathinfo right").contains("feathers=6"));
    assert!(s.items().len() >= 6);
    let low = change(&s, "pathset right steps=8 quality=delivery;require");
    let triangles = |s: &Scene| s.selected("right").unwrap()[0].1.mesh.indices.len() / 3;
    assert!(
        triangles(&low) * 4 <= triangles(&s) * 3,
        "{} vs {}",
        triangles(&low),
        triangles(&s)
    );
    assert!(query(&low, "pathinfo right").contains("marks=36"));
    assert!(!low.glb(None).unwrap().is_empty());
    let low = change(&low, "pathset left steps=8 quality=delivery;require");
    let silhouette = |scene: &Scene| {
        for id in ["left", "right"] {
            assert_eq!(
                query(scene, &format!("intersections {id}")),
                "intersections=0 []"
            );
        }
        let png = joltcad::view::render_scene(scene, 0., 320, 256, 0., 0.).unwrap();
        let mut reader = png::Decoder::new(png.as_slice()).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgb);
        // The amber vane has a warmer red channel than the studio backdrop.
        // Count maxima on its visible envelope, with two-pixel prominence.
        let shape = pixels
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| p[0] > p[2].saturating_add(3))
            .collect::<Vec<_>>();
        for half in [0..160, 160..320] {
            let (mut rising, mut high, mut low, mut peaks) = (true, 0, 0, 0);
            for x in half {
                let h = (0..256).find(|y| shape[y * 320 + x]).map_or(0, |y| 256 - y);
                if rising {
                    high = high.max(h);
                    if high >= h + 2 {
                        peaks += 1;
                        low = h;
                        rising = false;
                    }
                } else {
                    low = low.min(h);
                    if h >= low + 2 {
                        high = h;
                        rising = true;
                    }
                }
            }
            assert_eq!(peaks, 6);
        }
        shape
    };
    let (master, delivery) = (silhouette(&s), silhouette(&low));
    let (mut intersection, mut union) = (0, 0);
    for (a, b) in master.into_iter().zip(delivery) {
        intersection += usize::from(a && b);
        union += usize::from(a || b);
    }
    assert!(
        intersection * 100 > union * 98,
        "silhouettes differ at {intersection}/{union}"
    );
}

#[test]
fn resized_gem_tracks_crown_and_prong_contact_on_actual_facets() {
    let s = scene(
        "mat blue 0F4185 .1 .14;mat gold E7C461 .9 .23;mat navy 203860 .2 .24;gemcut cut diameter=.04 sides=12 prongs=6 crown=32 pavilion=41 metal=gold fallback=navy :blue;require",
    );
    let m = change(&s, "pathset cut diameter=.044 opaque=on;require");
    for sc in [&s, &m] {
        let info = query(sc, "pathinfo cut");
        assert!(field(&info, "contact_error_m=") < 1e-7);
        assert!(field(&info, "crown_clearance_m=") > 0.);
        assert!(sc.items().len() >= 2);
    }
    let big = query(&m, "pathinfo cut");
    let small = query(&s, "pathinfo cut");
    assert!((field(&big, "crown_m=") / field(&small, "crown_m=") - 1.1).abs() < 1e-5);
    assert!(big.contains("opaque=true"));
    bad(&s, "pathset cut prongs=22");
    bad(&s, "pathset cut gap=.02");
}

#[test]
fn oval_wrap_recalculates_turns_and_places_two_recesses_per_stitch() {
    let s = scene(
        "mat flax E9D7AE;mat oxblood 52291A;gripwrap handle length=.114 pitch=.018 overlap=.0025 stitch=.008 threadmat=flax :oxblood;require",
    );
    let m = change(&s, "pathset handle length=.18;require");
    let a = query(&s, "pathinfo handle");
    let b = query(&m, "pathinfo handle");
    assert!(field(&b, "turns=") > field(&a, "turns=") + 3.);
    assert!(field(&b, "stitches=") > field(&a, "stitches="));
    assert_eq!(field(&b, "holes="), 2. * field(&b, "stitches="));
    assert!(
        field(&b, "min_spacing_m=") > 0.006 && field(&b, "max_spacing_m=") < 0.01,
        "{b}"
    );
    for code in [
        "pathset handle overlap=.02",
        "pathset handle stitch=.00002",
        "pathset handle taper=0",
        "pathset handle length=10000",
    ] {
        bad(&s, code);
    }
    change(&s, "pathset handle stitch=0;require");
}

// Intersect the actual surface in the front/back direction. A material-only
// overlay would leave these two extrema unchanged.
fn y_limits(m: &joltcad::Mesh, x: f32, z: f32) -> [f32; 2] {
    use glam::{Vec2, Vec3};
    let p = Vec2::new(x, z);
    let mut bounds = [f32::INFINITY, f32::NEG_INFINITY];
    for tri in m.indices.as_chunks::<3>().0 {
        let xyz = tri.map(|i| Vec3::from(m.positions[i as usize]));
        let [a, b, c] = xyz.map(|q| Vec2::new(q.x, q.z));
        let d = (b - a).perp_dot(c - a);
        if d.abs() < 1e-14 {
            continue;
        }
        let v = (p - a).perp_dot(c - a) / d;
        let w = (b - a).perp_dot(p - a) / d;
        let u = 1. - v - w;
        if u.min(v).min(w) >= -1e-5 {
            let y = xyz[0].y * u + xyz[1].y * v + xyz[2].y * w;
            bounds = [bounds[0].min(y), bounds[1].max(y)];
        }
    }
    assert!(bounds[0].is_finite());
    bounds
}

#[test]
fn seventeen_genuine_recesses_per_face_and_independent_engraving_slots() {
    let initial = scene(
        "mat wall 322711 .8 .36;mat enamel 114478 .1 .15;mat core 65B6EC;bladegrind sword length=.8 width=.08 height=.012 fuller=.022 depth=.002;curve3d zig line -.004,0,.025 .004,0,.035 .004,0,.025 -.004,0,.035;require",
    );
    let carved = change(
        &initial,
        "runecut sword zig face=both kind=v width=.002 depth=.0008 copies=17 offset=0,0,.025 wallmat=wall enamel=enamel core=core;require",
    );
    let info = query(&carved, "pathinfo sword");
    assert!(info.contains("marks_per_face=17 faces=2"), "{info}");
    assert!(
        (field(&info, "remaining_wall_m=") - 0.0064).abs() < 1e-5,
        "{info}"
    );
    assert!(carved.items().len() >= 4);
    let m = &carved.selected("sword").unwrap()[0].1.mesh;
    for i in 0..17 {
        let z = 0.03 + 0.025 * i as f32;
        for y in y_limits(m, 0., z) {
            assert!((y.abs() - 0.0032).abs() < 1e-5, "mark {i} y={y}");
        }
        for y in y_limits(m, -0.007, z) {
            assert!((y.abs() - 0.004).abs() < 1e-5);
        }
    }
    let restored = change(&carved, "pathpop sword;require");
    assert_eq!(restored.glb(None).unwrap(), initial.glb(None).unwrap());
    bad(
        &initial,
        "runecut sword zig face=both width=.002 depth=.004 wall=.0001",
    );
    bad(&initial, "runecut sword zig width=.02");
}

#[test]
fn closed_u_groove_preserves_negative_space_and_removable_snapshots() {
    let s = scene(
        "box plate .2 .012 .2;curve3d badge line -.02,0,-.02 .02,0,-.02 .02,0,.02 -.02,0,.02 closed=on",
    );
    let m = change(
        &s,
        "runecut plate badge width=.006 depth=.002 kind=u;require",
    );
    let mesh = &m.selected("plate").unwrap()[0].1.mesh;
    assert!((y_limits(mesh, 0., 0.)[0] + 0.006).abs() < 1e-6);
    assert!((y_limits(mesh, 0.02, 0.)[0] + 0.004).abs() < 1e-6);
    assert_eq!(
        change(&m, "pathpop plate;require").glb(None).unwrap(),
        s.glb(None).unwrap()
    );
}

#[test]
fn local_lattice_holds_shut_lines_and_replays_without_uv_drift() {
    let input = scene("box hood 2 1 .2;subdivide hood 2 0;require");
    let a = change(
        &input,
        "cagewarp hood lattice grid=3,3,3 controls=1,1,2:0,0,.15|2,1,2:.02,0,.02 freeze=base,rim symmetry=x;require",
    );
    let src = input.selected("hood").unwrap()[0].1.mesh.clone();
    let out = a.selected("hood").unwrap()[0].1.mesh.clone();
    assert_eq!(src.uvs, out.uvs);
    assert_eq!(src.indices, out.indices);
    assert_ne!(src.positions, out.positions);
    for (p, q) in src.positions.iter().zip(&out.positions) {
        if p[0].abs() == 1. || p[1].abs() == 0.5 || p[2] < 0. {
            assert_eq!(p, q, "shut line moved");
        }
    }
    let b = change(&a, "pathset hood controls=1,1,2:0,0,.21;require");
    let expected = change(
        &input,
        "cagewarp hood lattice controls=1,1,2:0,0,.21 freeze=base,rim symmetry=x;require",
    );
    assert_eq!(b.glb(None).unwrap(), expected.glb(None).unwrap());
    assert_eq!(
        change(&b, "pathpop hood").glb(None).unwrap(),
        input.glb(None).unwrap()
    );
    for code in [
        "pathset hood controls=1,1,7:1,0,0",
        "pathset hood grid=1000,1000,1000",
        "pathset hood controls=1,1,1:inf,0,0",
    ] {
        bad(&a, code);
    }
}

#[test]
fn bend_followed_by_falloff_and_target_shrink_preserves_anchors() {
    let s = scene(
        "curve3d straight line 0,0,0 0,0,1;railform horn straight width=.15 height=.15 sides=12 steps=16;curve3d bend bezier 0,0,0 0,0,.35 .1,0,.65 .3,0,1;cagewarp horn bend bend freeze=base;cagewarp horn taper factor=.32 freeze=base;require",
    );
    let m = change(&s, "curvept bend 3 .45,.2,.92;require");
    let (a, b) = (
        s.selected("horn").unwrap()[0].1.mesh.clone(),
        m.selected("horn").unwrap()[0].1.mesh.clone(),
    );
    assert_eq!(a.uvs, b.uvs);
    assert_ne!(a.positions, b.positions);
    for (p, q) in a.positions.iter().zip(&b.positions) {
        if p[2] == 0. {
            assert_eq!(p, q);
        }
    }
    change(
        &m,
        "cagewarp horn twist angle=20 falloff=0:0,1:1;cagewarp horn squash factor=.95;cagewarp horn stretch factor=1.05;require",
    );
    let cover = scene(
        "box receiver 3 3 .01 @0,0,.15;box cover 1 1 .1;cagewarp cover shrink receiver direction=0,0,1 freeze=base offset=.005;require",
    );
    let top = |s: &Scene| {
        s.selected("cover").unwrap()[0]
            .1
            .mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(0_f32, f32::max)
    };
    assert!((top(&cover) - 0.14).abs() < 1e-6);
    assert!((top(&change(&cover, "move receiver 0 0 .01")) - 0.15).abs() < 1e-6);
    bad(&cover, "delete receiver");
    bad(
        &cover,
        "cagewarp receiver shrink cover direction=0,0,-1 miss=hold",
    );
}

#[test]
fn one_rule_resizes_nested_wheel_and_grille_patterns_without_losing_exceptions() {
    let code = "box spoke .1 .01 .01;box variant .06 .03 .01;box post .01 .01 .04;curve3d grille line 1,0,0 3,0,0;arrayrule teeth 6;patharray row post path grille rule=teeth factor=2 margin=.05 skip=1;patharray spokes spoke radial radius=.24 rule=teeth seed=17 variants=variant;arrayitem spokes 2 variant=variant offset=0,0,.01;patharray wheels spokes.* radial count=2 radius=1.2;require";
    let s = scene(code);
    let m = change(&s, "arrayrule teeth 8;require");
    for (k, n) in [("row.", 15), ("spokes.", 8), ("wheels.", 16)] {
        assert_eq!(m.selected(&format!("{k}*")).unwrap().len(), n, "{k}");
    }
    assert!(m.selected("row.1").is_err());
    let mesh = |s: &Scene, k: &str| s.selected(k).unwrap()[0].1.mesh.clone();
    assert!(std::sync::Arc::ptr_eq(
        &mesh(&m, "spokes.2"),
        &mesh(&m, "variant")
    ));
    assert!(std::sync::Arc::ptr_eq(
        &mesh(&m, "wheels.0.2"),
        &mesh(&m, "variant")
    ));
    assert_eq!(m.selected("wheels.0.2").unwrap()[0].1.matrix.w_axis.z, 0.01);
    let restored = change(&m, "arrayrule teeth 2;arrayrule teeth 8;require");
    assert_eq!(restored.glb(None).unwrap(), m.glb(None).unwrap());
    for fail in [
        "arrayrule teeth 999999",
        "arraytune spokes gap=2",
        "arrayitem row 99 skip=on",
        "arrayrelease spokes",
        "patharray row post path grille count=1",
        "arrayitem spokes 1 variant=missing",
        "arraytune row count=8",
        "arraytune row seed=nan",
        "arrayitem row 2 offset=0,0,nan",
    ] {
        bad(&m, fail);
    }
}

#[test]
fn area_boundary_and_distance_layouts_honor_holes_spacing_and_replay() {
    let code = "section3d holes -1,-1 1,-1 1,1 -1,1 / -.3,-.3 -.3,.3 .3,.3 .3,-.3;box mark .02 .02 .02;patharray paneldots mark panel holes count=34 margin=.06 gap=.08 seed=13;patharray outline mark boundary holes loop=1 spacing=.2;box host 1 1 .1 @0,0,3;patharray topdots mark surface host count=12 margin=.08 normal=0,0,1 cone=5 footprint=.02 gap=.03 seed=42;require";
    let s = scene(code);
    assert_eq!(s.glb(None).unwrap(), scene(code).glb(None).unwrap());
    let dots = s.selected("paneldots.*").unwrap();
    for (i, (_, d)) in dots.iter().enumerate() {
        let p = d.matrix.w_axis.truncate();
        assert!(p.x.abs().max(p.y.abs()) < 0.941);
        assert!(p.x.abs().max(p.y.abs()) > 0.299);
        for (_, previous) in &dots[..i] {
            assert!(p.distance(previous.matrix.w_axis.truncate()) >= 0.07999);
        }
    }
    let m = change(&s, "move host 0 0 1;require");
    for (_, d) in m.selected("topdots.*").unwrap() {
        let p = d.matrix.w_axis.truncate();
        assert!((p.z - 4.05).abs() < 1e-6 && p.x.abs().max(p.y.abs()) <= 0.401);
    }
    assert!(s.selected("outline.*").unwrap().len() >= 11);
    bad(&s, "arraytune topdots gap=3");
    bad(&s, "patharray excess mark surface host spacing=.0000001");
}

#[test]
fn adaptive_view_levels_preserve_control_data_and_master_geometry() {
    let s = scene(
        "curve3d a bezier 0,0,0 0,0,.4 .01,0,.9 .2,0,1;railform master a width=.023 height=.014 end=tip caplen=.03;box blank .2 .2 .2;camera thumbnail 0 -6 .5 0 0 .5 50 36 64 64;require",
    );
    let source = query(&s, "curveinfo a;curveinfo a point 1;pathinfo master");
    let m = change(
        &s,
        "pathlod master low delivery camera=thumbnail;pathlod master high render;edgelevel blank bevel_low .01 delivery pixels=64 span=1;edgelevel blank bevel_high .01 render;require",
    );
    let draw = |s: &Scene, k: &str| s.selected(k).unwrap()[0].1.mesh.clone();
    let n = |k: &str| draw(&m, k).indices.len();
    assert!(n("low") < n("master") && n("master") < n("high"));
    assert!(n("bevel_low") < n("bevel_high"));
    assert!(std::sync::Arc::ptr_eq(
        &draw(&s, "master"),
        &draw(&m, "master")
    ));
    assert_eq!(
        query(&m, "curveinfo a;curveinfo a point 1;pathinfo master"),
        source
    );
    assert!(query(&m, "pathinfo low").contains("level=delivery"));
    for k in ["high", "master", "low"] {
        let p = draw(&m, k);
        assert!(p.positions.contains(&[0.2, 0., 1.]), "{k} lost its tip");
    }
    let next = change(&m, "curvept a 3 .18,0,1.1;require");
    assert!(std::sync::Arc::ptr_eq(
        &draw(&m, "low"),
        &draw(&next, "low")
    ));
    assert_ne!(
        draw(&m, "master").positions,
        draw(&next, "master").positions
    );
    for code in [
        "pathlod master master render",
        "pathlod master bad delivery pixels=0",
        "pathlod master bad delivery camera=missing",
        "pathlod master bad edit importance=nan",
        "edgelevel blank bad .01 render turn=.5",
        "pathlod master bad delivery bake=99999",
    ] {
        bad(&s, code);
    }
}

#[test]
fn masks_report_three_review_sizes_and_bake_real_feather_marks() {
    let s = scene(
        "mat gold E4B85B .9 .16;mat ink 301C12 .4 .52;quillwing quill length=.12 width=.036 height=.005 marks=6 markwidth=.0012 crest=gold chase=ink;require",
    );
    let text = query(&s, "pathdetail quill span=.12");
    assert!(
        text.contains("64=")
            && text.contains("256=")
            && text.contains("1024=")
            && text.contains("px/lost")
            && text.contains("px/clear"),
        "{text}"
    );
    let m = change(
        &s,
        "detailmask quill p64 64 span=.12 @.06,0,0;detailmask quill p256 256 span=.12 @.12,0,0;detailmask quill p1024 1024 span=.12 @.18,0,0;pathlod quill small delivery pixels=64 span=.12 bake=256 cage=.003 @.24,0,0;require",
    );
    let b = query(&m, "pathinfo small");
    assert!(
        b.contains("misses=0") && b.contains("chase=") && !b.contains("chase=0"),
        "{b}"
    );
    let low = &m.selected("small").unwrap()[0].1;
    assert!(low.mesh.indices.len() < s.selected("quill").unwrap()[0].1.mesh.indices.len());
    assert_eq!(low.mat.texture.as_ref().unwrap().width, 256);
    let normal = low.mat.maps.normal.as_ref().unwrap();
    assert!(
        normal
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .any(|p| p[0] > 180 || p[1] > 180)
    );
    assert!(!m.glb(None).unwrap().is_empty());
}

#[test]
fn distance_grip_and_runes_retain_real_projected_pigment_and_emission() {
    let s = scene(
        "mat flax DABB93;mat dark 201620;mat blue 1E95CC;emission blue 1AA5F2 2;gripwrap h length=.075 width=.03 height=.025 stitch=.008 pitch=.018 thread=.00036 threadmat=flax :dark;box tablet .12 .012 .12;curve3d sign line -.035,0,-.02 0,0,.026 .035,0,-.02;runecut tablet sign width=.009 depth=.002 wallmat=dark core=blue;require",
    );
    let m = change(
        &s,
        "pathlod h wrap_small delivery bake=256 cage=.002;pathlod tablet tablet_small delivery bake=256 cage=.003 grooves=map;require",
    );
    for (name, feature) in [("wrap_small", "thread"), ("tablet_small", "core")] {
        let report = query(&m, &format!("pathinfo {name}"));
        assert!(
            report.contains("misses=0") && report.contains(feature),
            "{report}"
        );
        let low = &m.selected(name).unwrap()[0].1;
        assert!(
            low.mat.maps.normal.is_some()
                && low.mat.maps.metallic.is_some()
                && low.mat.maps.roughness.is_some()
        );
    }
    let tablet = &m.selected("tablet_small").unwrap()[0].1;
    assert_eq!(tablet.mesh.indices.len(), 36);
    assert!(
        tablet
            .mat
            .finish
            .as_ref()
            .unwrap()
            .emitter
            .as_ref()
            .unwrap()
            .rgb
            .iter()
            .any(|&v| v > 128)
    );
    assert!(s.selected("tablet").unwrap()[0].1.mesh.indices.len() > 100);
    bad(&s, "pathlod tablet bad delivery grooves=map");
    bad(
        &s,
        "pathlod tablet bad delivery bake=128 grooves=map cage=.00001",
    );
}

#[test]
fn saved_project_replays_sources_slots_arrays_and_rolls_back_failed_batches() {
    use joltcad::session::{Request, Session};
    use std::fs;
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    let folder = std::env::temp_dir().join(format!(
        "joltcad-paths-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir(&folder).unwrap();
    let scratch = Scratch(folder);
    let path = scratch.0.join("test.forge");
    let apply = |session: &mut Session, code: &str| {
        let rev = session.revision().to_owned();
        session.apply(Request {
            code,
            revision: Some(&rev),
            ..Request::default()
        })
    };
    let mut project = Session::open(&path).unwrap();
    assert!(apply(&mut project,"mat gold F8DA87 .8 .13;curve3d arc1 bezier 0,0,0 0,0,.1 .1,0,.2 .3,0,.2;railform scroll arc1 end=tip sides=12 :gold;link scroll pair;scale pair -1 1 1;quillwing mark marks=3 crest=gold;arrayrule dial 4;patharray fan mark radial radius=.35 rule=dial;arrayitem fan 1 skip=on;pathlod mark low delivery;require").unwrap().saved);
    assert!(
        apply(
            &mut project,
            "curvept arc1 1 0,.03,.14;arrayrule dial 6;pathset scroll taper=.51;require"
        )
        .unwrap()
        .saved
    );
    let rev = project.revision().to_owned();
    let data = fs::read(&path).unwrap();
    let glb = project.scene().glb(None).unwrap();
    let info = "curveinfo arc1;pathinfo scroll;pathinfo low;arrayinfo fan";
    let text = query(project.scene(), info);
    assert!(
        apply(
            &mut project,
            "curvept arc1 1 0,.05,.06;arrayrule dial 8;pathset scroll sides=1;require"
        )
        .is_err()
    );
    assert_eq!(rev, project.revision());
    assert_eq!(fs::read(&path).unwrap(), data);
    assert_eq!(project.scene().glb(None).unwrap(), glb);
    drop(project);
    let mut reopened = Session::open(&path).unwrap();
    assert_eq!(reopened.revision(), rev);
    assert_eq!(query(reopened.scene(), info), text);
    assert_eq!(reopened.scene().glb(None).unwrap(), glb);
    assert!(
        apply(
            &mut reopened,
            "curvept arc1 2 .13,.02,.2;arrayrule dial 7;require"
        )
        .unwrap()
        .saved
    );
    let edited = reopened.scene().glb(None).unwrap();
    assert_ne!(edited, glb);
    assert_eq!(
        Session::open(&path).unwrap().scene().glb(None).unwrap(),
        edited
    );
}

#[test]
fn sparse_circle_uses_intermediate_frames_and_omitted_scatter_items_reserve_their_spots() {
    let s = scene(
        "curve3d ring arc 0,0,0 1,0,0 0,0,1;box bar .04 .02 .01;patharray pair bar path ring count=2 up=0,0,1;section3d panel -1,-1 1,-1 1,1 -1,1;patharray dots bar panel panel count=12 gap=.2 seed=73;curve3d strip line 0,0,0 1,0,0;patharray row bar path strip spacing=.2;require",
    );
    let transform = |s: &Scene, k: &str| s.selected(k).unwrap()[0].1.matrix;
    let (a, b) = (transform(&s, "pair.0"), transform(&s, "pair.1"));
    assert!(a.x_axis.dot(b.x_axis) < -0.99999);
    assert!(a.z_axis.dot(b.z_axis) > 0.99999);
    assert_eq!(s.selected("row.*").unwrap().len(), 6);
    let t = change(&s, "arrayitem dots 3 skip=on;require");
    assert!(t.selected("dots.3").is_err());
    for i in (0..12).filter(|&i| i != 3) {
        let k = format!("dots.{i}");
        assert_eq!(transform(&s, &k), transform(&t, &k));
    }
    assert_eq!(
        change(&t, "arrayitem dots 3 reset").glb(None).unwrap(),
        s.glb(None).unwrap()
    );
}

#[test]
fn closed_bezier_handles_and_wrap_seams_remain_continuous() {
    let s = scene(
        "curve3d badge bezier 0,0,0 1,0,0 1,1,0 0,1,0 -1,1,0 -1,0,0 0,0,0 closed=on;curvept badge 1 .8,.1,0 smooth;curvept badge 0 0,0,.2 smooth;railform edge badge width=.02 height=.01;gripwrap grip stitch=0 repeat=.014;require",
    );
    for (i, v) in [
        (0, "[0.0, 0.0, 0.2]"),
        (1, "[0.8, 0.1, 0.2]"),
        (5, "[-0.8, -0.1, 0.2]"),
        (6, "[0.0, 0.0, 0.2]"),
    ] {
        assert!(query(&s, &format!("curveinfo badge point {i}")).contains(v));
    }
    let tiles = field(&query(&s, "pathinfo grip"), "around_repeats=") as f32;
    assert!(tiles >= 2.);
    let mesh = &s.selected("grip").unwrap()[0].1.mesh;
    let mut seam = 0;
    for (p, [u, v]) in mesh.positions.iter().zip(&mesh.uvs) {
        if *u == 0. && p[2] > 1e-5 && p[2] < 0.15999 {
            seam += 1;
            assert!(
                mesh.positions
                    .iter()
                    .zip(&mesh.uvs)
                    .any(|(q, [a, b])| p == q && (a - tiles).abs() < 1e-5 && (b - v).abs() < 1e-5)
            );
        }
    }
    assert!(seam > 20);
}

#[test]
fn fender_preserves_authored_landmarks_across_perpendicular_world_planes() {
    let s = scene(
        "section3d nose -.09,0,-.05:A -.09,0,.05:B .09,0,.05:C .09,0,-.05:D;section3d turn -.09,.05:A -.09,-.05:B .09,-.05:C .09,.05:D origin=0,.7071,.2929 normal=0,1,1 axis=1,0,0;section3d crown .09,.95,1:C -.09,.95,1:B -.09,1.05,1:A .09,1.05,1:D;skinloft fender nose turn crown start=0,1,0 end=0,0,1;require",
    );
    let mesh = &s.selected("fender").unwrap()[0].1.mesh;
    for p in [
        [-0.09, 0., -0.05],
        [0.09, 0., 0.05],
        [0.09, 0.95, 1.],
        [-0.09, 1.05, 1.],
    ] {
        assert!(
            mesh.positions
                .iter()
                .any(|&q| glam::Vec3::from(p).distance(glam::Vec3::from(q)) < 1e-6)
        );
    }
    assert!(query(&s, "pathinfo fender").contains("columns=4"));
}

#[test]
fn path_help_is_unique_and_legacy_sweep_and_loft_signatures_survive() {
    let design = joltcad::help(Some("design")).unwrap();
    for cmd in "curve3d curvept curveknot curvejoin curveinfo section3d sectionpt sectioninfo skinloft pathset pathinfo pathdetach pathlod edgelevel pathdetail detailmask arrayrule patharray arraytune arrayitem arrayinfo arrayrelease cagewarp pathpop runecut gripwrap gemcut bladegrind grindslice quillwing railform inlaywire".split_whitespace() {
        let sig=joltcad::help(Some(cmd)).unwrap();
        assert_eq!(sig.split_whitespace().next(),Some(cmd));
        assert_eq!(design.lines().filter(|line|line.split_whitespace().next().is_some_and(|names|names.split('|').any(|op|op==cmd))).count(),1,"duplicate help for {cmd}");
    }
    assert!(
        joltcad::help(Some("sweep"))
            .unwrap()
            .contains("radiusX radiusY")
    );
    assert!(joltcad::help(Some("loft")).unwrap().contains("ascending z"));
}

#[test]
fn host_watches_include_generated_instances_and_the_deformed_receivers_own_frame() {
    let s = scene(
        "box support .4 .4 .02;patharray sides support radial radius=1 count=3;curve3d guide line -.1,0,.3 .1,0,.3;inlaywire wire guide sides.1 embed=.002 width=.02 height=.01;require",
    );
    let t = change(&s, "arrayitem sides 1 offset=.1,.2,.3;require");
    let matrix = |s: &Scene, k: &str| s.selected(k).unwrap()[0].1.matrix;
    assert_ne!(matrix(&s, "wire"), matrix(&t, "wire"));
    assert_eq!(matrix(&t, "wire"), matrix(&t, "sides.1"));
    bad(&t, "arrayitem sides 1 skip=on");
    let sh = scene(
        "box receiver 3 3 .01 @0,0,.15;box cover 1 1 .1;cagewarp cover shrink receiver direction=0,0,1 freeze=base offset=.005;require",
    );
    let t = change(&sh, "move cover 0 0 .04;require");
    let d = &t.selected("cover").unwrap()[0].1;
    let top = d
        .mesh
        .positions
        .iter()
        .map(|p| d.matrix.transform_point3(glam::Vec3::from(*p)).z)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!((top - 0.14).abs() < 1e-6);
    bad(&sh, "move cover 0 0 .4");
}

#[test]
fn section_point_identity_survives_clockwise_input_and_hole_normalization() {
    let s = scene(
        "section3d outline 0,0:A 0,1:B 1,1:C 1,0:D / .3,.3 .7,.3 .7,.7 .3,.7;sectionpt outline 0 1 .02,1.3;sectionpt outline 1 3 .312,.711",
    );
    let a = query(&s, "sectioninfo outline point 0 1");
    assert!(a.contains("label=B xy=[0.02, 1.3]"), "{a}");
    assert!(query(&s, "sectioninfo outline point 1 3").contains("xy=[0.312, 0.711]"));
    assert!(query(&s, "sectioninfo outline").contains("landmarks=A,B,C,D"));
    bad(&s, "sectioninfo outline point 1 4");
}

#[test]
fn engraved_hollow_blade_keeps_importable_corner_angles_under_twenty_thousand_triangles() {
    let s = scene(
        "mat polish FFF8DA 1 .08;mat dark 273240 .8 .6;mat steel 91ABC0 .85 .24;mat enamel 114478 .1 .15;mat core 65B6EC;bladegrind sword length=.8 width=.08 height=.012 style=hollow edge=.0003 fuller=.022 depth=.002 polish=polish floor=dark :steel;curve3d zig line -.004,0,.025 .004,0,.035 .004,0,.025 -.004,0,.035;runecut sword zig face=both kind=v width=.002 depth=.0008 copies=17 offset=0,0,.025 wallmat=polish enamel=enamel core=core;require 20000",
    );
    let m = &s.selected("sword").unwrap()[0].1.mesh;
    // Both cutting-edge extrema must survive the transition from the full
    // polished arc to the reduced near-pole ring.
    for &[x, y, z] in &m.positions {
        if z > 0.75 && y == 0. && x > 0. {
            assert!(
                m.positions.contains(&[-x, 0., z]),
                "asymmetric cutting edge at {z}"
            );
        }
    }
    for face in m.indices.as_chunks::<3>().0 {
        let p = face.map(|i| glam::Vec3::from(m.positions[i as usize]).as_dvec3());
        for i in 0..3 {
            let a = (p[(i + 1) % 3] - p[i]).normalize();
            let b = (p[(i + 2) % 3] - p[i]).normalize();
            assert!(a.cross(b).length() > 0.0004, "sliver at {p:?}");
        }
    }
    bad(&s, "edgelevel sword beveled .0001 edit");
    let copy = change(
        &s,
        "pathlod sword distant delivery grooves=map bake=512 cage=.002 @.12,0,0;require",
    );
    let d = &copy.selected("distant").unwrap()[0].1;
    assert!(d.mesh.indices.len() * 10 < m.indices.len());
    assert!(query(&copy, "pathinfo distant").contains("misses=0"));
    // Look up each physical crossing in the actual baked atlas, on both
    // sides. A nonzero global count alone could miss an entire row of runes.
    let texture = d.mat.texture.as_ref().unwrap();
    let point_has_core = |z: f32, side: f32| {
        use glam::Vec2;
        let p = Vec2::new(0., z);
        d.mesh.indices.as_chunks::<3>().0.iter().any(|f| {
            let coords = f.map(|i| d.mesh.positions[i as usize]);
            if !coords.iter().all(|p| p[1] * side > 0.) {
                return false;
            }
            let [a, b, c] = coords.map(|p| Vec2::new(p[0], p[2]));
            let den = (b - a).perp_dot(c - a);
            if den.abs() < 1e-12 {
                return false;
            }
            let v = (p - a).perp_dot(c - a) / den;
            let w = (b - a).perp_dot(p - a) / den;
            let u = 1. - v - w;
            if u.min(v).min(w) < -1e-5 {
                return false;
            }
            let [a, b, c] = f.map(|i| Vec2::from(d.mesh.uvs[i as usize]));
            let uv = (a * u + b * v + c * w) * texture.width as f32;
            let x = uv.x as i32;
            let y = uv.y as i32;
            (y - 2..=y + 2).any(|row| {
                (x - 2..=x + 2).any(|col| {
                    if !(0..texture.width as i32).contains(&col)
                        || !(0..texture.height as i32).contains(&row)
                    {
                        return false;
                    }
                    let offset = 3 * (row as usize * texture.width as usize + col as usize);
                    let rgb = &texture.rgb[offset..offset + 3];
                    rgb[2] > 200 && rgb[1] > 140 && rgb[0] < 155
                })
            })
        })
    };
    for side in [-1., 1.] {
        for index in 0..17 {
            let z = 0.03 + index as f32 * 0.025;
            assert!(point_has_core(z, side), "missing baked core {side} {index}");
            assert!(
                !point_has_core(z + 0.0125, side),
                "filled gap {side} {index}"
            );
        }
    }
}

#[test]
fn reference_examples_execute_as_independent_checked_batches() {
    let mut count = 0;
    for block in include_str!("../docs/paths.md").split("```jolt\n").skip(1) {
        let code = block.split_once("\n```").unwrap().0;
        assert!(code.lines().last().unwrap().starts_with("require"));
        let s = scene(code);
        assert!(!s.glb(None).unwrap().is_empty());
        count += 1;
    }
    assert_eq!(count, 10);
}

#[test]
fn straight_guide_still_resolves_a_nonlinear_product_of_dimension_laws() {
    let s = scene(
        "curve3d guide line 0,0,0 0,0,1;railform shape guide shape=ribbon width=0:.2,1:.05 height=.05 taper=0:.4,1:1 chord=.0001;require",
    );
    let mesh = &s.selected("shape").unwrap()[0].1.mesh;
    let middle = mesh
        .positions
        .iter()
        .filter(|p| p[2] == 0.5)
        .map(|p| p[0].abs())
        .fold(0_f32, f32::max);
    assert!(
        (middle - 0.04375).abs() < 1e-6,
        "midpoint width {}",
        2. * middle
    );
    assert!(field(&query(&s, "pathinfo shape"), "stations=") > 5.);
}

#[test]
fn endpoint_matching_distinguishes_position_direction_and_derivative() {
    let initial = scene("curve3d src line 0,0,0 1,0,0;curve3d dst bezier 0,1,0 0,3,0 2,3,0 3,2,0");
    let c0 = change(&initial, "curvejoin dst start src end c0");
    let g1 = change(&initial, "curvejoin dst start src end g1");
    let c1 = change(&initial, "curvejoin dst start src end c1");
    for sc in [&c0, &g1, &c1] {
        assert!(query(sc, "curveinfo dst point 0").contains("xyz=[1.0, 0.0, 0.0]"));
    }
    assert!(query(&c0, "curveinfo dst point 1").contains("xyz=[1.0, 2.0, 0.0]"));
    assert!(query(&g1, "curveinfo dst point 1").contains("xyz=[3.0, 0.0, 0.0]"));
    assert_eq!(
        field(&query(&g1, "curveinfo dst parameter 0"), "speed="),
        6.
    );
    assert_eq!(
        field(&query(&c1, "curveinfo dst parameter 0"), "speed="),
        1.
    );
    bad(&initial, "curvejoin dst start src end c2");
}

#[test]
fn selected_top_patch_checks_both_triangles_and_detects_a_thin_exclusion() {
    let s = scene("box guard .4 .25 .02;curve3d guide line -.14,0,.3 .14,0,.3");
    let guard = &s.selected("guard").unwrap()[0].1.mesh;
    let top = guard
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, f)| f.iter().all(|&j| guard.positions[j as usize][2] > 0.))
        .map(|(i, _)| i.to_string())
        .collect::<Vec<_>>();
    assert_eq!(top.len(), 2);
    let m = change(
        &s,
        &format!(
            "inlaywire trim guide guard width=.01 height=.005 embed=.001 clearance=.01 faces={};require",
            top.join(",")
        ),
    );
    assert!((field(&query(&m, "pathinfo trim"), "relief_m=") - 0.004).abs() < 1e-6);
    for code in [
        format!("pathset trim faces={}", top[0]),
        format!("pathset trim faces={},{}", top[0], top[0]),
        "pathset trim keepout=.071,0,.01,.0001".into(),
        "pathset trim clearance=.09".into(),
        "pathset trim axis=0,0,0".into(),
    ] {
        bad(&m, &code);
    }
}

#[test]
fn pattern_exclusions_collision_skips_and_release_preserve_link_ownership() {
    let s = scene(
        "box stamp .05 .04 .01;curve3d stations line -1,0,0 1,0,0;patharray marks stamp path stations count=5 avoid=0,0,0,.04;require",
    );
    assert_eq!(s.selected("marks.*").unwrap().len(), 4);
    assert!(s.selected("marks.2").is_err());
    let m = change(&s, "arraytune marks avoid=- gap=.51 onhit=skip;require");
    assert_eq!(m.selected("marks.*").unwrap().len(), 3);
    for id in ["marks.0", "marks.2", "marks.4"] {
        assert!(m.selected(id).is_ok());
    }
    bad(&m, "move marks.2 0 0 .1");
    let released = change(
        &m,
        "arrayrelease marks;move marks.2 0 0 .1;reshape stamp box .07 .04 .01;require",
    );
    let source = &released.selected("stamp").unwrap()[0].1;
    for (_, d) in released.selected("marks.*").unwrap() {
        assert!(std::sync::Arc::ptr_eq(&source.mesh, &d.mesh));
    }
    assert!((released.selected("marks.2").unwrap()[0].1.matrix.w_axis.z - 0.1).abs() < 1e-6);
}

#[test]
fn local_anchor_spheres_and_silhouette_importance_change_only_eligible_samples() {
    let before = scene("box hood 2 1 .2;subdivide hood 2 0;require");
    let after = change(
        &before,
        "cagewarp hood lattice controls=1,1,2:0,0,.2 anchors=0,0,.1,.02 freeze=base;require",
    );
    let a = &before.selected("hood").unwrap()[0].1.mesh;
    let b = &after.selected("hood").unwrap()[0].1.mesh;
    assert_eq!(a.uvs, b.uvs);
    let mut locked = false;
    for (p, q) in a.positions.iter().zip(&b.positions) {
        if (glam::Vec3::from(*p) - glam::Vec3::Z * 0.1).length() < 0.02 {
            locked = true;
            assert_eq!(p, q);
        }
    }
    assert!(locked && a.positions != b.positions);
    let s = scene(
        "curve3d bow arc 0,0,0 .5,0,0 0,0,1 angle=125;railform ring bow width=.06 height=.04;pathlod ring low edit importance=.5;pathlod ring high edit importance=2;require",
    );
    let tris = |id: &str| s.selected(id).unwrap()[0].1.mesh.indices.len();
    assert!(tris("low") < tris("ring") && tris("ring") < tris("high"));
    for k in ["low", "high", "ring"] {
        assert!(
            (field(&query(&s, &format!("pathinfo {k}")), "length_m=") - 0.5 * 125_f64.to_radians())
                .abs()
                < 1e-7
        );
    }
}
