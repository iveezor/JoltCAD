//! Validate the warm and replay paths with real journals, PNGs and atomic writes.
use joltcad::session::{Request, Session};
use std::{fs, path::PathBuf};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "Jolt history {} {:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir.join("Current file.forge"))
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
fn edit(session: &mut Session, code: &str) -> Result<String, String> {
    let rev = session.revision().to_owned();
    session
        .apply(Request {
            code,
            revision: Some(&rev),
            ..Default::default()
        })
        .map(|r| r.text)
}

#[test]
fn checkpoints_recover_exact_source_and_binary_across_replay() {
    let p = Scratch::new();
    let original = "// existing journal\r\nmat metal 909090 .8 .3;box body 1 2 1 :metal";
    fs::write(&p.0, original).unwrap();
    let mut s = p.open();
    let mut versions = Vec::new();
    for i in 0..28 {
        versions.push((
            fs::read(&p.0).unwrap(),
            s.revision().to_owned(),
            s.scene().glb(None).unwrap(),
        ));
        edit(
            &mut s,
            &format!("mat metal {i:02x}99AB .5 .4;move body .1 0 0"),
        )
        .unwrap();
    }
    for (source, rev, data) in versions.iter().rev() {
        edit(&mut s, "undo").unwrap();
        assert_eq!(&fs::read(&p.0).unwrap(), source);
        assert_eq!(s.revision(), rev);
        assert_eq!(&s.scene().glb(None).unwrap(), data);
        assert_eq!(p.open().scene().glb(None).unwrap(), *data);
    }
    assert_eq!(original, fs::read_to_string(&p.0).unwrap());
    assert!(edit(&mut s, "undo").is_err());
    assert!(
        s.apply(Request {
            code: "redo",
            ..Default::default()
        })
        .err()
        .unwrap()
        .contains("rev=")
    );
    for (source, rev, data) in versions.iter().skip(1).take(8) {
        edit(&mut s, "redo").unwrap();
        assert_eq!(&fs::read(&p.0).unwrap(), source);
        assert_eq!(s.revision(), rev);
        assert_eq!(&s.scene().glb(None).unwrap(), data);
    }
}
#[test]
fn invalid_edits_and_previews_do_not_consume_redo_but_new_branches_do() {
    let p = Scratch::new();
    let mut s = p.open();
    edit(&mut s, "box a 1 1 2").unwrap();
    edit(&mut s, "move a 1 0 0").unwrap();
    let after = fs::read(&p.0).unwrap();
    edit(&mut s, "undo").unwrap();
    assert!(edit(&mut s, "move missing 1 2 3").is_err());
    assert!(edit(&mut s, "trial redo").is_err());
    edit(&mut s, "trial move a 2 0 0").unwrap();
    let rev = s.revision().to_string();
    assert!(
        s.apply(Request {
            code: "redo",
            revision: Some(&rev),
            preview: Some((0, 0, 0., 50.)),
            ..Default::default()
        })
        .is_err()
    );
    edit(&mut s, "redo").unwrap();
    assert_eq!(fs::read(&p.0).unwrap(), after);
    edit(&mut s, "undo").unwrap();
    edit(&mut s, "move a 3 0 0").unwrap();
    assert!(edit(&mut s, "redo").is_err());
    edit(&mut s, "undo").unwrap();
    fs::write(&p.0, "box b 2 2 3").unwrap();
    assert!(edit(&mut s, "redo").is_err());
    assert!(edit(&mut s, "redo").is_err());
    assert_eq!(fs::read_to_string(&p.0).unwrap(), "box b 2 2 3");
}
#[test]
fn draft_accept_checks_only_actual_assets_before_replaying() {
    use joltcad::operation;
    use std::time::Instant;
    let p = Scratch::new();
    let paint = p.0.with_file_name("rough.png");
    let effect = p.0.with_file_name("poster.png");
    let write = |path: &PathBuf, c: u8| {
        let mut encoder = png::Encoder::new(fs::File::create(path).unwrap(), 8, 8);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[c; 192])
            .unwrap();
    };
    write(&paint, 74);
    write(&effect, 85);
    let mut s = p.open();
    edit(
        &mut s,
        "box wall 2 .1 2;pbr @wall rough.png - -;panel poster wall front poster.png",
    )
    .unwrap();
    let call = |s: &mut Session, code: &str| {
        s.apply_mcp(
            Request {
                code,
                ..Default::default()
            },
            0.,
            true,
            None,
        )
    };
    let prepare = |s: &mut Session| {
        let r = call(s, "trial move wall 0 .1 0").unwrap();
        format!(
            "accept {}",
            r.text
                .split_once(" accept ")
                .unwrap()
                .1
                .split_whitespace()
                .next()
                .unwrap()
        )
    };
    let accept = |s: &mut Session, code: &str, changed: bool| {
        let scope = operation::begin(Instant::now(), Default::default(), None, None, None);
        let r = call(s, code);
        let metrics = scope.finish(
            if changed { "error" } else { "ok" },
            &serde_json::Value::Null,
        );
        assert_eq!(
            metrics["phases_us"].get("replay_artwork").is_some(),
            changed
        );
        if changed {
            assert!(r.err().unwrap().contains("artwork changed"));
        } else {
            assert!(r.unwrap().saved);
        }
        assert_eq!(
            s.scene().glb(None).unwrap(),
            p.open().scene().glb(None).unwrap()
        );
    };
    for (i, path) in [&paint, &effect].into_iter().enumerate() {
        let ok = prepare(&mut s);
        accept(&mut s, &ok, false);
        let stale = prepare(&mut s);
        let saved = fs::read(&p.0).unwrap();
        write(path, 210 + i as u8);
        accept(&mut s, &stale, true);
        assert_eq!(saved, fs::read(&p.0).unwrap());
        s = p.open();
    }
    // Comments do not authorize or require touching another file.
    let mut source = fs::read_to_string(&p.0).unwrap();
    source.push_str("// missing.png\n");
    fs::write(&p.0, source).unwrap();
    s = p.open();
    let ok = prepare(&mut s);
    accept(&mut s, &ok, false);
}

#[test]
fn png_change_cannot_restore_stale_artwork() {
    let p = Scratch::new();
    let asset = p.0.with_file_name("art.png");
    let write = |c: u8| {
        let file = fs::File::create(&asset).unwrap();
        let mut png = png::Encoder::new(file, 4, 4);
        png.set_color(png::ColorType::Rgb);
        png.write_header()
            .unwrap()
            .write_image_data(&[c; 48])
            .unwrap();
    };
    write(26);
    let mut s = p.open();
    edit(&mut s, "mat stone FFFFFF 0 .8 art.png;box a 1 2 3 :stone").unwrap();
    let before = s.scene().glb(None).unwrap();
    edit(&mut s, "move a 1 0 0").unwrap();
    write(190);
    edit(&mut s, "undo").unwrap();
    assert_ne!(s.scene().glb(None).unwrap(), before);
    assert_eq!(
        s.scene().glb(None).unwrap(),
        p.open().scene().glb(None).unwrap()
    );
    fs::remove_file(&asset).unwrap();
    assert!(edit(&mut s, "redo").is_err());
    write(130);
    edit(&mut s, "redo").unwrap();
    assert_eq!(
        s.scene().glb(None).unwrap(),
        p.open().scene().glb(None).unwrap()
    );
}

#[test]
fn interrupt_after_sync_never_publishes_a_file_folder_or_partial_scene() {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Instant,
    };
    let p = Scratch::new();
    let mut s = p.open();
    edit(&mut s, "box q 1 1 1;camera Front 0 -4 0 0 0 0 50 36 48 32").unwrap();
    let original = fs::read(&p.0).unwrap();
    let rev = s.revision().to_owned();
    for code in [
        "move q 1 0 0",
        "export cancelled.glb",
        "studio Cancelled",
        "reference Front Pass 2 1",
    ] {
        if code.starts_with("reference") && !cfg!(feature = "reference") {
            continue;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stop_at_publish = stop.clone();
        let scope = joltcad::operation::begin(
            Instant::now(),
            stop.clone(),
            None,
            None,
            Some(Box::new(move |_, phase| {
                if phase == "publish" {
                    stop_at_publish.store(true, Ordering::Relaxed)
                }
            })),
        );
        let message = edit(&mut s, code).unwrap_err();
        assert!(
            stop.load(Ordering::Relaxed) && message.contains("cancelled"),
            "{code}: {message}"
        );
        drop(scope);
        assert_eq!(s.revision(), rev);
        assert_eq!(fs::read(&p.0).unwrap(), original);
        assert_eq!(
            s.scene().glb(None).unwrap(),
            p.open().scene().glb(None).unwrap()
        );
        for child in fs::read_dir(p.0.parent().unwrap()).unwrap() {
            let path = child.unwrap().path();
            assert!(
                path == p.0 || path == p.0.with_extension("forge.lock"),
                "{path:?}"
            );
        }
    }
    edit(&mut s, "move q 1 0 0").unwrap();
    assert_eq!(
        fs::read_to_string(&p.0).unwrap().matches("move q").count(),
        1
    );
}

#[test]
fn diff_pages_are_stable_and_expire_on_edit() {
    let p = Scratch::new();
    let mut s = p.open();
    let code = (0..130)
        .map(|i| format!("box item{i:03} 1 1 1"))
        .collect::<Vec<_>>()
        .join(";");
    edit(&mut s, &code).unwrap();
    let page = |s: &mut Session, cmd: &str| -> serde_json::Value {
        let result = edit(s, cmd).unwrap();
        serde_json::from_str(result.split_once(' ').unwrap().1).unwrap()
    };
    assert_eq!(
        page(&mut s, "changes 128 2")["ids"],
        serde_json::json!(["item128", "item129"])
    );
    let rev = s.revision().to_owned();
    let trial = s
        .apply_mcp(
            Request {
                code: "trial move item* 0 1 0",
                ..Default::default()
            },
            0.,
            true,
            None,
        )
        .unwrap();
    let token = trial
        .text
        .split(" accept ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    let first = page(&mut s, &format!("changes @{token} 0 128"));
    assert_eq!(first["total"], 130);
    assert_eq!(first["next"], 128);
    assert_eq!(first["draft"], true);
    assert_eq!(s.revision(), rev);
    assert!(edit(&mut s, "changes 0 900").is_err());
    edit(&mut s, "delete item001").unwrap();
    assert_eq!(
        page(&mut s, "changes")["ids"],
        serde_json::json!(["item001"])
    );
    assert!(edit(&mut s, &format!("changes @{token}")).is_err());
}

#[test]
fn trial_render_reuse_is_scoped_to_body_camera_and_base() {
    use joltcad::operation;
    use std::time::Instant;
    let p = Scratch::new();
    let mut s = p.open();
    edit(&mut s, "mat copper A87B55;box part 1 .5 .3 :copper").unwrap();
    let preview = |s: &mut Session, code: &str, az: f32, expected: bool| {
        let scope = operation::begin(Instant::now(), Default::default(), None, None, None);
        let rev = s.revision().to_string();
        let response = s
            .apply(Request {
                code,
                revision: Some(&rev),
                preview: Some((128, 96, az, 15.)),
                ..Default::default()
            })
            .unwrap();
        let trace = scope.finish("ok", &serde_json::Value::Null);
        assert_eq!(trace["preview_hit"], expected, "{code}");
        response.png.unwrap()
    };
    let a = "trial mat copper 33AA77";
    let b = "trial mat copper 112244";
    let original = preview(&mut s, "stats", 15., false);
    let first = preview(&mut s, a, 15., false);
    assert_ne!(original, first);
    assert_eq!(first, preview(&mut s, a, 15., true));
    assert_eq!(original, preview(&mut s, "stats", 15., true));
    assert_ne!(first, preview(&mut s, a, 30., false));
    let other = preview(&mut s, b, 30., false);
    edit(&mut s, "mat copper 112244").unwrap();
    assert_eq!(other, preview(&mut s, "stats", 30., true));
    preview(&mut s, b, 30., false);
    edit(&mut s, "reshape part sphere .5").unwrap();
    let changed = preview(&mut s, b, 30., false);
    assert_ne!(changed, other);
    fs::write(&p.0, "mat copper AA8888;box part 1 1 1 :copper").unwrap();
    assert!(edit(&mut s, b).unwrap_err().contains("need current rev="));
    assert_ne!(preview(&mut s, b, 30., false), changed);
}
