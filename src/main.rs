#![cfg_attr(all(windows, feature = "desktop"), windows_subsystem = "windows")]

mod mcp;
mod proof;
use joltcad::{
    delivery, help, projects,
    session::{self, Request, Session},
    view,
};
use std::{
    env,
    io::{Read, Write},
    path::Path,
};

const USAGE: &str = "joltcad                         open a fresh blank project
joltcad designflow|precision|interchange|evaluation --help  optional local Python tools
joltcad gpu                     probe GPU visibility and shadow rendering
joltcad update [--check]        download a verified update or check only
joltcad workspace               show the active project path
joltcad view [SCENE.forge]      follow a file in a viewport (Tab hides controls and activity glow)
joltcad proof SCENE.forge FRAME.png [--camera ID] [--check]    compare a reference
joltcad mcp [SCENE.forge]       persistent MCP server on stdio (send done or cancel alone to end a task)
joltcad run SCENE.forge CODE    atomic edit/query, use - for stdin
joltcad build NEW.forge SOURCE.jolt   validate a new project, use - for stdin
joltcad shots IN.forge NEW_FOLDER fps width height t,az,el,zoom[,panX,panY] ...
joltcad render IN.forge NEW.png CAMERA_ID
joltcad render IN.forge NEW.png [width height [azimuth elevation [seconds]]]
joltcad export IN.forge NEW.glb|NEW.fbx [clip|@pack] [panels=SECONDS|panels=off] [fps=1..240] [images=png|jpeg]
joltcad studio IN.forge NEW_FOLDER [limit=20000 [clip|@pack]]
joltcad uvkit IN.forge SELECTOR NEW_FOLDER [size=1024 [padding=4]]
joltcad frames IN.forge CLIP|fx:SECONDS NEW_FOLDER [fps=24 [width height [az el]]]
Camera 0 0 looks from -Y, 90 0 from +X, 0 90 from above. Defaults 32 25 degrees.
joltcad --version
joltcad help [command]
joltcad capabilities [group|command [offset]]  versioned JSON
Session only (standalone): trial BATCH, source [offset], workspace, build, export, studio, uvkit, frames, shots, trace, reference, lod, motionlod, deliver, texkit, examine, bodysheet, clear, undo, redo.
Use joltcad run SCENE.forge --rev REV [--replace] CODE for guarded edits.";
fn open_existing(path: &Path) -> Result<Session, String> {
    if !path.is_file() {
        return Err("input scene missing".into());
    }
    Session::open(path)
}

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
// A client can finish reading early, e.g. when filtering a long help reply.
fn output(message: impl std::fmt::Display) -> Result<(), String> {
    match writeln!(std::io::stdout().lock(), "{message}") {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        // A disconnected Windows pipe can also return ERROR_NO_DATA.
        #[cfg(windows)]
        Err(e) if e.raw_os_error() == Some(232) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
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
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    let a: Vec<_> = args.iter().map(String::as_str).collect();
    if let [
        name @ ("designflow" | "precision" | "interchange" | "evaluation"),
        args @ ..,
    ] = a.as_slice()
    {
        let script = joltcad::resources::worker(name)?;
        let python = env::var_os("JOLTCAD_PYTHON")
            .unwrap_or_else(|| if cfg!(windows) { "python" } else { "python3" }.into());
        let mut command = std::process::Command::new(python);
        if env::var_os("JOLTCAD_BIN").is_none() {
            command.env("JOLTCAD_BIN", joltcad::update::launcher());
        }
        let status = command
            .args(["-I", "-B"])
            .arg(script)
            .args(args)
            .status()
            .map_err(|e| {
                format!(
                    "could not run {name}. Set JOLTCAD_PYTHON to a Python 3.11+ executable ({e})"
                )
            })?;
        if !status.success() {
            std::process::exit(status.code().unwrap_or(1));
        }
        return Ok(());
    }
    if matches!(a.as_slice(), ["update"] | ["update", "--check"]) {
        return output(joltcad::update::check(a.len() == 2)?);
    }
    if matches!(a.as_slice(), ["workspace"]) {
        return output(projects::current()?.display());
    }
    #[cfg(target_os = "macos")]
    let a = if matches!(a.as_slice(), [s] if s.starts_with("-psn_")) {
        Vec::new()
    } else {
        a
    };
    // Linux launchers before 0.9 expanded no-argument view/mcp to this
    // absolute path before forwarding to an updated binary. Leave that file intact.
    let legacy = cfg!(target_os = "linux")
        && env::var_os("JOLTCAD_BOOTSTRAP").is_some()
        && matches!(a.as_slice(),["view"|"mcp",file] if joltcad::update::launcher().ancestors().nth(3)
           .is_some_and(|base|base.join("studio.forge")==Path::new(file)&&
             std::fs::read_to_string(base.join("joltcad")).is_ok_and(|s|s.contains("Seed only the shared demo"))));
    let default;
    let path = if matches!(a.as_slice(), [] | ["view" | "mcp"]) || legacy {
        default = if a.first() == Some(&"mcp") {
            projects::current()?
        } else {
            projects::fresh()?
        };
        &default
    } else {
        Path::new(a.get(1).copied().unwrap_or(""))
    };
    match a.as_slice() {
        ["gpu"] => output(view::gpu_info()?),
        ["-V" | "--version"] => output(format_args!("joltcad {}", env!("CARGO_PKG_VERSION"))),
        [] | ["view"] | ["view", _] => watch(path),
        ["proof", _, image, options @ ..] => {
            let (options, check) = options
                .strip_suffix(&["--check"])
                .map_or((options, false), |opts| (opts, true));
            let camera = match options {
                [] => None,
                ["--camera", id] => Some(*id),
                _ => return Err(USAGE.into()),
            };
            proof::run(path, Path::new(image), camera, check)
        }
        ["mcp"] | ["mcp", _] => mcp::serve(path, a.len() == 1 || legacy),
        ["run", _, options @ .., code] => {
            let (revision, replace) = match options {
                [] => (None, false),
                ["--rev", rev] => (Some(*rev), false),
                ["--rev", rev, "--replace"] => (Some(*rev), true),
                _ => return Err(USAGE.into()),
            };
            let input;
            let code = if *code == "-" {
                let mut bytes = Vec::new();
                std::io::stdin()
                    .take(65537)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                if bytes.len() > 65536 {
                    return Err("code exceeds 64 KiB".into());
                }
                input = String::from_utf8(bytes).map_err(|e| e.to_string())?;
                &input
            } else {
                *code
            };
            let _gpu = view::prepare_renderer(code);
            let response = Session::open(path)?.apply(Request {
                code,
                revision,
                replace,
                preview: None,
            })?;
            output(response.text)
        }
        ["studio", _, folder, opts @ ..] => output(delivery::studio_bundle(
            open_existing(path)?.scene(),
            Path::new(folder),
            opts,
        )?),
        ["uvkit", _, id, folder, opts @ ..] => output(delivery::uvkit(
            open_existing(path)?.scene(),
            id,
            Path::new(folder),
            opts,
        )?),
        ["build", _, source] => {
            let report = if *source == "-" {
                session::build(path, std::io::stdin().lock())?
            } else {
                session::build_file(path, Path::new(source))?
            };
            output(report)
        }
        ["shots", _, folder, opts @ ..] => output(delivery::shots(
            open_existing(path)?.scene(),
            Path::new(folder),
            opts,
        )?),
        ["frames", _, clip, folder, opts @ ..] => output(delivery::frames(
            open_existing(path)?.scene(),
            clip,
            Path::new(folder),
            opts,
        )?),
        ["export", _, out, opts @ ..] if out.ends_with(".glb") || out.ends_with(".fbx") => {
            let session = open_existing(path)?;
            let bytes = delivery::model(session.scene(), out, opts)?;
            session::write_atomic(Path::new(out), &bytes, false)
        }
        ["render", _, out, camera] if out.ends_with(".png") => {
            let session = open_existing(path)?;
            session::write_atomic(
                Path::new(out),
                &view::render_saved(session.scene(), camera)?,
                false,
            )
        }
        ["render", _, out, opts @ ..]
            if out.ends_with(".png") && matches!(opts.len(), 0 | 2 | 4 | 5) =>
        {
            let session = open_existing(path)?;
            let get = |i: usize, default: &str| opts.get(i).copied().unwrap_or(default).to_owned();
            let scene = session.scene();
            let width = get(0, "1280").parse().map_err(|_| "width")?;
            let height = get(1, "960").parse().map_err(|_| "height")?;
            let bytes = if opts.len() <= 2
                && let Some((eye, target, fov)) = scene.viewpoint()
            {
                view::render_camera(scene, 0., width, height, eye, target, fov)?
            } else {
                view::render_scene(
                    scene,
                    get(4, "0").parse().map_err(|_| "seconds")?,
                    width,
                    height,
                    get(2, "32").parse().map_err(|_| "azimuth")?,
                    get(3, "25").parse().map_err(|_| "elevation")?,
                )?
            };
            session::write_atomic(Path::new(out), &bytes, false)
        }
        ["capabilities", rest @ ..] => output(joltcad::capabilities(rest)?),
        ["help", op] => output(help(Some(op))?),
        ["help" | "--help" | "-h"] => output(format_args!("{USAGE}\n\n{}", help(None)?)),
        _ => Err(USAGE.into()),
    }
}
