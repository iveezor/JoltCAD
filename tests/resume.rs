//! A failed batch must not force the client to resend the commands that
//! already succeeded. Verify the resume token flow end to end, plus the
//! tolerant key=value parsing for documented default arguments that used to
//! read like named options but were positional-only.
use joltcad::session::{Request, Session};
use std::fs;

struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "joltcad resume {name} {:?}",
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir.join("scene.forge"))
    }
    fn open(&self) -> Session {
        Session::open(&self.0).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
    }
}
fn mcp(s: &mut Session, code: &str) -> Result<String, String> {
    s.apply_mcp(
        Request {
            code,
            revision: None,
            replace: false,
            preview: None,
        },
        0.,
        true,
        None,
    )
    .map(|r| r.text)
}

#[test]
fn resume_replays_only_the_working_prefix() {
    let scratch = Scratch::new("basic");
    let mut s = scratch.open();
    let err = mcp(
        &mut s,
        "start box a 1 1 1;box b 1 1 1;fillet a .1 bogus=1;box c 1 1 1",
    )
    .unwrap_err();
    assert!(err.contains("unknown option 'bogus'"), "{err}");
    let token = err
        .lines()
        .find_map(|l| l.strip_prefix("resume="))
        .and_then(|l| l.split_whitespace().next())
        .expect("resume token present");
    // Nothing was saved from the failed batch.
    assert_eq!(s.revision(), Session::open(&scratch.0).unwrap().revision());

    let ok = mcp(&mut s, &format!("resume {token} fillet a .1;box c 1 1 1")).unwrap();
    assert!(ok.contains("3 objects"), "{ok}");
    let list = mcp(&mut s, "list").unwrap();
    assert!(list.contains('a') && list.contains('b') && list.contains('c'));
}

#[test]
fn resume_rejects_a_stale_or_unknown_token() {
    let scratch = Scratch::new("stale");
    let mut s = scratch.open();
    let err = mcp(&mut s, "resume deadbeefcafebabe box a 1 1 1").unwrap_err();
    assert!(err.contains("missing") || err.contains("changed"), "{err}");
    mcp(&mut s, "start box a 1 1 1").unwrap();
    let err = mcp(&mut s, "box b 1 1 1;fillet a .1 bogus=1").unwrap_err();
    let token = err
        .lines()
        .find_map(|l| l.strip_prefix("resume="))
        .and_then(|l| l.split_whitespace().next())
        .unwrap()
        .to_owned();
    // An unrelated successful edit moves the revision and invalidates the token.
    mcp(&mut s, "move a 1 0 0").unwrap();
    let err = mcp(&mut s, &format!("resume {token} fillet a .1")).unwrap_err();
    assert!(err.contains("changed") || err.contains("missing"), "{err}");
}

#[test]
fn documented_defaults_accept_key_value_or_positional() {
    let scratch = Scratch::new("kwargs");
    let mut s = scratch.open();
    mcp(
        &mut s,
        "start mat paint E8461E metal=.25 rough=.32;box a 1 1 1 :paint",
    )
    .unwrap();
    mcp(&mut s, "mat paint2 3366FF .1 .2 oak;box b 1 1 1 :paint2").unwrap();
    // bevel's documented [segments=3] accepts both forms too.
    mcp(&mut s, "bevel a .05 segments=4").unwrap();
    mcp(&mut s, "bevel b .05 5").unwrap();
    // A typo'd key still reports a clear, actionable error instead of
    // silently reinterpreting it as the wrong positional value.
    let err = mcp(&mut s, "mat bad 112233 shininess=.5").unwrap_err();
    assert!(err.contains("unknown option"), "{err}");
}

#[test]
fn fillet_accepts_its_own_documented_segments_option() {
    // help fillet has always shown [segments=3]; the initial call used to
    // reject that key and accept only the bare positional segment count.
    let scratch = Scratch::new("fillet_segments");
    let mut s = scratch.open();
    mcp(&mut s, "start box a 1 1 1;fillet a .1 segments=5").unwrap();
    let info = mcp(&mut s, "fillet_info a").unwrap();
    assert!(info.contains("segments=5"), "{info}");
}

fn token(err: &str) -> String {
    err.lines()
        .find_map(|l| l.strip_prefix("resume="))
        .and_then(|l| l.split_whitespace().next())
        .expect("resume token present")
        .to_owned()
}

#[test]
fn resume_rejects_a_document_changed_by_another_writer() {
    // The revision has to be compared after the reload, not before it.
    let scratch = Scratch::new("external");
    let mut s = scratch.open();
    mcp(&mut s, "start box a 1 1 1").unwrap();
    let t = token(&mcp(&mut s, "box b 1 1 1;fillet a .1 bogus=1").unwrap_err());
    let mut other = scratch.open();
    mcp(&mut other, "delete a;box a 9 9 9").unwrap();
    let err = mcp(&mut s, &format!("resume {t} fillet a .1")).unwrap_err();
    assert!(err.contains("the document changed"), "{err}");
    let list = mcp(&mut s, "list").unwrap();
    assert!(
        !list.contains("b "),
        "prefix leaked into the new document: {list}"
    );
}

#[test]
fn resume_keeps_the_automatic_require_of_start() {
    let scratch = Scratch::new("require");
    let mut s = scratch.open();
    // Collapsed UVs are legal to author and only the guard objects to them.
    let direct = mcp(&mut s, "start box a 1 1 1;uv a 0 1").unwrap_err();
    assert!(direct.contains("(require)"), "{direct}");
    let t = token(&mcp(&mut s, "start box a 1 1 1;fillet a .1 bogus=1").unwrap_err());
    let err = mcp(&mut s, &format!("resume {t} uv a 0 1")).unwrap_err();
    assert!(err.contains("(require)"), "{err}");
    // The guard's own failure can be resumed too, and still ends in require.
    let ok = mcp(
        &mut s,
        &format!("resume {} delete a;box b 1 1 1", token(&err)),
    )
    .unwrap();
    assert!(ok.contains("1 objects"), "{ok}");
}

#[test]
fn resume_needs_new_commands_and_stays_a_session_command() {
    let scratch = Scratch::new("shape");
    let mut s = scratch.open();
    let t = token(&mcp(&mut s, "start box a 1 1 1;fillet a .1 bogus=1").unwrap_err());
    for empty in [format!("resume {t}"), format!("resume {t} ; // nothing")] {
        let err = mcp(&mut s, &empty).unwrap_err();
        assert!(err.contains("needs the fixed command"), "{err}");
    }
    assert!(mcp(&mut s, &format!("trial resume {t} box b 1 1 1")).is_err());
    // A failed attempt above must not consume the token.
    mcp(&mut s, &format!("resume {t}\nbox b 1 1 1")).unwrap();
    assert!(mcp(&mut s, &format!("resume {t} box c 1 1 1")).is_err());
    assert!(
        joltcad::help(Some("resume"))
            .unwrap()
            .contains("resume token")
    );
}

#[test]
fn corrections_replace_single_commands_by_number() {
    let scratch = Scratch::new("numbered");
    let mut s = scratch.open();
    let err = mcp(
        &mut s,
        "start box a 1 1 1;box b 1 1;fillet a .1 bogus=1;mirror a a x;box c 1 1 1;move c 0 0 2;box d 1 1",
    )
    .unwrap_err();
    // Every independent mistake at once, each with its number.
    for line in [
        "command 2 (box b",
        "command 3 (fillet a",
        "command 7 (box d",
    ] {
        assert!(err.contains(line), "{line}: {err}");
    }
    assert!(
        !err.contains("command 5") && !err.contains("command 6"),
        "{err}"
    );
    assert!(err.contains("#2"), "{err}");
    let t = token(&err);
    let bad = mcp(&mut s, &format!("resume {t} #9 box z 1 1 1")).unwrap_err();
    assert!(bad.contains("#9"), "{bad}");
    let ok = mcp(
        &mut s,
        &format!("resume {t} #2 box b 1 1 1;box e 1 1 1;#3 fillet a .1;#4;#7 box d 1 1 1"),
    )
    .unwrap();
    assert!(ok.contains("5 objects"), "{ok}");
    // The same token does not work twice.
    assert!(mcp(&mut s, &format!("resume {t} #2 box q 1 1 1")).is_err());
}

#[test]
fn corrections_may_need_another_round() {
    let scratch = Scratch::new("rounds");
    let mut s = scratch.open();
    let first = token(&mcp(&mut s, "start box a 1 1;box b 1 1 1").unwrap_err());
    let err = mcp(&mut s, &format!("resume {first} #1 box a 1")).unwrap_err();
    let second = token(&err);
    assert_ne!(first, second);
    let ok = mcp(&mut s, &format!("resume {second} #1 box a 1 1 1")).unwrap();
    assert!(ok.contains("2 objects"), "{ok}");
    // More at the end, without counting.
    let third = token(&mcp(&mut s, "box f 1 1;box g 1 1 1").unwrap_err());
    let fix = format!("resume {third} #1 box f 1 1 1;#+ box h 1 1 1;#+ box i 1 1 1");
    let ok = mcp(&mut s, &fix).unwrap();
    assert!(ok.contains("6 objects"), "{ok}");
    // One wrong command alone is as short as its correction.
    let err = mcp(&mut s, "box c 1").unwrap_err();
    assert!(!err.contains("resume="), "{err}");
}

#[test]
fn a_failed_trial_stays_a_trial() {
    let scratch = Scratch::new("trial");
    let mut s = scratch.open();
    mcp(&mut s, "start box a 1 1 1").unwrap();
    let rev = s.revision().to_owned();
    let t = token(&mcp(&mut s, "trial box b 1 1 1;box c 1").unwrap_err());
    let ok = mcp(&mut s, &format!("resume {t} #2 box c 1 1 1")).unwrap();
    assert!(ok.contains("trial (unsaved) 3 objects"), "{ok}");
    // The word counts wherever it stands.
    let ok = mcp(&mut s, "box b 1 1 1;trial box c 1 1 1").unwrap();
    assert!(ok.contains("trial (unsaved) 3 objects"), "{ok}");
    assert_eq!(s.revision(), rev);
}

/// Skipped words are named, but the end of a task is never skipped.
#[test]
fn done_in_the_middle_is_an_error() {
    let scratch = Scratch::new("done-middle");
    let mut s = scratch.open();
    mcp(&mut s, "start box a 1 1 1").unwrap();
    for code in ["done;stats", "cancel;box b 1 1 1", "gameasset"] {
        let e = mcp(&mut s, code).unwrap_err();
        assert!(!e.contains("skipped"), "{e}");
    }
}

#[test]
fn clear_mistakes_are_mended_and_named() {
    let scratch = Scratch::new("mended");
    let mut s = scratch.open();
    let mut run = |code: &str, note: &str| {
        let ok = mcp(&mut s, code).unwrap_or_else(|e| panic!("{code}: {e}"));
        assert!(ok.contains(note), "{code}: {ok}");
        let check = mcp(&mut s, "require").unwrap();
        assert!(check.contains("flagged=0"), "{check}");
    };
    run(
        "start box a 1 1 1;cage a;fillet a .05;box cut .4 .4 2;boolean a difference cut",
        "cage_release a before boolean",
    );
    run("box b 1 1 1 @3,0,0;fillet b .05;shade b 40", "cage_apply b");
    run(
        "joint root - 0 0 0;bind a root;clip turn 1;track turn root_body 0,0,0,0 1,0,0,90",
        "root_body",
    );
    run(
        "loft tower 2:-1,-1:1,-1:1,1:-1,1 0:-2,-2:2,-2:2,2:-2,2 @8,0,0",
        "sorted the rings",
    );
    run("box c 1 1 1 @12,0,0;fillet c .6", "edges would overlap");
    run("mat steel 8899AA .9 .3;finish steel brush=.6", "anisotropy");
    run("paint c oak", "dress c oak instead of paint");
    run("extrude e8 .2 20,0 21,1 21,0 20,1", "e8 crossed itself");
    run(
        "loft e9 0:24,0:25,1:25,0:24,1 1:24,0:25,0:25,1:24,1",
        "e9 crossed itself",
    );
    run("tube e10 .05 0,4,0 0,4,1 1,4,1", "10 sides");
    run("coat c linen res=64", "coat cloth instead of linen");
    run(
        "dress b mahogany-wood",
        "dress oak instead of mahogany-wood",
    );
    run(
        "rock e11 boulder height=.5 res=64 @4,4,0",
        "rock calls height= size=",
    );
    run(
        "tree e12 bush size=1 tris=300 sparkle=2 @8,4,0",
        "tree has no sparkle=",
    );
    run("paint b glass if 0 else steel", "steel in paint");
    run(
        "tube e15 .01 5 20,4,1 20,5,1 if 0 else 1",
        "skipped tube e15, if 0",
    );
    run("project continue;box e13 1 1 1 @12,4,0", "");
    run(
        "gameasset;box e14 1 1 1 @16,4,0",
        "gameasset is no command, skipped",
    );
    // A question without an answer does not undo the edits.
    run(
        "box e 1 1 1 @16,0,0;bounds nothing",
        "unknown object nothing",
    );
    let list = mcp(&mut s, "list").unwrap();
    assert!(list.contains('e'), "{list}");
    // The saved file holds the commands that ran, so it opens the same way.
    let source = fs::read_to_string(&scratch.0).unwrap();
    assert!(
        source.contains("cage_release a;boolean a difference cut"),
        "{source}"
    );
    assert_eq!(scratch.open().revision(), s.revision());
}

#[test]
fn shapes_accept_what_describes_a_solid() {
    let scratch = Scratch::new("shapes");
    let mut s = scratch.open();
    let ok = mcp(
        &mut s,
        "start lathe cup 32 0,0 .05,0 .05,.1 .045,.1 .045,.005 0,.005;\
         lathe ring 32 .1,0 .1,.03 .08,.03 .08,0;\
         lathe down 16 0,1 .5,1 .5,0 0,0;\
         extrude wedge .1 0,0 1,0 2,0 2,1;\
         mesh tetra 0,0,0 1,0,0 0,1,0 0,0,1 / 0,2,1 0,1,3 1,2,3 0,3,2;\
         loft body 0:-1,0:0,0:1,0:1,1:0,1:-1,1 1:-1,0:0,-.1:1,0:1,1:0,1.2:-1,1 2:-1,0:0,.1:1,0:1,1:0,.9:-1,1;\
         box plate 1 1 1;cage plate triangles;mat glass FFFFFF;slot plate 0-99 glass;finish glass alpha=.3;\
         lighting studio clock=15;\
         box nail .1 .1 .1;pattern nail n line 3 1 0 0;pattern n.* m line 2 0 1 0",
    )
    .unwrap();
    assert!(!ok.contains("mended"), "{ok}");
    let volume = |s: &mut Session, id: &str| mcp(s, &format!("inspect {id}")).unwrap();
    for id in ["cup", "ring", "down", "tetra", "body"] {
        let info = volume(&mut s, id);
        assert!(!info.contains("unknown"), "{info}");
    }
    let err = mcp(&mut s, "lathe knot 16 0,0 1,0 .2,1 1,1 .5,-.5;box z 1 1 1").unwrap_err();
    assert!(err.contains("crosses itself"), "{err}");
    let err = mcp(
        &mut s,
        "loft turned 0:-1,-1:1,-1:1,1:-1,1 1:1,1:-1,1:-1,-1:1,-1",
    )
    .unwrap_err();
    assert!(err.contains("twists"), "{err}");
}

#[test]
fn a_drawing_stays_whole_in_front_of_a_file() {
    use joltcad::session::steps;
    let list = steps(
        "box a 1 .1 1;print a <svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\"><rect style=\"fill:#f00;stroke:#000\" width=\"9\" height=\"9\"/></svg>;photo auto a.png;done",
    );
    assert_eq!(list.len(), 3, "{list:?}");
    assert!(
        list[0].ends_with("</svg>") && list[0].lines().count() == 2,
        "{list:?}"
    );
}

#[test]
fn steps_split_edits_from_files() {
    use joltcad::session::steps;
    assert_eq!(
        steps("start box a 1 1 1;box b 1 1 1; photo auto a.png ;studio Parts;done"),
        [
            "start box a 1 1 1;\nbox b 1 1 1",
            "photo auto a.png",
            "studio Parts",
            "done"
        ]
    );
    for whole in [
        "box a 1 1 1",
        "photo auto a.png",
        "done;stats",
        "trial box a 1 1 1;done",
    ] {
        assert_eq!(steps(whole), [whole]);
    }
}

#[test]
fn whole_groups_take_shading_and_rounding() {
    let scratch = Scratch::new("groups");
    let mut s = scratch.open();
    mcp(
        &mut s,
        "start box a.one 1 1 1;box a.two .2 .2 .2;link a.one a.copy @3,0,0;cylinder b 1 1 8;
         shade * 0;box c.one 1 1 1;box c.two 2 1 1;bevel c.* .02 1",
    )
    .unwrap();
    // Each part keeps its own safe radius.
    let ok = mcp(&mut s, "fillet a.* .2").unwrap();
    assert!(ok.contains("mended: fillet a.two"), "{ok}");
    assert!(!ok.contains("a.one") && !ok.contains("a.copy"), "{ok}");
    assert!(mcp(&mut s, "shade none* 0").is_err());
}

#[test]
fn errors_name_the_earlier_commands_of_a_part() {
    let scratch = Scratch::new("earlier");
    let mut s = scratch.open();
    let err = mcp(
        &mut s,
        "start box body 1 1 1;box other 1 1 1;cylinder tool .2 3;at tool 0 0 .5;boolean body differ tool",
    )
    .unwrap_err();
    assert!(
        err.contains("earlier: #1 box body 1 1 1;#3 cylinder tool .2 3;#4 at tool 0 0 .5\n"),
        "{err}"
    );
}

#[test]
fn lists_of_parts_and_repeated_exports_just_work() {
    let scratch = Scratch::new("lists");
    let mut s = scratch.open();
    mcp(
        &mut s,
        "start box a.top 1 1 1;box a.leg 1 1 1 @2,0,0;box b.top 1 1 1 @4,0,0;link a.top d;at d 8 0 0",
    )
    .unwrap();
    let text = mcp(&mut s, "bevel a.*,b.top .05 3;inspect *.top").unwrap();
    assert!(text.contains("a.top") && text.contains("b.top"), "{text}");
    assert!(!text.contains("a.leg"), "{text}");
    // A copy keeps its shape when its source goes.
    let text = mcp(&mut s, "delete a.top,a.leg").unwrap();
    assert!(text.contains("unlinked d"), "{text}");
    assert!(mcp(&mut s, "list").unwrap().contains("b.top d"));
    // Its own export may be written again, a file of someone else may not.
    mcp(&mut s, "export out.glb").unwrap();
    mcp(&mut s, "delete d").unwrap();
    mcp(&mut s, "export out.glb").unwrap();
    let file = scratch.0.with_file_name("out.glb");
    fs::write(&file, "mine").unwrap();
    assert!(mcp(&mut s, "export out.glb").is_err());
    assert_eq!(fs::read(&file).unwrap(), b"mine");
}

#[test]
fn two_failed_batches_can_both_be_resumed() {
    let scratch = Scratch::new("two");
    let mut s = scratch.open();
    mcp(&mut s, "start box z 1 1 1").unwrap();
    let token = |e: String| {
        let line = e.lines().find_map(|l| l.strip_prefix("resume=")).unwrap();
        line.split_whitespace().next().unwrap().to_owned()
    };
    let one = token(mcp(&mut s, "trial box a 1 1 1 @3,0,0;frob it").unwrap_err());
    let two = token(mcp(&mut s, "trial box b 1 1 1 @3,0,0;frob it").unwrap_err());
    // One past the end adds a command.
    let ok = mcp(&mut s, &format!("resume {one} #2 stats;#3 list")).unwrap();
    assert!(ok.contains("a z"), "{ok}");
    let ok = mcp(&mut s, &format!("resume {two} #2 list")).unwrap();
    assert!(ok.contains("b z"), "{ok}");
}

#[test]
fn slips_with_one_meaning_are_put_right() {
    let cases = [
        (
            "style lowpoly;terrain t dunes size=9 res=128;facets t;bounds t",
            "no facets for t",
            "4.5",
        ),
        (
            "sphere a .1;link a b;link a c;link a d;delete a",
            "unlinked 3 parts, b to d, they keep their shape",
            "3 objects",
        ),
        (
            "box a .1 .1 .1;pattern a b line 90 .2 0 0;delete a",
            "unlinked 89 parts, b.1 to b.9, they keep their shape",
            "89 objects",
        ),
        (
            "style semi;box a .1 .1 .1;pattern a b line 3 .2 0 0;shader b.* color=mix(#5d472c,#bda177,fbm(p*30))",
            "3 parts on",
            "3 objects",
        ),
        (
            "style lowpoly;terrain t dunes size=9 res=64;box a .5 .5 .5 @0,0,9;scatter a b on=t count=4 gap=30 slope=1 at=0,0,0 radius=1",
            "nothing fit before",
            "scatter b: 1",
        ),
        ("box a 1 1 1;decimate a 6", "decimate stops at 12", " tris"),
        (
            "cylinder a .1 .2 24 .004 @1,0,0;bounds a",
            "fillet rounds the rim of a",
            "[1.1, 0.1, 0.1]",
        ),
        (
            "box b .15 .008 .09 .006 2;bounds b",
            "box b radius 0.0036",
            "0.075, 0.004, 0.045",
        ),
        (
            "lathe c 16 0,0 .05,0 .05,.03 0,.0388 0,.0372",
            "from axis to axis",
            "1 objects",
        ),
        (
            "lathe d 16 .05,0 .05,.03 0,.03 0,0",
            "from axis to axis",
            "1 objects",
        ),
        ("loft smooth e 0:0,0:1,0:1,1 1:0,0:1,0:1,1", "", "1 objects"),
        (
            "box f 1 1 1;at f* 1,2,3;bounds f",
            "at takes x y z",
            "[1.5, 2.5, 3.5]",
        ),
        (
            "box g 1 1 1;unlink g",
            "already has its own mesh",
            "1 objects",
        ),
        // A second mirror along another axis finds free names.
        (
            "box p 1 1 1 @2,3,0;mirror p x;mirror p,p.m y;list",
            "NAME.y where NAME.m was taken",
            "p p.m p.m.m p.y",
        ),
        // Pairs that exist stay two.
        (
            "box p 1 1 1 @2,3,0;mirror p x;box q 1 1 1 @2,0,3;mirror * x;list",
            "NAME.x",
            "p p.m q q.m",
        ),
        (
            "box p 1 1 1 @2,0,0;array p 3 0 0 2;array p,p.1 2 0 0 5;list",
            "p.a1",
            "p p.1 p.1.1 p.2 p.a1",
        ),
        (
            "box a .1 .1 .1;box b .1 .1 .1 @.3,0,0;print a,b res=128 <svg viewBox='0 0 10 10'><circle cx='5' cy='5' r='1' fill='#f00'/></svg>",
            "each got the whole drawing",
            "2 objects",
        ),
    ];
    for (i, (code, note, sign)) in cases.into_iter().enumerate() {
        let scratch = Scratch::new(&format!("slip{i}"));
        let mut s = scratch.open();
        let ok = mcp(&mut s, &format!("start {code}")).unwrap_or_else(|e| panic!("{code}: {e}"));
        assert!(ok.contains(note) && ok.contains(sign), "{code}: {ok}");
        assert_eq!(scratch.open().revision(), s.revision(), "{code}");
    }
    let scratch = Scratch::new("slip rate");
    let mut s = scratch.open();
    let rig = "start joint r - 0 0 0;joint a r 0 0 1;clip T 1;track T a 0,0,0,0 1,9,0,0;";
    let ok = mcp(&mut s, &format!("{rig}curvekey T a 0 1 ease fps=8")).unwrap();
    assert!(ok.contains("plain number"), "{ok}");
    // What stays wrong says how the command is written.
    let err = mcp(&mut s, "curvekey T a").unwrap_err();
    assert!(err.contains("curvekey clip joint start end"), "{err}");
    let err = mcp(&mut s, "box k 1 1 1;shader k n=fbm(p) color=vec3(n.z)").unwrap_err();
    assert!(err.contains("normal"), "{err}");
}

#[test]
fn an_export_answers_for_the_written_file() {
    let scratch = Scratch::new("export");
    let mut s = scratch.open();
    mcp(
        &mut s,
        "start box a 1 1 1;box b 1 1 1 @2,0,0;dress a oak;joint r - 0 0 0;joint k r 0 0 1;bind b k;clip Nod 2 loop;swing Nod k 9,0,0",
    )
    .unwrap();
    let ok = mcp(&mut s, "export out.glb").unwrap();
    assert!(
        ok.contains("read back: 2 parts, 24 tris, 2 materials, 3 pictures")
            && ok.contains("clip Nod 2 s"),
        "{ok}"
    );
}

#[test]
fn the_word_batch_and_smoothed_ground_pass() {
    let scratch = Scratch::new("ground");
    let mut s = scratch.open();
    let text = mcp(
        &mut s,
        "start batch\nstyle lowpoly\nterrain land dunes size=6 height=.4 detail=20 edge=round base=.4\nshade land 0",
    )
    .unwrap();
    assert!(text.contains("flagged=0"), "{text}");
}

#[test]
fn a_resumed_batch_ends_like_one_without_mistakes() {
    let head = "box wall 2 .3 2 @0,0,1;box post .3 .3 2.4 @1.4,0,1.2;copy post post2 @-1.4,0,1.2";
    let paint = "coat wall keep wear=.4 grime=.3 res=1024;shader post* color=mix(#7a5030,#caa070,fbm(p*4)) res=1024";
    let tail = "box step 3 .8 .2 @0,-.6,.1;coat step keep dust=.5 res=256";
    let straight = Scratch::new("straight");
    let mut s = straight.open();
    mcp(&mut s, &format!("start {head};{paint};{tail}")).unwrap();

    // The mistake comes after the slow part, then once more behind it.
    let mended = Scratch::new("mended");
    let mut s = mended.open();
    let err = mcp(
        &mut s,
        &format!("start {head};{paint};box step 3 .8;coat step keep dust=.5 res=256"),
    )
    .unwrap_err();
    let fix = format!(
        "resume {} #6 box step 3 .8 .2 @0,-.6,.1;#7 coat step keep dust=lots",
        token(&err)
    );
    let err = mcp(&mut s, &fix).unwrap_err();
    assert!(
        err.contains("command 7 ") && !err.contains("command 6 "),
        "{err}"
    );
    let fix = format!("resume {} #7 coat step keep dust=.5 res=256", token(&err));
    mcp(&mut s, &fix).unwrap();
    let text = |s: &Scratch| fs::read_to_string(&s.0).unwrap();
    assert_eq!(text(&straight), text(&mended));

    // A correction before the slow part starts from there.
    let early = Scratch::new("early");
    let mut s = early.open();
    let err = mcp(
        &mut s,
        &format!(
            "start {};{paint};{tail};nonsense here",
            head.replace("2.4", "3")
        ),
    )
    .unwrap_err();
    let fix = format!("resume {} #2 box post .3 .3 2.4 @1.4,0,1.2;#8", token(&err));
    mcp(&mut s, &fix).unwrap();
    assert_eq!(text(&straight), text(&early));
    // What is in memory is what a fresh start makes of the document.
    mcp(&mut s, "export kept.glb").unwrap();
    mcp(&mut early.open(), "export fresh.glb").unwrap();
    let file = |name| fs::read(early.0.with_file_name(name)).unwrap();
    assert!(file("kept.glb") == file("fresh.glb"));
}

#[test]
fn one_sensible_meaning_is_enough() {
    let scratch = Scratch::new("meaning");
    let mut s = scratch.open();
    let text = mcp(
        &mut s,
        "start tube rail .05 8 smooth 0,0,1/1,0,1/2,1,1;box a 1 1 1 @0,3,0;box b 1 1 1 @0,5,0;link a c;at c 0 7 0;dress a b oak;cylinder pipe .3 2 24 @4,0,0;etch pipe rivets ring=z:-.4,.4 width=.05 gap=.2 res=128;delete nosuch b;check pipe;preview;reshape c box 2 1 1;terrain land plain size=12,8 height=.5 detail=40 pond=0,0,6 at=20,0,0",
    )
    .unwrap();
    for told in [
        "nothing is called nosuch",
        "inspect pipe",
        "preview is a field",
        "reshaped a, c and its other copies",
        "fits the land",
    ] {
        assert!(text.contains(told), "{told}: {text}");
    }
    let parts = mcp(&mut s, "list").unwrap();
    assert!(
        parts.contains("rail") && !parts.contains("nosuch"),
        "{parts}"
    );
    // Bends tighter than the tube is thick are pressed flat inside.
    mcp(
        &mut s,
        "tube u .06 12 1,0,2.6 1,0,3 1.06,0,3 1.06,0,2.6;tube ring .1 10 smooth 0,0,3 -.12,0,2.9 -.12,0,2.8 0,0,2.7 .12,0,2.8 .12,0,2.9 0,0,3;check",
    )
    .unwrap();
}

#[test]
fn slips_that_cost_a_turn_are_put_right() {
    let scratch = Scratch::new("turns");
    let mut s = scratch.open();
    let text = mcp(
        &mut s,
        "start box a 1 1 1;box b 1 1 1 @3,0,0;coat nosuch* steel;coat a steel res=128;etch a studs size=.0001 res=2048;delete b,missing;list",
    )
    .unwrap();
    for told in ["nothing there", "the smallest that fits", "missing"] {
        assert!(text.contains(told), "{told}: {text}");
    }
    assert!(!mcp(&mut s, "list").unwrap().contains(" b"));
}

/// A better version of a part of the last batch comes under the same name.
#[test]
fn a_part_can_be_made_anew() {
    let scratch = Scratch::new("anew");
    let mut s = scratch.open();
    mcp(&mut s, "start box a 1 1 1;box b 1 1 1 @3,0,0").unwrap();
    let text = mcp(&mut s, "sphere a .5;sphere b .5 @3,0,0").unwrap();
    assert!(text.contains("made anew a and 1 more"), "{text}");
    // The same name twice in one batch is a mistake.
    let e = mcp(&mut s, "sphere c .5;box c 1 1 1").unwrap_err();
    assert!(e.contains("c exists"), "{e}");
    let e = mcp(&mut s, "sphere a .4;box a 1 1 1").unwrap_err();
    assert!(e.contains("a exists"), "{e}");
}

#[cfg(feature = "sculpt")]
#[test]
fn sculpting_goes_on_after_a_rig() {
    let scratch = Scratch::new("sculpt");
    let mut s = scratch.open();
    let text = mcp(
        &mut s,
        "start sphere skin .5 48 24;sculptlayer fine skin;sculptstroke fine inflate 0,-.5,0 .2 .02;joint root - 0 0 0;joint trunk root 0 0 0;skin skin 2 trunk;sculptstroke fine inflate 0,.5,0 .2 .02;sculptfreeze fine",
    )
    .unwrap();
    assert!(text.contains("new sculpt layer fine on skin"), "{text}");
    let text = mcp(
        &mut s,
        "sculptlayer deep skin;sculptstroke deep grab 0,-.5,0 .06 1 dir=1,0,0",
    )
    .unwrap();
    assert!(text.contains("more would fold the skin"), "{text}");
}
