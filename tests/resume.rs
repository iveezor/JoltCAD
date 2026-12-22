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
