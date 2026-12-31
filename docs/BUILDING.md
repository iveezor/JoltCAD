# Build and verify JoltCAD

[Choose your download](../README.md#desktop-downloads) and get its matching `.sha256` file from the same artifact or [release](https://github.com/iveezor/JoltCAD/releases/latest). Extract into a new folder. Keep the folder together. No Rust or Python installation is needed to use the viewport or MCP server. The command line and MCP work without a display.

## Windows x64

Check the digest in PowerShell before extracting. Stop if the files do not match.

```powershell
$zip = 'JoltCAD-1.4.0-windows-x86_64.zip'
$expected = (Get-Content "$zip.sha256").Split(' ')[0]
if ((Get-FileHash -Algorithm SHA256 $zip).Hash -ne $expected) { throw 'Checksum mismatch' }
Expand-Archive -LiteralPath $zip -DestinationPath JoltCAD-install
Set-Location JoltCAD-install\JoltCAD
.\joltcad-cli.exe --version
.\joltcad-cli.exe workspace
.\JoltCAD.exe
```

Open `JoltCAD.exe` for the viewport. Use `joltcad-cli.exe` in PowerShell and MCP settings. New files go to `%USERPROFILE%\JoltCAD\Projects`. The portable ZIP is unsigned. Windows may show a publisher warning. If local policy blocks it, use a trusted source build or consult the administrator.

## Mac

Choose **Apple silicon** for an Apple chip or **Intel** for an Intel processor in About This Mac. Use macOS 13 or newer. In Terminal, change to the download directory. For Intel, replace `arm64` with `x86_64`.

```sh
set -e
archive=JoltCAD-1.4.0-macos-arm64.zip
shasum -a 256 -c "$archive.sha256"
mkdir JoltCAD-install
ditto -x -k "$archive" JoltCAD-install
cd JoltCAD-install/JoltCAD
codesign --verify --deep --strict JoltCAD.app
./joltcad --version
open JoltCAD.app
```

New files go to `~/JoltCAD/Projects`. Keep the `joltcad` launcher next to the app when using MCP. The ad hoc signature checks bundle integrity. It provides no verified developer identity or notarization. macOS may block downloaded apps. Use a trusted source build if the download cannot run under your system policy.

## Use the Linux bundle

Check the glibc requirement in the release notes against `getconf GNU_LIBC_VERSION` on your machine. If the loader reports a missing `GLIBC_…` version, build from source locally. The bundled binary runs without Rust. For the viewer, use a graphical session with X11 or XWayland and the X11 and Xcursor runtime libraries.

Place the archive and its matching `.sha256` file together. From that folder, set `archive` to the downloaded filename and run the following in a shell. Always extract into **a new directory**. Keep your existing project folder and any linked PNGs together when upgrading.

```sh
set -e
archive=JoltCAD-1.4.0-linux-x86_64.tar.gz
sha256sum --check "$archive.sha256"
mkdir JoltCAD-install
tar -xzf "$archive" -C JoltCAD-install
cd JoltCAD-install/JoltCAD
./joltcad run examples/racer.forge 'stats'
./joltcad
```

For the Linux file picker, install Zenity or KDialog. The setup buttons use wl-copy on Wayland or xclip on X11. The release viewer creates a per-user application entry pointing to the launcher and icon. Set `JOLTCAD_NO_DESKTOP=1` to skip desktop registration. The window uses its filename as the title. Desktop shells may group all windows under JoltCAD.

## Automatic updates

Install 0.7.0 or later once. Version 0.6.1 and earlier cannot discover updates. Never extract over existing projects. Keep the installed launcher and any working files in place.

- Official viewers check the public GitHub release channel after startup and every six hours while open. No project, client configuration or image is sent. Network requests go to GitHub and its download service. The application remains usable offline.
- **File → Check for updates** checks immediately. The CLI equivalent is `./joltcad update` or `.\joltcad-cli.exe update`. Append `--check` to verify availability without fetching the archive. Ordinary CLI and MCP commands do not start network checks.
- The updater verifies a signed Ed25519 record, platform, increasing build number, archive hash and installed executable hashes. Source builds have no release build number and skip the updater. A downloaded update is used on the next launch. Restart any open AI server to load it. The launcher remains the same. A Studio plugin already copied elsewhere must be updated separately from a new export.
- Downloads use system curl with HTTPS, then tar on Linux and Windows or ditto on Mac. On Linux the package cache lives in `$XDG_DATA_HOME/JoltCAD/updates` or `~/.local/share/JoltCAD/updates`. On Mac it is in `~/Library/Application Support/JoltCAD/updates`. On Windows it is in `%LOCALAPPDATA%\JoltCAD\updates`. Treat the cache as replaceable. Keep projects outside it.
- Set `JOLTCAD_NO_UPDATE=1` before launching for offline operation with the original installed version. If an update cannot launch, close the app and MCP servers, move the affected numbered cache folder aside and retry. Old cached builds can also be removed after closing those processes.

## Compact installation

From an extracted full desktop bundle, run `python3 scripts/runtime.py . ../JoltCAD-runtime` (on Windows use `python`). Use a new destination with an existing parent. This copies the same desktop app, CLI, artwork directory, Studio plugin, API, notices and optional workers. It leaves the original installation and projects intact. Keep the full bundle for the examples, tests, engine source and build tools. The app and MCP server run without Python. The optional workers need their own Python environments.

## Build from source

Install Rust stable with Cargo via [rustup](https://rustup.rs/). The example build used Rust 1.100.1. Keep the checked-in `Cargo.lock`. On Windows use the MSVC Rust toolchain and Visual Studio Build Tools with Desktop development with C++ and a Windows SDK. Run `cargo build --locked --release` and start `.\target\release\joltcad.exe`. On macOS install Xcode command line tools and use `cargo build --locked --release` followed by `./target/release/joltcad`. On Ubuntu or Debian install the native build tools and X11 headers.

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libx11-dev libxcursor-dev
cargo build --locked --release
./joltcad help game
./joltcad run examples/character.forge 'studio_check;clips'
```

The executable is `target/release/joltcad`. The `./joltcad` launcher builds it on demand when absent. In a Git checkout the launcher also rebuilds if a Rust source file, Studio plugin script, Cargo manifest or lockfile is newer than the executable. Run the build command explicitly after changing compiler settings or editing an extracted bundle. If using a custom Cargo target directory, pass `--target-dir target` when building to use the launcher and test scripts.

### Optional components and memory

A normal release build includes GPU support, the offline reference renderer, sculpt layers and embedded example artwork. Packaged downloads use the `distribution` profile with whole-program optimization. They read the same artwork from the installed assets directory. Keep the bundle intact. For a smaller CPU-only program, run `cargo build --locked --release --no-default-features`. Add back individual features with `--features gpu,reference,sculpt,embedded-art`. Run `joltcad capabilities` before replaying a document in a reduced build. Omitted commands require a compatible build.

Set `JOLTCAD_GPU=off` to force the CPU path, `JOLTCAD_TEXTURE_MIB` to a decoded texture budget from 1 to 256, or `JOLTCAD_HISTORY_MIB` to an estimated checkpoint budget from 0 to 48. Lowering a limit can make a large scene fail to open. It never edits the source to fit. `RAYON_NUM_THREADS` controls the thread pool. [Session behavior](sessions.md) explains timing and cache settings.

Python is optional for normal modeling. The CLI can start [designflow](designflow.md), [precision](precision.md), [interchange](interchange.md) or [evaluation](evaluation.md) from its own installed files. Use `JOLTCAD_PYTHON` to point to an isolated Python 3.11+ interpreter with the dependencies for that worker. Run `joltcad WORKER --help` for its inputs. These explicit local subcommands are unavailable to a scene journal.

### Upgrade from 0.4

Keep the [Studio plugin](plugin.md) and Rust binary on the same version. The binary archive includes JoltCAD.lua. The source build writes it into each Studio delivery. Keep PNGs alongside the .forge source and preserve the full export folder. The optional [direct agent helper](agent-import.md) uses Python and the official MCP client. The core Rust server, CLI and viewport have no Python dependency.

### Upgrade from 0.3

Use the new executable and MCP tool name `joltcad`. Point the MCP client at the same scene as before, then refresh its tool list. See [the 0.3 migration guide](../API.md#migrating-a-03-project).

### Upgrade from 0.2

Replace the old executable and MCP tool name `forge` with `joltcad`. Run `./codex-joltcad` for a local Codex session. Keep the scene extension `.forge`, existing source files and relative texture paths. See [client migration](../API.md#migrating-a-02-project) for the compatibility details.

## Open a viewport or start a local agent

Each normal launch creates a new file under `JoltCAD/Projects` in your home folder. Run `./joltcad workspace` or `.\joltcad-cli.exe workspace` to locate the active file. Launch the local server with `mcp` alone to follow the focused window. Explicit scene arguments pin a server to one path. File → Open demo opens a separate [R42](../examples/racer.forge) copy.

To start a fresh project, use an unused path such as `./joltcad run prop.forge 'box base 2 1 .3 .04;require'`. Point `./joltcad view prop.forge` and `./joltcad mcp prop.forge` at that same file. Commands use the caller's working directory for relative paths. See the [API reference](../API.md) for the wire protocol and [viewport controls](view.md) for navigation.

## Verify

The full Linux checks below use Python 3.11 or later and an isolated environment. Runtime users can skip these development dependencies.

```sh
rustup component add rustfmt clippy
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --no-default-features -- -D warnings
cargo test --locked --release --no-default-features
python3 tests/catalog.py
cargo build --locked --release
cargo test --locked --release
python3 scripts/assemble_api.py --check
python3 tests/launcher.py
python3 tests/packaging.py
python3 -m venv .venv
.venv/bin/pip install 'mcp>=1.20,<2' Pillow
.venv/bin/python -I tests/interchange.py --engine target/release/joltcad --modern
.venv/bin/python tests/mcp_smoke.py
.venv/bin/python tests/operation.py
.venv/bin/python tests/platform_smoke.py target/release/joltcad
.venv/bin/python tests/studio_agent.py
```

To exercise live reload on an isolated X11 display, install `xvfb`, `xauth`, `x11-apps` and `xdotool`. Run `python3 tests/viewport.py`.

The optional measurement script uses `tiktoken`. Install it into the same environment and run `.venv/bin/python scripts/measure.py`. See [the measurement methodology](../PLAN.md), [Blender handoff checks](exchange.md) and [animation checks](rig.md). Use `python3 scripts/assemble_api.py` after changing the API chapters.

## Create a local release

For Windows and Mac, use a native Git checkout and Python 3.12 with `mcp>=1.20,<2` and `Pillow` installed. Stage the intended contents and run `python scripts/desktop.py` from the repository root. It uses the Git index, packages the executable and resources, and tests an extracted copy under a path containing spaces. It starts a native viewer on Windows and on Macs with a Metal device. Results appear in `dist/`. The script performs no upload.

Windows ships a console binary and a windowed binary. Each includes Vulkan and Direct3D 12. The packaging script uses Cargo's size optimization level `z` for the Windows bindings, graphics API and shader compiler crates in the distribution profile. The modeling engine, image processing, numeric libraries and shader programs keep their usual settings. Measure adapter startup and frame times on the intended hardware. A software-only CI runner can verify CPU fallback.

For Linux, use a Linux x86-64 Git checkout with Python 3.11+, Rust, Git and GNU binutils. The archive uses **the Git index** for both the build and the copy of the sources. In a clean checkout this is the checked-out commit. For a local candidate, stage only the changes you intend to release and review `git diff --cached`. The package excludes unstaged changes, untracked modules, working scenes and local build outputs.

```sh
archive=$(python3 scripts/package.py)
python3 tests/packaging.py "$archive"
work=$(mktemp -d)
tar -xzf "$archive" -C "$work"
cd "$work/JoltCAD"
./joltcad studio examples/highpoly.forge delivery
```

For native x86-64 Linux packaging, install Valgrind and the distribution’s libc debug symbols to group code used by common document operations. During the final link, Callgrind profiles a temporary local shape, edit and export. The packaging driver uses the resulting symbol order as an LLD hint. No instrumentation or profiler ships inside the runtime. The default `JOLTCAD_LAYOUT=auto` uses the ordinary linker when Valgrind is absent. Set it to `on` to require a measured layout or `off` to omit the packaging step.

The script checks the assembled API, version and third-party notices. It rejects symlinks and paths pointing into the builder’s home directory or checkout embedded in staged files. It uses a separate build directory in `target/bundle` and prints the highest glibc symbol version required by the executable to stderr. The binary bundle, source archive and SHA-256 files are in `dist/`. Both archives omit the hosted trailer and its download links. The source archive omits the compiled executable, working scene and Git history. The package test verifies that the remaining files match byte for byte. Verify the runtime requirement on the actual artifact, since linking on newer Linux distributions may raise it.

The [CI workflow](../.github/workflows/ci.yml) tests the source checkout and then runs the launchers and Python MCP SDK against an extracted bundle. For pushes to `main` and manual runs on any branch, it saves checked archives and checksums as a seven-day [workflow artifact](https://github.com/actions/upload-artifact). Successful pushes to main in the official repository also run a separate publishing job. Manual runs outside `main` use build zero so the updater stays disabled. On `main` the workflow run number is the monotonic release build. Keep the workflow identity stable. The first build of a version uses its version tag. Later pushes use a build suffix. The job signs a manifest with the repository secret `JOLTCAD_UPDATE_SIGNING_KEY`, checks the signature against `scripts/update-public.pem` and compares the uploaded digests before publishing. Stale builds cannot replace a newer main commit. Pull requests and manual runs do not publish.

## Reproduce the design measurements

The [benchmark guide](../benchmarks/design/README.md) covers alternating fresh launches, resident editing, exact geometry comparisons, wheel paths, worker scaling, adapter transfers and linear-light rendering. For packaged performance use the distribution profile. The ordinary release profile keeps artwork embedded and avoids whole-program optimization of each integration test binary.

## Measure motion on your project

Run `joltcad gpu` to probe a real adapter and `cargo test --release --locked --lib gpu_parity -- --ignored --nocapture` to compare hardware with software on the same geometry. Set `JOLTCAD_GPU=off` and then `JOLTCAD_GPU=on` for separate timing runs. Set `JOLTCAD_BENCH_SCENE` to an animated document containing `play CLIP`, then run `cargo test --release --locked --lib motion_benchmark -- --ignored --nocapture`. Each camera path warms up for four frames and measures 48 frames. Times cover posing, visibility, shading and effects. Window presentation and PNG encoding are excluded. Keep CPU thread count, scene and build profile constant for comparisons.
