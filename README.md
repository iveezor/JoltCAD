<a href="https://github.com/iveezor/Tesseralto/releases/tag/v0.3.0"><img src="docs/media/tesseralto.jpg" width="100%" alt="Tesseralto — A 3D modeler for AI game development. The sun sets over the spires of Sunward Reach."></a>

<p align="center">
 <a href="https://github.com/iveezor/Tesseralto/releases/tag/v0.3.0"><img src="docs/media/version.svg" height="27" alt="Tesseralto 0.3.0"></a>
 <a href="Cargo.toml"><img src="docs/media/engine.svg" height="27" alt="Rust 2024"></a>
 <a href="docs/contract.md"><img src="docs/media/mcp.svg" height="27" alt="MCP over stdio"></a>
 <a href="docs/exchange.md"><img src="docs/media/output.svg" height="27" alt="glTF 2.0"></a>
 <a href="docs/studio.md"><img src="docs/media/studio.svg" height="27" alt="Roblox Studio"></a>
</p>

<p align="center">
 <a href="https://github.com/iveezor/Tesseralto/releases/download/v0.3.0/Tesseralto.mp4"><strong>Watch the film</strong></a> &nbsp; · &nbsp;
 <a href="#quick-start">Quick start</a> &nbsp; · &nbsp;
 <a href="API.md">AI handoff</a> &nbsp; · &nbsp;
 <a href="examples/sunward/">Explore the world</a> &nbsp; · &nbsp;
 <a href="https://github.com/iveezor/Tesseralto/releases/tag/v0.3.0">Downloads</a>
</p>

**Tesseralto is a headless Rust modeler for game worlds and animated assets.** An AI agent edits named objects through one persistent MCP tool. The engine keeps geometry in memory, validates changes and returns a small report or an optional preview. Follow the model in a viewport, run the CLI without a display, or [embed the engine in Rust](examples/in_process.rs).

## Sunward Reach

<a href="https://github.com/iveezor/Tesseralto/releases/download/v0.3.0/Tesseralto.mp4"><img src="docs/media/reach.gif" width="100%" alt="Play the 48-second film with sound. Fly through the gates, watch the palace assemble and see the sun set over the harbor."></a>

<p align="center">
 <a href="https://github.com/iveezor/Tesseralto/releases/download/v0.3.0/Sunward-Reach.mp4">3840 × 1620 master</a> &nbsp; · &nbsp;
 <a href="https://github.com/iveezor/Tesseralto/releases/download/v0.3.0/Sunward-Cinema.zip">Free flight, film source and score</a> &nbsp; · &nbsp;
 <a href="https://github.com/iveezor/Tesseralto/releases/download/v0.3.0/SunwardReach.glb">Full world GLB</a>
</p>

This [editable coastal world](examples/sunward/) contains **13,398 parts and 686,718 triangles**. Its six layers include the Heliarch's Palace, two harbor towns, a viaduct, forests, mountains and a fleet of trading balloons. The scene is plain text. Python generators lay out the parts and Tesseralto builds the geometry.

### One command changes 1,037 parts

```text
mat p.ivory 164658
```

That instruction swaps ivory trim for deep teal across the palace. We exported the world before and after the edit and compared material factors for every named node.

| Measurement | Result |
|---|---:|
| Command text · `o200k_base` | **7 tokens** |
| Serialized MCP request / reply | 51 / 47 tokens |
| Instances affected | 1,037 |
| Triangles on those instances | 57,992 |
| Warm local edit including file save · 20 trials | 6.83 ms median · 7.62 ms p95 |

[Raw measurements](examples/sunward/benchmark.json) · [Reproduce the test](examples/sunward/measure_world.py) · [Earlier benchmarks](PLAN.md)

The timing covers an edit on one Linux workstation. It excludes model inference, loading, rendering and export. The seven-token count covers just the command. Agent instructions, tool definitions, image previews and conversation history have separate costs.

## Quick start

Use [the Linux x86-64 archive](https://github.com/iveezor/Tesseralto/releases/download/v0.3.0/Tesseralto-0.3.0-linux-x86_64.tar.gz) on glibc 2.43 or newer, or follow the [build instructions](docs/BUILDING.md) to compile locally. Only the interactive viewport requires a display.

```sh
git clone https://github.com/iveezor/Tesseralto.git
cd Tesseralto
cargo build --locked --release
./tesseralto
```

The launcher opens a working copy of the palace. Drag to orbit, right-drag to pan and scroll to zoom. Press **F** to fit the scene. In another terminal in the same directory, try a material edit.

```sh
./tesseralto run studio.forge 'mat p.ivory 164658;require'
./tesseralto render studio.forge palace.png 1920 1080 23 14
./tesseralto export studio.forge palace.glb
```

Use unused output paths. For the complete world, open `examples/sunward/SunwardReach.forge`. The [cinema kit](https://github.com/iveezor/Tesseralto/releases/download/v0.3.0/Sunward-Cinema.zip) includes a separate free-flight viewer. Run `uv run fly.py` inside the extracted kit on Linux with EGL and OpenGL 4.3. The film's water, sky, lighting, motion graphics and score belong to this presentation pipeline. The native modeling viewport and exported GLB use different rendering paths.

![The Heliarch at dusk](docs/media/dusk.jpg)

## Connect an AI agent

Start Codex CLI with `./codex-tesseralto` or register this server in another MCP host. Replace the example paths with absolute paths on your machine.

```json
{
  "mcpServers": {
    "tesseralto": {
      "command": "/absolute/path/to/Tesseralto/tesseralto",
      "args": ["mcp", "/absolute/path/to/Tesseralto/studio.forge"]
    }
  }
}
```

Give the agent [API.md](API.md). Begin with `{"code":"stats;list"}`, reuse the returned revision on writes, and request a PNG only at review points. `help game`, `help optimize`, `help atlas` and `help motion` return short references. Existing `.forge` documents and undo history remain compatible. [Migration notes](docs/contract.md#migrating-a-02-project)

| Workflow | Guide | Try it |
|---|---|---|
| Profiles, lofts, sweeps and booleans | [Geometry](docs/geometry.md) | [Palace](examples/heliarch.forge) |
| Subdivision, decimation and polishing | [Optimization](docs/optimize.md) | [Dense torus](examples/highpoly.forge) |
| UV unwrapping and AI texture painting | [Atlas](docs/atlas.md) | [Painted parcel](examples/parcel.forge) · [Texture workflow](docs/media/paint.png) |
| Skinning, keyframes and animation packs | [Motion](docs/rig.md) | [Pip](examples/character.forge) · [Walk](samples/walk.mp4) · [GLB](samples/Pip.glb) |
| Local Roblox Studio delivery | [Studio](docs/studio.md) | [Sealed mesh parts](samples/Sealed/) · [Animation pack](samples/Courier/) |
| Blender interchange | [Exchange](docs/exchange.md) | [Radio](samples/radio.blend) · [Lamp](samples/lamp.blend) |

## Release status

Tesseralto 0.3 is a development release. It works with triangle meshes, UVs, opaque base color, scalar metal and roughness, and skeletal animation. Preserve the source for parameter edits. Blender remains useful for sculpting, advanced materials, rig constraints and manual retopology. The world passes local geometry checks and GLB validation. Live Studio import and device-level gameplay performance still need verification.

[Production plan](PLAN.md) · [Build and test](docs/BUILDING.md) · [CI](https://github.com/iveezor/Tesseralto/actions/workflows/ci.yml) · [Dependency notices](THIRD_PARTY.txt)
