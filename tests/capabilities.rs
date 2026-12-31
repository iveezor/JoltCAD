use joltcad::{
    capabilities, help,
    session::{Request, Session},
};
use serde_json::Value;
use std::fs;
fn page(words: &[&str]) -> Value {
    serde_json::from_str(&capabilities(words).unwrap()).unwrap()
}
#[test]
fn all_advertised_groups_work_and_lookup_is_lossless() {
    let index = page(&[]);
    assert_eq!(index["schema"], 1);
    assert_eq!(index["engine"], env!("CARGO_PKG_VERSION"));
    let root = std::env::temp_dir().join(format!(
        "Jolt catalog {} {:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir(&root).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let mut errors = vec![];
    for group in index["groups"].as_array().unwrap() {
        let name = group["id"].as_str().unwrap();
        assert!(seen.insert(name));
        let folder = root.join(name);
        fs::create_dir(&folder).unwrap();
        let mut session = Session::open(&folder.join("project.forge")).unwrap();
        let mut offset = 0;
        loop {
            let p = page(&[name, &offset.to_string()]);
            assert_eq!(p["total"], group["signatures"]);
            if offset == 0 {
                let smoke = p["group_smoke"].as_array().unwrap();
                assert!(!smoke.is_empty());
                for code in smoke {
                    let rev = session.revision().to_owned();
                    if let Err(e) = session.apply(Request {
                        code: code.as_str().unwrap(),
                        revision: Some(&rev),
                        ..Default::default()
                    }) {
                        errors.push(format!("{name} {code} -> {e}"));
                        break;
                    }
                }
            }
            for sig in p["signatures"].as_array().unwrap() {
                offset += 1;
                for word in sig
                    .as_str()
                    .unwrap()
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .split('|')
                {
                    let cmd = page(&[word]);
                    assert_eq!(cmd["available"], true, "{word}");
                    assert!(
                        cmd["signatures"].as_array().unwrap().contains(sig),
                        "{word}"
                    );
                    assert!(help(Some(word)).is_ok(), "{word}");
                }
            }
            if p["next"].is_null() {
                assert_eq!(offset, p["total"]);
                break;
            }
            assert_eq!(offset, p["next"]);
        }
    }
    fs::remove_dir_all(root).unwrap();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
#[test]
fn help_and_schema_follow_current_features_and_do_not_claim_unavailable_tools() {
    let idx = page(&[]);
    for (cmd, built) in [
        ("reference", cfg!(feature = "reference")),
        ("sculptlayer", cfg!(feature = "sculpt")),
    ] {
        assert_eq!(page(&[cmd])["available"], built);
        assert_eq!(help(Some(cmd)).is_ok(), built);
    }
    assert_eq!(idx["compiled"]["gpu"], cfg!(feature = "gpu"));
    assert_eq!(page(&["arbitrary"])["available"], false);
    assert_eq!(page(&["precision"])["available"], false);
    assert!(capabilities(&["geometry", "-1"]).is_err());
    assert!(capabilities(&["geometry", &usize::MAX.to_string()]).is_err());
    let s = joltcad::Scene::default();
    let (change, code, reply) = s.batch("capabilities", std::path::Path::new(".")).unwrap();
    assert!(change.is_none() && code.is_empty());
    assert_eq!(idx, serde_json::from_str::<Value>(&reply).unwrap());
}

#[test]
fn smoke_reversible_diagnostics_and_tangent_repair() {
    let s = joltcad::Scene::default();
    let code = "box part 1 1 1;tangentfix part;tangentcheck part strict;
        repair_stage trialSolid from part;diagnose trialSolid;repair_discard trialSolid;
        joint Root - 0 0 0;clip Test 1;marker Test step .2;unmarker Test step;markers Test;require";
    let (update, _, _) = s.batch(code, std::path::Path::new(".")).unwrap();
    let current = update.unwrap();
    assert!(
        current
            .batch("diagnose trialSolid", std::path::Path::new("."))
            .is_err()
    );
    assert!(
        current
            .batch("unmarker Test step", std::path::Path::new("."))
            .is_err()
    );
}

#[test]
fn sheet_trim_and_annotation_removal_are_replayable() {
    let code = "bodypatch panel 16 12 1mm 0,-1,0 1,-1,0 0,0,0 1,0,0;
        paneltrim panel u1 10mm 15mm;bodyinfo panel;require";
    let s = joltcad::Scene::default();
    let (next, journal, _) = s.batch(code, std::path::Path::new(".")).unwrap();
    let again = s
        .batch(&journal, std::path::Path::new("."))
        .unwrap()
        .0
        .unwrap();
    assert_eq!(next.unwrap().glb(None).unwrap(), again.glb(None).unwrap());
    let code="box guard 2 1 2;camera front 0 -4 0 0 0 0 40 36 96 80;lockview hero front full;
        markview dent hero point 45,40;unmarkview dent;unlockview hero;cameras front;materials;help sweep";
    let (next, _, reply) = s.batch(code, std::path::Path::new(".")).unwrap();
    assert!(reply.contains("sweep"));
    assert!(
        next.unwrap()
            .batch("unlockview hero", std::path::Path::new("."))
            .is_err()
    );
}

#[test]
fn smoke_standalone_outputs_never_mutate_the_model() {
    let root = std::env::temp_dir().join(format!(
        "Jolt delivery smokes {} {:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir(&root).unwrap();
    let path = root.join("scene.forge");
    let source = "sweep handle .06 .03 30 12 0,0,0 0,0,.5 .05,0,.75;
        sphere ball .25 32 16 @.5,0,.5;camera c 0 -3 1 0 0 .4 45 36 96 72";
    let mut s = Session::open(&path).unwrap();
    s.apply(Request {
        code: source,
        ..Default::default()
    })
    .unwrap();
    let before = fs::read(&path).unwrap();
    for (code, artifact) in [
        ("source 0", None),
        ("export Out.glb", Some("Out.glb")),
        ("studio Parts", Some("Parts/Model.glb")),
        ("shots Film 2 96 64 0,35,10,1 1,90,18,1.2", Some("Film")),
        ("frames fx:1 Flip 3 96 96", Some("Flip")),
        ("trace c Lit.png 1 17", Some("Lit.png")),
        ("lod ball Lower 500 240", Some("Lower/Level0.glb")),
    ] {
        let reply = s
            .apply(Request {
                code,
                ..Default::default()
            })
            .unwrap_or_else(|e| panic!("{code}: {e}"));
        assert!(!reply.saved);
        if let Some(name) = artifact {
            let item = root.join(name);
            if item.is_dir() {
                assert!(item.read_dir().unwrap().count() >= 2);
            } else {
                assert!(fs::metadata(&item).unwrap().len() > 16);
            }
        } else {
            assert!(reply.text.contains("sweep handle"));
        }
        assert_eq!(before, fs::read(&path).unwrap());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn help_answers_words_that_are_no_commands() {
    let path = std::env::temp_dir().join(format!("joltcad-topic-{}.forge", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_joltcad"))
        .args([
            "run",
            path.to_str().unwrap(),
            "help hand creature cloth nonsense",
        ])
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&path);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("detail ID hand at="), "{text}");
    assert!(text.contains("for creature: body"), "{text}");
    assert!(
        text.contains("cloth is no command. Mentioned by: sheet"),
        "{text}"
    );
    assert!(text.contains("unknown: nonsense"), "{text}");
}
