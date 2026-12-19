use joltcad::Scene;
use serde_json::Value;
use std::path::Path;

fn run(s: &Scene, cmd: &str) -> Scene {
    s.batch(cmd, Path::new("."))
        .unwrap_or_else(|e| panic!("{cmd}: {e}"))
        .0
        .unwrap()
}
fn query(s: &Scene, cmd: &str) -> Value {
    let (next, log, reply) = s
        .batch(cmd, Path::new("."))
        .unwrap_or_else(|e| panic!("{cmd}: {e}"));
    assert!(next.is_none() && log.is_empty());
    serde_json::from_str(&reply).unwrap_or_else(|e| panic!("{cmd}: {e}: {reply}"))
}
const BASE: &str = "box guard 2 1 2;camera front 0 -4 0 0 0 0 40 36 96 80;lockview hero front full";
#[test]
fn inspection_probe() {
    let s = run(&Scene::default(), BASE);
    let q = query(&s, "probeview hero thickness 48,40");
    assert_eq!(q["features"]["object"], "guard");
    assert!((q["value"].as_f64().unwrap() - 1.).abs() < 1e-5);
    assert_eq!(query(&s, "probeview hero overdraw 48,40")["value"], 2.);
    assert!(
        s.inspection_preview("hero:budget")
            .unwrap()
            .starts_with(b"\x89PNG")
    );
}

use joltcad::session::{Request, Session};
use std::{fs, path::PathBuf};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!(
            "joltcad-review-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&d).unwrap();
        Self(d)
    }
    fn path(&self) -> PathBuf {
        self.0.join("working.forge")
    }
    fn session(&self, cmd: &str) -> Session {
        let mut session = Session::open(&self.path()).unwrap();
        self.apply(&mut session, cmd);
        session
    }
    fn apply(&self, s: &mut Session, cmd: &str) -> String {
        s.apply(Request {
            code: cmd,
            ..Default::default()
        })
        .unwrap_or_else(|e| panic!("{cmd}: {e}"))
        .text
    }
    fn manifest(&self, name: &str) -> Value {
        serde_json::from_slice(&fs::read(self.0.join(name).join("manifest.json")).unwrap()).unwrap()
    }
    fn read(&self, f: &str) -> Vec<u8> {
        fs::read(self.0.join(f)).unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn image(png: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut reader = png::Decoder::new(png).read_info().unwrap();
    let mut rgb = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgb).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    (info.width as usize, info.height as usize, rgb)
}
fn render(s: &Scene, spec: &str) -> Vec<u8> {
    s.inspection_preview(spec)
        .unwrap_or_else(|e| panic!("{spec}: {e}"))
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

#[test]
fn lock_freezes_camera_crop_lighting_exposure_and_overrides_across_reopen() {
    let d = Temp::new();
    let mut session=d.session("mat polish B8CADA 1 .2;box hood 2 1 .4 .09;camera cam 1 -3 2 0 0 0 44 36 96 72 .7;light key 0 -1 1 FFFFFF 8 2;lighting studio 12;lookdev test studio rotate=30 ev=.25 area=20,45,2,2,1,3,FFEEEE;lockview detail cam detail look=@test mat=hood:polish crop=18,10,50,32 samples=2");
    let q = query(session.scene(), "viewlocks detail");
    assert_eq!(q["crop"], serde_json::json!([18, 10, 50, 32]));
    assert!((num(&q["look"]["ev"]) - 0.95).abs() < 1e-6);
    let a = render(session.scene(), "detail:trace");
    assert_eq!((image(&a).0, image(&a).1), (50, 32));
    d.apply(&mut session,"camera cam 1 -4 2 0 0 0 24 36 64 64;lighting studio 1;fxedit key move 2 1 0;mat polish 00CC33 .3 .5;lookdev test strip");
    let b = query(session.scene(), "viewdiff detail");
    assert_eq!(b["camera_changed"], true);
    assert_eq!(b["lighting_changed"], true);
    assert_eq!(b["override_changed"], true);
    assert_eq!(b["model_changed"], false);
    assert!(render(session.scene(), "detail:trace") == a);
    let reopened = Session::open(&d.path()).unwrap();
    assert!(render(reopened.scene(), "detail:trace") == a);
    d.apply(&mut session, "move hood .4 0 0");
    assert_eq!(
        query(session.scene(), "viewdiff detail")["model_changed"],
        true
    );
    assert!(render(session.scene(), "detail:trace") != a);
}
#[test]
fn diagnose_every_pass_and_recover_a_source_with_repairs() {
    let d = Temp::new();
    let mut session = d.session(&format!(
        "{BASE};lockview work front full budget=6;uv guard 10 1"
    ));
    let all = [
        "stretch",
        "density",
        "flipped",
        "thickness",
        "curvature",
        "strain",
        "overdraw",
        "seams",
        "aliasing",
        "budget",
    ];
    for m in all {
        let q = query(session.scene(), &format!("probeview work {m} 43,44"));
        assert_eq!(q["metric"], m);
        assert!(q["value"].is_number(), "{q}");
        assert!(q["repairs"].as_array().unwrap().len() >= 2);
        assert!(q["anchor"]["barycentric"].is_array());
    }
    assert_eq!(
        query(session.scene(), "probeview work flipped 43,44")["value"],
        0.
    );
    assert_eq!(
        query(session.scene(), "probeview work flipped 43,44 layer=1")["value"],
        1.
    );
    let q = query(session.scene(), "probeview work budget 43,44");
    assert_eq!(q["value"], 200.);
    assert_eq!(q["flagged"], true);
    let q = query(session.scene(), "probeview work stretch 43,44");
    assert!(num(&q["value"]) > 3., "{q}");
    d.apply(
        &mut session,
        &format!("examine Stats work passes={} verify=on", all.join(",")),
    );
    let m = d.manifest("Stats");
    for pass in all {
        let png = d.read(&format!("Stats/{pass}.png"));
        let (w, h, bytes) = image(&png);
        assert_eq!((w, h), (96, 80));
        assert!(bytes.iter().any(|&b| b != 0));
        let meta = &m["frames"][0]["passes"][pass];
        assert_eq!(meta["metric"], pass);
        assert!(meta["valid_pixels"].as_u64().unwrap() > 0);
    }
    let flagged = &m["frames"][0]["passes"]["budget"]["probe_pixel"];
    assert!(matches!(flagged[0].as_u64(), Some(47 | 48)));
    assert!(matches!(flagged[1].as_u64(), Some(39 | 40)));
    let cmd = format!("probeview work budget {},{}", flagged[0], flagged[1]);
    assert_eq!(query(session.scene(), &cmd)["features"]["source"], "guard");
    assert_eq!(m["verified_against_fresh"], true);
    assert!(image(&d.read("Stats/sheet.png")).0 > 96);
}

#[test]
fn suggested_thickness_probe_prefers_a_measurable_defect_over_an_open_cut() {
    let d = Temp::new();
    let mut s = d.session("box split .7 .2 .5 @-.45,0,0;box thin .7 .001 .5 @.45,-.15,0;camera c 0 -3 0 0 0 0 40 36 96 80;lockview half c detail cut=y,0,-");
    d.apply(&mut s, "examine Thin half passes=thickness");
    let manifest = d.manifest("Thin");
    let stats = &manifest["frames"][0]["passes"]["thickness"];
    assert!(num(&stats["unresolved_pixels"]) > 0.);
    let xy = &stats["probe_pixel"];
    let q = query(
        s.scene(),
        &format!("probeview half thickness {},{}", xy[0], xy[1]),
    );
    assert_eq!(q["features"]["object"], "thin");
    assert!(q["flagged"] == true && (num(&q["value"]) - 0.001).abs() < 1e-5);
}

#[test]
fn marks_follow_transforms_reproject_and_stale_on_replacement() {
    let d = Temp::new();
    let mut s=d.session(&format!("{BASE};markview dent hero point 45,40 note=reflection_break;markview edge hero edge 22,40;markview patch hero face 46,42;markview back hero point 45,40 layer=1"));
    let m = query(s.scene(), "viewmarks dent hero");
    assert_eq!(m["visible"], true);
    assert_eq!(m["note"], "reflection_break");
    assert!((num(&m["pixel"][0]) - 45.).abs() < 1e-4);
    assert_eq!(query(s.scene(), "viewmarks back hero")["visible"], false);
    assert!(num(&query(s.scene(), "measureview edge")["edge_m"]) > 0.5);
    assert_eq!(query(s.scene(), "measureview patch")["face_count"], 1);
    let b = query(s.scene(), "measureview dent back");
    assert!((num(&b["delta_m"][1]) - 1.).abs() < 1e-4);
    d.apply(&mut s,"move guard .3 .1 0;camera side 4 0 0 0 0 0 40 36 100 80;lockview detail side detail focus=dent zoom=2");
    let reopened = Session::open(&d.path()).unwrap();
    let projected = query(reopened.scene(), "viewmarks dent detail");
    assert_eq!(projected["anchor"], m["anchor"]);
    assert!((num(&projected["pixel"][0]) - 49.5).abs() < 1e-3);
    assert!((num(&projected["world_m"][0]) - num(&m["world_m"][0]) - 0.3).abs() < 1e-5);
    d.apply(&mut s, "reshape guard sphere 1 16");
    assert_eq!(query(s.scene(), "viewmarks dent")["status"], "stale");
    assert!(s.scene().inspection_preview("hero:mask.dent").is_err());
    assert!(s.scene().batch("measureview dent", Path::new(".")).is_err());
}

#[test]
fn region_lasso_occlusion_and_section_choose_the_right_source() {
    let s = run(
        &Scene::default(),
        &format!(
            "{BASE};box rear 1 .5 1 @0,1,0;markview a hero region 37,29 56,51;markview b hero lasso 36,30 55,30 55,50 36,50 through;lockview sliced front detail cut=y,.6,+;lockview alone front profile isolate=rear"
        ),
    );
    let visible = query(&s, "viewmarks a");
    let through = query(&s, "viewmarks b");
    assert_eq!(visible["objects"], serde_json::json!(["guard"]));
    assert_eq!(through["objects"], serde_json::json!(["guard", "rear"]));
    assert!(num(&through["face_count"]) > num(&visible["face_count"]));
    assert_eq!(
        query(&s, "pickview hero point 48,40 layer=2")["anchor"]["object"],
        "rear"
    );
    assert_eq!(
        query(&s, "pickview sliced face 48,40")["anchor"]["object"],
        "rear"
    );
    assert_eq!(
        query(&s, "pickview alone face 48,40")["anchor"]["object"],
        "rear"
    );
    let faces = query(&s, "markfaces b 1");
    assert_eq!(
        num(&faces["total"]) - 1.,
        faces["faces"].as_array().unwrap().len() as f64
    );
    assert!(render(&s, "alone:object.rear") == render(&s, "sliced:object.rear"));
    let mask = image(&render(&s, "hero:mask.a")).2;
    assert!(mask.contains(&255) && mask.contains(&0));
    assert!(mask.iter().all(|v| matches!(v, 0 | 255)));
    assert_ne!(image(&render(&s, "hero:ids")).2[3 * (40 * 96 + 48) + 2], 0);
}

#[test]
fn pin_command_can_be_replayed_and_rejects_an_invalid_geometry_key() {
    let s = run(&Scene::default(), BASE);
    let a = query(&s, "pickview hero point 30,30")["anchor"].clone();
    let cmd = format!(
        "pinview review guard {} {} {} {} viewport",
        a["face"],
        a["barycentric"][1],
        a["barycentric"][2],
        a["geometry"].as_str().unwrap()
    );
    let pinned = run(&s, &cmd);
    assert_eq!(query(&pinned, "viewmarks review")["anchor"], a);
    assert!(
        s.batch(
            &cmd.replace(a["geometry"].as_str().unwrap(), &"0".repeat(64)),
            Path::new(".")
        )
        .is_err()
    );
    assert!(pinned.batch(&cmd, Path::new(".")).is_err());
}

#[test]
fn no_markup_or_diagnostic_leaks_into_ordinary_render_or_glb() {
    let s = run(&Scene::default(), BASE);
    let glb = s.glb(None).unwrap();
    let saved = joltcad::view::render_saved(&s, "front").unwrap();
    let m = run(
        &s,
        "markview note hero point 47,33 note=problem;markview f hero face 49,39",
    );
    assert!(render(&m, "hero:quick") != render(&m, "hero:markup.note"));
    for spec in ["hero:normal", "hero:depth", "hero:mask.f", "hero:stretch"] {
        render(&m, spec);
    }
    assert!(m.glb(None).unwrap() == glb);
    assert!(joltcad::view::render_saved(&m, "front").unwrap() == saved);
}

#[test]
fn crop_is_identical_in_native_and_inspection_paths() {
    let s = run(
        &Scene::default(),
        "mat nickel CFD6CA .85 .13;sphere hood 1 24 :nickel;lighting studio 13;camera c 0 -4 0 0 0 0 40 36 96 80;lockview main c full samples=3 seed=47;lockview cut c detail crop=13,11,46,33 samples=3 seed=47",
    );
    for pass in ["quick", "trace", "native", "ids", "normal", "stretch"] {
        let (w, _, full) = image(&render(&s, &format!("main:{pass}")));
        let (cw, ch, crop) = image(&render(&s, &format!("cut:{pass}")));
        for y in 0..ch {
            let start = 3 * ((11 + y) * w + 13);
            assert!(
                full[start..start + 3 * cw] == crop[3 * y * cw..3 * (y + 1) * cw],
                "mismatch in {pass} row {y}"
            );
        }
    }
}

#[test]
fn lightning_and_motion_share_48_exclusive_frames_and_check_bad_end_keys() {
    let d = Temp::new();
    let mut s=d.session("box hull .7 .1 .7 @0,.2,0;box wing .5 .08 .2 @.25,0,0;joint root - 0 0 0;joint arm root 0 0 0;bind wing arm;clip flight 2 loop;key flight arm 0 0 0 0;key flight arm 1 0 100 0;key flight arm 2 0 0 0;play flight;lighting studio 13;beam bolt -.4 -.13 0 .4 -.13 0 .05 20B2FF .04 71EDFF .10 1 .8;camera c 0 -3 0 0 0 0 40 36 32 24;lockview flight c full frames=48 samples=2 duration=2");
    let q = query(s.scene(), "timecheck flight");
    assert_eq!(q["duplicate_timestamp"], false);
    assert_eq!(q["pose"]["closure_within_1mm"], true);
    assert_eq!(q["pose"]["authored_closure_within_1mm"], true);
    let times = q["timestamps"].as_array().unwrap();
    assert_eq!(times.len(), 48);
    for (i, t) in times.iter().enumerate() {
        assert!((num(t) - i as f64 / 24.).abs() < 1e-6);
    }
    d.apply(
        &mut s,
        "examine Paired flight passes=quick,trace,fx,ids verify=on",
    );
    let m = d.manifest("Paired");
    assert_eq!(m["first_last_equal"]["ids"], false);
    assert_eq!(m["first_last_equal"]["trace"], false);
    let frames = m["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 48);
    for (i, frame) in frames.iter().enumerate() {
        assert_eq!(frame["sample_times"][0], times[i]);
        assert!(num(&frame["dynamic_triangles"]) > 0.);
        if i > 0 {
            assert_eq!(frame["static_tree_reused"], true);
            assert_eq!(frame["static_hits_reused"], true);
        }
    }
    for pass in ["quick", "trace", "fx", "ids"] {
        assert!(
            d.read(&format!("Paired/{pass}_0000.png"))
                != d.read(&format!("Paired/{pass}_0017.png")),
            "{pass}"
        );
        assert!(!d.0.join(format!("Paired/{pass}_0048.png")).exists());
        assert!(
            d.read(&format!("Paired/{pass}_0047.png"))
                == render(s.scene(), &format!("flight:{pass}:47"))
        );
    }
    d.apply(&mut s, "key flight arm 2 0 30 0");
    let q = query(s.scene(), "timecheck flight");
    assert_eq!(q["pose"]["closure_within_1mm"], false);
    assert_eq!(q["pose"]["authored_closure_within_1mm"], false);
    assert!(num(&q["pose"]["authored_endpoint_max_m"]) > 0.1);
    assert!(num(&q["pose"]["end_left_max_m"]) > 0.1);
    assert!(num(&q["pose"]["end_exact_max_m"]) < 1e-6);
}

#[test]
fn shutter_blurs_rig_and_effects_without_changing_camera_or_playback() {
    let s = run(
        &Scene::default(),
        "box blade .5 .1 .1 @.25,0,0;joint root - 0 0 0;joint spin root 0 0 0;bind blade spin;clip cut 1 loop;key cut spin 0 0 0 0;key cut spin .5 0 160 0;camera c 0 -2 0 0 0 0 44 36 48 48;beam flash -.6 -.2 .1 .5 -.2 .4 .1 FA82C2 .01 34FFB0 .1 1 1;lockview sharp c full clip=cut frames=4 samples=2;lockview blur c full clip=cut frames=4 samples=2 shutter=1 temporal=4",
    );
    assert!(s.playing_clip().is_none());
    let q = query(&s, "timecheck blur");
    assert_eq!(
        q["first_samples"],
        serde_json::json!([0.03125, 0.09375, 0.15625, 0.21875])
    );
    assert!(render(&s, "blur:trace") != render(&s, "sharp:trace"));
    assert!(render(&s, "blur:quick") != render(&s, "sharp:quick"));
    assert!(render(&s, "blur:fx") != render(&s, "sharp:fx"));
    assert!(render(&s, "blur:ids") == render(&s, "sharp:ids"));
    assert!(s.playing_clip().is_none());
}

#[test]
fn native_saved_path_matches_direct_render_and_animates_effects() {
    let s = run(
        &Scene::default(),
        "box base .6 .6 .3;lighting studio 15;beam line -.7 -.7 .1 .7 -.7 .1 .04 99DFFF .08 FFCFFF .2 1 .6;camera c 0 -3 0 0 0 0 40 36 48 36;lockview test c full frames=8 duration=2",
    );
    assert!(render(&s, "test:native") == joltcad::view::render_saved(&s, "c").unwrap());
    assert!(render(&s, "test:native:3") != render(&s, "test:native:0"));
}

#[test]
fn turntable_has_stable_film_and_no_extra_last_angle() {
    let s = run(
        &Scene::default(),
        "box part 1 .2 .5 @.35,0,0;camera c 0 -3 0 0 0 0 40 36 72 64;lockview spin c turntable frames=8 duration=2;markview p spin face 45,32",
    );
    assert!(render(&s, "spin:ids:0") != render(&s, "spin:ids:2"));
    assert!(render(&s, "spin:ids:0") != render(&s, "spin:ids:7"));
    assert!(s.inspection_preview("spin:ids:8").is_err());
    let a = query(&s, "viewmarks p spin 0");
    let b = query(&s, "viewmarks p spin 4");
    assert_eq!(a["anchor"], b["anchor"]);
    assert_eq!(a["visible"], true);
    assert_eq!(b["visible"], false);
}

#[test]
fn moving_lights_reflections_alpha_and_silhouettes_never_reuse_stale_pixels() {
    const SOURCE: &str = "mat mirror EDEDFC 1 .07;mat glass 689AB9 0 .1;finish glass opacity=.45 transmission=.3;mat orange EC6712;sphere globe .58 20 :mirror;box board .55 .05 1 @.6,-.7,0 :orange;box window .6 .06 1 @-.25,-.8,0 :glass;light fill 0 -1 .5 FFDACA 4 6;camera c 0 -3 0 0 0 0 40 36 52 42;lockview a c full samples=2";
    let d = Temp::new();
    let mut s = d.session(SOURCE);
    d.apply(&mut s, "examine First a passes=quick,trace,ids verify=on");
    let initial = d.read("First/trace.png");
    for (i, cmd) in [
        "fxedit fill move .8 0 -.5",
        "mat mirror FFEACC .95 .35",
        "finish glass opacity=.1 transmission=.72",
        "move board -.18 .2 .25",
        "rotate board 0 0 35",
    ]
    .iter()
    .enumerate()
    {
        let name = format!("step{i}");
        d.apply(&mut s, &format!("{cmd};lockview {name} c full samples=2"));
        d.apply(
            &mut s,
            &format!("examine out{i} {name} passes=quick,trace,ids verify=on"),
        );
        let m = d.manifest(&format!("out{i}"));
        assert_eq!(m["verified_against_fresh"], true);
        assert_eq!(m["frames"][0]["static_tree_reused"], i < 3);
        assert_eq!(m["frames"][0]["static_hits_reused"], i < 3);
        assert_eq!(m["frames"][0]["quick_radiance_reused"], false);
        assert_eq!(m["frames"][0]["trace_radiance_reused"], false);
        let current = d.read(&format!("out{i}/trace.png"));
        assert!(initial != current, "{cmd}");
        if i > 0 {
            assert!(
                current != d.read(&format!("out{}/trace.png", i - 1)),
                "{cmd}"
            );
        }
        if i < 3 {
            assert!(d.read("First/ids.png") == d.read(&format!("out{i}/ids.png")));
        }
    }
}

#[test]
fn calibrated_profiles_rotate_reflections_and_find_clipped_chrome() {
    let d = Temp::new();
    let mut s=d.session("mat chrome FDFDFD 1 .05;sphere hood 1 28 :chrome;camera c 0 -4 0 0 0 0 40 36 96 80;lookdev booth studio area=30,45,2,1,1,2,FFEEFF card=0,0,2,.25,2,0,000000 chart=on;lockview studio c full look=@booth samples=2;lockview neutral c full look=daylight samples=2;lockview stripes c full look=strip samples=2 transform=srgb ev=3;lockview rotated c full look=strip samples=2 transform=srgb ev=3 rotate=60");
    let studio = render(s.scene(), "studio:trace");
    let neutral = render(s.scene(), "neutral:trace");
    let strip = render(s.scene(), "stripes:trace");
    assert!(studio != neutral && neutral != strip && strip != studio);
    assert!(strip != render(s.scene(), "rotated:trace"));
    d.apply(&mut s, "examine Booth studio passes=trace,highlights");
    let chart = d.manifest("Booth")["chart"]["patches"].clone();
    assert_eq!(chart.as_array().unwrap().len(), 24);
    let (w, h, rgb) = image(&d.read("Booth/chart.png"));
    assert_eq!((w, h), (384, 256));
    let mid = &rgb[(32 * w + 160) * 3..(32 * w + 160) * 3 + 3];
    assert!(mid.iter().all(|&c| (117..=119).contains(&c)));
    d.apply(&mut s, "examine Strip stripes passes=trace,highlights");
    let stats = d.manifest("Strip")["frames"][0]["trace_highlights"].clone();
    assert!(num(&stats["clipped_chrome_pixels"]) > 0., "{stats}");
}

#[test]
fn compare_reference_changes_inside_and_outside_visible_masks() {
    let d = Temp::new();
    let mut s = d.session(&format!("{BASE};mat bright EC612A"));
    fs::write(d.0.join("baseline.png"), render(s.scene(), "hero:quick")).unwrap();
    d.apply(
        &mut s,
        "examine Exact hero passes=quick,object.guard reference=baseline.png",
    );
    assert_eq!(d.manifest("Exact")["comparison"]["changed_pixels"], 0);
    d.apply(&mut s, "paint guard bright");
    d.apply(
        &mut s,
        "examine Changed hero passes=quick,object.guard reference=baseline.png",
    );
    let m = d.manifest("Changed");
    let delta = &m["comparison"]["masks"]["object.guard"];
    assert!(num(&delta["changed_inside"]) > 0.);
    assert_eq!(delta["changed_outside"], 0);
    assert!(
        image(&d.read("Changed/difference.png"))
            .2
            .iter()
            .any(|&x| x != 0)
    );
}

#[test]
fn examine_is_atomic_and_rejects_unsafe_or_over_budget_work() {
    let d = Temp::new();
    let mut s=d.session(&format!("{BASE};lockview large front full size=2048x2048 samples=128;lockview tiny front full size=12x8"));
    let rev = s.revision().to_owned();
    let source = d.read("working.forge");
    for cmd in [
        "examine ../escape hero",
        "examine Bad hero passes=wrong",
        "examine Bad hero passes=quick,quick",
        "examine Bad hero verify=on cache=off",
        "examine Bad large passes=trace",
        "examine Bad hero frame=1",
        "examine Bad hero reference=../private.png",
        "examine Bad hero passes=mask.none",
        "examine Bad hero passes=quick,junk",
        "examine Bad hero;move guard 1 0 0",
        "trial examine Bad hero",
    ] {
        assert!(
            s.apply(Request {
                code: cmd,
                ..Default::default()
            })
            .is_err(),
            "{cmd}"
        );
        assert!(!d.0.join("Bad").exists());
        assert_eq!(s.revision(), rev);
        assert_eq!(d.read("working.forge"), source);
    }
    d.apply(&mut s, "examine Good tiny passes=quick,trace,ids");
    let sheet = d.read("Good/sheet.png");
    assert!(
        s.apply(Request {
            code: "examine Good hero",
            ..Default::default()
        })
        .is_err()
    );
    assert_eq!(sheet, d.read("Good/sheet.png"));
    let failed = s.apply_inspection(
        Request {
            code: "move guard 1 0 0",
            preview: Some((32, 32, 0., 0.)),
            ..Default::default()
        },
        true,
        "hero:wrong",
    );
    assert!(failed.is_err());
    assert_eq!(d.read("working.forge"), source);
    let good = s
        .apply_inspection(
            Request {
                code: "stats",
                preview: Some((32, 32, 0., 0.)),
                ..Default::default()
            },
            true,
            "tiny:normal",
        )
        .unwrap();
    let (w, h, _) = image(&good.png.unwrap());
    assert_eq!((w, h), (12, 8));
}
#[test]
fn invalid_numeric_ranges_unknown_arguments_and_unbounded_selection_fail_closed() {
    let s = run(&Scene::default(), BASE);
    for cmd in [
        "lockview hero front full",
        "lockview bad front wrong",
        "lockview bad front full t=NaN",
        "lockview bad front full budget=0",
        "lockview bad front full crop=94,0,3,2",
        "lockview bad front full size=4096x4096",
        "lockview bad front full size=0x1",
        "lockview bad front full t=10000 duration=.0001 frames=100",
        "lockview bad front full samples=9999",
        "lockview bad front full shutter=.5",
        "lockview bad front full temporal=5",
        "lockview bad front full clip=nonexistent",
        "lockview bad front full ev=99",
        "lockview bad front full unknown=1",
        "lockview bad front full ev=1 ev=2",
        "lockview bad front full zoom=inf",
        "lockview bad front full focus=unknown",
        "lookdev bad studio strip=0,0,1,1,1,1,000000",
        "lookdev bad studio area=NaN,0,1,1,1,1,000000",
        "lookdev bad studio rotate=inf",
        "lookdev bad strip card=0,0,1,1,1,-1,FFFFFF",
        "lookdev bad studio area=1,1,1,1,1,1,0000é",
        "pickview hero lasso 1,1 2,2",
        "pickview hero point Nan,0",
        "pickview hero point 96,2",
        "pickview hero region 40,40 48,44 through layer=1",
        "markview bad hero point 45,40 layer=999",
        "markview bad hero point 0,0",
        "probeview hero thickness 48,40 layer=NaN",
        "pinview bad guard 0 NaN .1 no",
        "unmarkview none",
        "unlockview none",
    ] {
        let cmd = format!("move guard .1 0 0;{cmd}");
        assert!(s.batch(&cmd, Path::new(".")).is_err(), "{cmd}");
        assert_eq!(query(&s, "viewdiff hero")["model_changed"], false);
    }
    for spec in [
        "hero:quick:1",
        "hero:quick:0:extra",
        "hero",
        "none:trace",
        "hero:mask.none",
        "hero:bad",
    ] {
        assert!(s.inspection_preview(spec).is_err(), "{spec}");
    }
}

#[test]
fn split_material_hosts_return_source_faces_and_override_every_slot() {
    let s = run(
        &Scene::default(),
        "mat satin EDD4C0 .1 .4;mat dark 123456;mat gold FFEC33 .8 .16;box panel 2 1 2 :satin;cage panel;slot panel y:min gold;slot panel y:max dark;camera front 0 -4 0 0 0 0 40 36 96 80;lockview hero front full;lockview swap front detail mat=panel:dark;markview cap hero face 44,36;markview throughAll hero region 43,35 52,44 through;markview edge hero edge 23,31",
    );
    assert_eq!(s.draws().len(), 1);
    assert_eq!(s.items().len(), 3);
    let p = query(&s, "probeview hero budget 44,36");
    let m = query(&s, "viewmarks cap hero");
    assert_eq!(p["anchor"], m["anchor"]);
    assert_eq!(p["features"]["object"], "panel");
    assert_eq!(p["features"]["material"], "satin");
    assert_eq!(p["features"]["display_material"], "gold", "{p}");
    assert!((num(&query(&s, "probeview hero thickness 44,36")["value"]) - 1.).abs() < 0.0001);
    assert!((num(&query(&s, "probeview hero curvature 44,36")["value"]) - 90.).abs() < 0.001);
    assert_eq!(
        query(&s, "probeview swap budget 44,36")["features"]["display_material"],
        "dark"
    );
    assert_eq!(m["visible"], true);
    assert!(num(&m["anchor"]["face"]) > 1.);
    assert!((num(&p["value"]) - 0.06).abs() < 1e-6);
    assert_eq!(
        query(&s, "viewmarks throughAll")["objects"],
        serde_json::json!(["panel"])
    );
    assert_eq!(
        query(&s, "measureview throughAll")["selected_triangle_area_m2"],
        8.
    );
    assert_eq!(query(&s, "measureview edge")["edge_m"], 2.);
    assert_eq!(
        query(&s, "measureview cap")["selected_triangle_area_m2"],
        2.
    );
    let mask = image(&render(&s, "hero:mask.cap")).2;
    let ids = image(&render(&s, "hero:ids")).2;
    let i = 3 * (36 * 96 + 44);
    assert_eq!(&mask[i..i + 3], &[255, 255, 255]);
    assert_eq!(&ids[i..i + 3], &[0, 0, 1]);
    assert!(render(&s, "swap:trace") != render(&s, "hero:trace"));
}
#[test]
fn a_hidden_point_or_edge_never_paints_over_a_thin_foreground_surface() {
    let s = run(
        &Scene::default(),
        "box panel 2 .003 2;camera c 0 -4 0 0 0 0 40 36 96 80;lockview v c full;markview hidden v point 47,41 layer=1;markview line v edge 47,41 layer=1;markview seen v point 47,41",
    );
    for name in ["hidden", "line"] {
        let v = query(&s, &format!("viewmarks {name} v"));
        assert_eq!(v["visible"], false, "{v}");
        assert!(
            image(&render(&s, &format!("v:mask.{name}")))
                .2
                .iter()
                .all(|&p| p == 0)
        );
    }
    assert!(image(&render(&s, "v:mask.seen")).2.contains(&255));
}
#[test]
fn changed_profile_lens_and_playback_are_classified_separately() {
    let s = run(
        &Scene::default(),
        "box part 1 1 1;joint root - 0 0 0;joint link root 0 0 0;bind part link;clip poseA 2 loop;key poseA link 0 0 0 0;pose poseA .25;camera c 0 -3 0 0 0 0 40 36 64 64;light key .4 -1.2 .4 FFFFFF 5 4;fxpulse key 9 1 .01 .5 .25 2;fxglow key 1 3 1;lookdev white studio ev=.5;lockview a c detail look=@white;lockview b c detail look=@white ev=.6",
    );
    let pixels = render(&s, "a:trace");
    let timing = query(&s, "timecheck a");
    assert_eq!(timing["lighting"]["lights"], 1);
    assert_eq!(timing["lighting"]["end_exact"]["exact_repeat"], true);
    let x = query(&s, "viewdiff a b");
    assert_eq!(x["camera_changed"], false);
    assert_eq!(x["exposure_changed"], true);
    assert_eq!(x["lighting_changed"], false);
    assert_eq!(query(&s, "viewdiff a")["time_changed"], false);
    let t = run(&s, "pose poseA .75;lookdev white strip");
    assert_eq!(query(&t, "viewdiff a")["profile_changed"], true);
    assert_eq!(query(&t, "viewdiff a")["time_changed"], true);
    assert_eq!(query(&t, "viewdiff a")["light_controls_changed"], false);
    let t = run(&t, "fxpulse key 22;fxglow key 6 5 2;fxlens 2 on");
    let x = query(&t, "viewdiff a");
    assert_eq!(x["light_controls_changed"], true);
    assert_eq!(x["lighting_changed"], true);
    assert_eq!(x["model_changed"], false);
    assert_eq!(x["materials_changed"], false);
    assert!(pixels == render(&t, "a:trace"));
}
#[test]
fn interleaving_two_documents_keeps_each_static_plate_warm() {
    let d = Temp::new();
    let lens = "camera c 0 -4 0 0 0 0 42 36 64 48;lockview inspect c full samples=2";
    let mut a = d.session(&format!("box stage 2 .2 1;{lens}"));
    let mut b = Session::open(&d.0.join("other.forge")).unwrap();
    d.apply(&mut b, &format!("sphere stage .65 24;{lens}"));
    for pass in 0..2 {
        for (name, doc) in [("Panel", &mut a), ("Ball", &mut b)] {
            let folder = format!("{name}{pass}");
            d.apply(
                doc,
                &format!("examine {folder} inspect passes=quick,trace,ids verify=on"),
            );
            let m = d.manifest(&folder);
            let frame = &m["frames"][0];
            for key in [
                "static_tree_reused",
                "static_hits_reused",
                "quick_radiance_reused",
                "trace_radiance_reused",
            ] {
                assert_eq!(frame[key], pass > 0, "{folder} {key}");
            }
            if pass > 0 {
                for image in ["quick", "trace", "ids"] {
                    assert!(
                        d.read(&format!("{name}0/{image}.png"))
                            == d.read(&format!("{name}1/{image}.png"))
                    );
                }
            }
        }
    }
    assert!(d.read("Panel0/ids.png") != d.read("Ball0/ids.png"));
}

#[test]
fn static_lit_plate_is_cached_under_animated_fx_and_invalidated_by_spill() {
    let d = Temp::new();
    let mut s=d.session("box stage 2 .2 1;lighting studio 12;beam flash -.7 -.3 .1 .7 -.3 .1 .08 99DFFF .08 FFCFFF .2 1 .6;camera c 0 -3 0 0 0 0 40 36 64 48;lockview v c full frames=5 duration=1 samples=2");
    d.apply(&mut s, "examine A v passes=quick,trace,fx verify=on");
    let m = d.manifest("A");
    for i in 0..5 {
        let f = &m["frames"][i];
        assert_eq!(f["quick_radiance_reused"], i > 0);
        assert_eq!(f["trace_radiance_reused"], i > 0);
    }
    assert!(d.read("A/trace_0000.png") != d.read("A/trace_0003.png"));
    d.apply(
        &mut s,
        "fxpulse flash 21 2 .02 .6 .5 1;fxglow flash 1 6 1 12 .6 1 2",
    );
    d.apply(&mut s, "examine B v passes=quick,trace,fx verify=on");
    for f in d.manifest("B")["frames"].as_array().unwrap() {
        assert_eq!(f["static_hits_reused"], true);
        assert_eq!(f["quick_radiance_reused"], false);
        assert_eq!(f["trace_radiance_reused"], false);
    }
}
#[test]
fn crop_keeps_offscreen_bloom_and_animated_spill_on_local_geometry() {
    let s = run(
        &Scene::default(),
        "box base 2 .5 1;beam glow -.9 -.6 .08 .9 -.6 .08 .06 E6FFFF .05 61FCFF .05 1 .4;fxpulse glow 24 1 .01 .7 .25 1;fxglow glow 4 1 3 60 .8 1 2;camera c 0 -4 0 0 0 0 40 36 96 80;lockview main c full frames=2 samples=2;lockview cut c detail crop=19,41,57,23 frames=2 samples=2",
    );
    for pass in ["quick", "trace", "native", "fx"] {
        let (w, _, full) = image(&render(&s, &format!("main:{pass}:1")));
        let (cw, ch, crop) = image(&render(&s, &format!("cut:{pass}:1")));
        for y in 0..ch {
            let start = 3 * ((41 + y) * w + 19);
            assert!(
                full[start..start + 3 * cw] == crop[3 * y * cw..3 * (y + 1) * cw],
                "mismatch in {pass} row {y}"
            );
        }
    }
}
#[test]
fn cancelled_inspection_does_not_publish_or_poison_warm_cache() {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Instant,
    };
    let d = Temp::new();
    let mut s = d.session(BASE);
    let rev = s.revision().to_owned();
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = stop.clone();
    let guard = joltcad::operation::begin(
        Instant::now(),
        stop,
        None,
        None,
        Some(Box::new(move |_, stage| {
            if stage == "inspection_trace" {
                cancel.store(true, Ordering::Relaxed);
            }
        })),
    );
    let failure = s
        .apply(Request {
            code: "examine Cancelled hero passes=trace,overdraw",
            ..Default::default()
        })
        .err()
        .unwrap();
    assert!(failure.contains("cancel"), "{failure}");
    drop(guard);
    assert!(!d.0.join("Cancelled").exists());
    assert_eq!(s.revision(), rev);
    d.apply(&mut s, "examine Clean hero passes=trace,overdraw verify=on");
    assert_eq!(
        d.manifest("Clean")["frames"][0]["trace_radiance_reused"],
        false
    );
}

#[test]
fn a_near_black_card_breaks_a_continuous_mirror_highlight() {
    let d = Temp::new();
    let mut s=d.session("mat mirror FFFFFF 1 .02;box panel 1.3 .04 1.3 :mirror;camera c 0 -2.8 0 0 0 0 42 36 96 96;lookdev clean studio area=0,0,1,1,1,5,FFFFFF;lookdev notch studio area=0,0,1,1,1,5,FFFFFF card=0,0,.7,.055,1,0,000000;lockview a c full look=@clean samples=8;lockview b c full look=@notch samples=8");
    d.apply(&mut s, "examine Clean a passes=trace,highlights");
    d.apply(&mut s, "examine Notch b passes=trace,highlights");
    let continuous = d.manifest("Clean")["frames"][0]["trace_highlights"].clone();
    let split = d.manifest("Notch")["frames"][0]["trace_highlights"].clone();
    assert_eq!(continuous["broken_highlight_candidates"], 0, "{continuous}");
    assert!(num(&split["broken_highlight_candidates"]) > 10., "{split}");
    let x = num(&split["first_gap"][0]);
    assert!((46.0..=49.).contains(&x), "{split}");
    let rgb = image(&d.read("Notch/highlights.png")).2;
    assert!(rgb.as_chunks::<3>().0.contains(&[0xbf, 0x66, 0xff]));
}

#[test]
fn brush_direction_coat_and_thin_film_change_the_locked_strip_reflection() {
    let d = Temp::new();
    let mut s = d.session("mat panel D1D5DD 1 .14;finish panel anisotropy=.8 angle=0;box sample 1.3 .04 1.3 :panel;camera c 0 -2.8 0 0 0 0 42 36 64 64;lookdev booth studio strip=0,0,1,.1,1,6,FFFFFF;lockview original c full look=@booth samples=3 mat=sample:panel;lockview live c full look=@booth samples=3");
    let baseline = render(s.scene(), "original:trace");
    let ids = render(s.scene(), "live:ids");
    let mut previous = [render(s.scene(), "live:quick"), baseline.clone()];
    for (i, change) in [
        "angle=90",
        "coat=1 coat_rough=.04",
        "iridescence=1 film_nm=380",
    ]
    .iter()
    .enumerate()
    {
        d.apply(&mut s, &format!("finish panel {change}"));
        let folder = format!("Look{i}");
        d.apply(
            &mut s,
            &format!("examine {folder} live passes=quick,trace,ids verify=on"),
        );
        for (image, pass) in previous.iter_mut().zip(["quick", "trace"]) {
            let next = d.read(&format!("{folder}/{pass}.png"));
            assert!(*image != next, "{pass} ignored {change}");
            *image = next;
        }
        assert!(d.read(&format!("{folder}/ids.png")) == ids);
        assert!(render(s.scene(), "original:trace") == baseline);
    }
    assert_eq!(
        query(s.scene(), "viewdiff original")["override_changed"],
        true
    );
}

#[test]
fn verification_compares_incremental_color_to_a_complete_fresh_film() {
    let d = Temp::new();
    let mut s=d.session("mat mirror EEEEEE 1 .08;mat pane D8F0FF;finish pane opacity=.45 transmission=.4;box hood 1 .2 1 .09 :mirror;box window .9 .1 .7 @-.3,-.7,0 :pane;lighting studio 12;light lamp .4 -1 .4 FFCEAA 4 3;beam flash -.5 -.4 .2 .5 -.4 .2 .08 BBDDFF;fxglow flash 4 1 2;camera c 0 -3 0 0 0 0 40 36 88 76;lockview cut c detail crop=32,19,30,29 samples=3;markview dent cut point 15,18");
    let passes =
        "passes=quick,trace,fx,native,normal,ids,object.hood,mask.dent,depth,stretch,highlights";
    d.apply(&mut s, &format!("examine Base cut {passes} verify=on"));
    let m = d.manifest("Base");
    assert_eq!(
        m["verified_full_film"],
        serde_json::json!([
            "quick",
            "trace",
            "fx",
            "native",
            "normal",
            "ids",
            "object.hood"
        ])
    );
    assert_eq!(m["frames"][0]["full_film_fx"], true);
    d.apply(
        &mut s,
        "fxedit lamp move -.9 0 .3;lockview shifted c detail crop=32,19,30,29 samples=3",
    );
    d.apply(
        &mut s,
        &format!("examine Shifted shifted {passes} verify=on"),
    );
    let m = d.manifest("Shifted");
    assert_eq!(m["frames"][0]["static_hits_reused"], true);
    assert_eq!(m["frames"][0]["trace_radiance_reused"], false);
    assert!(d.read("Base/trace.png") != d.read("Shifted/trace.png"));
    assert!(d.read("Base/ids.png") == d.read("Shifted/ids.png"));
    d.apply(&mut s, "move window -.4 -.1 .05");
    d.apply(
        &mut s,
        &format!("examine Changed shifted {passes} verify=on"),
    );
    assert_eq!(
        d.manifest("Changed")["frames"][0]["static_hits_reused"],
        false
    );
    assert!(d.read("Base/ids.png") != d.read("Changed/ids.png"));
}

#[test]
fn mirrored_skin_marks_stay_on_the_same_world_point_at_the_rest_pose() {
    let s = run(
        &Scene::default(),
        "box right 1 .2 1 @.8,0,0;mirror right left x;joint base - 0 0 0;joint hand base -.8 0 0;skin left .2 hand;clip flex 1 once;key flex hand 0 0 0 0;key flex hand 1 0 70 0;camera c -.8 -3 0 -.8 0 0 40 36 80 60;lockview restFrame c full;lockview motion c full clip=flex frames=2;markview pin motion point 34,35;markview side restFrame edge 26,34",
    );
    let rest = query(&s, "viewmarks pin restFrame");
    let posed = query(&s, "viewmarks pin motion");
    assert_eq!(rest["anchor"], posed["anchor"]);
    for i in 0..3 {
        assert!((num(&rest["world_m"][i]) - num(&posed["world_m"][i])).abs() < 1e-5);
    }
    assert!((num(&rest["pixel"][0]) - 34.).abs() < 1e-4);
    assert!((num(&rest["pixel"][1]) - 35.).abs() < 1e-4);
    assert!(num(&query(&s, "probeview motion strain 34,35")["value"]).abs() < 0.001);
    assert!(render(&s, "motion:mask.side") == render(&s, "restFrame:mask.side"));
    assert_ne!(
        query(&s, "viewmarks pin motion 1")["world_m"],
        posed["world_m"]
    );
}
#[test]
fn strain_is_measured_from_the_posed_and_rest_triangle_edges() {
    let s = run(
        &Scene::default(),
        "box wing 1 .1 2;joint base - 0 0 0;joint foot base 0 0 -1;joint tip base 0 0 1;skin wing .2 foot tip;region low wing z min;region high wing z max;pin low foot=1;pin high tip=1;clip flex 1 once;key flex tip 0 0 0 0;key flex tip 1 0 85 0;camera c 0 -4 0 0 0 0 45 36 96 80;lockview bent c full clip=flex t=1;lockview straight c full clip=flex t=0",
    );
    let a = query(&s, "probeview straight strain 47,42");
    let b = query(&s, "probeview bent strain 47,42");
    assert!(num(&a["value"]).abs() < 0.001);
    assert!(num(&b["value"]).abs() > 10., "{b}");
    assert_eq!(b["flagged"], true);
    assert!(render(&s, "straight:strain") != render(&s, "bent:strain"));
}

#[test]
fn stored_pins_can_be_reprobed_after_orbit_without_repicking_an_occluder() {
    let d = Temp::new();
    let mut s=d.session(&format!("{BASE};markview dot hero point 44,40;lockview around front turntable frames=4;remarkview dot reflection_gap"));
    let picked = query(s.scene(), "probeview hero thickness 44,40");
    let pin = query(s.scene(), "probeview around thickness @dot frame=2");
    assert_eq!(picked["anchor"], pin["anchor"]);
    assert_eq!(pin["visible"], false);
    assert_eq!(pin["note"], "reflection_gap");
    assert_eq!(pin["mark"], "dot");
    assert!((num(&pin["value"]) - 1.).abs() < 1e-5);
    assert!(
        s.scene()
            .batch("probeview hero thickness @dot layer=1", Path::new("."))
            .is_err()
    );
    let reopened = Session::open(&d.path()).unwrap();
    assert_eq!(
        query(reopened.scene(), "probeview around thickness @dot frame=2"),
        pin
    );
    d.apply(&mut s, "reshape guard sphere 1 16");
    assert!(
        s.scene()
            .batch("probeview hero thickness @dot", Path::new("."))
            .is_err()
    );
}

#[cfg(feature = "reference")]
#[test]
fn reference_transport_uses_locked_lens_shutter_crop_and_a_glowing_lamp() {
    let d = Temp::new();
    let mut s=d.session("box stage .8 .2 .5;camera lens 0 -2 0 0 0 0 40 36 54 48 .25;light bulb 0 -.5 .08 64DFFF 2 2;fxglow bulb 3 .5 2 16 .65 1 1;fxpulse bulb 4 0 0 .4 .5 1;lockview a lens full frames=4 duration=1 temporal=2 shutter=1;lockview b lens detail crop=13,14,21,18 frames=4 duration=1 temporal=2 shutter=1;lockview off lens full frames=4 duration=1 temporal=2 shutter=1 fx=off;lockview strips lens full look=strip;camera lens 1 -3 2 0 0 0 45 36 40 40;fxedit bulb move 1 0 0");
    for (key, folder) in [("a", "Whole"), ("b", "Part"), ("off", "Quiet")] {
        d.apply(
            &mut s,
            &format!("reference @{key} {folder} 2 11 frame=1 bounces=2"),
        );
        let report = d.manifest(folder);
        let times = report["times"].as_array().unwrap();
        assert_eq!(times.len(), 2);
        for (i, entry) in times.iter().enumerate() {
            assert_eq!(entry["time"], [0.3125, 0.4375][i]);
            assert_eq!(entry["ev"], 0.25);
            assert_eq!(entry["composite_fx"], key != "off");
        }
    }
    assert_eq!(d.manifest("Part")["offset"], serde_json::json!([13, 14]));
    for image_name in ["beauty", "raw"] {
        let (w, h, full) = image(&d.read(&format!("Whole/{image_name}.png")));
        let (cw, ch, crop) = image(&d.read(&format!("Part/{image_name}.png")));
        assert_eq!((w, h, cw, ch), (54, 48, 21, 18));
        for y in 0..ch {
            let x = 3 * ((14 + y) * w + 13);
            assert!(
                full[x..x + 3 * cw] == crop[3 * y * cw..3 * (y + 1) * cw],
                "reference mismatch in {image_name} row {y}"
            );
        }
    }
    assert!(d.read("Whole/beauty.png") != d.read("Quiet/beauty.png"));
    for cmd in [
        "reference @a Invalid 1 2 frame=4",
        "reference @strips Invalid 1 2",
    ] {
        assert!(
            s.apply(Request {
                code: cmd,
                ..Default::default()
            })
            .is_err()
        );
        assert!(!d.0.join("Invalid").exists());
    }
}

#[test]
fn viewdiff_tracks_the_evaluated_pose_and_effect_edits_independently() {
    let s = run(
        &Scene::default(),
        "box guard 1 .2 .5 @.5,0,0;joint root - 0 0 0;joint arm root 0 0 0;bind guard arm;clip bend 1 once;key bend arm 0 0 0 0;key bend arm 1 0 30 0;camera c 0 -3 0 0 0 0 40 36 64 48;beam arc -.6 -.5 0 .6 -.5 0 .1 99FFCC;lookdev neutral studio;lockview held c detail clip=bend t=.5 look=@neutral",
    );
    let a = query(&s, "viewdiff held");
    assert_eq!(a["pose_changed"], false);
    assert_eq!(a["fx_changed"], false);
    let changed = run(
        &s,
        "key bend arm 1 0 65 0;fxedit arc tint FFE0A1;lookdev neutral studio transform=filmic chart=on ev=.4",
    );
    let b = query(&changed, "viewdiff held");
    for key in [
        "pose_changed",
        "fx_changed",
        "profile_changed",
        "exposure_changed",
        "transform_changed",
        "chart_changed",
    ] {
        assert_eq!(b[key], true, "{key} {b}");
    }
    for key in [
        "model_changed",
        "camera_changed",
        "lighting_changed",
        "materials_changed",
    ] {
        assert_eq!(b[key], false, "{key} {b}");
    }
}
#[test]
fn emissive_maps_in_overrides_survive_edits_and_reopen() {
    let d = Temp::new();
    for (name, color) in [("red", [255u8, 0, 0]), ("blue", [0u8, 0, 255])] {
        let file = fs::File::create(d.0.join(format!("{name}.png"))).unwrap();
        let mut writer = png::Encoder::new(file, 4, 4);
        writer.set_color(png::ColorType::Rgb);
        writer
            .write_header()
            .unwrap()
            .write_image_data(&color.repeat(16))
            .unwrap();
    }
    let mut s=d.session("mat paint 070707;emission paint FFFFFF 4 red.png;box panel .8 .1 .8 :paint;camera c 0 -2 0 0 0 0 42 36 48 48;lockview fixed c detail mat=panel:paint;lockview live c detail");
    let before = render(s.scene(), "fixed:trace");
    assert!(before == render(s.scene(), "live:trace"));
    d.apply(&mut s, "emission paint FFFFFF 4 blue.png");
    let after = render(s.scene(), "live:trace");
    assert!(before != after);
    let index = 3 * (24 * 48 + 24);
    assert!(image(&before).2[index] > 230 && image(&after).2[index + 2] > 230);
    let diff = query(s.scene(), "viewdiff fixed");
    assert_eq!(diff["materials_changed"], true);
    assert_eq!(diff["override_changed"], true);
    assert_eq!(diff["model_changed"], false);
    let reopened = Session::open(&d.path()).unwrap();
    assert!(before == render(reopened.scene(), "fixed:trace"));
    assert!(after == render(reopened.scene(), "live:trace"));
}

#[test]
fn equal_still_pixels_are_reported_apart_from_duplicate_timestamps() {
    let d = Temp::new();
    let mut s = d.session(&format!(
        "{BASE};lockview hold front full frames=3 duration=1.5 samples=2"
    ));
    d.apply(&mut s, "examine Still hold passes=quick,trace,ids");
    let m = d.manifest("Still");
    assert_eq!(
        m["first_last_equal"],
        serde_json::json!({"quick":true,"trace":true,"ids":true})
    );
    assert_eq!(m["timeline"]["duplicate_timestamp"], false);
    assert_eq!(
        m["timeline"]["timestamps"],
        serde_json::json!([0.0, 0.5, 1.0])
    );
}

// Opt in with the original comparison projects present. Keep every edit
// and generated frame in an isolated directory, including the session lock.
#[test]
#[ignore = "uses the local Showdown dragon and sword projects and renders 48 frames of each"]
fn showroom_motion_matches_the_paired_24_fps_clock() {
    let mut clocks = Vec::new();
    for (asset, camera, clip) in [
        ("dragon", "7 -16 5 0 .55 .30 39", "clip=Hover"),
        ("sword", ".12 -.84 .42 0 0 .397 58", "clip=rest"),
    ] {
        let d = Temp::new();
        fs::copy(
            format!("dist/Showdown/{asset}/joltcad/source.forge"),
            d.path(),
        )
        .unwrap();
        let mut s = Session::open(&d.path()).unwrap();
        d.apply(
            &mut s,
            &format!("camera paired {camera} 36 112 84;lockview pair paired full frames=48 duration=2 {clip} samples=2 seed=11"),
        );
        let start = s.revision().to_owned();
        d.apply(
            &mut s,
            "examine Frames pair passes=quick,trace,fx,ids verify=on",
        );
        let report = d.manifest("Frames");
        let timeline = &report["timeline"];
        let frames = report["frames"].as_array().unwrap();
        assert_eq!(frames.len(), 48);
        assert_eq!(report["verified_against_fresh"], true);
        assert_eq!(report["first_last_equal"]["trace"], false);
        assert_eq!(timeline["duplicate_timestamp"], false);
        assert_eq!(timeline["end_exclusive"], 2.);
        clocks.push(timeline["timestamps"].clone());
        if asset == "dragon" {
            assert_eq!(timeline["pose"]["authored_closure_within_1mm"], true);
            assert_eq!(timeline["pose"]["closure_within_1mm"], true);
            assert!(num(&timeline["pose"]["last_rendered_max_m"]) > 0.01);
            assert_eq!(report["first_last_equal"]["ids"], false);
        } else {
            assert_eq!(timeline["lighting"]["lights"], 14);
            assert_eq!(timeline["lighting"]["end_exact"]["exact_repeat"], true);
            assert_eq!(timeline["fx"]["closure_within_one_rgb_level"], true);
            assert_eq!(report["first_last_equal"]["fx"], false);
            assert_eq!(report["first_last_equal"]["ids"], true);
            assert!(
                frames[1..]
                    .iter()
                    .all(|f| f["trace_radiance_reused"] == true)
            );
        }
        for (i, frame) in frames.iter().enumerate() {
            let t = i as f32 / 24.;
            assert_eq!(num(&frame["time"]), t as f64);
            assert_eq!(frame["sample_times"], serde_json::json!([t]));
            assert!(num(&frame["trace_highlights"]["visible_pixels"]) > 0.);
            #[cfg(feature = "reference")]
            {
                let folder = format!("Transport{i:04}");
                d.apply(
                    &mut s,
                    &format!("reference @pair {folder} 2 11 frame={i} bounces=3"),
                );
                let meta = d.manifest(&folder);
                assert_eq!(meta["times"][0]["time"], frame["time"]);
                assert_eq!(meta["times"][0]["composite_fx"], asset == "sword");
                let (w, h, _) = image(&d.read(&format!("{folder}/beauty.png")));
                assert_eq!((w, h), (112, 84));
            }
        }
        #[cfg(feature = "reference")]
        assert!(d.read("Transport0000/beauty.png") != d.read("Transport0047/beauty.png"));
        assert_eq!(s.revision(), start);
    }
    assert_eq!(clocks[0], clocks[1]);
}
