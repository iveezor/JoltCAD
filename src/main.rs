mod mcp;
mod proof;
use joltcad::{
    delivery, help,
    session::{self, Request, Session},
    view,
};
use std::{env, io::Read, path::Path};

const USAGE: &str = "joltcad                         open live studio.forge
joltcad view [SCENE.forge]      follow a file in a viewport
joltcad proof SCENE.forge NATIVE.png [--check]     inspect a Studio reference
joltcad mcp [SCENE.forge]       persistent MCP server on stdio
joltcad run SCENE.forge CODE    atomic edit/query, use - for stdin
joltcad render IN.forge NEW.png [width height [azimuth elevation [seconds]]]
joltcad export IN.forge NEW.glb [clip|@pack]
joltcad studio IN.forge NEW_FOLDER [limit=20000 [clip|@pack]]
joltcad uvkit IN.forge SELECTOR NEW_FOLDER [size=1024 [padding=4]]
joltcad frames IN.forge CLIP|fx:SECONDS NEW_FOLDER [fps=24 [width height [az el]]]
Camera 0 0 looks from -Y, 90 0 from +X, 0 90 from above. Defaults 32 25 degrees.
joltcad --version
joltcad help [command]
Session only (standalone): source [offset], export, studio, uvkit, frames, clear, undo.
Use joltcad run SCENE.forge --rev REV [--replace] CODE for guarded edits.";
fn watch(path: &Path) -> Result<(), String> {
    let mut previous = None;
    let mut last_error = None;
    view::live_window(move || {
        let mut load = || {
            let src = session::read(path)?;
            if previous.as_ref() == Some(&src) {
                return Ok(None);
            }
            previous = Some(src);
            session::compile(path, previous.as_ref().unwrap()).map(Some)
        };
        match load() {
            Ok(Some(items)) => {
                last_error = None;
                Some(items)
            }
            Ok(None) => None,
            Err(e) => {
                if last_error.as_ref() != Some(&e) {
                    eprintln!("{e}");
                    last_error = Some(e)
                }
                None
            }
        }
    })
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("joltcad: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    let a: Vec<_> = args.iter().map(String::as_str).collect();
    let path = Path::new(a.get(1).copied().unwrap_or("studio.forge"));
    match a.as_slice() {
        ["-V" | "--version"] => {
            println!("joltcad {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [] | ["view"] | ["view", _] => watch(path),
        ["proof", _, image] => proof::run(path, Path::new(image), false),
        ["proof", _, image, "--check"] => proof::run(path, Path::new(image), true),
        ["mcp"] | ["mcp", _] => mcp::serve(Session::open(path)?),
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
