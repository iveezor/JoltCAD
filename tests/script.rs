//! Loops, names, formulas, conditions, macros and dice unfold into plain
//! commands. The saved file never holds a script.
use joltcad::Scene;
use joltcad::session::{Request, Session};
use std::{fs, path::Path};

struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new(name: &str) -> Self {
        let id = std::thread::current().id();
        let dir = std::env::temp_dir().join(format!("joltcad script {name} {id:?}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir.join("scene.forge"))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
    }
}
fn mcp(s: &mut Session, code: &str) -> Result<String, String> {
    let req = Request {
        code,
        ..Default::default()
    };
    s.apply_mcp(req, 0., true, None).map(|r| r.text)
}
/// The plain commands a script stands for.
fn log(code: &str) -> Vec<String> {
    match Scene::default().batch(code, Path::new(".")) {
        Ok((_, log, _)) => {
            let all = log.split([';', '\n']).map(str::trim);
            all.filter(|c| !c.is_empty()).map(str::to_owned).collect()
        }
        Err(e) => panic!("{code}\n{e}"),
    }
}
fn wrong(code: &str) -> String {
    match Scene::default().batch(code, Path::new(".")) {
        Ok((_, log, _)) => panic!("{code} gave {log}"),
        Err(e) => e,
    }
}
/// What a formula writes, read back from the size of a box.
fn value(text: &str) -> f64 {
    let line = &log(&format!("let v={text};box a {{10+v}} 1 1"))[0];
    line.split(' ').nth(2).unwrap().parse::<f64>().unwrap() - 10.
}

#[test]
fn formulas() {
    for (text, want) in [
        ("1+2*3", 7.),
        ("(1+2)*3", 9.),
        ("2**3**0+-1", 1.),
        ("-2**2", -4.),
        ("7//2 + 7%4", 6.),
        ("-1%4", 3.),
        ("sind(30)+cos(0)", 1.5),
        ("sqrt(16)/2-abs(-1)", 1.),
        ("1 if 3>2 and not 2>3 else 5", 1.),
        ("0 ? 4 : 2", 2.),
        ("[4,5,6][4]", 5.),
        ("len([1,2,3])+sum(range(4))", 9.),
        ("min(4,2,3)+max([1,2])", 4.),
        ("mix(2,4,.5)+clamp(9,0,1)", 4.),
        ("round(2.345,2)", 2.35),
        ("1.5e1/10", 1.5),
        ("(3 in [1,3])+(2 in range(2))", 1.),
        ("([1,2]+[3,4])[1]", 6.),
        ("math.floor(pi)", 3.),
    ] {
        assert!(
            (value(text) - want).abs() < 1e-4,
            "{text} gave {}",
            value(text)
        );
    }
}

#[test]
fn blocks_unfold() {
    let made = log("def post(x,h=.7) {
          // a comment in a body
          box post.{x} .1 .1 {h}; at post.{x} {x} 0 {h/2}
        }
        for i in 0..5 {
          if i==1 { continue }
          if i==4 { break } else if i%2 { post(i,.5) } else { post i }
        }
        for a,b in [[1,oak],
                    [2,ash]] { mat {b} 80604{a} }
        for i,m in enumerate([oak,ash]) { box m{i} 1 1 1 :{m} }
        for k in 0..=1 step .5 { box k{k*2} 1 1 1 }
        for n 2 { for j 2 { box g.{n}.{j:02} 1 1 1 @{n,j,0} } }");
    let has = |s: &str| assert!(made.iter().any(|l| l == s), "{s} is missing in {made:#?}");
    has("box post.0 .1 .1 0.7");
    has("box post.2 .1 .1 0.7");
    has("at post.3 3 0 0.25");
    has("mat ash 806042");
    has("box m1 1 1 1 :ash");
    has("box k2 1 1 1");
    has("box g.1.01 1 1 1 @1,1,0");
    assert_eq!(made.iter().filter(|l| l.starts_with("box post")).count(), 3);
    assert_eq!(made.iter().filter(|l| l.starts_with("box g")).count(), 4);
}

#[test]
fn words_and_colors() {
    let made = log(
        "let look=rusty-metal,tone=6B3A1C,dark=003366,part=leg.l,h=2,k=1;
        mat a {tone};mat b {pick(#A0B0C0)};mat c {dark};box {part} 1 1 {h-k}
        box side.{[left,right][1]} 1 1 1;tag=str(1,2);box t 1 1 1 @{tag},3",
    );
    let want = "mat a 6B3A1C|mat b A0B0C0|mat c 003366|box leg.l 1 1 1|box side.right 1 1 1";
    assert_eq!(made[..5].join("|"), want);
    // A drawing keeps the braces of its style sheet, and its values are filled in.
    let made = log(
        "let n=7;box a 1 1 1;print a res=128 <svg viewBox='0 0 10 10'><style>.x{fill:red;opacity:.5}</style><rect class='x' width='{n}' height='9'/></svg>",
    );
    assert!(
        made[1].contains(".x{fill:red`opacity:.5}") && made[1].contains("width='7'"),
        "{made:?}"
    );
}

#[test]
fn dice_stay_put() {
    let row = "for i 6 { box b.{i} {rnd(1,2)} {pick(1,2)} {randint(1,3)} }";
    let first = log(row);
    assert_eq!(first, log(row));
    assert_ne!(first, log(&format!("seed 5;{row}"))[..].to_vec());
    let sizes: std::collections::BTreeSet<_> =
        first.iter().map(|l| l.split(' ').nth(2).unwrap()).collect();
    assert_eq!(sizes.len(), 6);
    for line in &first {
        let v: Vec<f64> = line
            .split(' ')
            .skip(2)
            .map(|v| v.parse().unwrap())
            .collect();
        assert!(
            (1. ..2.).contains(&v[0]) && [1., 2., 3.].contains(&v[2]),
            "{line}"
        );
    }
    // Another command before it may change without moving anything.
    let with = |first: &str| log(&format!("{first};{row}"))[1..].to_vec();
    assert_eq!(with("box z 1 1 1"), with("box z 3 1 {rnd(1,2)}"));
}

#[test]
fn mistakes_name_the_written_command() {
    let told = wrong("box a 1 1 1;for i 3 { box b.{i} 1 1 1 }\nbevil a .1");
    assert!(told.starts_with("command 3 (bevil a .1)"), "{told}");
    let told = wrong("box a 1 1 1;for i 3 { box b.{i} 1 1 {2-i} }");
    assert!(
        told.starts_with("command 2 at i=2 (box b.2 1 1 0)"),
        "{told}"
    );
    let told = wrong("for i 3 { box b.{i} {zz} 1 1;box c 1 1 {1/0} };let a=1+bb;box d {a} 1 1");
    assert_eq!(told.lines().count(), 3, "{told}");
    assert!(told.contains("nothing is called zz"), "{told}");
    assert!(told.contains("division by zero"), "{told}");
    assert!(told.contains("command 2 (let a=1+bb)"), "{told}");
    for (code, why) in [
        ("def for(a) { sphere s 1 }", "new word"),
        ("def f(a) { f(a) };f(1)", "never seem to end"),
        ("for i 30000 { box b.{i} 1 1 1 }", "more than 20000"),
        ("for i 9e9 { box b.{i} 1 1 1 }", "fewer than"),
        ("def f(a) { box b {a} 1 1 };f()", "f(a)"),
        ("box a {1+} 1 1", "a value is missing"),
        ("box a {(1} 1 1", "without its )"),
        ("box a {[1,2} 1 1", "a list goes"),
        ("box a {1 1 1", "without its }"),
        ("for i in 0..3 { box a 1 1 1", "for i in"),
        ("box a {sqrt(-1)} 1 1", "no number"),
        ("box a {foo(1)} 1 1", "no function foo"),
    ] {
        let told = wrong(code);
        assert!(told.contains(why), "{code} gave {told}");
    }
}

#[test]
fn sessions_keep_names_and_correct_blocks() {
    let file = Scratch::new("names");
    let mut s = Session::open(&file.0).unwrap();
    mcp(
        &mut s,
        "start let r=.5; def peg(i) { cylinder peg.{i} {r} 1 @{i},0,.5 }; peg(1)",
    )
    .unwrap();
    mcp(&mut s, "peg(2); r=.25; peg 3").unwrap();
    let saved = fs::read_to_string(&file.0).unwrap();
    assert!(saved.contains("cylinder peg.3 0.25 1 @3,0,.5"), "{saved}");
    assert!(!saved.contains('{') && !saved.contains("let "), "{saved}");

    let why = mcp(
        &mut s,
        "box a 1 1 1;for i 3 { box b.{i} 1 1 1;bevil b.{i} .1 };def q(x) { box q.{x} 1 1 -1 };q(1);q(2);box z 1 1 0",
    )
    .unwrap_err();
    assert!(why.contains("command 2 at i=0 (bevil b.0 .1)"), "{why}");
    assert!(why.contains("(and 2 more like it)"), "{why}");
    assert!(
        why.contains("command 3 called by #4 (box q.1 1 1 -1)"),
        "{why}"
    );
    assert!(why.contains("command 6 (box z 1 1 0)"), "{why}");
    let token = why
        .split("resume=")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap();
    let fixed = "#2 for i 3 { box b.{i} 1 1 1;bevel b.{i} .1 };#3 def q(x) { box q.{x} 1 1 1 };#6 box z 1 1 2";
    let done = mcp(&mut s, &format!("resume {token} {fixed}")).unwrap();
    assert!(done.contains("10 objects"), "{done}");
    // A new connection reads the same scene.
    let again = Session::open(&file.0).unwrap();
    assert_eq!(again.revision(), s.revision());

    // A trial leaves no names behind until it is accepted.
    let trial = mcp(&mut s, "trial w=3;box w {w} 1 1").unwrap();
    assert!(mcp(&mut s, "box x {w} 1 1").is_err());
    let accept = trial
        .split(" accept ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    mcp(&mut s, &format!("accept {accept}")).unwrap();
    mcp(&mut s, "box x {w} 1 1").unwrap();
}

#[test]
fn a_finished_animal_unfolds_into_plain_parts() {
    let build = |code: &str| {
        let (s, _, text) = Scene::default().batch(code, Path::new(".")).unwrap();
        (s.unwrap(), text)
    };
    let (s, _) = build("body rex dog h=.6 main=c8601f tris=9000 res=512 at=2,0,0");
    let skin = &s.selected("rex").unwrap()[0].1;
    let at = |p: &[f32; 3]| skin.matrix.transform_point3((*p).into());
    let points: Vec<_> = skin.mesh.positions.iter().map(at).collect();
    let lo = points.iter().copied().reduce(|a, b| a.min(b)).unwrap();
    let hi = points.iter().copied().reduce(|a, b| a.max(b)).unwrap();
    assert!(skin.mat.texture.is_some());
    assert!(
        (lo.x + hi.x - 4.).abs() < 0.02 && lo.z.abs() < 0.01,
        "{lo} {hi}"
    );
    assert!(s.selected("rex.eye.*").unwrap().len() == 2);
    for (code, says) in [
        (
            "body rex llama",
            "dolphin|dragon|eagle|elephant|fish|fox|frog|giraffe|goat|griffin",
        ),
        ("body rex dog wings=2", "wings is no option of dog"),
        ("body rex dog skin=zebra", "skin=beast|off"),
        ("body rex", "body ID"),
    ] {
        let e = Scene::default().batch(code, Path::new(".")).err().unwrap();
        assert!(e.contains(says), "{code}: {e}");
    }
}

#[test]
fn a_bear_a_dragon_and_a_wyvern_stand_and_move() {
    for (kind, eyes, clips) in [
        ("bear h=1.05", 2, "Idle,Walk"),
        ("deer", 2, "Idle,Walk"),
        ("elephant", 2, "Idle,Walk"),
        ("goat", 2, "Idle,Walk"),
        ("dragon fold=.4", 2, "Walk,Fly"),
        ("dragon legs=2", 2, "Idle"),
    ] {
        let code = format!(
            "style realistic;body b {kind} tris=3000 res=256;autorig b,b.*{};moves {clips}",
            if kind.contains("legs=2") {
                ""
            } else {
                " quadruped"
            }
        );
        let (s, _, text) = Scene::default().batch(&code, Path::new(".")).unwrap();
        let s = s.unwrap();
        assert_eq!(s.selected("b.eye.*").unwrap().len(), eyes, "{kind}");
        assert!(text.contains("Idle") || text.contains("Fly"), "{text}");
        // Hooves are parts of their own.
        let low = (s.selected("b,b.*").unwrap().iter())
            .flat_map(|(_, d)| {
                let up = |p: &[f32; 3]| d.matrix.transform_point3((*p).into()).z;
                d.mesh.positions.iter().map(up).collect::<Vec<_>>()
            })
            .fold(f32::MAX, f32::min);
        assert!(low.abs() < 0.03, "{kind} stands at {low}");
    }
}

#[test]
fn names_with_dots_stay_whole_beside_variables() {
    let code = "let a=2,b0=3;box floor.0.a 1 1 1;box wains.b0 1 1 1;for s in [floor.0.a,wains.b0] { move {s} 0 0 {a} };delete none.*;box k 1 1 1;normals_weighted k";
    let (s, _, text) = Scene::default().batch(code, Path::new(".")).unwrap();
    let z = |id: &str| {
        s.as_ref().unwrap().selected(id).unwrap()[0]
            .1
            .matrix
            .w_axis
            .z
    };
    assert_eq!([z("floor.0.a"), z("wains.b0")], [2., 2.]);
    assert!(text.contains("nothing there"), "{text}");
}

#[test]
fn words_with_values_inside_work_in_lets_and_calls() {
    let code = "def peg(n,x) { box peg.{n} 1 1 1 @{x},0,0 }
for i in 1..3 { let P=f\"tail{i}\",Q=arm.{i:02}.l,k={i}*2,{z}={k+1}; box {P} 1 1 1 @{k},0,{z};box {Q} 1 1 1; peg(f\"a{i:02}\",i*2) }";
    assert_eq!(
        log(code),
        [
            "box tail1 1 1 1 @2,0,3",
            "box arm.01.l 1 1 1",
            "box peg.a01 1 1 1 @2,0,0",
            "box tail2 1 1 1 @4,0,5",
            "box arm.02.l 1 1 1",
            "box peg.a02 1 1 1 @4,0,0",
        ]
    );
}

#[test]
fn drawings_keep_their_own_transforms_and_division_works_in_blocks() {
    let code = "def art(n,how,k) { if how=='translate(-12 215) scale(1 -1)' { box {n} 1 1 {k} } }
art(a,translate(-12 215) scale(1 -1),2);art(b,rotate(20 1 1),3)";
    assert_eq!(log(code), ["box a 1 1 2"]);
    assert_eq!(
        log("for i in 3..5 { let k=i//2; box c.{i} {k} 1 1 }"),
        ["box c.3 1 1 1", "box c.4 2 1 1"]
    );
}

#[test]
fn what_was_meant_is_done() {
    // Two names over plain values count along.
    assert_eq!(
        log("for i,x in [-2,3] { box b.{i} 1 1 1 @{x},0,0 }"),
        ["box b.0 1 1 1 @-2,0,0", "box b.1 1 1 1 @3,0,0"]
    );
    // Lists of parts may hold a star.
    assert_eq!(
        log("box rope.a 1 1 1;box cap1 1 1 1;for s in [rope.*,cap*] { move {s} 1 0 0 }")[2..],
        ["move rope.* 1 0 0", "move cap* 1 0 0"]
    );
    // A def with the name of a command uses that command inside.
    assert_eq!(
        log("def box(id,w) { box {id} {w} 1 1 };box(a,2);box b 3"),
        ["box a 2 1 1", "box b 3 1 1"]
    );
}

#[test]
fn an_insect_brings_its_joints_and_clips() {
    let run = |code: &str| {
        let (s, _, text) = Scene::default().batch(code, Path::new(".")).unwrap();
        (s.unwrap(), text)
    };
    let low = |s: &Scene, ids: &str| {
        let all = s.selected(ids).unwrap();
        let point = |(_, d): &(String, joltcad::Draw)| {
            let up = |p: &[f32; 3]| d.matrix.transform_point3((*p).into()).z;
            d.mesh.positions.iter().map(up).fold(f32::MAX, f32::min)
        };
        all.iter().map(point).fold(f32::MAX, f32::min)
    };
    for kind in [
        "mantis h=1.2",
        "spider",
        "turtle",
        "gecko h=.2",
        "hawk fold=.2",
        "gryphon h=1.4",
        "shark",
        "rabbit",
    ] {
        let last = match kind.starts_with(['h', 'g']) && !kind.starts_with("gecko") {
            true => "Fly",
            false => "Attack",
        };
        let walk = if kind == "shark" { "Swim" } else { "Walk" };
        // Asking for what it has already does no harm.
        let (s, text) = run(&format!(
            "body bug {kind} res=256;autorig bug,bug.*;moves {walk},{last};clips"
        ));
        for clip in [walk, "Idle", last] {
            assert!(text.contains(clip), "{kind}: {text}");
        }
        assert!(text.contains("came with its joints"), "{text}");
        assert!(low(&s, "bug,bug.*").abs() < 0.02, "{kind}");
        let wings = s.selected("bug.wing*").is_ok();
        assert!(wings == kind.starts_with("mantis"), "{kind}");
    }
    let e = (Scene::default())
        .batch("body bug ant res=256;moves Fly", Path::new("."))
        .err()
        .unwrap();
    assert!(e.contains("Make Fly with clip"), "{e}");
    // A name brings its options, what is written goes first.
    let tall = |kind: &str| {
        let (s, _) = run(&format!("body a {kind} skin=off"));
        let (lo, hi) = span(&s.selected("a").unwrap()[0].1);
        hi.z - lo.z
    };
    assert!(tall("fawn") < 0.8 * tall("doe"));
    assert!(tall("fawn h=1.1") > 1.3 * tall("fawn"));
    // Two of them stand in one scene as figures.
    let (s, text) = run("body a beetle at=-2,0,0 res=256;body b ant rig=off res=256;clips");
    assert!(!text.contains("Walk"), "{text}");
    assert!(low(&s, "a,a.*").abs() < 0.02);
    let at = s.selected("a").unwrap()[0]
        .1
        .matrix
        .transform_point3(glam::Vec3::ZERO);
    assert!((at.x + 2.).abs() < 0.2, "{at}");
}

#[test]
fn a_choice_between_names_needs_no_quotes() {
    let code = "for i in 0..3 { mat {red if i<2 else blue} ff0000 0 .5;box p{i} .1 .1 .1 @{i},0,0 :{i<2 ? red : blue} };for i in 0..3 { bounds p{i} }";
    let (s, _, _) = Scene::default().batch(code, Path::new(".")).unwrap();
    assert_eq!(s.unwrap().selected("p*").unwrap().len(), 3);
}

#[test]
fn a_condition_can_be_a_value() {
    let out = log("for k in 0..3 { let d=if k==0 {.1} else {.6};box b{k} 1 1 {d} }");
    assert_eq!(out.len(), 3, "{out:?}");
    assert!(
        out[0].ends_with("0.1") || out[0].ends_with(" .1"),
        "{out:?}"
    );
    assert!(
        out[1].ends_with("0.6") && out[2].ends_with("0.6"),
        "{out:?}"
    );
}

#[test]
fn a_word_is_a_word_again_after_the_loop_that_used_it() {
    let code = "def sag(n,z) { box s_{n} 1 1 1 @0,0,{z} };for i in 0..2 { let a=i*3;box k{i} 1 1 1 @{a},0,0 };sag(a,2);sphere t {a+1}";
    let out = log(code);
    assert!(out[2].starts_with("box s_a "), "{out:?}");
    // In a formula it still is the last value.
    assert!(out[3].ends_with(" 4"), "{out:?}");
    // The next loop has it as its own.
    let out = log(
        "def put(z) { box b{z} 1 1 1 @0,0,{z*2} };for i in 0..2 { let z=i };for z in 3..5 { put(z) }",
    );
    assert!(out[1].ends_with("@0,0,8"), "{out:?}");
}

#[test]
fn a_part_is_not_the_variable_of_the_same_name() {
    let run = |code: &str| {
        let (s, ..) = Scene::default().batch(code, Path::new(".")).unwrap();
        s.unwrap()
    };
    let s = run(
        "def pin(id,r) { cylinder {id}.p {r} .2 };def pair(id) { let B=.4;pin {id} {B/10};pin {id}2 .05 };pair B",
    );
    assert!(s.selected("B.p").is_ok() && s.selected("B2.p").is_ok());
    // The recipes on board use short names too, and a hat goes over the hair.
    let s = run("body B human tris=5000 res=256 hat=soldier wear=soldier hair=bun");
    assert!(s.selected("B.hat").is_ok() && s.selected("B.hair.*").is_ok());
    for (id, kind) in [("g", "owl"), ("s", "horse"), ("w", "frog")] {
        let s = run(&format!("body {id} {kind} res=256"));
        assert!(s.selected(id).is_ok() && s.selected(&format!("{id}.*")).is_ok());
    }
}

#[test]
fn a_person_comes_dressed_groomed_and_ready_to_walk() {
    let build = |code: &str| {
        let (s, _, text) = Scene::default().batch(code, Path::new(".")).unwrap();
        (s.unwrap(), text)
    };
    let tris = |s: &Scene, id: &str| s.selected(id).unwrap()[0].1.mesh.indices.len() / 3;
    let plain = "body p human tris=5000 res=256";
    let (bare, _) = build(plain);
    // Everyday words mean the nearest style, and skin under cloth is gone.
    let code = format!(
        "{plain} wear=detective main=8a6a4a hair=curls:7a3b1e beard=mustache;autorig p,p.* human;moves Walk;rig"
    );
    let (s, text) = build(&code);
    assert!(tris(&s, "p") < tris(&bare, "p") * 7 / 10);
    for part in ["p.coat", "p.belt", "p.shoe.sole.m"] {
        assert_eq!(s.selected(part).unwrap().len(), 1, "{part}");
    }
    // The clothes hide neither arms nor legs, and no hem passes for a tail.
    assert!(text.contains("Hand_L") && text.contains("Foot_R"), "{text}");
    assert!(!text.contains("Tail") && !text.contains("Ear_"), "{text}");
    for (code, says) in [
        ("body p human wear=toga", "wear=trench|suit"),
        ("body p human hair=mullet", "hair=buzz|short"),
        ("body p dog wear=suit", "wear is no option of dog"),
    ] {
        let e = Scene::default().batch(code, Path::new(".")).err().unwrap();
        assert!(e.contains(says), "{code}: {e}");
    }
}

#[test]
fn a_short_def_is_a_formula_and_sums_need_no_braces() {
    let log = |code: &str| {
        let (_, out, _) = Scene::default().batch(code, Path::new(".")).unwrap();
        out.split([';', '\n'])
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let out = log(
        "def lift(x,k=.5) = k*x^2+.1;for i in 0..3 { box a{i} .1 .1 .2+.1*i @i-1,{lift(i)},{lift(i,1)} };box b.main {lift(1)} 1 1",
    );
    assert!(out[2].contains(" 0.4 @1,2.1,4.1"), "{out:?}");
    assert!(out[3].starts_with("box b.main 0.6 1 1"), "{out:?}");
    // Names with a dash and formulas for a surface stay as they are.
    let out = log("let i=2;box post-i 1 1 1;shader post-i color=vec3({i*.1},.2-.05*p.z,0) res=128");
    assert!(out[0].starts_with("box post-i "), "{out:?}");
    assert!(out[1].contains(".2-.05*p.z"), "{out:?}");
}
fn span(d: &joltcad::Draw) -> (glam::Vec3, glam::Vec3) {
    let at = |p: &[f32; 3]| d.matrix.transform_point3((*p).into());
    let all = d.mesh.positions.iter().map(at);
    let none = (glam::Vec3::MAX, glam::Vec3::MIN);
    all.fold(none, |s, p| (s.0.min(p), s.1.max(p)))
}

/// Small slips that used to cost a whole answer.
#[test]
fn slips_seen_in_real_sessions_are_put_right() {
    let dir = Scratch::new("slips");
    let mut s = Session::open(&dir.0).unwrap();
    let mut say = |code: &str| mcp(&mut s, code).unwrap_or_else(|e| panic!("{code}: {e}"));
    say(
        "trial start mat glass DDF2F0 0 .04;box h.a 1 1 1 .02 2 :glass;box h.b 1 1 1 .02 2 @2,0,0 :glass",
    );
    say(
        "mat glass DDF2F0 0 .04;box h.a 1 1 1 .02 2 :glass;box h.b 1 1 1 .02 2 @2,0,0 :glass;unbind h.a",
    );
    let text = say("inspect h");
    assert!(
        text.contains("group of 2 parts") && text.contains("max="),
        "{text}"
    );
    assert!(say("stats h.*").contains("2 objects"));
    let text = say("dress glass glass tint=E4F4F0");
    assert!(text.contains("2 parts of material glass"), "{text}");
    say("datum cd .25 -.3 0 1 0 0 0 0 1");
    say("sphere d .2 32 16 @0,0,2;carve d height=\"0.004*noise(p*40)\"");
    say("coat h.a rubber dust=.25:C9A878 res=128");
    let text = say("coat h.a rubber grime=.25:C9A878 res=128");
    assert!(text.contains("grime=.25, it has no color"), "{text}");
    // A correction in the same breath, and a body asked for again.
    let text = say("lathe gl 12 .06,0 .06,.4 @1,1,1;lathe gl 12 0,0 .06,0 .06,.4 0,.4 @1,1,1");
    assert!(text.contains("gl was written twice"), "{text}");
    let text = say("body gg frog res=256;box hat .1 .1 .1 @0,0,.7;bind hat Head");
    assert!(!text.contains("takes its place"), "{text}");
    let text = say("body gg frog h=.3 res=256;clips");
    assert!(
        text.contains("takes its place") && text.contains("bind hat Head") && text.contains("Walk"),
        "{text}"
    );
    let text = say("delete gg*;body gg rabbit res=256;clips");
    assert!(text.contains("Walk"), "{text}");
    say("delete gg* hat");
    say("body mm human tris=4000 res=256 wear=suit;autorig mm,mm.*;moves Idle");
    let text = say("body mm human tris=4000 res=256 wear=robe;autorig mm,mm.*;moves Idle;clips");
    assert!(
        text.contains("takes its place") && text.contains("Idle"),
        "{text}"
    );
    // The two sides, after a length was called l.
    let all = log("let l=.2;for s,g in [[l,1],[r,-1]] { box p.{s} {l} 1 {2+g} }");
    assert!(
        all[0].starts_with("box p.l .2 1 3") || all[0].starts_with("box p.l 0.2 1 3"),
        "{all:?}"
    );
    let all = log("let l=.2,r=.3;for s in [l,r] { box p{s*10} 1 1 1 }");
    assert!(all[0].starts_with("box p2 "), "{all:?}");
    // Several words between commas are one text.
    let all = log("for i,s in [[0,BAY RUM],[1,PINE & CO]] { box b{i} {len(s)} 1 1 }");
    assert!(
        all[0].starts_with("box b0 7 ") && all[1].starts_with("box b1 9 "),
        "{all:?}"
    );
    assert!(wrong("for i in [1 2 3] { box b{i} 1 1 1 }").contains("a list goes"));
}

#[test]
fn an_open_skin_gets_fewer_triangles_and_keeps_its_rim() {
    let run = |code: &str| {
        let (s, ..) = Scene::default().batch(code, Path::new(".")).unwrap();
        s.unwrap()
    };
    let dressed = "body p human tris=6000 res=256 wear=suit";
    let (full, less) = (run(dressed), run(&format!("{dressed};decimate p 1500")));
    let mesh = |s: &Scene| s.selected("p").unwrap()[0].1.mesh.clone();
    let rim = |m: &joltcad::Mesh| {
        let at = |i: u32| m.positions[i as usize].map(f32::to_bits);
        let mut open = std::collections::BTreeSet::new();
        for t in m.indices.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                if !open.remove(&(at(b), at(a))) {
                    open.insert((at(a), at(b)));
                }
            }
        }
        open
    };
    let (a, b) = (mesh(&full), mesh(&less));
    assert!(a.indices.len() / 3 > 1500 && b.indices.len() / 3 <= 1500);
    assert!(!rim(&a).is_empty() && rim(&a) == rim(&b));
}

#[test]
fn a_formula_may_give_a_point_in_round_brackets() {
    let build = |code: &str| Scene::default().batch(code, Path::new(".")).unwrap().0;
    let code = "def P(a,k) = (k*cosd(a), k*sind(a), .1)\ntube t .01 6 {P(0,1)} {P(90,1)};box b .1 .1 .1 @{P(180,2)}";
    let s = build(code).unwrap();
    let at = s.selected("b").unwrap()[0].1.matrix.w_axis;
    assert!(
        (at.x + 2.).abs() < 1e-3 && (at.z - 0.1).abs() < 1e-3,
        "{at}"
    );
}

#[test]
fn lists_grow_by_append() {
    let list =
        log("let a=[]\nfor i in 0..3 { let a=append(a,[i,i*2]) }\nbox b {a[2][1]} {len(a)} 1");
    assert_eq!(list.last().unwrap(), "box b 4 3 1");
}

/// Every house has a door on the ground, daylight and a roof.
#[test]
fn houses_of_every_kind_stand() {
    use rayon::prelude::*;
    let kinds = [
        "cottage", "timber", "brick", "adobe", "villa", "cabin", "shop", "barn", "tower",
    ];
    let bad: Vec<String> = kinds
        .par_iter()
        .filter_map(|kind| {
            let (s, text) = Scene::default()
                .batch(&format!("building h {kind}"), Path::new("."))
                .map(|r| (r.0.unwrap(), r.2))
                .unwrap_or_else(|e| panic!("{kind}: {e}"));
            let parts: Vec<_> = s.selected("*").unwrap();
            let tris: usize = parts.iter().map(|d| d.1.mesh.indices.len() / 3).sum();
            let has = |p: &str| parts.iter().any(|d| d.0.starts_with(p));
            let low = parts
                .iter()
                .flat_map(|(_, d)| {
                    d.mesh
                        .positions
                        .iter()
                        .map(|p| d.matrix.transform_point3((*p).into()).z)
                })
                .fold(f32::MAX, f32::min);
            let fine =
                tris < 24_000 && has("h.wall") && has("h.leaf") && !has("h.cut") && low > -0.2;
            (!fine).then(|| format!("{kind}: {tris} triangles, lowest {low}, {text}"))
        })
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
    let wide = Scene::default().batch(
        "building h adobe size=9,7 floors=2 tint=e3c49c at=4,5",
        Path::new("."),
    );
    let s = wide.unwrap().0.unwrap();
    let (a, b) = s.selected("h.wall").unwrap()[0]
        .1
        .mesh
        .positions
        .iter()
        .fold((glam::Vec3::MAX, glam::Vec3::MIN), |a, p| {
            (a.0.min((*p).into()), a.1.max((*p).into()))
        });
    assert!(
        ((b - a).truncate() - glam::vec2(9., 7.)).length() < 0.05,
        "{a} {b}"
    );
    assert!(
        Scene::default()
            .batch("building h igloo", Path::new("."))
            .is_err()
    );
}
