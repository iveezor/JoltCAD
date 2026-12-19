use joltcad::Scene;
use std::path::Path;

fn edit(s: &Scene, code: &str) -> Scene {
    let (next, _, _) = s
        .batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}\n{e}"));
    next.expect("expected an edit")
}
fn query(s: &Scene, code: &str) -> String {
    let (next, log, report) = s
        .batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}\n{e}"));
    assert!(next.is_none() && log.is_empty(), "query changed the scene");
    report
}
fn reject(s: &Scene, code: &str) {
    assert!(
        s.batch(code, Path::new(".")).is_err(),
        "unexpected success: {code}"
    );
}
fn value(output: &str, key: &str) -> f64 {
    let token = output
        .split_whitespace()
        .find_map(|v| v.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("missing {key} in {output}"));
    token
        .parse()
        .unwrap_or_else(|_| panic!("invalid {key} in {output}"))
}
fn approx(actual: f64, expected: f64, tol: f64) {
    assert!(
        (actual - expected).abs() <= tol,
        "{actual} != {expected} ±{tol}"
    );
}

#[test]
fn physical_lengths_round_trip_and_legacy_meters_are_unchanged() {
    let code = "units mm;allowance shut 3 .2; sized box suv 200cm 4914 1.8m; sized box trim .3 1in $shut @0,0,1cm; box metric 1 2 3; units in; units cm; units m; require";
    let (s, log, _) = Scene::default().batch(code, Path::new(".")).unwrap();
    let s = s.unwrap();
    let result = query(
        &s,
        "partsize suv mm;partsize trim mm;partsize metric m;unitvalue 1in mm;unitvalue $shut mm",
    );
    let rows: Vec<_> = result.lines().collect();
    approx(value(rows[0], "y"), 4914., 0.001);
    approx(value(rows[1], "x"), 0.3, 1e-5);
    approx(value(rows[1], "y"), 25.4, 1e-5);
    approx(value(rows[1], "z"), 3., 1e-5);
    approx(value(rows[2], "y"), 2., 1e-6);
    approx(value(rows[3], "value"), 25.4, 1e-9);
    approx(value(rows[4], "value"), 3., 1e-9);
    let replay = edit(&Scene::default(), &log);
    assert_eq!(
        query(&s, "bounds;units;partsize trim mm"),
        query(&replay, "bounds;units;partsize trim mm")
    );
    for bad in [
        "units inches",
        "sized box x 1deg 2 3",
        "sized scale suv 2 1 2",
        "allowance bad NaN .1",
        "allowance bad 2in -1e1",
        "allowance shut 3mm .5mm",
        "unitvalue $absent m",
        "sized box x 1e20mm 3 1",
        "sized move suv 1mm 1mm 1e9999m",
    ] {
        reject(&s, bad);
    }
}

#[test]
fn planes_features_and_mirrored_pivots_preserve_world_coordinates() {
    let s = edit(
        &Scene::default(),
        "units mm;datum side 100,0,0 0,1,0 1,0,0;datum height 0,0,300 1,0,0 0,0,1;datum front 0,200,0 1,0,0 0,1,0;sized box part 300 40 10;onframe part side 0,0,0;mirror part twin x",
    );
    let before = query(&s, "bounds twin");
    let s = edit(
        &s,
        "pivotref twin point -102,0,0;turnabout twin side 90deg;turnabout twin side -90",
    );
    let d = s.selected("twin").unwrap().pop().unwrap().1;
    approx(d.matrix.w_axis.x as f64, -0.102, 1e-6);
    assert!(d.matrix.determinant() < 0.);
    assert_eq!(before, query(&s, "bounds twin"));
    let s = edit(&s, "snappoint part planes side front height");
    let p = s.selected("part").unwrap()[0].1.matrix.w_axis;
    approx(p.x as f64, 0.1, 1e-6);
    approx(p.y as f64, 0.2, 1e-6);
    approx(p.z as f64, 0.3, 1e-6);
    let q = query(
        &s,
        "pointread vertex part 0;pointread edge part 0 0 .5;pointread face part 0 .2 .5;pointread nearest part 109,200,300;pointread curve .25 0,0,0 0,10,0 30,10,0;pointread pierce height 1,2,3 0,0,1",
    );
    let rows: Vec<_> = q.lines().collect();
    approx(value(rows[4], "y_m"), 0.01, 1e-8);
    approx(value(rows[5], "z_m"), 0.3, 1e-8);
    for bad in [
        "datum bad 0,0,0 0,1,0 0,1,0",
        "pointread planes side height height",
        "pointread face part 0 .9 .9",
        "pointread edge part 0 3 .5",
        "pointread vertex part 999999",
        "pointread pierce side 0,1,2 0,0,1",
        "turnabout twin side 3m",
    ] {
        reject(&s, bad);
    }
}

#[test]
fn arc_length_path_snap_uses_source_geometry() {
    let s = edit(
        &Scene::default(),
        "curve3d road line 0,0,0 0,2,0 0,2,6;box axle 1 1 1;snappoint axle path road .5",
    );
    let p = s.selected("axle").unwrap()[0].1.matrix.w_axis;
    approx(p.y as f64, 2., 1e-5);
    approx(p.z as f64, 2., 1e-5);
    reject(&s, "snappoint axle path unknown .5");
}

const DOOR: &str = "box chassis .2 .2 .8;box door 1 .04 .8;box latch .05 .03 .05;box stop .09 .09 .4 @.5,.5,0;
hardpoint post chassis 0,0,0 1,0,0 0,0,1;hardpoint pin door -.5,0,0 1,0,0 0,0,1;
mechanism swing hinge pin post 0 95deg;hardpoint handle door .425,-.035,0 1,0,0 0,0,1;hardpoint screw latch 0,0,0 1,0,0 0,0,1;
mechanism grip fixed screw handle";

#[test]
fn moving_door_finds_first_actual_contact_and_keeps_labels() {
    let s = edit(&Scene::default(), DOOR);
    let before = query(&s, "inspect door;inspect latch");
    let report = query(&s, "sweepjoint swing 0 90 90 door stop");
    assert!(report.contains("pair=door,stop"), "{report}");
    // At first contact the outer stop corner is exactly half a door width off the hinge line.
    let expected = (0.455f64.atan2(0.545) - (0.02 / 0.455f64.hypot(0.545)).asin()).to_degrees();
    approx(value(&report, "first_deg"), expected, 0.001);
    assert_eq!(before, query(&s, "inspect door;inspect latch"));
    assert!(query(&s, "sweepjoint swing 0 20 8 door stop").contains("contact=none"));
    let moved = edit(&s, "drivejoint swing 90;require");
    let center = moved.selected("latch").unwrap()[0].1.matrix.w_axis;
    approx(center.y as f64, 0.925, 1e-6);
    approx(center.x as f64, 0.035, 1e-6);
    let moved = edit(&moved, "move chassis 1 2 0;explodejoint grip 0,0,12mm");
    let center = moved.selected("latch").unwrap()[0].1.matrix.w_axis;
    approx(center.x as f64, 1.035, 1e-6);
    approx(center.z as f64, 0.012, 1e-6);
    let reset = edit(
        &moved,
        "explodejoint grip 0,0,0;drivejoint swing 0;move chassis -1 -2 0",
    );
    assert_eq!(before, query(&reset, "inspect door;inspect latch"));
    for bad in [
        "move door 2 0 0",
        "rotate latch 0 0 15",
        "origin door 1 2 3",
        "delete chassis",
        "drivejoint swing -1",
        "drivejoint swing 96",
        "drivejoint grip 2",
        "drivejoint swing NaN",
        "mechanism cycle fixed post screw",
        "unport post",
        "sweepjoint swing 0 125 10 door stop",
        "sweepjoint swing 0 1 999999999 door stop",
    ] {
        reject(&s, bad);
    }
    assert_eq!(before, query(&s, "inspect door;inspect latch"));
}

#[test]
fn oriented_slider_gear_chain_limits_and_release() {
    let text = "units mm; box rail 1 .1 .1;box chair .3 .3 .3;box wheel .2 .2 .2;
    hardpoint seat rail 0,0,50 0,1,0 1,0,0;hardpoint base chair 0,0,-150 0,1,0 1,0,0;
    mechanism slide slider base seat -200 200;hardpoint hub rail 0,0,50 1,0,0 0,1,0;
    hardpoint rim wheel 0,0,0 1,0,0 0,1,0;mechanism turn hinge rim hub -30 30;
    gearlink slide turn .01;drivejoint turn 15";
    let s = edit(&Scene::default(), text);
    let report = query(&s, "jointstate slide");
    approx(value(&report, "value_m"), 0.15, 1e-9);
    let center = s.selected("chair").unwrap()[0].1.matrix.w_axis;
    approx(center.x as f64, 0.15, 1e-6);
    approx(center.z as f64, 0.2, 1e-6);
    reject(&s, "drivejoint turn 25");
    reject(&s, "drivejoint slide 1");
    reject(&s, "gearlink turn slide 2");
    reject(&s, "unmount turn");
    let s = edit(
        &s,
        "ungear slide;drivejoint slide 2in;unmount slide;unport base;delete chair",
    );
    assert_eq!(query(&s, "list"), "rail wheel");
}

#[test]
fn contact_uses_triangles_and_enclosed_volume_instead_of_box_overlap() {
    let s = edit(
        &Scene::default(),
        "box a 1 .04 .1 ^0,0,45;copy a b @0,.14142136,0;box shell 2 2 2;box inner .2 .2 .2;box cross .03 1 .03",
    );
    let r = query(&s, "partclear a b 50mm");
    approx(value(&r, "gap_mm"), 60., 0.001);
    assert!(
        r.contains("contact=false") && r.contains("pass=true"),
        "{r}"
    );
    assert!(query(&s, "partclear a b 70mm").contains("pass=false"));
    assert!(query(&s, "partclear shell inner").contains("contained=true"));
    assert!(query(&s, "partclear a cross").contains("contact=true"));
    reject(&s, "partclear a a");
    reject(&s, "partclear a b -1");
}

#[test]
fn calibrated_pose_radial_lens_and_held_out_errors_are_independent() {
    use std::fmt::Write;
    let mut code = String::from(
        "camera initial .06 -4.8 .94 .04 .2 .97 37 36 900 600;photoguide frontCar front initial",
    );
    // Independent projection of a camera on -Y at height 1, 40mm on 36mm.
    let points: [(&str, f64, f64, f64); 12] = [
        ("rearWheel", -0.9, 1.4, 0.4),
        ("frontWheel", -0.9, -1.4, 0.4),
        ("farWheel", 0.9, 1.4, 0.4),
        ("lampLeft", -0.75, -1.85, 0.91),
        ("lampRight", 0.75, -1.85, 0.91),
        ("roofLeft", -0.77, 0.5, 1.89),
        ("roofRight", 0.77, -0.25, 1.89),
        ("belt", 0.88, 0.2, 1.15),
        ("chin", 0., -2.1, 0.3),
        ("holdWheel", 0.9, -1.4, 0.4),
        ("holdLamp", -0.66, -1.97, 0.84),
        ("holdRoof", 0.67, 0.23, 1.88),
    ];
    for (key, x, y, z) in points {
        let (a, b) = (x / (5. + y), (1. - z) / (5. + y));
        let f = 1000. * (1. + 0.18 * (a * a + b * b));
        let (u, v, role) = if key.starts_with("hold") {
            (449.5 + a * f + 3., 299.5 + b * f + 4., "test")
        } else {
            (449.5 + a * f, 299.5 + b * f, "fit")
        };
        write!(
            code,
            ";refpoint {key} - {x},{y},{z};correspond frontCar {key} {u} {v} .25 {role}"
        )
        .unwrap();
    }
    code.push_str(";calibview frontCar full;sealguide frontCar");
    let (s, log, _) = Scene::default().batch(&code, Path::new(".")).unwrap();
    let s = s.unwrap();
    let info = query(&s, "photoinfo frontCar");
    approx(value(&info, "focal_px"), 1000., 0.001);
    approx(value(&info, "k1"), 0.18, 0.00001);
    assert!(info.contains("locked=true"));
    let report = query(&s, "reproject frontCar test");
    for name in ["holdWheel", "holdLamp", "holdRoof"] {
        assert!(report.contains(name));
    }
    assert!(!report.contains("rearWheel"));
    approx(value(&report, "rms_px"), 5., 0.0001);
    approx(value(&report, "rms_sigma"), 20., 0.001);
    approx(
        value(&query(&s, "reproject frontCar fit"), "rms_px"),
        0.,
        0.0001,
    );
    let s2 = edit(&s, "camera initial 0 -10 2 0 0 0 24 36 800 600");
    assert_eq!(query(&s2, "reproject frontCar test"), report);
    assert_eq!(
        query(&edit(&Scene::default(), &log), "reproject frontCar test"),
        report
    );
    reject(&s, "calibview frontCar pose");
    reject(&s, "correspond frontCar roofLeft 10 20 1 fit");
}

#[test]
fn locked_side_rear_and_three_quarter_views_never_supply_fit_points() {
    use std::fmt::Write;
    let mut code = String::from("box vehicle 1.8 4 1.6");
    let markers = [
        ("wheelCenter", 0.9, -1.4, 0.4),
        ("headlampCorner", 0.76, -1.97, 0.88),
        ("roofLine", 0.63, 0.31, 1.86),
    ];
    for (name, x, y, z) in markers {
        write!(code, ";refpoint {name} vehicle {x},{y},{z}").unwrap();
    }
    let cameras = [
        ("front", 0., 1.),
        ("side", -1., 0.),
        ("rear", 0., -1.),
        ("threequarter", -0.6, 0.8),
    ];
    for (name, x, y) in cameras {
        let lens = if name == "front" { 35 } else { 40 };
        write!(
            code,
            ";camera cam{} {} {} 1 0 0 1 {lens} 36 900 600;photoguide g{name} {name} cam{name}",
            name,
            -6. * x,
            -6. * y
        )
        .unwrap();
        for (mark, px, py, pz) in markers {
            let depth = 6. + px * x + py * y;
            let u = 449.5 + 1000. * (y * px - x * py) / depth;
            let v = 299.5 + 1000. * (1. - pz) / depth;
            let role = if name == "front" { "fit" } else { "test" };
            write!(code, ";correspond g{name} {mark} {u} {v} .5 {role}").unwrap();
        }
        if name == "front" {
            code.push_str(";calibview gfront lens");
        }
        write!(code, ";sealguide g{name}").unwrap();
    }
    let s = edit(&Scene::default(), &code);
    approx(
        value(&query(&s, "photoinfo gfront"), "focal_px"),
        1000.,
        0.001,
    );
    let raised = edit(&s, "move vehicle 0 0 .01");
    for name in ["side", "rear", "threequarter"] {
        let q = format!("reproject g{name}");
        let r = query(&s, &q);
        approx(value(&r, "rms_px"), 0., 0.0001);
        for (part, ..) in markers {
            assert!(r.contains(part), "{r}");
        }
        reject(&s, &format!("reproject g{name} fit"));
        assert!(value(&query(&raised, &q), "rms_px") > 1.);
    }
}

#[test]
fn reference_scale_mask_and_rank_validation_are_fail_closed() {
    let code="camera cam 0 -5 0 0 0 0 50 36 720 480;photoguide profile side cam;photoguide reverse rear cam;photoguide three threequarter cam;
        box car 1 1 1;refpoint a car 0,0,0;refpoint b car 1,0,0;refpoint c car 0,1,0;
        rulerref axle a b 2000mm 1mm fit;rulerref lamp a c 2010mm 5mm test;refscale fit;
        correspond profile b 710 239.5 2 test";
    let s = edit(&Scene::default(), code);
    let result = query(&s, "metricerror lamp");
    approx(value(&result, "scale"), 2., 1e-7);
    approx(value(&result, "error_mm"), -10., 1e-6);
    assert!(!result.contains("_px"));
    let change = edit(&s, "move car -.5 0 0");
    approx(
        value(&query(&change, "markpixel profile b"), "x_px"),
        559.5,
        0.0001,
    );
    reject(&s, "calibview profile full");
    reject(&s, "correspond reverse a NaN 0 1 fit");
    reject(&s, "correspond reverse a 100 10 0 fit");
    reject(&s, "photoguide tmp front cam ../bad.png");
    reject(&s, "sealguide profile invalid");
    reject(&s, "sealguide profile;refscale fit");
    reject(&s, "delete car");
    reject(
        &s,
        "correspond reverse a 359.5 239.5 1 fit;calibview reverse lens",
    );
    reject(
        &s,
        "correspond reverse a 359.5 239.5 1 fit;correspond reverse c 359.5 239.5 1 fit;calibview reverse radial",
    );
}

#[test]
fn binary_reference_mask_and_source_digest_survive_replay() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!(
        "jolt-reference-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir(&dir).unwrap();
    let write = |bytes: &[u8]| {
        let mut enc = png::Encoder::new(fs::File::create(dir.join("mask.png")).unwrap(), 4, 2);
        enc.set_color(png::ColorType::Grayscale);
        enc.write_header().unwrap().write_image_data(bytes).unwrap();
    };
    write(&[0, 255, 255, 0, 0, 255, 255, 0]);
    let src =
        "camera cam 0 -5 0 0 0 0 50 36 4 2;photoguide g front cam - mask.png;refpoint p - 0,0,0";
    let s = Scene::default().batch(src, &dir).unwrap().0.unwrap();
    let info = query(&s, "photoinfo g");
    let hash = info
        .split_whitespace()
        .find_map(|v| v.strip_prefix("sha256="))
        .unwrap();
    assert_eq!(hash.len(), 64);
    assert!(s.batch("correspond g p 0 1 1 test", &dir).is_err());
    assert!(s.batch("correspond g p 1 1 1 test", &dir).is_ok());
    let lock = format!("{src};sealguide g {hash}");
    assert!(Scene::default().batch(&lock, &dir).is_ok());
    // Hold the mask fixed while changing only the referenced RGB image.
    fs::copy(dir.join("mask.png"), dir.join("photo.png")).unwrap();
    let photo = src.replace("cam - mask.png", "cam photo.png mask.png");
    let s = Scene::default().batch(&photo, &dir).unwrap().0.unwrap();
    let info = query(&s, "photoinfo g");
    let digest = info
        .split_whitespace()
        .find_map(|v| v.strip_prefix("sha256="))
        .unwrap();
    let locked = format!("{photo};sealguide g {digest}");
    assert!(Scene::default().batch(&locked, &dir).is_ok());
    {
        let mut enc = png::Encoder::new(fs::File::create(dir.join("photo.png")).unwrap(), 4, 2);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header()
            .unwrap()
            .write_image_data(&[173; 24])
            .unwrap();
    }
    assert!(Scene::default().batch(&locked, &dir).is_err());
    assert!(Scene::default().batch(&lock, &dir).is_ok());
    write(&[255; 8]);
    assert!(Scene::default().batch(&lock, &dir).is_err());
    fs::remove_dir_all(dir).unwrap();
}

const BODY:&str="allowance reveal 3mm .2mm;
bodypatch hood 20 24 2mm -1,-1,0 -.5,-1,.05 0,-1,0 -1,0,.08 -.5,0,.18 0,0,.1 -1,1,0 -.5,1,.07 0,1,0;
bodypatch wing 20 24 2mm .005,-1,0 .505,-1,-.15 1,-1,-.21 .005,0,.1 .505,0,-.05 1,0,-.11 .005,1,0 .505,1,-.15 1,1,-.21";

#[test]
fn g2_patch_network_measures_a_real_seam_after_reshaping() {
    let s = edit(&Scene::default(), BODY);
    let raw = query(&s, "joinreport wing:u0 hood:u1 50");
    assert_eq!(raw, query(&s, "joinreport wing:u0 hood:u1 50 32deg 25deg"));
    reject(&s, "joinreport wing:u0 hood:u1 50 32deg 91deg");
    approx(value(&raw, "distance_mm"), 5., 0.001);
    assert!(value(&raw, "angle_deg") > 5.);
    assert!(value(&raw, "curvature_delta_inv_m") > 0.08);
    let s = edit(&s, "panelfit wing:u0 hood:u1 g2; require");
    let smooth = |s: &Scene| {
        for az in [0, 45, 90, 135, 190] {
            let report = query(s, &format!("joinreport wing:u0 hood:u1 50 {az} 36"));
            approx(value(&report, "distance_mm"), 0., 0.0002);
            approx(value(&report, "angle_deg"), 0., 0.002);
            approx(value(&report, "curvature_delta_inv_m"), 0., 0.0005);
            approx(value(&report, "reflection_deg"), 0., 0.005);
        }
    };
    smooth(&s);
    let next = edit(&s, "bodypoint hood 5 0,0,.14;require");
    smooth(&next);
    assert_ne!(query(&s, "bounds wing"), query(&next, "bounds wing"));
    reject(&next, "panelfit hood:u1 wing:u0 g2");
    reject(&next, "bodypoint hood 99 0,0,0");
    reject(&next, "reshape hood box 1 1 1");
    reject(&next, "delete hood");
    let baked = edit(&next, "bodyrelease *;reshape hood box 1 1 1;require");
    assert_eq!(query(&baked, "list"), "hood wing");
}

#[test]
fn actual_surface_gap_at_fifty_stations_after_crown_change_and_lamp_corner() {
    let code = format!(
        "{BODY};panelfit wing:u0 hood:u1 g2 reveal;gasket weather hood:u1 wing:u0 .8mm 10;require"
    );
    let (start, log, _) = Scene::default().batch(&code, Path::new(".")).unwrap();
    let s = start.unwrap();
    let report = query(&s, "panelgap wing:u0 hood:u1 reveal 50 strict");
    assert!(report.contains("pass=true") && report.contains("stations=50"));
    approx(value(&report, "end_mm"), 3., 0.2);
    let change = "bodypoint hood 5 0,0,.16;bodypoint hood 8 .018,1,.04;require";
    let next = edit(&s, change);
    let report = query(&next, "panelgap wing:u0 hood:u1 reveal 50 strict");
    for which in ["min_mm", "max_mm", "start_mm", "end_mm"] {
        approx(value(&report, which), 3., 0.2);
    }
    assert_ne!(query(&s, "bounds weather"), query(&next, "bounds weather"));
    let replay = edit(&Scene::default(), &format!("{log};{change}"));
    assert_eq!(query(&replay, "panelgap wing:u0 hood:u1 reveal 50"), report);
    let open = edit(&next, "move wing .002 0 0");
    reject(&open, "panelgap wing:u0 hood:u1 reveal 50 strict");
    assert!(query(&open, "panelgap wing:u0 hood:u1 reveal 50").contains("pass=false"));
    reject(&s, "gasket tooLarge hood:u1 wing:u0 2mm 10");
    reject(&s, "paneltrim hood u0 5m");
}

#[test]
fn coons_boundary_fill_scan_and_blend_are_closed_solids() {
    let code = "curve3d left line 0,0,0 0,1,0;curve3d right line 1,0,0 1,1,0;
    curve3d front line 0,0,0 1,0,0;curve3d rear line 0,1,0 1,1,0;
    bodyfill fill 16 16 1mm @left @right @front @rear;
    bodypatch rim 12 16 1mm 1.25,0,-.02 2,0,-.02 1.25,1,-.02 2,1,-.02;
    bodyblend shoulder fill:u1 rim:u0 20 1mm g2;
    flange fold rim:u1 18mm 90deg 1mm;
    datum sample .5,.5,.5 1,0,0 0,0,1;scanbody scan fill sample .8 .8 1 12 12 1mm;require";
    let s = edit(&Scene::default(), code);
    for check in [
        "joinreport shoulder:u0 fill:u1",
        "joinreport shoulder:u1 rim:u0",
    ] {
        let result = query(&s, check);
        approx(value(&result, "distance_mm"), 0., 0.001);
        approx(value(&result, "angle_deg"), 0., 0.01);
        approx(value(&result, "curvature_delta_inv_m"), 0., 0.003);
    }
    approx(value(&query(&s, "partsize fold mm"), "z"), 18., 0.01);
    approx(value(&query(&s, "partsize scan mm"), "x"), 800., 0.01);
    reject(&s, "bodyfill bad 8 8 1mm @left @right @rear @front");
    reject(&s, "scanbody b fill sample 2 2 1 10 10 .1");
    reject(&s, "bodypatch x 9999 9999 .001 0,0,0 1,0,0 0,1,0 1,1,0");
}

#[test]
fn variable_fillet_cuts_both_hosts_and_has_true_circular_sections() {
    let base = edit(
        &Scene::default(),
        "bodypatch roof 20 16 2mm -1,0,1 0,0,1 -1,1,1 0,1,1;bodypatch wall 20 16 2mm 0,0,1 0,0,0 0,1,1 0,1,0",
    );
    let s = edit(
        &base,
        "panelround rail roof:u1 wall:u0 50mm 100mm 24 2mm; require",
    );
    for (i, r) in [(0, 0.05), (8, 0.075), (16, 0.1)] {
        let result = query(&s, &format!("panelat rail .5 {}", i as f64 / 16.));
        let (x, z) = (value(&result, "x_m"), value(&result, "z_m"));
        approx(x, -r + r / std::f64::consts::SQRT_2, 1e-6);
        approx(z, 1. + x, 1e-6);
        approx((x + r).hypot(z - 1. + r), r, 1e-6);
    }
    for query_text in ["joinreport roof:u1 rail:u0", "joinreport wall:u0 rail:u1"] {
        let r = query(&s, query_text);
        approx(value(&r, "distance_mm"), 0., 0.0001);
        approx(value(&r, "angle_deg"), 0., 0.025);
    }
    reject(&base, "panelround crash roof:u1 wall:u0 .05 1.1 16 .002");
    reject(&base, "panelround crash roof:u1 roof:u0 .05 .1 16 .002");
    approx(value(&query(&base, "partsize roof"), "x"), 1., 1e-6);
}

const CABIN:&str="allowance window 3mm .2mm;allowance skin 2mm .05mm;
bodypatch frame 16 12 $skin -1,-1.5,.2 1,-1.5,.2 -1,-1.5,1.8 1,-1.5,1.8;
cutwindow frame 2 3 14 10 12mm 10mm; windowfit glass frame window 4mm 1mm;
offsetskin lining frame -30mm $skin;
bodypatch seat 10 10 55mm -.6,0,.65 .6,0,.65 -.6,.7,.7 .6,.7,.7;stitchrail piping seat:v0 10mm 7mm .5mm;
datum chair 0,.35,.54 1,0,0 0,0,1;seattracks rails chair .6 .75 32mm 24mm;
bodypatch dash 16 10 3mm -.8,-.95,.64 .8,-.95,.64 -.8,-.4,.72 .8,-.4,.72;
cutwindow dash 6 3 10 7;flange trim dash:v0 12mm 90 1mm;require";

#[test]
fn window_rebate_glass_and_seat_fittings_are_real_meshes() {
    let s = edit(&Scene::default(), CABIN);
    assert!(query(&s, "bodyinfo frame").contains("opening=true"));
    assert!(query(&s, "bodyinfo lining").contains("opening=true"));
    reject(&s, "panelat frame .5 .5");
    approx(value(&query(&s, "partsize glass mm"), "x"), 1494., 0.01);
    approx(
        value(&query(&s, "partclear glass frame"), "gap_mm"),
        1.,
        0.001,
    );
    approx(value(&query(&s, "partsize rails.* mm"), "x"), 782., 0.001);
    assert!(query(&s, "hardpointinfo rails.left.slide").contains("axis=0.00000000,1.00000000"));
    assert!(s.selected("piping").unwrap()[0].1.mesh.indices.len() > 3000);
    assert!(s.glb(None).unwrap().len() > 1000);
    let bumped = edit(&s, "move glass .004 0 0");
    assert!(query(&bumped, "partclear glass frame").contains("contact=true"));
    reject(&s, "windowfit bad frame window 10mm 1mm");
    reject(&s, "cutwindow seat 0 1 9 9");
    reject(
        &s,
        "stitchrail bad seat:u0 .000000001 .0000000002 .00000000001",
    );
    reject(&s, "seattracks bad chair .25 .1 .12 .05");
}

const DENT: &str = "bodypatch bonnet 24 24 2mm -1,-1,0 0,-1,0 1,-1,0 -1,0,0 0,0,0 1,0,0 -1,1,0 0,1,0 1,1,0;copy bonnet master;bodypoint bonnet 4 0,0,-.08;datum top 0,0,1 1,0,0 0,0,1";

#[test]
fn review_detects_dent_light_leak_and_normal_break_at_repeatable_locations() {
    let hood = edit(&Scene::default(), DENT);
    let dev = query(&hood, "bodydeviation bonnet master .2mm");
    approx(value(&dev, "max_mm"), 20., 0.002);
    assert!(
        dev.contains("pass=false") && dev.contains("part=bonnet"),
        "{dev}"
    );
    let comb = query(&hood, "bodycomb bonnet u 12");
    approx(value(&comb, "max_abs_inv_m"), 0.04, 0.001);
    assert!(comb.contains("station=12 "), "{comb}");
    let clear = query(&hood, "lightleak bonnet top 1.85 1.85 2 17 17");
    assert_eq!(value(&clear, "misses"), 0.);
    let hole = edit(&hood, "cutwindow bonnet 10 10 14 14;require");
    let leak = query(&hole, "lightleak bonnet top 1.85 1.85 2 17 17");
    assert!(
        value(&leak, "misses") >= 4. && leak.contains("first_m="),
        "{leak}"
    );
    reject(&hole, "lightleak bonnet top 1.85 1.85 2 17 17 strict");
    reject(&hole, "bodycomb bonnet u 12");
    reject(&hole, "lightleak bonnet top 100 100 100 999999 999999");
    let seam = edit(
        &Scene::default(),
        &format!("{BODY};panelfit wing:u0 hood:u1 g0"),
    );
    let r = query(&seam, "joinreport wing:u0 hood:u1 50 35 22");
    assert!(
        value(&r, "angle_deg") > 5. && r.contains("angle_deg_at_m=") && r.contains("az=35 el=22"),
        "{r}"
    );
    let cross = edit(
        &Scene::default(),
        "box lid 2 1 .1;datum cut 0,0,0 0,1,0 1,0,0",
    );
    let section = query(&cross, "bodysection lid cut");
    approx(value(&section, "length_m"), 2.2, 1e-6);
    assert!(section.contains("open_ends=0"), "{section}");
}

#[test]
fn installed_cabin_visible_from_exterior_views_and_trim_faults_reported() {
    let code = format!(
        "{CABIN};
        bodypatch back 12 14 .07 -.6,.69,.68 0,.76,.675 .6,.69,.68 -.6,.78,.98 0,.89,1.02 .6,.78,.98 -.6,.93,1.35 0,.94,1.38 .6,.93,1.35;
        sized box support .5 .13 .17 @0,.98,1.43;
        bodypatch floor 8 8 6mm -1,-1.5,.528 1,-1.5,.528 -1,1.2,.528 1,1.2,.528;
        bodypatch rearWall 8 8 6mm -1,1.2,.528 1,1.2,.528 -1,1.2,1.8 1,1.2,1.8;
        mat glazing F5FAFF 0 .04;finish glazing transmission=.95 ior=1.45 thickness=.004;
        paint glass glazing;lighting studio 14;mat leather E73414;
        paint seat leather;paint back leather;paint support leather;
        camera left -.6 -4 1.8 0 .3 .8 40 36 240 160;
        camera right .6 -4 1.8 0 .3 .8 40 36 240 160;
        camera mid 0 -4 1.8 0 .3 .8 40 36 240 160;
        datum footwell 0,-.675,1 1,0,0 0,0,1"
    );
    let s = edit(&Scene::default(), &code);
    let repaint = edit(&s, "mat leather 0088FF");
    let render = |s: &Scene, name: &str| {
        let image = joltcad::view::render_saved(s, name).unwrap();
        let mut reader = png::Decoder::new(image.as_slice()).read_info().unwrap();
        let mut rgb = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut rgb).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgb);
        rgb
    };
    for name in ["left", "mid", "right"] {
        let r = query(&s, &format!("throughglass {name} seat glass 48"));
        assert!(
            value(&r, "through_pixels") > 0. && r.contains("opaque_glazing=0"),
            "{r}"
        );
        let a = render(&s, name);
        let b = render(&repaint, name);
        let changed = a
            .as_chunks::<3>()
            .0
            .iter()
            .zip(b.as_chunks::<3>().0)
            .enumerate()
            .filter(|(i, (a, b))| {
                (76..164).contains(&(i % 240))
                    && (42..104).contains(&(i / 240))
                    && a[0] > a[2]
                    && b[0] < b[2]
            })
            .count();
        assert!(
            changed > 150,
            "{name} only {changed} upholstered pixels visible behind glazing"
        );
    }
    let faults = query(&s, "cabinfit glass frame trim dash .2mm");
    assert!(
        faults.contains("glass_contact=false") && faults.contains("floating=0"),
        "{faults}"
    );
    let s = edit(
        &s,
        "move glass .007 0 0;move trim 0 0 .1;box block 3 .1 3 @0,-2,1",
    );
    let r = query(&s, "cabinfit glass frame trim dash .2mm");
    assert!(
        r.contains("glass_contact=true") && r.contains("floating=1") && r.contains("trim"),
        "{r}"
    );
    let holes = query(&s, "lightleak dash footwell 1.4 .4 1 36 12");
    assert!(
        value(&holes, "misses") > 0. && value(&holes, "hits") > 0.,
        "{holes}"
    );
    approx(
        value(
            &query(&s, "throughglass mid seat glass 48"),
            "through_pixels",
        ),
        0.,
        0.,
    );
}

#[test]
fn diagnostic_bundle_is_deterministic_and_does_not_mutate_design_or_export() {
    use joltcad::session::{Request, Session};
    use std::fs;
    let dir = std::env::temp_dir().join(format!(
        "jolt-sheet-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir(&dir).unwrap();
    let doc = dir.join("car.forge");
    let mut session = Session::open(&doc).unwrap();
    let run = |s: &mut Session, code: &str| {
        s.apply(Request {
            code,
            ..Default::default()
        })
    };
    run(
        &mut session,
        &format!("{DENT};camera high 0 -3 3 0 0 0 40 36 160 120;require"),
    )
    .unwrap();
    let log = fs::read(&doc).unwrap();
    let glb = session.scene().glb(None).unwrap();
    for mode in ["zebra", "lines", "curvature", "sections", "deviation"] {
        let r = query(
            session.scene(),
            &format!("bodymap bonnet {mode} 23deg 74deg master 20mm"),
        );
        assert_eq!(r.lines().count(), 65);
    }
    let clipping = query(session.scene(), "clipreport high 220");
    assert!(
        clipping.contains("pixels=19200") && clipping.contains("first_xy="),
        "{clipping}"
    );
    reject(session.scene(), "clipreport high 256");
    run(
        &mut session,
        "bodysheet samples bonnet 0 90 master 20mm 128",
    )
    .unwrap();
    run(&mut session, "bodysheet proof bonnet 0 90 master 20mm 128").unwrap();
    let image = |folder: &str, name: &str| fs::read(dir.join(folder).join(name)).unwrap();
    for file in [
        "zebra.png",
        "lines.png",
        "curvature.png",
        "sections.png",
        "deviation.png",
        "review.json",
    ] {
        let a = image("samples", file);
        assert_eq!(a, image("proof", file));
        if file.ends_with(".png") {
            let mut reader = png::Decoder::new(a.as_slice()).read_info().unwrap();
            assert_eq!((reader.info().width, reader.info().height), (128, 128));
            let mut pixels = vec![0; reader.output_buffer_size()];
            reader.next_frame(&mut pixels).unwrap();
            assert!(
                pixels
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .any(|&rgb| rgb != [29, 33, 37])
            );
        }
    }
    let meta: serde_json::Value = serde_json::from_slice(&image("samples", "review.json")).unwrap();
    approx(meta["peak_signed_depth_mm"].as_f64().unwrap(), -20., 0.05);
    assert_eq!(meta["depth_peak"]["part"], "bonnet");
    assert!(run(&mut session, "bodysheet samples bonnet 0 90").is_err());
    assert!(run(&mut session, "bodysheet ../oops bonnet 0 90").is_err());
    assert!(run(&mut session, "bodysheet wrong bonnet 0 90 absent").is_err());
    assert!(!dir.join("wrong").exists());
    assert_eq!(fs::read(&doc).unwrap(), log);
    assert_eq!(glb, session.scene().glb(None).unwrap());
    drop(session);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn two_sided_patch_constraints_rebuild_without_drift_or_conflicting_corners() {
    let code = "bodypatch left 12 12 2mm -1,0,.01 0,0,0 -1,1,.02 0,1,0;
        bodypatch right 12 12 2mm 1,0,.03 2,0,.08 1,1,.05 2,1,.10;
        bodypatch span 16 12 2mm .01,0,.02 .99,0,.02 .01,1,.02 .99,1,.02;
        panelfit span:u0 left:u1 g2;panelfit span:u1 right:u0 g2;
        bodypoint left 3 0,1,.02;bodypoint right 0 1,0,.04;require";
    let s = edit(&Scene::default(), code);
    let refit = edit(
        &s,
        "panelfit span:u0 left:u1 g1;panelfit span:u0 left:u1 g2",
    );
    assert_eq!(value(&query(&refit, "bodyinfo span"), "operations"), 2.);
    assert_eq!(s.glb(None).unwrap(), refit.glb(None).unwrap());
    for q in ["joinreport span:u0 left:u1", "joinreport span:u1 right:u0"] {
        let r = query(&s, q);
        approx(value(&r, "distance_mm"), 0., 0.0001);
        approx(value(&r, "angle_deg"), 0., 0.001);
        approx(value(&r, "curvature_delta_inv_m"), 0., 0.001);
    }
    reject(
        &s,
        "bodypatch incompatible 16 12 1mm 0,-1,.01 1,-1,.01 0,0,.01 1,0,.01;panelfit span:v0 incompatible:v1 g2",
    );
    let s = edit(&s, "cutwindow span 3 3 13 9 .22 .01;require");
    reject(&s, "paneltrim span v0 .6");
}

#[test]
fn cancelled_preparation_does_not_publish_a_surface_or_leave_a_stale_job() {
    use std::{
        sync::{Arc, atomic::AtomicBool},
        time::Instant,
    };
    let s = edit(&Scene::default(), BODY);
    let before = s.glb(None).unwrap();
    {
        let _scope = joltcad::operation::begin(
            Instant::now(),
            Arc::new(AtomicBool::new(true)),
            None,
            None,
            None,
        );
        for code in [
            "panelfit wing:u0 hood:u1 g2",
            "bodymap wing zebra 30 30",
            "partclear hood wing",
            "pointread nearest hood 0,0,0",
        ] {
            let reason = s.batch(code, Path::new(".")).err().unwrap();
            assert!(reason.contains("cancelled"), "{reason}");
        }
    }
    assert_eq!(s.glb(None).unwrap(), before);
    assert!(query(&s, "bodyinfo wing").contains("operations=0"));
}

#[test]
fn swept_travel_finds_thin_obstructions_between_clear_endpoints_in_both_directions() {
    let code = "box carriage .05 .05 .0004;box shim .2 .2 .0003 @0,0,.3873;
        hardpoint start - 0,0,0 1,0,0 0,0,1;hardpoint base carriage 0,0,0 1,0,0 0,0,1;
        mechanism travel slider base start 0 1";
    let s = edit(&Scene::default(), code);
    let report = query(&s, "sweepjoint travel 0 1 1 carriage shim");
    approx(value(&report, "first_m"), 0.3873 - 0.00035, 0.000001);
    approx(
        value(
            &query(&s, "sweepjoint travel 1 0 1 carriage shim"),
            "first_m",
        ),
        0.3873 + 0.00035,
        0.000001,
    );
    approx(
        value(
            &query(&s, "sweepjoint travel 0 1 1 carriage shim 3mm"),
            "first_m",
        ),
        0.3873 - 0.00335,
        0.000001,
    );
    let door = edit(&Scene::default(), DOOR);
    approx(
        value(
            &query(&door, "sweepjoint swing 0 90 1 door stop"),
            "first_deg",
        ),
        38.242976,
        0.0001,
    );
    let drive = edit(
        &Scene::default(),
        &format!(
            "{};box hub .1 .1 .1;hardpoint axle hub 0,0,0 1,0,0 0,0,1;mechanism spin hinge axle post 0 180;gearlink swing spin 2",
            DOOR.replace("0 95deg", "0 360deg")
        ),
    );
    // Identical endpoint poses hide a full revolution on the driven hinge.
    approx(
        value(
            &query(&drive, "sweepjoint spin 0 180 1 door stop"),
            "first_deg",
        ),
        38.242976 / 2.,
        0.0001,
    );
}

#[test]
fn clipping_follows_the_saved_camera_exposure() {
    let scene = edit(
        &Scene::default(),
        "mat white FFFFFF;box paintwork 2 1 1 :white;lighting studio 18;
        camera normal 0 -3 3 0 0 0 40 36 160 120;
        camera clipped 0 -3 3 0 0 0 40 36 160 120 10",
    );
    let a = query(&scene, "clipreport normal");
    let b = query(&scene, "clipreport clipped");
    assert!(
        value(&a, "any_channel") < value(&b, "any_channel"),
        "{a}\n{b}"
    );
    assert!(
        value(&b, "all_channels") > 0. && b.contains("first_xy="),
        "{b}"
    );
}

#[test]
fn moving_lamp_returns_to_its_designed_corner_gap_across_reopen_and_undo() {
    use joltcad::session::{Request, Session};
    use std::fs;
    let dir = std::env::temp_dir().join(format!(
        "jolt-lamp-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("car.forge");
    let mut session = Session::open(&path).unwrap();
    let apply = |s: &mut Session, code: &str| {
        let rev = s.revision().to_owned();
        s.apply(Request {
            code,
            revision: Some(&rev),
            ..Default::default()
        })
    };
    let setup="allowance lampGap 3mm .2mm;mat lens E1F6FF 0 .1;finish lens transmission=.95;
        bodypatch fascia 16 24 2mm -1,-1.92,.65 -.5,-2,.65 0,-1.98,.65 -1,-1.94,.8 -.5,-2.02,.8 0,-2,.8 -1,-1.92,.95 -.5,-2,.95 0,-1.98,.95;
        bodypatch lamp 16 24 4mm 0,-2,.65 .6,-1.93,.65 0,-2,.95 .6,-1.93,.95 :lens;
        panelfit lamp:u0 fascia:u1 g2 lampGap;bodypoint fascia 8 .012,-1.97,.95;
        hardpoint hinge - .6,-1.93,.8 1,0,0 0,0,1;
        hardpoint service lamp .6,-1.93,.8 1,0,0 0,0,1;
        mechanism open hinge service hinge 0 80;require";
    let check = "panelgap lamp:u0 fascia:u1 lampGap 50 strict";
    apply(&mut session, setup).unwrap();
    let home = query(session.scene(), check);
    approx(value(&home, "end_mm"), 3., 0.2);
    let original = session.scene().glb(None).unwrap();
    let log = fs::read(&path).unwrap();
    assert!(apply(&mut session, &format!("drivejoint open 35;{check}")).is_err());
    assert_eq!(fs::read(&path).unwrap(), log);
    apply(&mut session, "drivejoint open 45").unwrap();
    let open = session.scene().glb(None).unwrap();
    assert_ne!(open, original);
    assert!(query(session.scene(), "panelgap lamp:u0 fascia:u1 lampGap").contains("pass=false"));
    drop(session);
    let mut session = Session::open(&path).unwrap();
    assert_eq!(session.scene().glb(None).unwrap(), open);
    apply(&mut session, "undo").unwrap();
    assert_eq!(query(session.scene(), check), home);
    assert_eq!(session.scene().glb(None).unwrap(), original);
    apply(&mut session, "drivejoint open 64;drivejoint open 0").unwrap();
    assert_eq!(query(session.scene(), check), home);
    assert_eq!(session.scene().glb(None).unwrap(), original);
    drop(session);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn long_combs_are_paged_and_path_edits_rebuild_the_attached_fill() {
    let s = edit(
        &Scene::default(),
        "curve3d left bezier 0,0,0 0,.333333,0 0,.666667,0 0,1,0;
        curve3d right line 1,0,0 1,1,0;curve3d front line 0,0,0 1,0,0;curve3d rear line 0,1,0 1,1,0;
        bodyfill patch 256 12 2mm @left @right @front @rear",
    );
    let page = query(&s, "bodycomb patch u 6");
    assert!(page.contains("more=true") && page.lines().count() == 97);
    let last = query(&s, "bodycomb patch u 6 10mm 192");
    assert!(last.contains("more=false") && last.lines().count() == 64 && last.contains("\n255 k="));
    reject(&s, "bodycomb patch u 6 10mm 255");
    let next = edit(
        &s,
        "curvept left 1 0,.333333,.1333333;curvept left 2 0,.666667,.1333333;require",
    );
    let a = query(&next, "pointread boundary patch:u0 .5");
    approx(value(&a, "z_m"), 0.1, 1e-5);
    assert_ne!(page, query(&next, "bodycomb patch u 6"));
    reject(&s, "curvept left 0 0,0,.1");
}
