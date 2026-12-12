#![cfg_attr(all(windows, feature = "desktop"), windows_subsystem = "windows")]

mod mcp;
mod proof;
use joltcad::{
    delivery, help,
    session::{self, Request, Session},
    view,
};
use std::{env, io::Read, path::Path};

const USAGE: &str = "joltcad                         open the default scene
joltcad update [--check]        download a verified update or check only
joltcad workspace               show the default scene path
joltcad view [SCENE.forge]      follow a file in a viewport (Tab hides controls and activity glow)
joltcad proof SCENE.forge NATIVE.png [--check]     inspect a Studio reference
joltcad mcp [SCENE.forge]       persistent MCP server on stdio (send done or cancel alone to end a task)
joltcad run SCENE.forge CODE    atomic edit/query, use - for stdin
joltcad build NEW.forge SOURCE.jolt   validate a new project, use - for stdin
joltcad shots IN.forge NEW_FOLDER fps width height t,az,el,zoom[,panX,panY] ...
joltcad render IN.forge NEW.png [width height [azimuth elevation [seconds]]]
joltcad export IN.forge NEW.glb [clip|@pack]
joltcad studio IN.forge NEW_FOLDER [limit=20000 [clip|@pack]]
joltcad uvkit IN.forge SELECTOR NEW_FOLDER [size=1024 [padding=4]]
joltcad frames IN.forge CLIP|fx:SECONDS NEW_FOLDER [fps=24 [width height [az el]]]
Camera 0 0 looks from -Y, 90 0 from +X, 0 90 from above. Defaults 32 25 degrees.
joltcad --version
joltcad help [command]
Session only (standalone): trial BATCH, source [offset], workspace, build, export, studio, uvkit, frames, shots, clear, undo.
Use joltcad run SCENE.forge --rev REV [--replace] CODE for guarded edits.";
fn watch(path: &Path) -> Result<(), String> {
    let mut previous = None;
    let mut current = std::path::PathBuf::new();
    view::project_window(path, move |path| {
        let src = session::read(path)?;
        if current == path && previous.as_ref() == Some(&src) {
            return Ok(None);
        }
        let scene = session::compile(path, &src)?;
        current = path.to_owned();
        previous = Some(src);
        Ok(Some(scene))
    })
}
fn main() -> std::process::ExitCode {
    if let Some(code) = joltcad::update::forward() {
        std::process::exit(code)
    }
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("joltcad: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
fn workspace() -> Result<std::path::PathBuf, String> {
    // Finder may start an app in / or a read-only translocated directory.
    // Use the same project outside the installation for both native clients.
    #[cfg(any(windows, target_os = "macos"))]
    {
        let home = env::home_dir().ok_or("home directory unavailable")?;
        Ok(home.join("JoltCAD").join("studio.forge"))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        env::current_dir()
            .map(|dir| dir.join("studio.forge"))
            .map_err(|e| e.to_string())
    }
}

#[cfg(any(windows, target_os = "macos", test))]
fn seed(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => return Ok(()),
        Ok(_) => return Err("default scene must be a regular file".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    std::fs::create_dir_all(path.parent().ok_or("missing project folder")?)
        .map_err(|e| e.to_string())?;
    // No overwrite, even if the editor and the MCP host start simultaneously.
    match session::write_atomic(path, include_bytes!("../examples/racer.forge"), false) {
        Err(_) if path.symlink_metadata().is_ok_and(|m| m.is_file()) => Ok(()),
        result => result,
    }
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    let a: Vec<_> = args.iter().map(String::as_str).collect();
    if matches!(a.as_slice(), ["update"] | ["update", "--check"]) {
        println!("{}", joltcad::update::check(a.len() == 2)?);
        return Ok(());
    }
    if matches!(a.as_slice(), ["workspace"]) {
        println!("{}", workspace()?.display());
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    let a = if matches!(a.as_slice(), [s] if s.starts_with("-psn_")) {
        Vec::new()
    } else {
        a
    };
    let default;
    let path = if matches!(a.as_slice(), [] | ["view" | "mcp"]) {
        default = workspace()?;
        #[cfg(any(windows, target_os = "macos"))]
        seed(&default)?;
        &default
    } else {
        Path::new(a.get(1).copied().unwrap_or("studio.forge"))
    };
    match a.as_slice() {
        ["-V" | "--version"] => {
            println!("joltcad {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [] | ["view"] | ["view", _] => watch(path),
        ["proof", _, image] => proof::run(path, Path::new(image), false),
        ["proof", _, image, "--check"] => proof::run(path, Path::new(image), true),
        ["mcp"] | ["mcp", _] => mcp::serve(Session::open(path)?, path),
        ["run", _, options @ .., code] => {
            let (revision, replace) = match options {
                [] => (None, false),
                ["--rev", rev] => (Some(*rev), false),
                ["--rev", rev, "--replace"] => (Some(*rev), true),
                _ => return Err(USAGE.into()),
            };
            let input;
            let code = if *code == "-" {
                input = std::io::read_to_string(std::io::stdin().take(65537))
                    .map_err(|e| e.to_string())?;
                &input
            } else {
                *code
            };
            let response = Session::open(path)?.apply(Request {
                code,
                revision,
                replace,
                preview: None,
            })?;
            println!("{}", response.text);
            Ok(())
        }
        ["studio", _, folder, opts @ ..] => {
            println!(
                "{}",
                delivery::studio_bundle(Session::open(path)?.scene(), Path::new(folder), opts)?
            );
            Ok(())
        }
        ["uvkit", _, id, folder, opts @ ..] => {
            println!(
                "{}",
                delivery::uvkit(Session::open(path)?.scene(), id, Path::new(folder), opts)?
            );
            Ok(())
        }
        ["build", _, source] => {
            let report = if *source == "-" {
                session::build(path, std::io::stdin().lock())?
            } else {
                session::build_file(path, Path::new(source))?
            };
            println!("{report}");
            Ok(())
        }
        ["shots", _, folder, opts @ ..] => {
            if !path.is_file() {
                return Err("input scene missing".into());
            }
            println!(
                "{}",
                delivery::shots(Session::open(path)?.scene(), Path::new(folder), opts)?
            );
            Ok(())
        }
        ["frames", _, clip, folder, opts @ ..] => {
            println!(
                "{}",
                delivery::frames(Session::open(path)?.scene(), clip, Path::new(folder), opts)?
            );
            Ok(())
        }
        ["export", _, out, opts @ ..] if out.ends_with(".glb") && opts.len() <= 1 => {
            let session = Session::open(path)?;
            session::write_atomic(
                Path::new(out),
                &session.scene().glb(opts.first().copied())?,
                false,
            )
        }
        ["render", _, out, opts @ ..]
            if out.ends_with(".png") && matches!(opts.len(), 0 | 2 | 4 | 5) =>
        {
            if !path.is_file() {
                return Err("input scene missing".into());
            }
            let session = Session::open(path)?;
            let get = |i: usize, default: &str| opts.get(i).copied().unwrap_or(default).to_owned();
            let bytes = view::render_scene(
                session.scene(),
                get(4, "0").parse().map_err(|_| "seconds")?,
                get(0, "1280").parse().map_err(|_| "width")?,
                get(1, "960").parse().map_err(|_| "height")?,
                get(2, "32").parse().map_err(|_| "azimuth")?,
                get(3, "25").parse().map_err(|_| "elevation")?,
            )?;
            session::write_atomic(Path::new(out), &bytes, false)
        }
        ["help", op] => {
            println!("{}", help(Some(op))?);
            Ok(())
        }
        ["help" | "--help" | "-h"] => {
            println!("{USAGE}\n\n{}", help(None)?);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod desktop_tests {
    use super::*;

    #[test]
    fn seed_preserves_work_across_upgrades() {
        let root = env::temp_dir().join(format!("JoltCAD test {}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let p = root.join("JoltCAD").join("studio.forge");
        seed(&p).unwrap();
        assert_eq!(
            std::fs::read(&p).unwrap(),
            include_bytes!("../examples/racer.forge")
        );
        std::fs::write(&p, b"box my_scene 1 2 3").unwrap();
        seed(&p).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"box my_scene 1 2 3");
        assert!(seed(&root).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
