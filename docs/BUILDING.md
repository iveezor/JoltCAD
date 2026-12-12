# Build and verify JoltCAD

Run commands from the repository root. This development build targets Linux x86-64 with GNU libc. The live viewport uses X11 or XWayland. The Rust library, MCP server, offscreen renderer and test suite run without a display.

## Use the Linux bundle

Check the glibc requirement in the release notes against `getconf GNU_LIBC_VERSION` on your machine. If the loader reports a missing `GLIBC_…` version, build from source locally. The bundled binary runs without Rust. For the viewer, use a graphical session with X11 or XWayland and the X11 and Xcursor runtime libraries.

Place the archive and its matching `.sha256` file together. From that folder, set `archive` to the downloaded filename and run the following in a shell. Always extract into **a new directory**, since the bundle includes a fresh `studio.forge`. Keep your existing project folder and any linked PNGs together when upgrading.

```sh
set -e
archive=JoltCAD-0.5.0-linux-x86_64.tar.gz
sha256sum --check "$archive.sha256"
mkdir JoltCAD-install
tar -xzf "$archive" -C JoltCAD-install
cd JoltCAD-install/JoltCAD
./joltcad run studio.forge 'stats'
./joltcad
```

## Build from source

Install Rust stable with Cargo via [rustup](https://rustup.rs/). The example build used Rust 1.100.1. Keep the checked-in `Cargo.lock`. On Ubuntu or Debian install the native build tools and X11 headers.

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libx11-dev libxcursor-dev
cargo build --locked --release
./joltcad help game
./joltcad run examples/character.forge 'studio_check;clips'
```

The executable is `target/release/joltcad`. The `./joltcad` launcher builds it on demand when absent. In a Git checkout the launcher also rebuilds if a Rust source file, Studio plugin script, Cargo manifest or lockfile is newer than the executable. Run the build command explicitly after changing compiler settings or editing an extracted bundle. If using a custom Cargo target directory, pass `--target-dir target` when building to use the launcher and test scripts.

### Upgrade from 0.4

Keep the [Studio plugin](plugin.md) and Rust binary on the same version. The binary archive includes JoltCAD.lua. The source build writes it into each Studio delivery. Keep PNGs alongside the .forge source and preserve the full export folder. The optional [direct agent helper](agent-import.md) uses Python and the official MCP client. The core Rust server, CLI and viewport have no Python dependency.

### Upgrade from 0.3

Use the new executable and MCP tool name `joltcad`. Point the MCP client at the same scene as before, then refresh its tool list. See [the 0.3 migration guide](../API.md#migrating-a-03-project).

### Upgrade from 0.2

Replace the old executable and MCP tool name `forge` with `joltcad`. Run `./codex-joltcad` for a local Codex session. Keep the scene extension `.forge`, existing source files and relative texture paths. See [client migration](../API.md#migrating-a-02-project) for the compatibility details.

## Open a viewport or start a local agent

Run `./joltcad` to start the live viewer. The launcher seeds a missing `studio.forge` beside itself from [the R42 race car](../examples/racer.forge). It leaves existing files intact, including an empty document. From the project root, `./joltcad mcp` uses that same scene. When running `view` or `mcp` from another folder, specify an absolute scene path to share the same document. The launcher keeps build diagnostics on stderr so the MCP transport owns stdout.

To start a fresh project, use an unused path such as `./joltcad run prop.forge 'box base 2 1 .3 .04;require'`. Point `./joltcad view prop.forge` and `./joltcad mcp prop.forge` at that same file. Commands use the caller's working directory for relative paths. See the [API reference](../API.md) for the wire protocol and [viewport controls](view.md) for navigation.

## Verify

The Python checks use Python 3.11 or later and an isolated environment. Runtime users can skip these development dependencies.

```sh
rustup component add rustfmt clippy
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release
cargo test --locked --release
python3 scripts/assemble_api.py --check
python3 tests/launcher.py
python3 tests/packaging.py
python3 -m venv .venv
.venv/bin/pip install 'mcp>=1.20,<2' Pillow
.venv/bin/python tests/mcp_smoke.py
.venv/bin/python tests/studio_agent.py
```

To exercise live reload on an isolated X11 display, install `xvfb`, `xauth`, `x11-apps` and `xdotool`. Run `python3 tests/viewport.py`.

The optional measurement script uses `tiktoken`. Install it into the same environment and run `.venv/bin/python scripts/measure.py`. See [the measurement methodology](../PLAN.md), [Blender handoff checks](exchange.md) and [animation checks](rig.md). Use `python3 scripts/assemble_api.py` after changing the API chapters.

## Create a local release

Use a Linux x86-64 Git checkout with Python 3.11+, Rust, Git and GNU binutils. The archive uses **the Git index** for both the build and the copy of the sources. In a clean checkout this is the checked-out commit. For a local candidate, stage only the changes you intend to release and review `git diff --cached`. The package excludes unstaged changes, untracked modules, working scenes and local build outputs.

```sh
archive=$(python3 scripts/package.py)
python3 tests/packaging.py "$archive"
work=$(mktemp -d)
tar -xzf "$archive" -C "$work"
cd "$work/JoltCAD"
./joltcad studio examples/highpoly.forge delivery
```

The script checks the assembled API, version and third-party notices. It rejects symlinks and paths pointing into the builder’s home directory or checkout embedded in staged files. It uses a separate build directory in `target/bundle` and prints the highest glibc symbol version required by the executable to stderr. The binary bundle, source archive and SHA-256 files are in `dist/`. Both archives omit the hosted trailer and its download links. The source archive omits the compiled executable, working scene and Git history. The package test verifies that the remaining files match byte for byte. Verify the runtime requirement on the actual artifact, since linking on newer Linux distributions may raise it.

The [CI workflow](../.github/workflows/ci.yml) tests the source checkout and then runs the launchers and Python MCP SDK against an extracted bundle. For pushes to `main` and manual runs on `main`, it saves both checked archives and checksums as a seven-day [workflow artifact](https://github.com/actions/upload-artifact). The workflow leaves publishing to the maintainer.
