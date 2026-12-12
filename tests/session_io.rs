//! Regression tests at the public CLI and stdio boundaries.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "joltcad-io-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn scene(&self) -> PathBuf {
        self.0.join("Example scene.forge")
    }
    fn run(&self, args: &[&str]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_joltcad"))
            .arg("run")
            .arg(self.scene())
            .args(args)
            .output()
            .unwrap()
    }
    fn mcp(&self, input: &[u8]) -> Vec<Value> {
        let mut p = Command::new(env!("CARGO_BIN_EXE_joltcad"))
            .arg("mcp")
            .arg(self.scene())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(input).unwrap();
        let result = p.wait_with_output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout)
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn revision(out: std::process::Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .strip_prefix("rev=")
        .unwrap()
        .to_string()
}

#[test]
fn undo_restores_exact_handwritten_source_across_restarts() {
    let d = Scratch::new();
    for first in [
        "box base 1 2 3",
        "box base 1 2 3 // note",
        "box base 1 2 3\r\n",
    ] {
        fs::write(d.scene(), first).unwrap();
        let old = revision(d.run(&["stats"]));
        let rev = revision(d.run(&["move base 1 0 0"]));
        let later = revision(d.run(&["copy base part"]));
        assert_eq!(revision(d.run(&["--rev", &later, "undo"])), rev);
        let restored = revision(d.run(&["--rev", &rev, "undo"]));
        assert_eq!(fs::read_to_string(d.scene()).unwrap(), first);
        assert_eq!(restored, old);
    }
}

#[test]
fn inline_comment_is_not_an_undo_boundary() {
    let d = Scratch::new();
    let first = "box a 1 1 1 // forge:batch\nbox b 2 2 2\n";
    fs::write(d.scene(), first).unwrap();
    let rev = revision(d.run(&["stats"]));
    assert!(!d.run(&["--rev", &rev, "undo"]).status.success());
    assert_eq!(fs::read_to_string(d.scene()).unwrap(), first);
}

#[cfg(unix)]
#[test]
fn edits_respect_scene_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let d = Scratch::new();
    fs::write(d.scene(), "box a 1 1 1\n").unwrap();
    fs::set_permissions(d.scene(), fs::Permissions::from_mode(0o600)).unwrap();
    revision(d.run(&["move a 1 2 3"]));
    assert_eq!(
        fs::metadata(d.scene()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::set_permissions(d.scene(), fs::Permissions::from_mode(0o400)).unwrap();
    let before = fs::read(d.scene()).unwrap();
    assert!(!d.run(&["delete *"]).status.success());
    assert_eq!(fs::read(d.scene()).unwrap(), before);
}
#[test]
fn invalid_mcp_ids_cannot_commit_edits() {
    let d = Scratch::new();
    let mut input = String::new();
    for id in [Value::Null, json!(2.5)] {
        let message = json!({"jsonrpc":"2.0","method":"tools/call","id":id,
             "params":{"name":"joltcad","arguments":{"code":"box unwanted 1 1 1"}}});
        input += &format!("{message}\n");
    }
    let replies = d.mcp(input.as_bytes());
    assert!(!d.scene().exists());
    assert_eq!(replies.len(), 2);
    for msg in replies {
        assert_eq!(msg["error"]["code"], -32600)
    }
}
#[test]
fn oversized_frame_is_drained_and_next_message_is_processed() {
    let d = Scratch::new();
    let mut input = vec![b' '; (1 << 20) + 40];
    input.extend_from_slice(b"{}\n{\"jsonrpc\":\"2.0\",\"id\":\"next\",\"method\":\"ping\"}\n");
    let replies = d.mcp(&input);
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["error"]["code"], -32600);
    assert_eq!(replies[1]["id"], "next");
    assert_eq!(replies[1]["result"], json!({}));
}
