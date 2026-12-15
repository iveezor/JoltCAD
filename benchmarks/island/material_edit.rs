//! Isolate a material-only edit on an existing scene. Validate the final GLB outside the clock.
use joltcad::Scene;
use std::{env, fs, hint::black_box, path::Path, time::Instant};
fn main() {
    let output = env::args().nth(1).expect("pass a new GLB output path");

    let src = fs::read_to_string("examples/sunward/SunwardReach.forge").unwrap();
    let s = Scene::default()
        .batch(&src, Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let mut results = vec![];
    let edit = "mat p.ivory 514049";
    for i in 0..55 {
        let start = Instant::now();
        let altered = black_box(&s)
            .batch(black_box(edit), Path::new("."))
            .unwrap();
        let ns = start.elapsed().as_nanos();
        if i >= 5 {
            results.push(ns)
        }
        let staged = black_box(altered.0.unwrap());
        if i == 54 {
            let bytes = staged.glb(None).unwrap();
            assert!(s.glb(None).unwrap() != bytes);
            joltcad::session::write_atomic(Path::new(&output), &bytes, false).unwrap();
        }
    }
    println!("{results:?}");
}
