use joltcad::Scene;
use std::path::Path;

fn run(s: &Scene, code: &str) -> Result<(Scene, String), String> {
    s.batch(code, Path::new("."))
        .map(|(next, _, text)| (next.unwrap_or_else(|| s.clone()), text))
}
fn build(code: &str) -> (Scene, String) {
    run(&Scene::default(), code).unwrap()
}
const FOX: &str = "sphere body .3 24 16 @0,0,.55;scale body .8 1.35 .85;sphere head .22 24 16 @0,-.42,.9;cone earl .08 .02 .2 16 @-.12,-.4,1.12;cone earr .08 .02 .2 16 @.12,-.4,1.12;sphere muzzle .12 16 12 @0,-.56,.84;cylinder l1 .07 .4 16 @-.14,-.24,.2;cylinder l2 .07 .4 16 @.14,-.24,.2;cylinder l3 .07 .4 16 @-.14,.24,.2;cylinder l4 .07 .4 16 @.14,.24,.2;tube tail .05 12 0,.38,.6 0,.55,.75 0,.62,.95";
const MAN: &str = "sphere head .13 24 16 @0,0,1.62;cylinder neck .055 .16 16 @0,0,1.46;box chest .36 .22 .5 .05 @0,0,1.2;box hips .34 .2 .2 .05 @0,0,.9;cylinder legl .08 .86 16 @.1,0,.45;cylinder legr .08 .86 16 @-.1,0,.45;box footl .1 .26 .08 .02 @.1,-.06,.04;box footr .1 .26 .08 .02 @-.1,-.06,.04;tube arml .045 12 .15,0,1.38 .4,0,1.38 .72,0,1.38;tube armr .045 12 -.15,0,1.38 -.4,0,1.38 -.72,0,1.38";

fn low(s: &Scene, clip: &str, t: f32) -> f32 {
    s.pose(clip, t)
        .unwrap()
        .iter()
        .flat_map(|d| {
            d.mesh
                .positions
                .iter()
                .map(|p| d.matrix.transform_point3((*p).into()).z)
                .collect::<Vec<_>>()
        })
        .fold(f32::INFINITY, f32::min)
}

#[test]
fn a_four_legged_body_gets_its_joints_and_walks() {
    let (s, text) = build(&format!("{FOX};autorig *;moves all"));
    assert!(text.contains("autorig quadruped"), "{text}");
    assert!(text.contains("4 legs, 2 ears"), "{text}");
    assert!(text.contains("feet slip 0.0 mm"), "{text}");
    assert!(!text.contains("Fly"), "{text}");
    let (_, clips) = run(&s, "clips").unwrap();
    for n in [
        "Idle", "Walk", "Run", "Attack", "Hit", "Jump", "Cheer", "Death",
    ] {
        assert!(clips.contains(n), "{n} in {clips}");
    }
    let (_, joints) = run(&s, "rig").unwrap();
    for n in [
        "Hips",
        "Head",
        "Tail1",
        "FrontPaw_L",
        "BackLower_R",
        "Ear_L",
    ] {
        assert!(joints.contains(n), "{n} in {joints}");
    }
    // Feet stay on the ground, not in it.
    for clip in ["Idle", "Walk", "Run", "Hit"] {
        for i in 0..8 {
            let z = low(&s, clip, i as f32 * 0.05);
            assert!((-0.035..0.06).contains(&z), "{clip} {i} {z}");
        }
    }
    // The same commands give the same result.
    let (again, _) = build(&format!("{FOX};autorig *;moves all"));
    assert_eq!(
        s.glb(Some("Walk")).unwrap(),
        again.glb(Some("Walk")).unwrap()
    );
}

#[test]
fn a_human_gets_arms_that_hang_and_roblox_names() {
    let (s, text) = build(&format!(
        "{MAN};autorig * human names=r15;moves Idle,Run,Attack prefix=Hero_"
    ));
    assert!(text.contains("2 legs, 2 arms"), "{text}");
    let (_, joints) = run(&s, "rig").unwrap();
    for n in [
        "HumanoidRootPart",
        "LowerTorso",
        "UpperTorso",
        "Head",
        "LeftUpperArm",
        "RightLowerArm",
        "LeftHand",
        "RightUpperLeg",
        "LeftLowerLeg",
        "RightFoot",
    ] {
        assert!(joints.contains(n), "{n} in {joints}");
    }
    assert!(text.contains("16 joints"), "{text}");
    // From the T pose to arms beside the body.
    let wide = |d: &[joltcad::Draw]| {
        d.iter()
            .filter_map(|d| {
                d.mesh
                    .positions
                    .iter()
                    .map(|p| d.matrix.transform_point3((*p).into()).x)
                    .max_by(f32::total_cmp)
            })
            .fold(0f32, f32::max)
    };
    assert!(wide(&s.pose("Hero_Idle", 0.).unwrap()) < 0.5);
}

#[test]
fn joints_can_be_corrected_and_a_second_run_replaces_the_first() {
    let (s, _) = build(&format!("{FOX};autorig *"));
    let (s, _) = run(
        &s,
        "autorig * joint=Head:0,-.4,.88;moves Walk speed=1.5 stride=.8",
    )
    .unwrap();
    // Without a time the whole clip is measured.
    assert!(run(&s, "strain Walk").unwrap().1.contains("strain"));
    let (_, head) = run(&s, "rig Head").unwrap();
    assert!(head.contains("-0.4"), "{head}");
    assert!(run(&s, "autorig * joint=Horn:0,0,1").is_err());
}

#[test]
fn a_body_that_cannot_stand_says_why() {
    let e = run(&Scene::default(), "sphere a .5;autorig a").unwrap_err();
    assert!(e.contains("feet"), "{e}");
    let e = run(&Scene::default(), &format!("{MAN};autorig * quadruped")).unwrap_err();
    assert!(e.contains("four feet"), "{e}");
    let e = run(&Scene::default(), &format!("{MAN};moves Walk")).unwrap_err();
    assert!(e.contains("autorig"), "{e}");
    let e = run(
        &Scene::default(),
        &format!("{MAN};autorig *;moves Moonwalk"),
    )
    .unwrap_err();
    assert!(e.contains("unknown move"), "{e}");
    let e = run(
        &Scene::default(),
        "joint Root - 0 0 0;box a 1 1 1;autorig a",
    )
    .unwrap_err();
    assert!(e.contains("exists already"), "{e}");
}

#[test]
fn a_coat_and_a_mane_move_with_the_skin() {
    let dog = "limb b.body 16 0,.4,.5,.1 0,0,.52,.13,.15 0,-.4,.56,.12,.15;limb b.head 12 0,-.45,.7,.09 0,-.7,.72,.05;limb b.hind 12 .1,.32,.5,.07 .12,.34,.25,.045 .12,.3,.04,.035;limb b.fore 12 .1,-.35,.5,.07 .12,-.33,.25,.045 .12,-.36,.04,.035;mirror b.hind,b.fore x;remesh b.* 5000 name=body blend=.04";
    let (s, text) = build(&format!(
        "{dog};fur body coat length=.05 tris=1500 res=128;hair mane root=0,-.45,.8/0,-.2,.68 fall=1,0,-.5 length=.15 on=body tris=400 res=128;autorig body,coat,mane quadruped;moves Walk"
    ));
    assert!(text.contains("4 legs"), "{text}");
    // Nothing of the coat leaves the body while it walks.
    let mut s = s;
    let rest = low(&s, "Walk", 0.);
    for t in [0.2, 0.5, 0.8] {
        assert!((low(&s, "Walk", t) - rest).abs() < 0.08);
    }
    s = run(&s, "require").unwrap().0;
    assert!(s.selected("coat").is_ok());
}

#[test]
fn a_long_coat_and_a_lost_button_do_not_hide_the_legs() {
    // The coat hangs around both legs, the button lies far beside the body.
    let (s, text) = build(&format!(
        "{MAN};cone coat .3 .2 .75 24 @0,0,.58;sphere button .012 8 6 @1.1,-.1,.9;autorig * human;moves Walk"
    ));
    assert!(
        text.contains("autorig human") && text.contains("2 legs"),
        "{text}"
    );
    let (_, rig) = run(&s, "rig").unwrap();
    assert!(
        rig.contains("UpperLeg_L") && rig.contains("LowerArm_R"),
        "{rig}"
    );
}

/// Vertex and joint names of the weights a moved clip gives: the parts that
/// leave their place at rest.
fn moved(s: &Scene, clip: &str, id: &str) -> f32 {
    let points = |list: Vec<joltcad::Draw>| {
        let d = list.into_iter().next().unwrap();
        let at = |p: &[f32; 3]| d.matrix.transform_point3((*p).into());
        d.mesh.positions.iter().map(at).collect::<Vec<_>>()
    };
    let at = s.draws().iter().position(|d| d.0 == id).unwrap();
    let still = points(vec![s.draws()[at].1.clone()]);
    let posed = points(vec![s.pose(clip, 0.2).unwrap()[at].clone()]);
    assert_eq!(still.len(), posed.len());
    (still.iter().zip(&posed))
        .map(|(a, b)| a.distance(*b))
        .fold(0., f32::max)
}

#[test]
fn a_bound_part_can_still_be_cut_painted_and_shaped() {
    let (s, _) = build(&format!("{FOX};autorig *;moves Walk"));
    let before = moved(&s, "Walk", "l1");
    assert!(before > 0.05, "{before}");
    let (s, _) = run(&s, "decimate l1,body 50%;coat l1 leather res=128").unwrap();
    let after = moved(&s, "Walk", "l1");
    assert!((after - before).abs() < 0.03, "{before} {after}");
    // The leg still hangs on the body and stands on the ground.
    assert!(low(&s, "Walk", 0.1) > -0.03);
    s.export_glb(&[]).unwrap();
}

#[test]
fn a_second_autorig_keeps_what_hung_on_a_joint() {
    let (s, _) = build(&format!(
        "{FOX};box hat .1 .1 .1 @0,-.4,1.2;autorig body,head,ear*,muzzle,l*,tail;bind hat Head;joint Plume Head 0 -.4 1.25;moves Walk"
    ));
    let (s, text) = run(&s, "autorig body,head,ear*,muzzle,l*,tail;moves Walk").unwrap();
    assert!(text.contains("Add again: joints Plume"), "{text}");
    assert!(moved(&s, "Walk", "hat") > 1e-4);
}

#[test]
fn heavy_files_store_their_pictures_as_jpeg() {
    let (s, _) = build("box a 1 1 1;coat a leather res=256");
    let has = |b: &[u8], what: &[u8]| b.windows(what.len()).any(|w| w == what);
    let png = s.export_glb(&[]).unwrap();
    assert!(!has(&png, b"image/jpeg"));
    let light = s.export_glb(&["images=jpeg"]).unwrap();
    assert!(has(&light, b"image/jpeg") && light.len() < png.len());
    assert_eq!(png, s.export_glb(&["images=png"]).unwrap());
    assert!(s.export_glb(&["images=gif"]).is_err());
}

#[test]
fn all_claws_of_a_wide_paw_go_together() {
    let (s, _) =
        build("body bear bear h=1.2 tris=6000 res=256;autorig bear,bear.* quadruped;moves Walk");
    let (_, rig) = run(&s, "rig").unwrap();
    assert!(rig.contains("FrontPaw_L"), "{rig}");
    for (claw, n) in [("f", 5), ("h", 5)] {
        let all: Vec<f32> = (1..=n)
            .map(|i| moved(&s, "Walk", &format!("bear.claw.{claw}{i}")))
            .collect();
        let (lo, hi) = all
            .iter()
            .fold((f32::MAX, 0f32), |a, m| (a.0.min(*m), a.1.max(*m)));
        assert!(lo > 0.01 && hi < 1.5 * lo, "{claw} {all:?}");
    }
}

#[test]
fn a_closed_hand_holds_a_tool() {
    let sword = "mat st 8a8f98 1 .3;cylinder sw.grip .014 .12 @2,0,1.06 :st;sphere sw.pommel .02 12 8 @2,0,.985 :st;box sw.guard .2 .03 .025 .008 2 @2,0,1.13 :st;box sw.blade .045 .008 .75 .002 1 @2,0,1.51 :st";
    let hammer =
        "cylinder ham.h .013 .4 @3,0,.2 :st;box ham.head .14 .04 .05 .004 1 @3.02,0,.41 :st";
    let man = "body p human sex=man skin=off hands=grip";
    let (s, text) = build(&format!(
        "{man};{sword};{hammer};hold p r sw.*;hold p left ham.*;autorig p,p.*,sw.* human;moves Attack;rig"
    ));
    assert!(text.contains("sw.* in the right hand"), "{text}");
    // The figure faces -Y, so its right hand is at -X.
    let middle = |s: &Scene, id: &str| {
        let (lo, hi) = span(&s.selected(id).unwrap()[0].1);
        (lo + hi) / 2.
    };
    let hand = middle(&s, "sw.grip");
    assert!(hand.x < -0.5 && (0.6..1.1).contains(&hand.z), "{hand}");
    let ahead = middle(&s, "sw.blade") - hand;
    assert!(ahead.y < -0.35 && ahead.x.abs() < 0.12, "{ahead}");
    assert!(middle(&s, "ham.h").x > 0.5);
    // The hammer is taken low on its handle, the head is far from the hand.
    assert!(middle(&s, "ham.head").y < -0.2);
    // Both go along with the arms.
    let pose = |id: &str, t: f32| {
        let at = s.selected("*").unwrap().iter().position(|i| i.0 == id);
        let d = &s.pose("Attack", t).unwrap()[at.unwrap()];
        d.matrix.transform_point3(d.mesh.positions[0].into())
    };
    let far = |id: &str| {
        (1..8)
            .map(|i| pose(id, i as f32 * 0.1).distance(pose(id, 0.)))
            .fold(0., f32::max)
    };
    assert!(far("sw.blade") > 0.2 || far("ham.head") > 0.2);
    // A hand stays at a place, the other one at a part of the tool.
    let (s, text) = run(
        &s,
        "moves Idle,Walk;reach r -.14,-.3,1.15 point=0,-.3,1;reach l sw.pommel;reach l .2,-.3,1.3 clip=Idle with=world",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(text.contains("reach: right hand in Idle, Walk"), "{text}");
    let place = |id: &str, clip: &str, t: f32| {
        let i = s.selected("*").unwrap().iter().position(|i| i.0 == id);
        let (lo, hi) = span(&s.pose(clip, t).unwrap()[i.unwrap()]);
        (lo + hi) / 2.
    };
    for t in [0., 0.3, 0.7] {
        let grip = place("sw.grip", "Walk", t);
        assert!(
            grip.distance(glam::vec3(-0.14, -0.3, 1.15)) < 0.09,
            "{grip}"
        );
        let up = place("sw.blade", "Walk", t) - grip;
        assert!(up.z > 0.35, "{up}");
    }
    assert!(run(&s, "reach r sw.grip").unwrap_err().contains("same arm"));
    let e = run(
        &Scene::default(),
        "body p human skin=off;box b .1 .1 .5;hold p r b",
    )
    .unwrap_err();
    assert!(e.contains("hands=grip"), "{e}");
}
fn span(d: &joltcad::Draw) -> (glam::Vec3, glam::Vec3) {
    let at = |p: &[f32; 3]| d.matrix.transform_point3((*p).into());
    let all = d.mesh.positions.iter().map(at);
    let none = (glam::Vec3::MAX, glam::Vec3::MIN);
    all.fold(none, |s, p| (s.0.min(p), s.1.max(p)))
}

#[test]
fn shoulders_are_no_wings_and_a_curled_tail_is_a_tail() {
    let rig = |kind: &str| {
        let code = format!("body a {kind} res=256;autorig a,a.*");
        build(&code).1
    };
    let goat = rig("goat");
    assert!(goat.contains("4 legs") && !goat.contains("wings"), "{goat}");
    let husky = rig("husky");
    assert!(husky.contains("tail joints"), "{husky}");
    let dragon = rig("dragon");
    assert!(dragon.contains("2 wings"), "{dragon}");
}
