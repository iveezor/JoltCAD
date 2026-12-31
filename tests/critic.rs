use joltcad::{
    Scene,
    session::{Preview, Request, Session},
};
use std::path::{Path, PathBuf};

const TABLE: &str = "box top 1.2 .7 .04 .01 @0,0,.74;box leg1 .06 .06 .72 @.55,-.3,.36;box leg2 .06 .06 .72 @-.55,-.3,.36;box leg3 .06 .06 .72 @.55,.3,.36;box leg4 .06 .06 .72 @-.55,.3,.36";

fn tell(code: &str) -> String {
    let dir = Path::new(".");
    let (s, ..) = Scene::default().batch(code, dir).unwrap();
    s.unwrap().batch("mistakes", dir).unwrap().2
}

#[test]
fn a_sound_model_has_no_mistakes() {
    let text = tell(TABLE);
    assert!(text.contains("mistakes=0"), "{text}");
}

#[test]
fn a_mirrored_part_is_not_inside_out() {
    let text = tell(
        "extrude rail .1 0,0 .4,0 .4,.1 0,.3 @.1,0,.05;mirror rail other x;box foot 1 .4 .1 @0,.15,-.05",
    );
    assert!(
        !text.contains("inside out") && !text.contains("dark"),
        "{text}"
    );
}
#[test]
fn planted_mistakes_are_named_with_their_fix() {
    let text = tell(&format!(
        "mat red C03020 0 .5;{TABLE};sphere ball .08 24 16 @-.35,.1,.95;box pad .4 .3 .02 @.1,0,.75 :red;box core .1 .1 .02 @0,0,.74;box railL .03 .5 .04 @-.55,0,.2;box railR .03 .5 .04 @.55,.012,.2"
    ));
    for part in [
        "floating: ball",
        "flicker: pad",
        "buried: core",
        "lopsided: rail",
    ] {
        assert!(text.contains(part), "{part} missing in {text}");
    }
    // Following the advice clears the mistake.
    let fix = text
        .lines()
        .find(|l| l.contains("floating: ball"))
        .and_then(|l| l.split_once(". "))
        .unwrap()
        .1;
    let text = tell(&format!("{TABLE};sphere ball .08 24 16 @-.35,.1,.95;{fix}"));
    assert!(!text.contains("floating"), "{fix} left {text}");
}

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
fn pictures_show_marks_changes_and_the_likeness() {
    let dir = Dir(std::env::temp_dir().join(format!("Jolt-Critic-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let file = dir.0.join("t.forge");
    let mut s = Session::open(&file).unwrap();
    let mut ask = |code: &str, view, sheet| {
        let rev = s.revision().to_string();
        let req = Request {
            code,
            revision: Some(&rev),
            replace: false,
            preview: view,
        };
        s.apply_preview(req, 0., true, sheet).unwrap()
    };
    let size = |png: &[u8]| {
        let at = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
        (at(16), at(20))
    };
    let first = ask(TABLE, Some((320, 256, 40., 20.)), None);
    std::fs::write(dir.0.join("goal.png"), first.png.unwrap()).unwrap();

    let marks = ask(
        "sphere ball .08 24 16 @-.35,.1,.95",
        None,
        Some(Preview::Marks),
    );
    assert!(marks.text.contains("floating: ball"), "{}", marks.text);
    assert!(size(&marks.png.unwrap()).0 >= 320);

    let changed = ask("move ball 0 0 -.11", None, Some(Preview::Changed));
    assert!(changed.png.is_some());

    let beside = ask(
        "delete ball",
        None,
        Some(Preview::Beside("goal.png".into())),
    );
    let percent = beside
        .text
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse::<u32>().ok())
        .any(|n| (85..=100).contains(&n));
    assert!(percent, "{}", beside.text);

    let walk = "joint Root - 0 0 0;joint Top Root 0 0 .7;bind top Top;clip Sway 2 loop;\
                key Sway Top 0 0 0 0;key Sway Top 1 0 0 20;key Sway Top 2 0 0 0;clip Nod 1;key Nod Top 0 0 0 0;key Nod Top 1 10 0 0";
    let film = |spec: &str| Some(Preview::Moments(spec.into()));
    let one = ask(walk, None, film("Sway"));
    assert!(
        one.text.contains("Sway 2.00 s loop, 8 moments"),
        "{}",
        one.text
    );
    let (w, h) = size(&one.png.unwrap());
    assert!(w == 1560 && (520..=1040).contains(&h), "{w}x{h}");
    let two = ask("stats", None, film("Sway,Nod:30,10"));
    assert!(
        two.text.contains("Nod 1.00 s once, 6 moments"),
        "{}",
        two.text
    );
    let (w, h) = size(&two.png.unwrap());
    assert!(w == 1560 && (346..=694).contains(&h), "{w}x{h}");

    let last = ask("stats", None, Some(Preview::Final));
    let (w, h) = size(&last.png.unwrap());
    assert!(w >= 640 && h >= 480, "{w}x{h}");
}

#[test]
fn a_cable_that_stops_in_the_air_is_named() {
    let say = |code: &str| {
        let s = Scene::default()
            .batch(code, Path::new("."))
            .unwrap()
            .0
            .unwrap();
        s.batch("mistakes", Path::new(".")).unwrap().2
    };
    let base = "box wall 1 .1 1 @0,0,.5;box shelf 1 .5 .1 @0,-.2,.05;";
    let loose = say(&format!(
        "{base}tube cable1 .01 12 smooth 0,0,.8 0,-.2,.75 0,-.3,.6 0,-.3,.4"
    ));
    assert!(
        loose.contains("loose end: cable1 stops in the air at 0")
            && loose.matches("loose").count() == 1,
        "{loose}"
    );
    let held = say(&format!(
        "{base}tube cable1 .01 12 smooth 0,0,.8 0,-.2,.75 0,-.3,.6 0,-.3,.08"
    ));
    assert!(!held.contains("loose"), "{held}");
    // A ring has no ends, a rod by another name may stop where it likes.
    let ring = say(&format!(
        "{base}torus cable.ring .1 .01 32 12 @0,-.05,.6 ^90,0,0;cylinder rod .01 .5 12 @0,-.3,.3"
    ));
    assert!(!ring.contains("loose"), "{ring}");
}

#[test]
fn an_empty_face_is_named_with_its_place() {
    let say = |code: &str| {
        let s = Scene::default()
            .batch(code, Path::new("."))
            .unwrap()
            .0
            .unwrap();
        s.batch("stylecheck", Path::new(".")).unwrap().2
    };
    let bare = say("style realistic;box case .5 1 1.4 .02 3 @0,0,.7;dress case paint wear=0");
    assert!(bare.contains("left of case and right"), "{bare}");
    // Hardware, prints and round bodies are not empty.
    let print = "<svg viewBox='0 0 100 140'><rect width='100' height='140' fill='#204060'/><path d='M0 0L100 140M100 0L0 140M50 0V140M0 35H100M0 70H100M0 105H100' stroke='#f0e0c0' stroke-width='6'/></svg>";
    let full = say(&format!(
        "style realistic;box case 1 .5 1.4 .02 3 @0,0,.7;print case from=front,back,left,right {print}"
    ));
    assert!(
        !full.contains("front of") && !full.contains("left of"),
        "{full}"
    );
    // Parts of the kit are finished as they come.
    let kit = say(
        "style realistic;box case .5 1 1.4 .02 3 @0,0,.7;dress case paint wear=0;detail v vent at=-.25,0,1 w=.3",
    );
    let bare = kit.split("bare faces").nth(1).unwrap_or("");
    assert!(
        !bare.contains("v.main") && !bare.contains("v.dark"),
        "{kit}"
    );
    let round = say("style realistic;sphere ball .5 @0,0,.5;dress ball paint wear=0");
    assert!(!round.contains("bare faces"), "{round}");
    // Stones are finished as they grow, so no side has a face to fill.
    let rocks = say("style semi;rock a boulder size=1;rock b slab size=1 at=1.2,0,0");
    assert!(!rocks.contains("bare faces"), "{rocks}");
}

#[test]
fn a_body_that_shows_through_its_robe_is_drawn_in() {
    let robe = "lathe robe 48 .3,0 .2,.8 .196,.8 .296,0 .3,0";
    let under = "lathe under 40 0,.05 .286,.05 .2395,.5 .188,.79 0,.79";
    let text = tell(&format!("{robe};{under}"));
    let line = text.lines().find(|l| l.contains("poking: under"));
    let fix = line.unwrap_or_else(|| panic!("not found in {text}"));
    let fix = fix.split_once(". ").unwrap().1;
    assert_eq!(fix, "tuck under in=robe");
    let text = tell(&format!("{robe};{under};{fix}"));
    assert!(!text.contains("poking"), "{text}");
    // One that keeps clear of it says nothing.
    let text = tell(&format!(
        "{robe};lathe under 40 0,.05 .27,.05 .21,.5 .17,.79 0,.79"
    ));
    assert!(!text.contains("poking"), "{text}");
}

#[test]
fn hidden_skin_is_taken_away() {
    let man = "lathe man 48 0,0 .2,0 .2,.2 .2,.4 .2,.6 .2,.8 .2,1 .2,1.2 .2,1.4 .2,1.6 0,1.6";
    let shirt = "lathe shirt 48 .22,.05 .25,.05 .25,1.55 .22,1.55 .22,.05";
    let man_of = |code: &str| built(code).selected("man").unwrap().remove(0).1.mesh;
    let whole = man_of(&format!("{man};{shirt}"));
    let cut = man_of(&format!("{man};{shirt};tuck man in=shirt cut=on;check"));
    // Four rows out of the six below the shirt, one stays at each end.
    assert_eq!(whole.indices.len() - cut.indices.len(), 4 * 96 * 3);
    // The rest stays where it was.
    assert!(cut.positions.iter().all(|p| whole.positions.contains(p)));
    let none = man_of(&format!(
        "{man};box far .1 .1 .1 @3,0,0;tuck man in=far cut=on"
    ));
    assert_eq!(none.indices.len(), whole.indices.len());
}

fn built(code: &str) -> Scene {
    let made = Scene::default().batch(code, Path::new(".")).unwrap();
    made.0.unwrap()
}
/// Distances of all points from the z axis, shortest and longest edge middle.
fn roundness(s: &Scene, at: usize) -> (f32, f32) {
    let m = &s.draws()[at].1.mesh;
    let r = |p: [f32; 3]| p[0].hypot(p[1]);
    let mut out = (f32::INFINITY, 0f32);
    for t in m.indices.as_chunks::<3>().0 {
        let z = t.map(|i| m.positions[i as usize][2]);
        for k in 0..3 {
            let [a, b] = [t[k], t[(k + 1) % 3]].map(|i| m.positions[i as usize]);
            // Around, not across the caps.
            if z != [z[0]; 3] {
                let mid = [0, 1, 2].map(|i| 0.5 * (a[i] + b[i]));
                out = (out.0.min(r(mid)), out.1.max(r(a)));
            }
        }
    }
    out
}

#[test]
fn refine_rounds_what_is_round() {
    // Smooth or flat shaded, twelve sides become a circle and stay closed.
    for ring in ["cylinder a .5 .2 12", "cylinder a .5 .2 12;shade a 0"] {
        let s = built(&format!("{ring};refine a tris=2000;require"));
        let (least, most) = roundness(&s, 0);
        assert!(least > 0.4985 && most < 0.503, "{ring}: {least} {most}");
    }
    // An arch cut into a wall is round too, and the wall stays flat.
    let s = built(
        "extrude wall .2 -1,0 -.5,0 -.5,1 -.433,1.25 -.25,1.433 0,1.5 .25,1.433 .433,1.25 .5,1 .5,0 1,0 1,2 -1,2;refine wall tris=2000;require",
    );
    let m = &s.draws()[0].1.mesh;
    let far = (m.positions.iter()).fold([0f32; 3], |b, p| [0, 1, 2].map(|k| b[k].max(p[k].abs())));
    assert_eq!(far, [1., 2., 0.1]);
    let arch: Vec<f32> = (m.positions.iter().zip(&m.normals))
        .filter(|(p, n)| n[2].abs() < 0.5 && p[0].abs() < 0.499 && p[1] > 1.001 && p[1] < 1.6)
        .map(|(p, _)| p[0].hypot(p[1] - 1.))
        .collect();
    assert!(arch.len() > 20, "{}", arch.len());
    assert!(arch.iter().all(|r| (r - 0.5).abs() < 0.004), "{arch:?}");
}

#[test]
fn refine_leaves_corners_and_straight_runs_alone() {
    for shape in [
        "box a 1 .6 .4 .05 3",
        "cylinder a .5 .2 8;shade a 0",
        "cylinder a .5 .2 6;shade a 0",
        // A bent rail: long runs between miters.
        "tube a .03 8 0,0,0 .06,0,0 .06,0,1 0,0,1",
        "tube a .03 8 0,0,0 1,0,0 1.7,.7,0 2.7,.7,0",
    ] {
        let old = built(shape);
        let new = built(&format!("{shape};refine a tol=.006 tris=20000"));
        assert_eq!(
            old.draws()[0].1.mesh.indices.len(),
            new.draws()[0].1.mesh.indices.len(),
            "{shape}"
        );
    }
}

#[test]
fn refine_spends_its_triangles_where_corners_show() {
    let code = "torus big 1 .1 12 6;torus small .05 .01 12 6 @3,0,0;link small twin @3.3,0,0";
    let before = built(code);
    let count = |s: &Scene, i: usize| s.draws()[i].1.mesh.indices.len() / 3;
    let after = built(&format!("{code};refine * tris=1500;require"));
    let total: usize = (0..3).map(|i| count(&after, i)).sum();
    assert!(total <= 1500 && count(&after, 0) > 3 * count(&before, 0));
    let ids: Vec<_> = after.draws().into_iter().map(|d| d.0).collect();
    assert_eq!(ids, ["big", "small", "twin"]);
    assert_eq!(count(&after, 1), count(&after, 2));
    // A limit below what is there changes nothing and says so.
    let full = Scene::default().batch("box a 1 1 1;refine a tris=4", Path::new("."));
    let (s, _, text) = full.unwrap();
    assert!(text.contains("12 triangles already"), "{text}");
    assert_eq!(count(&s.unwrap(), 0), 12);
    // The style check asks for it, and only until it is done.
    let ask = |more: &str| tell_style(&format!("style cartoon;{code}{more}"));
    assert!(ask("").contains("refine *"), "{}", ask(""));
    assert!(!ask(";refine * tris=60000").contains("refine *"));
}
fn tell_style(code: &str) -> String {
    let dir = Path::new(".");
    let (s, ..) = Scene::default().batch(code, dir).unwrap();
    s.unwrap().batch("stylecheck", dir).unwrap().2
}

#[test]
fn wood_and_steel_too_dark_to_see_are_named() {
    let of = |tint: &str| {
        tell_style(&format!(
            "style realistic;box stock 1 .1 .2 .03 3;coat stock fine-wood tint={tint} res=256"
        ))
    };
    let dark = of("1C1009");
    assert!(
        dark.contains("nearly black") && dark.contains("stock"),
        "{dark}"
    );
    assert!(!of("7A5030").contains("nearly black"));
    // Black plastic is meant to be black.
    let tire = tell_style("style realistic;box t 1 .1 .2 .03 3;mat r 101112 0 .7;paint t r");
    assert!(!tire.contains("nearly black"), "{tire}");
}

#[test]
fn milky_panes_are_named() {
    let pane =
        "style realistic;box wall 1 .1 1 .01 3 @0,.4,0;dress wall brick size=256;box pane 1 .01 1;";
    let milk = tell_style(&format!(
        "{pane}mat gl CFE8DF 0 .06;finish gl opacity=.13;paint pane gl"
    ));
    assert!(milk.contains("looks like milk"), "{milk}");
    let clear = tell_style(&format!("{pane}dress pane glass"));
    assert!(!clear.contains("looks like milk"), "{clear}");
}
