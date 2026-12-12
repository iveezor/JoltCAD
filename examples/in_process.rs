//! A Rust host can own a scene directly. No JSON, command process or display.
use std::{hint::black_box, path::Path, time::Instant};
use tesseralto::Scene;

fn main() -> Result<(), String> {
    let dir = Path::new("examples");
    let (radio, _, _) = Scene::default().batch(include_str!("radio.forge"), dir)?;
    let mut scene = radio.unwrap();
    let mut timings = Vec::new();
    for i in 0..1050 {
        let cmd = if i % 2 == 0 {
            "move needle .01 0 0"
        } else {
            "move needle -.01 0 0"
        };
        let start = Instant::now();
        let (next, _, _) = black_box(&scene).batch(black_box(cmd), dir)?;
        scene = next.unwrap();
        black_box(&scene);
        if i >= 50 {
            timings.push(start.elapsed().as_nanos())
        }
    }
    timings.sort_unstable();
    println!(
        "{} | in-memory radio edit, no disk or RPC, 1000 trials | median {:.4} ms p95 {:.4} ms",
        scene.stats(),
        timings[499] as f64 / 1e6,
        timings[949] as f64 / 1e6
    );
    Ok(())
}
