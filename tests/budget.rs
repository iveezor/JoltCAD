use joltcad::Scene;
use std::{collections::HashSet, path::Path, sync::Arc};

fn run(s: &Scene, code: &str) -> Result<(Scene, String), String> {
    s.batch(code, Path::new("."))
        .map(|(next, _, text)| (next.unwrap_or_else(|| s.clone()), text))
}
fn build(code: &str) -> Scene {
    run(&Scene::default(), code)
        .unwrap_or_else(|e| panic!("{code}: {e}"))
        .0
}
fn faces(s: &Scene, id: &str) -> usize {
    s.selected(id)
        .unwrap()
        .iter()
        .map(|d| d.1.mesh.indices.len() / 3)
        .sum()
}
fn names(s: &Scene) -> Vec<String> {
    s.selected("*").unwrap().into_iter().map(|d| d.0).collect()
}
fn bounds(s: &Scene, id: &str) -> (glam::Vec3, glam::Vec3) {
    s.selected(id)
        .unwrap()
        .iter()
        .flat_map(|(_, d)| {
            let at = |p: &[f32; 3]| d.matrix.transform_point3((*p).into());
            d.mesh.positions.iter().map(at).collect::<Vec<_>>()
        })
        .fold((glam::Vec3::MAX, glam::Vec3::MIN), |a, p| {
            (a.0.min(p), a.1.max(p))
        })
}
/// Pictures of colors in use.
fn pictures(s: &Scene, id: &str) -> usize {
    s.selected(id)
        .unwrap()
        .iter()
        .filter_map(|d| d.1.mat.texture.as_ref().map(Arc::as_ptr))
        .collect::<HashSet<_>>()
        .len()
}

/// A cart: a body with studs on it, two spoked wheels, a glass lamp.
const CART: &str = "box bed .8 1.6 .2 .03 3 @0,0,.55;dress bed planks;\
    sphere stud .012 16 12 @.401,-.6,.55;pattern stud studs line 7 0 .2 0;\
    gear front wheel at=0,-.55,.3 r=.3 width=.05 spokes=20;gear rear wheel at=0,.55,.3 r=.3 width=.05 spokes=20;\
    sphere lamp .06 32 20 @0,-.84,.6;tube rail .015 16 -.35,.7,.6 -.35,.7,1 .35,.7,1 .35,.7,.6";

#[test]
fn the_limit_holds_at_every_size() {
    let cart = build(CART);
    let before = bounds(&cart, "*");
    assert!(faces(&cart, "*") > 15_000);
    let mut last = 0;
    for limit in [150, 400, 1_000, 3_000, 9_000] {
        let (s, text) = run(&cart, &format!("budget * {limit};require {limit}")).unwrap();
        let n = faces(&s, "*");
        assert!(n <= limit && n * 10 >= limit * 7, "{limit}: {n} {text}");
        assert!(n > last);
        last = n;
        let now = bounds(&s, "*");
        assert!(
            (now.0 - before.0).abs().max_element() < 0.04,
            "{limit} {now:?}"
        );
        assert!(
            (now.1 - before.1).abs().max_element() < 0.04,
            "{limit} {now:?}"
        );
    }
    // The same call gives the same model.
    let again = |_: usize| run(&cart, "budget * 1000").unwrap().0;
    let (a, b) = (again(0), again(1));
    for ((n, x), (m, y)) in (a.selected("*").unwrap().iter()).zip(&b.selected("*").unwrap()) {
        assert!(n == m && x.mesh.positions == y.mesh.positions && x.mesh.uvs == y.mesh.uvs);
    }
}

#[test]
fn a_model_that_fits_stays_as_it_is() {
    let a = build("box a 1 1 1;sphere b .5 16 8 @2,0,0");
    let (b, text) = run(&a, "budget * 20000").unwrap();
    assert_eq!(faces(&a, "*"), faces(&b, "*"), "{text}");
}

#[test]
fn round_parts_stay_round() {
    let s = build("cylinder a .5 .2 96 @0,0,1 ^0,90,0;budget a 60");
    let d = &s.selected("a").unwrap()[0].1;
    // Corners of the outline lie on one circle at even steps.
    let mut turns: Vec<f32> = (d.mesh.positions.iter())
        .map(|p| d.matrix.transform_point3((*p).into()) - glam::Vec3::Z)
        .filter(|p| p.y.hypot(p.z) > 0.46)
        .map(|p| p.z.atan2(p.y).to_degrees())
        .collect();
    turns.sort_by(f32::total_cmp);
    turns.dedup_by(|a, b| (*a - *b).abs() < 1.);
    let steps: Vec<f32> = turns.windows(2).map(|w| w[1] - w[0]).collect();
    let (lo, hi) = (steps.iter()).fold((f32::MAX, 0f32), |a, &x| (a.0.min(x), a.1.max(x)));
    assert!(turns.len() >= 6 && hi - lo < 2., "{turns:?}");
}

#[test]
fn flat_pictures_share_one_sheet() {
    let (s, text) = run(&build(CART), "budget * 500").unwrap();
    assert!(text.contains("as flat pictures"), "{text}");
    let all = s.selected("*").unwrap();
    let cut: HashSet<_> = (all.iter())
        .filter(|d| (d.1.mat.finish.as_ref()).is_some_and(|f| f.alpha != Default::default()))
        .filter_map(|d| d.1.mat.name.clone())
        .collect();
    assert_eq!(cut.len(), 1, "{cut:?}");
}

#[test]
fn options_do_what_they_say() {
    let cart = build(CART);
    let plain = run(&cart, "budget * 900 texture=off").unwrap().0;
    assert_eq!(pictures(&plain, "front*"), 0);
    let one = run(&cart, "budget * 900 sheet=all").unwrap().0;
    // One for solid parts, one for the see-through cards.
    assert!(pictures(&one, "*") <= 2);
    let one = run(&cart, "budget * 900 sheet=all cards=off").unwrap().0;
    assert_eq!(pictures(&one, "*"), 1);
    let (solid, text) = run(&cart, "budget * 900 cards=off").unwrap();
    assert!(
        faces(&solid, "*") <= 900 && !text.contains("flat picture"),
        "{text}"
    );
    let even = run(&cart, "budget * 900").unwrap().0;
    let more = run(&cart, "budget * 900 focus=lamp:20").unwrap().0;
    assert!(faces(&more, "*") <= 900);
    assert!(faces(&more, "lamp") > faces(&even, "lamp"));
}

#[test]
fn joints_and_clips_stay() {
    let s = build(&format!(
        "{CART};joint root - 0 0 0;joint front root 0 -.55 .3;joint body root 0 0 .5;\
         bind front.* front;bind bed,studs*,stud,lamp,rail,rear.* body;\
         clip Ride 1;track Ride front 0,0,0,0 .25,90,0,0 .5,180,0,0 .75,270,0,0 1,360,0,0;budget * 700"
    ));
    assert!(faces(&s, "*") <= 700);
    // A quarter turn moves the wheel, not the bed.
    let at = |t: f32| s.pose("Ride", t).unwrap();
    let moved: Vec<bool> = (at(0.).iter().zip(&at(0.125)))
        .map(|(a, b)| !a.matrix.abs_diff_eq(b.matrix, 1e-4) || a.mesh.positions != b.mesh.positions)
        .collect();
    for (name, moved) in names(&s).iter().zip(moved) {
        assert_eq!(name.starts_with("front"), moved, "{name}");
    }
}

#[test]
fn soft_skin_still_bends() {
    let s = build("body rex dog h=.55;autorig rex,rex.* quadruped;moves Walk;budget * 2500");
    let n = faces(&s, "*");
    assert!((1_800..=2_500).contains(&n), "{n}");
    let (a, b) = (s.pose("Walk", 0.).unwrap(), s.pose("Walk", 0.5).unwrap());
    assert!((a.iter().zip(&b)).any(|(a, b)| a.mesh.positions != b.mesh.positions));
}

#[test]
fn copies_stay_copies() {
    let s = build("sphere a .5 48 32;link a b @3,0,0;link a c @6,0,0;budget * 300");
    let all = s.selected("*").unwrap();
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|d| Arc::ptr_eq(&d.1.mesh, &all[0].1.mesh)));
    assert!(faces(&s, "*") <= 300);
}

#[test]
fn mirrored_parts_face_outward() {
    let s = build("box p 1 .6 .4 .1 5 @2,0,0;dress p planks;mirror p x;budget * 120");
    for (name, d) in s.selected("*").unwrap() {
        let mid = d.matrix.transform_point3(glam::Vec3::ZERO);
        let flip = d.matrix.determinant().signum();
        let volume: f32 = (d.mesh.indices.as_chunks::<3>().0.iter())
            .map(|t| {
                let at = |i: u32| {
                    d.matrix
                        .transform_point3(d.mesh.positions[i as usize].into())
                        - mid
                };
                at(t[0]).dot(at(t[1]).cross(at(t[2]))) * flip
            })
            .sum();
        assert!(volume > 0., "{name} {volume}");
    }
}

#[test]
fn leaves_get_fewer_and_larger() {
    let full = build("tree oak oak height=5 seed=3");
    let (s, text) = run(&full, "budget oak 1500").unwrap();
    let n = faces(&s, "oak");
    assert!((1_200..=1_500).contains(&n), "{n} {text}");
    let (a, b) = (bounds(&full, "oak"), bounds(&s, "oak"));
    let (a, b) = (a.1 - a.0, b.1 - b.0);
    assert!(
        (b / a).min_element() > 0.85 && (b / a).max_element() < 1.1,
        "{a} {b}"
    );
}

#[test]
fn a_card_replaces_what_it_shows() {
    let grid =
        "box bar .02 .02 1 @0,0,.5;pattern bar bars line 12 .1 0 0;box top 1.2 .03 .03 @.55,0,1";
    let s = build(&format!("{grid};card * name=fence"));
    assert_eq!(names(&s), ["fence"]);
    assert_eq!(faces(&s, "fence"), 2);
    let size = bounds(&s, "fence").1 - bounds(&s, "fence").0;
    assert!((size.x - 1.2).abs() < 0.05 && size.y < 0.01, "{size}");
    assert_eq!(
        faces(
            &build(&format!("{grid};card * sides=2 name=fence")),
            "fence"
        ),
        4
    );
}

#[test]
fn wrong_calls_say_what_is_right() {
    let s = build("box a 1 1 1");
    let no = |code: &str| run(&s, code).err().unwrap();
    assert!(no("budget a 2").contains("4..="));
    assert!(no("budget nothing 100").contains("nothing"));
    assert!(no("budget a 8 sheet=some").contains("needed|all"));
    assert!(no("card a sides=5").contains("sides"));
    let stuck = no("decimate a 6");
    assert!(stuck.contains("budget ID 6"), "{stuck}");
    run(&s, "budget a 6;require 6").unwrap();
}

/// Four linked wheels under a body with windows, at a count that allows no
/// wheel its own rim.
#[test]
fn linked_wheels_and_windows_survive_a_small_limit() {
    let wheel = "lathe wa.tire 64 .2,-.08 .3,-.08 .305,0 .3,.08 .2,.08 .2,-.08 ^0,90,0;\
         lathe wa.rim 48 0,.03 .2,.03 .2,.07 .1,.05 0,.05 ^0,90,0;at wa.tire .8 1.2 .3;at wa.rim .8 1.2 .3;";
    let rest: String = [
        ("wb", -0.8, 1.2, -90),
        ("wc", 0.8, -1.2, 90),
        ("wd", -0.8, -1.2, -90),
    ]
    .iter()
    .flat_map(|(n, x, y, a)| {
        ["tire", "rim"].map(|q| format!("link wa.{q} {n}.{q} @{x},{y},.3 ^0,{a},0;"))
    })
    .collect();
    let code = format!(
        "mat rubber 1b1b1c;mat steel c0c0c0 1 .3;mat glass a9c0c4 0 .05;finish glass transmission=1;\
         {wheel}paint wa.tire rubber;paint wa.rim steel;{rest}box hull 1.5 3.6 .7 .1 6 @0,0,.7;\
         box cab 1.3 1.6 .5 .1 6 @0,.2,1.25;box hole 2 1.2 .3 @0,.2,1.28;boolean cab difference hole;\
         box pane 1.24 1.24 .34 @0,.2,1.28;paint pane glass"
    );
    let full = build(&code);
    for limit in [2_000, 600, 260] {
        let (s, text) = run(&full, &format!("budget * {limit}")).unwrap();
        assert!(faces(&s, "*") <= limit);
        for w in ["wa", "wb", "wc", "wd"] {
            assert!(
                names(&s).iter().any(|n| n.starts_with(w)),
                "{limit} {w}: {text}"
            );
            let (a, b) = (
                bounds(&full, &format!("{w}*")),
                bounds(&s, &format!("{w}*")),
            );
            assert!(
                (a.1.z - b.1.z).abs() < 0.04 && (a.0.y - b.0.y).abs() < 0.04,
                "{w} {b:?}"
            );
        }
        let top = bounds(&s, "*").1.z;
        assert!((top - 1.5).abs() < 0.03, "{limit} {top}");
    }
}

#[test]
fn rods_do_not_turn_into_cones() {
    for limit in [16, 28, 60] {
        let s = build(&format!("cylinder a .02 .5 48 @0,0,.25;budget a {limit}"));
        let d = &s.selected("a").unwrap()[0].1;
        let wide = |z: f32| {
            (d.mesh.positions.iter())
                .map(|p| d.matrix.transform_point3((*p).into()))
                .filter(|p| (p.z - z).abs() < 0.05)
                .map(|p| p.truncate().length())
                .fold(0., f32::max)
        };
        assert!(wide(0.) > 0.015 && wide(0.5) > 0.015, "{limit}");
    }
}
