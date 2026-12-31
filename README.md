<a href="RELEASE.md"><img src="docs/media/joltcad.jpg" width="100%" alt="JoltCAD · AI workflow for 3D modeling. Built to replace Blender. Create game assets faster with AI. Available for Windows, macOS and Linux."></a>

<p align="center">
 <a href="RELEASE.md"><img src="docs/media/version.svg" height="27" alt="Build 1.4.0"></a>
 <a href="Cargo.toml"><img src="docs/media/engine.svg" height="27" alt="Rust 2024"></a>
 <a href="docs/contract.md"><img src="docs/media/mcp.svg" height="27" alt="MCP over stdio"></a>
 <a href="docs/exchange.md"><img src="docs/media/output.svg" height="27" alt="glTF 2.0"></a>
 <a href="docs/studio.md"><img src="docs/media/studio.svg" height="27" alt="Roblox Studio"></a>
</p>

<p align="center">
<!-- film:start -->
 <a href="https://github.com/iveezor/JoltCAD/releases/download/first-light/JoltCAD-1.0.0.mp4"><strong>Watch the 1.0.0 trailer</strong></a> &nbsp; · &nbsp;
 <a href="#showcase-projects">Showcase projects</a> &nbsp; · &nbsp;
<!-- film:end -->
 <a href="#desktop-downloads">Download JoltCAD</a> &nbsp; · &nbsp;
 <a href="#quick-start">Quick start</a> &nbsp; · &nbsp;
 <a href="API.md">AI handoff</a> &nbsp; · &nbsp;
 <a href="RELEASE.md">Release notes</a>
</p>

## JoltCAD 1.4.0

Try `{"code":"start cylinder cap .3 .18 32;bevel cap .025 4","preview":"quick"}` for a first draft. See [bevel limits](docs/geometry.md#bevel-an-existing-solid), [subsurface light](docs/pbr.md#subsurface-light) and [the release notes](RELEASE.md).

**Headless 3D CAD for AI agents.** Describe a model to your AI. JoltCAD’s Rust engine builds it locally from short commands and keeps the scene in memory. Ask for a different color, another row of lights or a new pose. Follow the edits in the live viewer or work entirely through MCP and the command line.

<!-- film:start -->
<a href="https://github.com/iveezor/JoltCAD/releases/download/first-light/JoltCAD-1.0.0.mp4"><img src="docs/media/play.gif" width="100%" alt="First Light trailer preview. A clockwork rabbit offers ticket 13, an electric superbike comes apart and the rings of an orrery turn above the trees."></a>

<p align="center">
 <a href="https://github.com/iveezor/JoltCAD/releases/download/first-light/JoltCAD-1.0.0.mp4"><strong>First Light · 54 s · 1080p · 110 MB</strong></a> &nbsp; · &nbsp;
 <a href="https://github.com/iveezor/JoltCAD/releases/download/first-light/JoltCAD-1.0.0-Compact.mp4">Compact MP4 · 4.75 MB</a> &nbsp; · &nbsp;
 <a href="https://github.com/iveezor/JoltCAD/releases/download/first-light/JoltCAD-1.0.0.en.srt">English captions</a>
</p>

### Showcase projects

Download the editable scenes from *First Light*. Each ZIP includes the JoltCAD source, textures, saved camera views, animated GLBs and a Roblox Studio bundle. The trailer adds cinematic lighting and camera work in a separate renderer.

| Project | Explore the scene | Full download |
|---|---|---|
| **Last Fare** | Watch the clockwork rabbit offer ticket 13 at the station counter. | [ZIP · 190 MB](https://github.com/iveezor/JoltCAD/releases/download/first-light/JoltCAD-1.0.0-Last-Fare.zip) |
| **Slipstream 07** | Inspect the superbike’s drilled brake discs and exposed motor windings. | [ZIP · 148 MB](https://github.com/iveezor/JoltCAD/releases/download/first-light/JoltCAD-1.0.0-Slipstream-07.zip) |
| **Meridian** | Follow a pilgrim to a golden star map turning above the autumn trees. | [ZIP · 358 MB](https://github.com/iveezor/JoltCAD/releases/download/first-light/JoltCAD-1.0.0-Meridian.zip) |

**[Game Pack · 74 MB](https://github.com/iveezor/JoltCAD/releases/download/first-light/JoltCAD-1.0.0-Game-Pack.zip)** includes lower-detail versions of all three scenes and four standalone models.

Extract the ZIP and keep the PNGs beside the scene. Open `Project/master.forge` to edit individual parts or `Project/motion.forge` to play the loop. For an animated import, choose `Runtime/Scene.glb`. For a static Studio import, follow `Studio/Import.txt` in a full project.

[Trailer notes and benchmark details](https://github.com/iveezor/JoltCAD/releases/tag/first-light) · [SHA-256 checksums](https://github.com/iveezor/JoltCAD/releases/download/first-light/SHA256SUMS.txt) · [Example asset license](LICENSE)

<!-- film:end -->

Open [Mossbell Station](examples/mossbell.forge) or ask your AI to build a [modular station](docs/mapcraft.md), [restyle the bellhop](docs/mascot.md) and review it at eye level. The illustrated signs and fabrics work offline. Try [painting your own textures](docs/paintcraft.md) and [testing the finish](docs/pbr.md).

### Desktop downloads

Get the archive for your computer from the [latest release](https://github.com/iveezor/JoltCAD/releases/latest) or [build from source](docs/BUILDING.md#build-from-source).

Ask your AI to **check the silhouette, test how a joint bends or blend two animations**. It can also measure which effect stands out in a shot. See [the review tools](docs/contract.md#review-a-design) or ask for `help craft`.

[GPU acceleration](docs/view.md#hardware-acceleration) speeds up visibility and shadows in large scenes. [Linked patterns](docs/contract.md#procedural-assemblies) repeat a whole assembly in one command. [GLB export](docs/exchange.md) carries signs and other image panels into Blender.

| Your computer | Desktop preview | Open after extracting |
|---|---|---|
| Windows · Intel or AMD 64-bit | `JoltCAD-1.4.0-windows-x86_64.zip` | `JoltCAD.exe` |
| Mac · Apple silicon | `JoltCAD-1.4.0-macos-arm64.zip` | `JoltCAD.app` |
| Mac · Intel | `JoltCAD-1.4.0-macos-x86_64.zip` | `JoltCAD.app` |
| Linux · x86-64 | `JoltCAD-1.4.0-linux-x86_64.tar.gz` | `./joltcad` |

[Setup and verification](docs/BUILDING.md) · [Compact installation](docs/BUILDING.md#compact-installation) · [Stable downloads](https://github.com/iveezor/JoltCAD/releases/latest) · [License](LICENSE)

**Free to use for personal and commercial projects.** [Your creations are yours.](LICENSE) The bundled artwork and code remain proprietary.

**On 0.7.0 or later?** Use **File → Check for updates**, reopen the app and reconnect your AI client.

**Using 0.6.1 or earlier?** Download once and extract into a fresh folder. Keep your projects and linked PNGs. The new desktop app checks GitHub in the background and verifies signed updates. Reopen the app and restart your AI server to use a downloaded update. [Update details and opt-out](docs/BUILDING.md#automatic-updates).

The Windows build is unsigned. Mac builds are ad hoc signed and have no Apple notarization. Your computer may warn or block the first launch. Check the download before running it.

### Try the workshop

Try the [workshop](examples/workshop.forge) to review an editable sign, folded foliage, swept conduit and worn steel. Use [saved views](docs/view.md#saved-views) for repeatable comparisons. [Author material maps](docs/atlas.md#surface-maps) or [generate delivery levels](docs/optimize.md#static-delivery-levels) from the same source.

```sh
./joltcad render examples/workshop.forge Entrance.png entrance
./joltcad studio examples/workshop.forge Workshop
```

**Start in [Codex, Antigravity or Claude Code](docs/ai-clients.md).** Your AI sends modeling instructions to JoltCAD. The viewer follows your project while your AI edits it. Use **File** to open a scene or try a fresh demo. Select **Connect your AI** to copy setup for that exact file. Press **Tab** for a clean viewport.

In the examples below, Windows users can substitute `.\joltcad-cli.exe` for `./joltcad` in PowerShell.

## Make a moving portal

![Starwell with a luminous arch and two animated fountains](docs/media/starwell.png)

Ask your AI to build a dusk portal with amber energy. On a blank project it can create the gate and show four moments in one request.

```json
{"code":"start kit arch portal palette=dusk;fx glow gate 0 0 0 1 FF7929;lighting studio 18","preview":[18,12,0,1.5]}
```

The [measured example](benchmarks/recipes/README.md) uses 26 command tokens for the portal, its effects and lighting. Its explicit expansion takes 4,245. The geometry and three timed previews matched byte for byte. This comparison covers the commands alone. The larger [Starwell scene](examples/starwell.forge) pictured above adds two pools, a pedestal and a suspended crystal.

Open `./joltcad view examples/starwell.forge`. Try `fxedit veil.* speed .7` to slow the gate or `fxedit west.* tint EE8EFF` to recolor one fountain. [Edit effects](docs/effects.md) · [Build a linked observatory](examples/observatory.forge) · [Design and measurement notes](docs/fast-workflow.md)

## Walk through Prism Station

![Live JoltCAD preview of a mountain tram display, holographic crystal and animated fireplace](docs/media/prism.gif)

The gondolas move across a 16-frame wall display. A crystal floats over the pedestal. Five particle emitters animate the fire, sparks and smoke. The animation above comes from the [same editable scene](examples/prism/Station.forge) you can open locally.

```sh
./joltcad view examples/prism/Station.forge
./joltcad studio examples/prism/Station.forge Prism
```

Press **Space** to pause an animation for inspection. Orbit and playback keep native resolution through 4K. Use [camera sequences](docs/view.md#camera-sequences) to render an orbit or a cut in one command.

Use **1** for Solid, **2** for Studio lighting, **3** for Classic and **0** for the saved view. Your AI can switch modes, place images and control motion through [one MCP tool](docs/effects.md).

**Compare with the real Roblox engine.** Open the included test place to see live effects or bring a Studio capture back into JoltCAD. The comparison window lets you slide between the two images at the same camera angle. The regular viewport works without Studio.

[Compare with Studio](docs/agent-import.md#compare-with-the-roblox-engine) · [Preview in Studio](docs/plugin.md) · [Connect a Studio agent](docs/agent-import.md) · [Apply permanent effects](docs/bridge.md)

### How long does the island take to build?

This earlier test with JoltCAD 0.4.0 populates two empty scenes with the same 13,398 parts. JoltCAD reads instructions in memory and builds meshes in Rust. The Blender Python script starts with decoded geometry and creates editable meshes, materials and objects, then updates the scene.

| Scripted build | Median of 15 local runs |
|---|---:|
| JoltCAD 0.4.0 · Rust | **0.022 s** |
| Blender 5.3.1 · Python | **1.374 s** |

The Blender script took **62.7× as long in this test**. The ratio uses unrounded medians. These scripts start from different inputs and perform different work. The comparison excludes AI generation, startup, file access, scene export and rendering.

[Method and matching checks](benchmarks/island/) · [Raw timings](benchmarks/island/results.json)

## Start with a project

![R42 Sunburst, Pixel Purr and Sunward Reach](docs/media/projects.jpg)

| Editable scene | Parts | Triangles | Try asking your AI |
|---|---:|---:|---|
| [R42 Sunburst](examples/racer.forge) | 722 | 86,888 | “Make the body blue. Keep the racing number and the stripes.” |
| [Pixel Purr](examples/arcade.forge) | 2,247 | 119,332 | “Change the marquee lights from yellow to mint.” |
| [Sunward Reach](examples/sunward/) | 13,398 | 686,718 | “Change the palace trim to dark teal.” |

[Rebuild the car and arcade](examples/builders/) · [Rebuild the island](examples/sunward/)

<!-- film:start -->
For the three examples in [the original film](https://github.com/iveezor/JoltCAD/releases/tag/composer-cut), download the [Studio exports](https://github.com/iveezor/JoltCAD/releases/download/composer-cut/JoltCAD-Studio.zip) and pick a model folder. Import its `Model.glb` with meters as the unit and **Merge Meshes** off. The [Studio guide](docs/studio.md) explains grouping, large mesh splitting and checks before publishing.

The desktop download includes these three editable originals in `examples/`. Open `racer.forge` to start with the orange car.

<!-- film:end -->

## One request for 24 lights

Pixel Purr already has a bulb on its sign. An AI could copy and move that bulb 24 times, saving after each request. This single instruction puts the same 24 lights in place, a quarter meter apart.

```text
array bulb 25 .25 0 0
```

| Local edit test | One at a time | All together |
|---|---:|---:|
| Requests | 24 | 1 |
| Median time including saves | 19.78 ms | 1.21 ms |
| Text exchanged in requests and replies | 2,369 tokens | 91 tokens |

The single request completed **16× faster** with **about 1/26 as much message text**. Both routes produced byte-identical GLB files. We timed this edit on one machine over 41 trials per method. AI inference, initial loading, rendering and export are excluded. Actual costs depend on your AI service and conversation.

[Method and results](docs/marquee.md) · [Raw measurements](docs/marquee.json) · [Run the test](scripts/measure_lights.py)

## Quick start

Extract the full download into a new folder and open the app listed above. Each launch opens a new blank file in `~/JoltCAD/Projects`. Choose **File → Open projects folder** to find your projects, or **File → Open demo** to load a separate copy of the R42 car. Drag with the middle mouse button to orbit, hold **Shift** while dragging it to pan and scroll to zoom. Press **F** to fit the scene and **P** to switch projection. Keep this window open while your agent works.

Try asking your AI to **build a lantern pavilion with twelve linked pillars**. The [Orchard Dial example](examples/rotunda.forge) shows the pattern commands. For the car tutorial, choose **File → Open demo** first, then ask your AI to **turn the orange body blue, keep the stripes, and export the car for Roblox Studio**. To do this yourself on a fresh demo, open a terminal in the extracted JoltCAD folder.

**Windows PowerShell**

```powershell
$scene = .\joltcad-cli.exe workspace
.\joltcad-cli.exe run "$scene" 'mat paint 1E6AFF .24 .23;require'
.\joltcad-cli.exe studio "$scene" BlueCar
```

**macOS and Linux**

```sh
scene="$(./joltcad workspace)"
./joltcad run "$scene" 'mat paint 1E6AFF .24 .23;require'
./joltcad studio "$scene" BlueCar
```

Use a new output folder for each export. Verify lighting, images and playback in Studio. The [Rust library](examples/in_process.rs), command line and MCP server work without a display. [Build from source](docs/BUILDING.md#build-from-source).

## Connect an AI agent

The pill reads **Connected** when a local MCP client is connected to the file you’re viewing. When the client uses JoltCAD, the pill switches to **Jolting...** with a lightning bolt and the edges of the viewport glow green. The glow stays on while your AI plans and checks its work. The rainbow returns once every active client has sent `done`, cancelled or disconnected. Click it to copy setup for another client. After an update, restart both JoltCAD and the client’s MCP server.

[Connect your AI client](docs/ai-clients.md) to a local stdio server. Use the absolute path to `joltcad-cli.exe` on Windows or `joltcad` on Mac and Linux. Use just `mcp` to follow the last focused window. Remove any old second argument that points to the car. To stay on one file, pass its absolute path as a second argument. A new client must ask whether to continue an existing project or start fresh before making edits.

```json
{
  "mcpServers": {
    "joltcad": {
      "command": "/absolute/path/to/JoltCAD/joltcad",
      "args": ["mcp"]
    }
  }
}
```

Use [API.md](API.md) when you need the full reference. Start a new project with `start BATCH` or inspect the active one with `workspace`. Reuse the returned revision on writes and request a PNG only at review points. `help game`, `help optimize`, `help atlas` and `help motion` return short references. See the [upgrade notes](RELEASE.md#upgrade-safely) for stricter geometry checks. [Migration notes](docs/contract.md#migrating-a-03-project)

| Workflow | Guide | Try it |
|---|---|---|
| Edit one rim and keep UV seams | [Named loops](docs/geometry.md#named-edge-loops) | [Preview a change](docs/contract.md#previewing-a-change) |
| Keep repeated walls aligned | [Links and sockets](docs/contract.md#linked-components-and-sockets) | [Three linked bays](docs/contract.md#linked-components-and-sockets) |
| Reduce animation keys and verify the result | [Measure drift](docs/rig.md#reduce-a-clip-and-measure-the-result) | [Correct a cuff](docs/rig.md#inspect-and-correct-a-cuff) |
| Profiles, lofts, sweeps and booleans | [Geometry](docs/geometry.md) | [Palace](examples/heliarch.forge) |
| Subdivision, decimation and polishing | [Optimization](docs/optimize.md) | [Dense torus](examples/highpoly.forge) |
| UV unwrapping and AI texture painting | [Atlas](docs/atlas.md) | [Painted parcel](examples/parcel.forge) · [Texture workflow](docs/media/paint.png) |
| Skinning, keyframes and animation packs | [Motion](docs/rig.md) | [Pip](examples/character.forge) · [Walk](samples/walk.mp4) · [GLB](samples/Pip.glb) |
| Local Roblox Studio delivery | [Studio](docs/studio.md) | [Sealed mesh parts](samples/Sealed/) · [Animation pack](samples/Courier/) |
| Blender interchange | [Exchange](docs/exchange.md) | [Radio](samples/radio.blend) · [Lamp](samples/lamp.blend) |

## Design tools in this branch

Start with `joltcad capabilities` to see the installed features and their limits. The [design checklist](docs/design-status.md) maps all 129 requested improvements to guides and tests.

| Task | Start here |
| --- | --- |
| Pick an art style, dress parts and check the look | [Styles and surfaces](docs/styles.md) |
| Tell the AI in your own project to use JoltCAD | [A note to copy](docs/project-note.md) |
| Bring a whole model under a triangle limit | [Triangle limits](docs/optimize.md#a-whole-model-inside-a-limit) |
| Build animals, people, nature, houses and maps, rig them and ship to an engine | [From idea to game asset](docs/assets.md) |
| Add hardware, machine parts, props and gear | [Details](docs/details.md) |
| Use loops, formulas and commands of your own | [Scripts](docs/script.md) |
| Render a finished picture or a camera move on the GPU | [Pictures and films](docs/photo.md) |
| Select edges, round a loft or edit a boolean | [Polygon cages and fillets](docs/topology.md) · [Curves, engravings and inlays](docs/paths.md) |
| Set panel gaps, steering or wheel motion | [Assemblies](docs/assemblies.md) · [Rig controls](docs/kinematics.md) |
| Shape a wing and check deformation | [Organic surfaces](docs/organics.md) · [Pose-aware simplification](docs/rendering.md) |
| Bake cavity detail, paint a mask or add emission | [UV and baking](docs/texturing.md) · [Finishes](docs/finishes.md) · [Lighting](docs/lighting.md) |
| Compare previews and ship a lighter GLB | [Inspection](docs/inspection.md) · [Delivery profiles](docs/profiles.md) |
| Automate edits and verify a result | [Sessions](docs/sessions.md) · [Design graphs](docs/designflow.md) · [Evaluation](docs/evaluation.md) |
| Use an optional CAD kernel or import an asset | [Precision](docs/precision.md) · [Interchange](docs/interchange.md) |

## Release status

JoltCAD 1.4.0 is a desktop preview for Windows, macOS and Linux. It adds exact triangle limits, finished animals and people, nature, buildings and whole maps, automatic rigs and engine export to the modeling, rendering, finishing and review tools of earlier versions. Preserve the source for parameter edits. Review target-specific fallbacks before delivery. The world passes local geometry checks and GLB validation. In a local Roblox Studio test, Prism Station loaded all 193 MeshParts with their metallic and roughness maps, plus 12 effects. Saved imports, in-game animation, final lighting and device performance still need verification.

[Production plan](PLAN.md) · [Build and test](docs/BUILDING.md) · [CI](.github/workflows/ci.yml) · [Security](SECURITY.md) · [Dependency notices](THIRD_PARTY.txt)

## License

Copyright © 2026 iveezor. The [proprietary license](LICENSE) lets you use JoltCAD for free and publish or sell your own work, including games. Bundled examples are for local learning and testing. Publishing those assets or adaptations requires separate permission. [Third-party components](THIRD_PARTY.txt) retain their own terms. Promotional films and production assets are separate.
