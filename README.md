<p align="center">
  <img src="docs/media/forge.png" alt="ForgeCAD — Model, paint and animate game assets with AI. Pip the courier responds to play wave." width="100%">
</p>

<p align="center">
  <a href="PLAN.md"><img src="docs/media/version.svg" height="28" alt="Build 0.2.0"></a>
  <a href="Cargo.toml"><img src="docs/media/engine.svg" height="28" alt="Rust 2024"></a>
  <a href="docs/contract.md"><img src="docs/media/mcp.svg" height="28" alt="MCP over stdio"></a>
  <a href="docs/exchange.md"><img src="docs/media/output.svg" height="28" alt="glTF 2.0"></a>
  <a href="docs/studio.md"><img src="docs/media/studio.svg" height="28" alt="Roblox Studio"></a>
</p>

<p align="center">
  <a href="https://github.com/iveezor/ForgeCAD/releases/tag/v0.2.0"><strong>Download 0.2.0</strong></a> &nbsp; · &nbsp;
  <a href="#quick-start">Quick start</a> &nbsp; · &nbsp;
  <a href="API.md">AI handoff</a> &nbsp; · &nbsp;
  <a href="docs/studio.md">Studio guide</a> &nbsp; · &nbsp;
  <a href="PLAN.md">Benchmarks</a>
</p>

**ForgeCAD is a headless Rust modeler for game development.** An AI agent sends short commands through one local MCP tool. Forge keeps the geometry in memory, edits named parts, and returns a small report or a preview. You can watch the result in a live viewport, run everything from a terminal, or [embed the engine in Rust](examples/in_process.rs).

<a href="https://github.com/iveezor/ForgeCAD/releases/download/v0.2.0/ForgeCAD-Showcase.mp4">
  <img src="docs/media/film.gif" width="100%" alt="Watch the 40-second ForgeCAD film with sound. Download the 1080p MP4.">
</a>

<p align="center"><a href="https://github.com/iveezor/ForgeCAD/releases/download/v0.2.0/ForgeCAD-Showcase.mp4">Download the film with sound</a> &nbsp; · &nbsp; <a href="https://github.com/iveezor/ForgeCAD/releases/download/v0.2.0/ForgeCAD-Film-Source.zip">Camera, motion graphics and score sources</a></p>

## Quick start

The development build targets **Linux x86-64**. The [prebuilt archive](https://github.com/iveezor/ForgeCAD/releases/download/v0.2.0/Forge-0.2.0-linux-x86_64.tar.gz) uses glibc 2.43. For older systems, compile locally. Build with Rust and the X11 development libraries listed in [Building and testing](docs/BUILDING.md). Only the live window requires a display.

```sh
git clone https://github.com/iveezor/ForgeCAD.git
cd ForgeCAD
cargo build --locked --release
cp examples/character.forge pip.forge
./forge view pip.forge
```

While the window is open, run these in another terminal in the same directory. Pip starts in an idle loop. The first edit cues a wave. The second writes the three-clip delivery folder.

```sh
./forge run pip.forge 'play wave'
./forge studio pip.forge Courier 20000 @courier
```

For a headless first render, try `./forge render examples/parcel.forge parcel.png`. Use fresh output paths. Drag to orbit, right-drag to pan, scroll to zoom, and press **F** to fit. [Viewport controls and rendering](docs/view.md)

## Give the agent one tool

For Codex CLI, run `./codex-forge`. For other MCP clients, register the following server, replacing the two absolute paths with your checkout and scene. Open the same scene in `./forge view` to follow each edit.

```json
{
  "mcpServers": {
    "forge": {
      "command": "/absolute/path/to/ForgeCAD/forge",
      "args": ["mcp", "/absolute/path/to/ForgeCAD/pip.forge"]
    }
  }
}
```

Give the agent [the API handoff](API.md). Start with `{"code":"stats;list"}`. For a compact workflow, ask for `help game`, `help atlas`, `help motion` or `help optimize`. Use the returned revision to guard edits. Keep texture files beside their scene.

### Twenty planks in 29 source tokens

```text
mat oak A37346;box plank 4 .8 .2 .035 :oak;array plank 20 0 .9 0
```

This [program](examples/planks.forge) and the [Blender Python example](scripts/bench_blender.py) build the same arrangement with different editable structures. With `o200k_base`, the scripts use **29 and 200 tokens** respectively. That's **85.5% fewer source tokens** for this example. Tool schemas, instructions, replies, retries and images also contribute to a real session.

| Measured task | Result |
|---|---:|
| Author Pip's 103 animation keys using 25 tracks | 1,045 vs 1,410 source tokens |
| Apply two edits in one local MCP call vs two calls | 0.0662 vs 0.1457 ms |
| Render a posed courier preview at 640 × 512 | 40.62 ms |
| Export Pip's three Studio clips locally | 11.49 ms |

Times are medians on one warm Linux workstation. They exclude AI inference, uploads and Studio import. See [raw measurements](docs/measurements-0.2.txt), [method and limitations](PLAN.md), or [repeat the benchmark](scripts/measure.py).

## From a sketch to a game asset

![Strand radio and Finch lamp rendered from their ForgeCAD scenes](docs/media/props.png)

| Step | What to use |
|---|---|
| [Shape](docs/geometry.md) | Extrude profiles, sweep tubes, revolve forms, loft sections and combine solids. |
| [Refine](docs/optimize.md) | Subdivide a cage, protect seams and simplify a copy of the detailed master. |
| [Paint](docs/atlas.md) | Unwrap a selection, export guides, edit its albedo in an image tool and load the painted PNG. |
| [Animate](docs/rig.md) | Create joints, bind rigid pieces or skin flexible ones, then author named clips and packs. |
| [Deliver](docs/studio.md) | Export a GLB with embedded images or a Studio folder with sealed, aligned mesh parts. |

### Paint a parcel

![UV layout, painted atlas and finished parcel](docs/media/paint.png)

The [parcel scene](examples/parcel.forge) uses a [UV guide](samples/ParcelUV/guide.png), a [paint prompt](examples/parcel-prompt.txt) and a [texture](examples/parcel.png) produced with the host's OpenAI image tool. The original guide was 1,024 pixels square. The tool returned 1,254 pixels square. The scene flips the vertical UV direction to keep the emblem upright. Forge runs locally and leaves the choice of image editor to the host.

### Send a model to Roblox Studio

```sh
./forge run examples/highpoly.forge 'studio_check'
./forge studio examples/highpoly.forge LoopDelivery
```

The 36,864-triangle torus becomes three sealed pieces. The largest contains **19,584 triangles**, below Roblox's [20,000-triangle limit per general mesh](https://create.roblox.com/docs/art/modeling/specifications). The internal caps raise the total to 43,008. Choose `decimate` first if runtime geometry cost matters more than retaining the detailed surface.

In [Studio's importer](https://create.roblox.com/docs/studio/importer), choose **File → Import**, select `Model.glb`, set **Scale Unit** to **Meters**, keep **Merge Meshes** off and retain pivots. Move the parent Model as one assembly. Use one copy of the character when importing multiple animations. Forge creates local files. Verify materials, scale, collisions and playback in your place before publishing. Live Studio import remains unverified. Marketplace avatars have separate requirements.

## Sample library

| Asset | Editable scene | Model or preview |
|---|---|---|
| Pip · 17 joints, 90 parts | [Character](examples/character.forge) | [Animated GLB](samples/Pip.glb) · [Walk](samples/walk.mp4) · [Wave](samples/wave.mp4) · [Studio pack](samples/Courier/) |
| Painted parcel | [Parcel](examples/parcel.forge) | [GLB](samples/Parcel/Model.glb) · [UV kit](samples/ParcelUV/) |
| Split torus | [High detail](examples/highpoly.forge) | [GLB](samples/Sealed/Model.glb) · [Part report](samples/Sealed/manifest.json) |
| Strand radio | [Radio](examples/radio.forge) | [GLB](samples/radio.glb) · [Blender](samples/radio.blend) |
| Finch lamp | [Lamp](examples/lamp.forge) | [GLB](samples/lamp.glb) · [Blender](samples/lamp.blend) |

## Inside the engine

[Geometry](src/geometry.rs) · [Scene language](src/scene.rs) · [MCP](src/mcp.rs) · [Transactions](src/session.rs) · [Renderer](src/view.rs) · [Tests](tests/) · [CI](https://github.com/iveezor/ForgeCAD/actions/workflows/ci.yml)

ForgeCAD works with triangle meshes, RGB base color and scalar metallic and roughness. Keep the Forge program for parameter edits. For advanced materials, sculpting, constraints or manual retopology, see [Blender interchange](docs/exchange.md). Precision CAD solids and STEP are outside this release.

Use trusted scenes and local working directories. Read [the production plan](PLAN.md) for remaining validation and [third-party notices](THIRD_PARTY.txt) for dependencies.
