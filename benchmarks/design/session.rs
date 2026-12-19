//! Benchmark the release library on disposable copies of the three previously generated fixtures.
//! No RPC transport, model calls or live projects. See README.md in this directory.
use joltcad::session::{Request, Session};
use std::{env, fs, hint::black_box, io::Write, path::Path, time::Instant};
const WARM: usize = 5;
const N: usize = 101;
fn main() {
    let mut args = env::args_os().skip(1);
    let temp = args
        .next()
        .expect("design_session NEW_DIRECTORY [FIXTURES]");
    let fixtures = args.next().unwrap_or_else(|| "dist/Showdown".into());
    assert!(args.next().is_none(), "unexpected argument");
    fs::create_dir(&temp).expect("provide a new output directory");
    let mut f = fs::File::create(Path::new(&temp).join("session.csv")).unwrap();
    writeln!(f, "project,stage,iteration,elapsed_ms,png_bytes").unwrap();
    for (project, material) in [
        ("sword", "Moonsteel"),
        ("car", "Glacier"),
        ("dragon", "hide"),
    ] {
        let source = Path::new(&fixtures)
            .join(project)
            .join("joltcad/source.forge");
        let path = Path::new(&temp).join(format!("{project}.forge"));
        assert!(!path.exists());
        fs::copy(&source, &path).unwrap();
        let mut s = Session::open(&path).unwrap();
        println!("{} {}", project, s.scene().stats());
        let initial = s.revision().to_owned();
        let initial_glb = s.scene().glb(None).unwrap();
        let base = s.scene().stats();
        let orig = fs::read_to_string(&source).unwrap();
        // Run each block in the same order on all three assets. The measured material alternates.
        for i in 0..N + WARM {
            let mut last_png = None;
            let rgb = if i % 2 == 0 { "CC7744" } else { "44BBCC" };
            let cmd = format!("mat {material} {rgb} .85 .35");
            let trial = format!("trial {cmd}");
            for (stage, text, quick) in [
                ("stats", "stats", false),
                ("trial", &trial, false),
                ("trial_quick", &trial, true),
                ("repeat_trial_quick", &trial, true),
                ("commit", &cmd, false),
                ("check", "check", false),
                ("repeat_check", "check", false),
                ("after_commit_quick", "stats", true),
                ("cached_quick", "stats", true),
                ("undo", "undo", false),
            ] {
                let rev = s.revision().to_owned();
                let req = Request {
                    code: text,
                    revision: Some(&rev),
                    ..Default::default()
                };
                let start = Instant::now();
                let res = if quick {
                    s.apply_quick(req, true)
                } else {
                    s.apply_mcp(req, 0., true, None)
                }
                .unwrap();
                let dt = start.elapsed().as_secs_f64() * 1e3;
                assert_eq!(quick, res.png.is_some());
                assert_eq!(stage == "undo" || stage == "commit", res.saved);
                if stage == "commit" {
                    assert_ne!(initial, s.revision());
                }
                if stage == "undo" || stage == "trial" || stage.ends_with("trial_quick") {
                    assert_eq!(initial, s.revision());
                }
                if quick {
                    match stage {
                        "trial_quick" | "after_commit_quick" => last_png = res.png.clone(),
                        "repeat_trial_quick" | "cached_quick" => assert_eq!(last_png, res.png),
                        _ => unreachable!(),
                    }
                }
                if i >= WARM {
                    writeln!(
                        f,
                        "{project},{stage},{},{dt:.6},{}",
                        i - WARM,
                        black_box(res.png.map_or(0, |p| p.len()))
                    )
                    .unwrap();
                }
            }
            assert_eq!(s.scene().stats(), base);
        }
        assert_eq!(orig, fs::read_to_string(&path).unwrap());
        assert_eq!(orig, fs::read_to_string(&source).unwrap());
        assert_eq!(initial_glb, s.scene().glb(None).unwrap());
        fs::write(Path::new(&temp).join(format!("{project}.glb")), initial_glb).unwrap();
        println!("{project} verified source and GLB after undo");
    }
}
