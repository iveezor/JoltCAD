# Build and verify JoltCAD

Run commands from the repository root. This development build targets Linux x86-64 with GNU libc. The live viewport uses X11 or XWayland. The Rust library, MCP server, offscreen renderer and test suite run without a display.

## Build from source

Install Rust stable with Cargo via [rustup](https://rustup.rs/). The example build used Rust 1.100.1. Keep the checked-in `Cargo.lock`. On Ubuntu or Debian install the native build tools and X11 headers.

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libx11-dev libxcursor-dev
cargo build --locked --release
./joltcad help game
./joltcad run examples/character.forge 'studio_check;clips'
```

The executable is `target/release/joltcad`. The `./joltcad` launcher builds it on demand when absent. Run the build command again after editing Rust code. If using a custom Cargo target directory, pass `--target-dir target` when building to use the launcher and test scripts.

### Upgrade from 0.3

Use the new executable and MCP tool name `joltcad`. Point the MCP client at the same scene as before, then refresh its tool list. See [the 0.3 migration guide](../API.md#migrating-a-03-project).

### Upgrade from 0.2

Replace the old executable and MCP tool name `forge` with `joltcad`. Run `./codex-joltcad` for a local Codex session. Keep the scene extension `.forge`, existing source files and relative texture paths. See [client migration](../API.md#migrating-a-02-project) for the compatibility details.

## Open a viewport or start a local agent

Run `./joltcad` to start the live viewer. The launcher seeds a missing `studio.forge` beside itself from [the R42 race car](../examples/racer.forge). It leaves existing files intact, including an empty document. From the project root, `./joltcad mcp` uses that same scene. The launcher keeps build diagnostics on stderr so the MCP transport owns stdout.

To start a fresh project, use an unused path such as `./joltcad run prop.forge 'box base 2 1 .3 .04;require'`. Point `./joltcad view prop.forge` and `./joltcad mcp prop.forge` at that same file. Commands use the caller's working directory for relative paths. See the [API reference](../API.md) for the wire protocol and [viewport controls](view.md) for navigation.

## Verify

The Python checks use Python 3.11 or later and an isolated environment. Runtime users can skip these development dependencies.

```sh
rustup component add rustfmt clippy
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
python3 scripts/assemble_api.py --check
python3 tests/launcher.py
python3 -m venv .venv
.venv/bin/pip install 'mcp>=1.20,<2'
.venv/bin/python tests/mcp_smoke.py
```

The optional measurement script uses `tiktoken`. Install it into the same environment and run `.venv/bin/python scripts/measure.py`. See [the measurement methodology](../PLAN.md), [Blender handoff checks](exchange.md) and [animation checks](rig.md). Use `python3 scripts/assemble_api.py` after changing the API chapters.

## Create a local release

From a Git checkout, run `python3 scripts/package.py`. The script builds a separate release in `target/bundle` and writes `dist/JoltCAD-<version>-linux-x86_64.tar.gz`. It uses the working copies of Git-tracked project sources, notices, documentation, images and examples. Review changes before packaging. Local outputs and personal studio edits stay outside the archive. The bundled `studio.forge` always starts from the R42 race car.

```sh
work=$(mktemp -d)
tar -xzf dist/JoltCAD-0.4.0-linux-x86_64.tar.gz -C "$work"
cd "$work/JoltCAD"
./joltcad studio examples/highpoly.forge delivery
```

The binary inherits the build host's system library requirements. On a system with older GNU libc, rebuild with `cargo build --release --locked` inside the extracted JoltCAD directory. The [CI workflow](../.github/workflows/ci.yml) checks the archive locally and leaves publishing to the maintainer.
