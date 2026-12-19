//! The same deterministic workload backs CI correctness and the timed release
//! sweep. Never compare a warm, prevalidated scene to an unevaluated one.
use joltcad::Scene;
use rayon::ThreadPoolBuilder;
use ring::digest::{Context, SHA256};
use std::{fmt::Write, path::Path, time::Instant};
fn edit(s: &Scene, code: &str) -> Scene {
    s.batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{e}"))
        .0
        .unwrap()
}
const PAIRS: &str = "mat red FF0000 .7 .25;mat blue 0000FF .3 .75;wear red 177 64 .4;box low1 .02 .02 .002;box high1 .021 .021 .0022 :red;copy low1 low2 @0,0,.003;copy high1 high2 @0,0,.003 :blue;bakepair a low1 high1 group=wings;bakepair b low2 high2 group=wings";
const SINGLE: &str = "box low 1 1 1;unwrap low 256;box high 1 1 1";
fn explicit(count: usize) -> String {
    let mut src = String::new();
    for i in 0..count {
        writeln!(&mut src,"mesh tri{i} 0.000,0.000,0.000,0.000,0.000 1.000,0.000,0.000,1.000,0.000 0.000,1.000,0.000,0.000,1.000 0.000,0.000,1.000,1.000,1.000 / 0,2,1 0,1,3 1,2,3 2,0,3 @{i},0,0").unwrap();
    }
    src
}
fn trees() -> Scene {
    let mut src =
        String::from("box panel 1 .1 .5;socket panel L tab 0 .5 .5;socket panel R tab 1 .5 .5;");
    for row in 0..16 {
        writeln!(&mut src, "link panel rail{row}_0 @0,{row},0").unwrap();
        for n in 1..=16 {
            writeln!(
                &mut src,
                "link panel rail{row}_{n};snap rail{row}_{n} L rail{row}_{} R",
                n - 1
            )
            .unwrap();
        }
    }
    edit(&Scene::default(), &src)
}
fn workloads(threads: usize, runs: usize) -> String {
    ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(||{
        let src=explicit(if runs==1{430}else{2100});
        assert!(src.len()>65536);
        let audit=(0..if runs==1{12}else{40}).map(|n|format!("sphere p{n} .25 48 24 @{n},0,0\n")).collect::<String>();
        let sockets=trees();
        let singles=edit(&Scene::default(),SINGLE);
        let pairs=edit(&Scene::default(),PAIRS);
        let mut digest=Context::new(&SHA256);
        let mut timings=[const{Vec::new()};5];
        for n in 0..runs {
            let mut time=|i:usize,f:&mut dyn FnMut()->Scene|{
                let t=Instant::now();
                let s=f();
                let duration=t.elapsed().as_secs_f64()*1000.;
                if n==0 {digest.update(&s.glb(None).unwrap());} else {timings[i].push(duration);}
                s
            };
            time(0,&mut ||edit(&Scene::default(),&src));
            let base=edit(&Scene::default(),&audit);
            time(1,&mut ||{
                let result=base.batch("require",Path::new(".")).unwrap();
                assert!(result.0.is_none());
                base.clone()
            });
            let snapped=time(2,&mut ||edit(&sockets,"reshape panel box 1.25 .1 .5"));
            let end=snapped.selected("rail15_16").unwrap().pop().unwrap().1;
            assert_eq!(end.matrix.w_axis.x,20.);
            time(3,&mut ||edit(&singles,"bake low high 256 .05"));
            time(4,&mut ||edit(&pairs,"multibake @wings 128 5 samples=4;require"));
        }
        let hash=digest.finish().as_ref().iter().map(|b|format!("{b:02x}")).collect::<String>();
        if runs>1{
            let mut results=serde_json::json!({"hash":hash,"threads":threads,"count":runs-1});
            for (label,mut values) in ["meshes","validation","constraints","normal","multibake"].into_iter().zip(timings){
                values.sort_by(f64::total_cmp);
                results[label]=serde_json::json!({"median_ms":values[values.len()/2],"p95_ms":values[(95*values.len()).div_ceil(100)-1]});
            }
            println!("WORKERS {results}");
        }
        hash
    })
}

#[test]
fn independent_tasks_keep_exact_mesh_and_map_bytes() {
    assert_eq!(workloads(1, 1), workloads(3, 1));
    let stable = trees();
    let error = stable
        .batch("snap rail15_0 L rail15_16 R", Path::new("."))
        .unwrap_err();
    assert!(error.contains("socket cycle"), "{error}");
    let original = stable.glb(None).unwrap();
    let s = edit(&stable, "reshape panel box 1.25 .1 .5");
    assert_eq!(
        edit(&s, "reshape panel box 1 .1 .5").glb(None).unwrap(),
        original
    );
}
#[test]
#[ignore = "benchmarks/design/workers.py counts warm samples under a dedicated process"]
fn throughput() {
    workloads(
        std::env::var("RAYON_NUM_THREADS").unwrap().parse().unwrap(),
        26,
    );
}
