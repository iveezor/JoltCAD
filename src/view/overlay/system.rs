use serde_json::json;
use std::{
    env,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

#[cfg(windows)]
fn powershell(script: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let root = env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut cmd =
        Command::new(PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe"));
    cmd.creation_flags(0x08000000).args([
        "-NoProfile",
        "-NonInteractive",
        "-STA",
        "-Command",
        script,
    ]);
    cmd
}

pub fn choose() -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    let result = powershell(
        r#"Add-Type -AssemblyName System.Windows.Forms
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$d=New-Object Windows.Forms.OpenFileDialog
$d.Filter='JoltCAD (*.forge)|*.forge'
if($d.ShowDialog() -eq 'OK'){ [Console]::Write($d.FileName) }"#,
    )
    .output();
    #[cfg(target_os = "macos")]
    let result = Command::new("/usr/bin/osascript")
        .args([
            "-e",
            r#"POSIX path of (choose file with prompt "Open a JoltCAD .forge scene")"#,
        ])
        .output();
    #[cfg(not(any(windows, target_os = "macos")))]
    let result = Command::new("/usr/bin/zenity")
        .args([
            "--file-selection",
            "--title=Open JoltCAD scene",
            "--file-filter=JoltCAD | *.forge",
        ])
        .output()
        .or_else(|_| {
            Command::new("/usr/bin/kdialog")
                .args(["--getopenfilename", ".", "*.forge"])
                .output()
        });
    let out = result.map_err(|_| {
        if cfg!(target_os = "linux") {
            "Install Zenity or KDialog to open files"
        } else {
            "File picker unavailable"
        }
    })?;
    if !out.status.success() || out.stdout.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(
        String::from_utf8(out.stdout)
            .map_err(|_| "Invalid filename")?
            .trim_end_matches(['\r', '\n']),
    );
    if path.extension().is_none_or(|s| s != "forge") {
        return Err("Select a .forge file".into());
    }
    if !path.is_absolute() || !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("Select a local scene file".into());
    }
    Ok(Some(path))
}

pub fn demo() -> Result<PathBuf, String> {
    let dir = env::home_dir()
        .ok_or("Cannot find home folder")?
        .join("JoltCAD/Demos");
    std::fs::create_dir_all(&dir).map_err(|_| "Cannot create Demos folder")?;
    for n in 1..1000 {
        let path = dir.join(format!("R42-{n}.forge"));
        if path.symlink_metadata().is_ok() {
            continue;
        }
        match crate::session::write_atomic(
            &path,
            include_bytes!("../../../examples/racer.forge"),
            false,
        ) {
            Ok(()) => return Ok(path),
            Err(_) if path.exists() => continue,
            Err(_) => return Err("Cannot save demo".into()),
        }
    }
    Err("Demos folder is full".into())
}
pub fn config(codex: bool) -> String {
    let exe = crate::update::launcher();
    if codex {
        format!(
            "[mcp_servers.joltcad]\ncommand = {}\nargs = [\"mcp\"]\n",
            json!(exe)
        )
    } else {
        serde_json::to_string_pretty(
            &json!({"mcpServers":{"joltcad":{"command":exe,"args":["mcp"]}}}),
        )
        .unwrap()
    }
}

pub fn copy(text: &str) -> bool {
    #[cfg(windows)]
    let mut cmd = powershell(
        "[Console]::InputEncoding = [Text.UTF8Encoding]::new($false); Set-Clipboard -Value ([Console]::In.ReadToEnd())",
    );
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("/usr/bin/pbcopy");
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = if env::var_os("WAYLAND_DISPLAY").is_some()
        && std::path::Path::new("/usr/bin/wl-copy").exists()
    {
        Command::new("/usr/bin/wl-copy")
    } else {
        let mut cmd = Command::new("/usr/bin/xclip");
        cmd.args(["-selection", "clipboard", "-in"]);
        cmd
    };
    let Ok(mut p) = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let wrote = p
        .stdin
        .take()
        .is_some_and(|mut input| input.write_all(text.as_bytes()).is_ok());
    p.wait().is_ok_and(|s| s.success()) && wrote
}

#[cfg(not(windows))]
fn opener() -> Command {
    #[cfg(target_os = "macos")]
    let program = "/usr/bin/open";
    #[cfg(not(target_os = "macos"))]
    let program = "/usr/bin/xdg-open";
    Command::new(program)
}

pub const REPOSITORY: &str = "https://github.com/iveezor/JoltCAD";

pub fn open_repository() -> std::thread::JoinHandle<bool> {
    // Some desktop handlers wait for the browser to exit. Never block the viewport.
    std::thread::spawn(|| {
        #[cfg(windows)]
        let mut cmd = powershell(&format!("Start-Process -ErrorAction Stop '{REPOSITORY}'"));
        #[cfg(not(windows))]
        let mut cmd = opener();
        #[cfg(not(windows))]
        cmd.arg(REPOSITORY);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

pub fn open_folder() -> Result<(), String> {
    let dir = crate::projects::folder()?;
    #[cfg(windows)]
    let mut cmd = Command::new(
        PathBuf::from(env::var_os("SystemRoot").ok_or("Cannot find Explorer")?)
            .join("explorer.exe"),
    );
    #[cfg(not(windows))]
    let mut cmd = opener();
    let mut child = cmd
        .arg(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| format!("Projects · {}", dir.display()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
