use joltcad::Scene;
use serde_json::Value;
use std::path::Path;
const CODE: &str = "mat blue 386094 .8 .2;mat glass CFE7E7 0 .2;finish glass transmission=.6;box floor 2 2 .1 @0,0,-.4;sphere shape .4 32 :blue;box lens .45 .05 .5 @.1,-.5,.1 :glass;joint Root - 0 0 0;joint hinge Root 0 0 -.2;joint top hinge 0 0 .3;skin shape .2 hinge top;clip test 1;track test top 0,0,0,0 1,0,15,80;camera c 0 -3 1 0 0 0 45 36 121 81";
fn probe(backend: &str) -> Value {
    let s = Scene::default()
        .batch(CODE, Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let bytes = s.glb(None).unwrap();
    let (update, code, info) = s
        .batch(
            &format!("gpucheck c test .5 backend={backend} runs=3"),
            Path::new("."),
        )
        .unwrap();
    assert!(update.is_none() && code.is_empty());
    assert_eq!(s.glb(None).unwrap(), bytes);
    let r: Value = serde_json::from_str(&info).unwrap();
    for name in [
        "skin",
        "cull",
        "material",
        "lighting",
        "ao",
        "transparency",
        "post",
        "frame",
    ] {
        let pass = &r["passes"][name];
        assert!(pass["cpu_us"]["median"].is_number(), "{name}: {pass}");
        if backend == "gpu" {
            assert!(
                pass["gpu_us"]["p95"].is_number()
                    && pass["readback_us"].is_number()
                    && pass["upload_us"].is_number()
            );
            assert_eq!(pass["within_tolerance"], true, "{name}: {pass}");
        } else {
            assert!(pass["gpu_us"].is_null());
        }
    }
    assert_eq!(r["pixels"], 121 * 81);
    assert!(r["weighted_vertices"].as_u64().unwrap() > 100);
    assert!(r["native_skin_peak_mm"].as_f64().unwrap() < 0.01);
    r
}
#[test]
fn cpu_reference_and_guards() {
    assert_eq!(probe("cpu")["backend"], "cpu");
    let s = Scene::default()
        .batch(CODE, Path::new("."))
        .unwrap()
        .0
        .unwrap();
    for arg in [
        "unknown",
        "c test -1",
        "c test .3 runs=0",
        "c backend=bogus",
        "c backend=cpu backend=gpu",
        "c runs=99",
    ] {
        assert!(s.batch(&format!("gpucheck {arg}"), Path::new(".")).is_err());
    }
}
#[test]
#[ignore = "requires a hardware Vulkan, Metal or DX12 adapter"]
fn hardware_matches_cpu() {
    let r = probe("gpu");
    println!("{r}");
    assert_ne!(r["backend"], "cpu");
}

#[test]
fn draft_is_a_cached_camera_review_without_saving() {
    use joltcad::session::{Request, Session};
    let dir = std::env::temp_dir().join(format!("Jolt-Draft-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.forge");
    std::fs::write(&path, CODE).unwrap();
    let mut s = Session::open(&path).unwrap();
    let mut apply = |code: &str, spec: &str| {
        s.apply_draft_view(
            Request {
                code,
                ..Default::default()
            },
            true,
            spec,
        )
    };
    let a = apply("stats", "c").unwrap();
    let b = apply("stats", "c").unwrap();
    assert_eq!(a.png, b.png);
    assert!(!a.saved);
    let c = apply("trial move shape .1 0 0", "c").unwrap();
    assert_ne!(a.png, c.png);
    assert_eq!(&c.png.unwrap()[16..24], &[0, 0, 0, 121, 0, 0, 0, 81]);
    assert!(apply("stats", "c:NaN").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), CODE);
    std::fs::remove_dir_all(dir).unwrap();
}
