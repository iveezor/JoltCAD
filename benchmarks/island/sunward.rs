//! Run in an existing process with the scene text already in memory.
use joltcad::Scene;
use std::{env, fs, hint::black_box, path::Path, time::Instant};

fn main() -> Result<(), String> {
    let args: Vec<_> = env::args().collect();
    let path = Path::new(&args[1]);
    let dir = path.parent().unwrap();
    let program = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let expected = fs::read(&args[2]).map_err(|e| e.to_string())?;
    let repeats: usize = args[3].parse().unwrap();
    let mut times = Vec::new();
    for i in 0..repeats {
        let empty = Scene::default();
        let start = Instant::now();
        let (next, log, result) = empty.batch(black_box(&program), dir)?;
        let scene = next.ok_or("Empty scene")?;
        let draws = black_box(scene.draws());
        let ns = start.elapsed().as_nanos();
        times.push(ns);
        black_box((&log, &result));
        // Export and verification take place after the clock stops.
        assert_eq!(draws.len(), 13_398);
        assert_eq!(
            draws
                .iter()
                .map(|(_, d)| d.mesh.indices.len() / 3)
                .sum::<usize>(),
            686_718
        );
        assert!(
            scene.glb(None)? == expected,
            "trial {i} differs from the fixture"
        );
        eprintln!(
            "JoltCAD: trial {} / {repeats}, {:.3} ms",
            i + 1,
            ns as f64 * 1e-6
        );
    }
    println!("{times:?}");
    Ok(())
}
