//! Repeatable frame timings without a window, desktop compositing or PNG encoding.
use super::*;
#[test]
#[ignore = "set JOLTCAD_BENCH_SCENE to a local animated .forge file"]
fn motion_benchmark() {
    let path = std::env::var_os("JOLTCAD_BENCH_SCENE").expect("set JOLTCAD_BENCH_SCENE");
    let session = crate::session::Session::open(Path::new(&path)).unwrap();
    let scene = session.scene();
    let clip = scene.playing_clip().expect("use a project with play CLIP");
    let reference = motion_bounds(scene, clip).unwrap();
    println!(
        "{} · {} threads",
        scene.stats(),
        rayon::current_num_threads()
    );
    for size in [(1120, 800), (1920, 1080)] {
        for orbit in [false, true] {
            let mut sky = SkyCache::default();
            let mut durations = Vec::new();
            for i in 0..52 {
                let time = i as f32 * 0.1;
                let camera = Camera {
                    azimuth: 66. + if orbit { (i % 12) as f32 * 0.8 } else { 0. },
                    elevation: 12.,
                    zoom: 1.38,
                    ..Camera::viewport()
                };
                let start = Instant::now();
                let items = scene.display(time).unwrap();
                let base = frame(
                    &items,
                    size,
                    camera,
                    Some(&mut sky),
                    &reference,
                    Some(scene),
                    scene.effects.mode,
                );
                std::hint::black_box(base.flatten(time));
                if i >= 4 {
                    durations.push(start.elapsed());
                }
            }
            durations.sort();
            println!(
                "{size:?} orbit={orbit} median {:?} p95 {:?}",
                durations[24], durations[45]
            );
        }
    }
}
