# JoltCAD 1.4.0 · Whole models inside any triangle limit

JoltCAD 1.4.0 turns the modeling engine into a full path from an idea to a game asset. Existing scenes open without migration. There are now 476 commands in 33 groups.

## What is new in 1.4.0

- **Triangle limits that hold.** `budget * 5000` brings a whole model to at most that many triangles. Shapes get coarser where it shows least, parts that touch share one skin, small parts move into the picture of the part below, and spokes, chains and fur become see-through cards. In the tests a car, a bicycle and a dog stayed inside every limit from 20,000 to 300 ([how it works](docs/optimize.md#a-whole-model-inside-a-limit)).
- **Models from elsewhere.** `import` reads GLB, FBX and OBJ. `remesh` rebuilds them as clean light meshes with baked detail ([import](docs/assets.md#models-from-elsewhere)).
- **Animals and people.** `body rex wolf` or `body hero human wear=tunic hair=braid` builds one of 46 kinds with muscles, eyes, coat and clothes. `autorig` and `moves` give it joints and clips with feet that stay on the ground ([bodies](docs/assets.md#animals-and-people)).
- **Nature and maps.** Trees, rocks, cliffs, terrain, ponds, plants, grass, mist and fallen leaves, planted with `scatter`. `building` makes houses to walk into and lines a street with them ([nature](docs/assets.md#nature), [whole maps](docs/assets.md#whole-maps)).
- **Machine parts and hardware.** `detail` adds finished handles, hinges, pipes, windows, props and gear ([details](docs/details.md)). `gear` makes wheels with spokes and tread, chains, sprockets and brake discs ([wheels and chains](docs/assets.md#wheels-chains-and-sprockets)).
- **Surfaces.** `coat` lays one of 35 looks over a form with worn edges and dirt in the seams. `shader` colors by formula, `print` lays SVG artwork on a part, `etch` carves patterns, `fur` and `hair` grow strands, and `viewkit` with `viewpaint` brings in pictures from an image generator ([surfaces](docs/assets.md#finished-surfaces)).
- **Scripts in a batch.** Loops, names, formulas, conditions and commands of your own ([scripts](docs/script.md)).
- **One command to an engine.** `ship Crate engine=unity` writes detail levels, collision and GLB or FBX for Unity, Unreal, Godot, Roblox or the web. `engine=roblox` ships a whole map with doors, water, lights and collision ([ship](docs/assets.md#ship-to-an-engine)).
- **Less work for the AI.** `workspace realistic vehicle` returns only the part of the manual that fits the job, common slips are repaired and named in the reply, and `mistakes` finds floating, flickering or buried parts.
- **Icons.** `icon` renders a transparent picture of one object with automatic framing ([icons](docs/photo.md#icons-and-single-objects)).

**Changed.** `export` stores the large opaque pictures of a file with more than 12 million pixels of maps as JPEG, which makes such files much smaller. Add `images=png` to keep every picture lossless.

**Faster without ray tracing hardware.** The renderer now stays open between pictures and film frames on Macs and on graphics cards without ray tracing units. In 1.3.0 it was opened again for each one. Camera and multi-view previews use the quick renderer when there is no graphics card or it is very slow.

**No more empty pictures.** On a Mac, a driver that stopped a long render could leave JoltCAD with an empty picture and no error. JoltCAD now notices and renders the picture on the processor.

**Limits.** At 300 to 500 triangles a complicated machine can lose a thin part or crumple a small window, so look at the result. The Roblox map export was checked with an offline stand-in and not in Roblox Studio itself. Reopen JoltCAD and restart the MCP server in your AI client after updating.

## Introduced in 1.3.0

JoltCAD 1.3.0 brought its own renderer.

- **Finished pictures.** `photo auto Hero.png` renders a path traced picture of any scene. It frames the subject, lights it with studio softboxes or a daylight sky and follows the scene's art style. It uses the ray tracing units of the graphics card through Vulkan or DirectX 12, a compute shader on Macs and cards without them, and the processor when there is no card ([pictures and films](docs/photo.md)).
- **Films.** `film orbit Turntable.mp4 4` circles the scene. `film Wide,Close Reveal.mp4 6 shutter=.5` glides through saved cameras with motion blur while clips play. MP4 needs ffmpeg. A folder name writes numbered frames.
- **Fog and lens blur.** `fog=40` fades what lies 40 metres away and glows around lamps. `fstop=2.8 focus=PART` blurs the background.
- **Speed.** On two measured scenes a picture took a fourth to a fifth of the time of Cycles with OptiX at the same samples and similar error ([method and numbers](docs/photo.md#measured-against-cycles)).
- **Art styles.** `style realistic`, `semi`, `cartoon`, `lowpoly`, `voxel`, `pixel` or `psx` sets the look, returns a recipe and a triangle budget, and steers later checks and pictures. `dress` and the surface library give parts matching materials in one command ([styles](docs/styles.md)).
- **Review while working.** Ask for `"preview":"photo"` with an edit to see a path traced preview in the conversation.

Hair strands, shaped smoke and light focused by curved glass are not simulated. Reopen JoltCAD and restart the MCP server in your AI client after updating.

## Introduced in 1.2.0

- **Finish a failed batch.** Batches stay atomic, so one bad command still saves nothing. The error now includes `resume=TOKEN`. Send `resume TOKEN` with the corrected command and everything after it, and JoltCAD replays the commands that worked. A token is tied to the exact revision. If the document changed in the meantime, it is refused. A batch begun with `start` keeps its automatic `require` ([how to resume](docs/sessions.md#recover-from-a-failed-batch-without-resending-it)).
- **Every command in the first reply.** The first `workspace` answer on a connection carries `manual`, the signature of every installed command. Clients no longer page through `capabilities` to find a name.
- **More forgiving arguments.** `mat`, `bevel`, `fillet`, `unwrap`, `paintmap`, `radial` and `bake` accept documented defaults by name, such as `mat steel 8899AA metal=.9 rough=.3` or `fillet case .02 segments=5`. The positional forms still work. A misspelled name is reported.
- **Several help topics at once.** `help fillet bevel cavity` answers all three. An unknown topic is reported in place and no longer rejects the batch.
- **Star on GitHub.** About one desktop window in five shows a small invitation after 30 seconds. Press **Esc** to dismiss it or choose **Don’t ask again**. It never appears in previews or exports ([viewer controls](docs/view.md)).


## Introduced in 1.1.0

- **420 commands across 20 capability groups.** Discover compiled capabilities, limits, fallbacks and group smoke tests with `joltcad capabilities` ([sessions & retries](docs/sessions.md)). Full checklist: [129-item design checklist](docs/design-status.md).
  - **Editable topology & live modifiers (`topology`, 43 commands):** Persistent polygon/n-gon cages (`polycage`, `cage`), composable semantic selections (`pick`), local `face_edit`/`edge_edit`/`vertex_edit`, universal selective `fillet`, live non-destructive `cutlive` booleans, per-face material `slot`/`slot_bake`, weighted normals, live `subsurf`, open `membrane` sheets and quarantined `diagnose`/`repair` drafts ([topology guide](docs/topology.md)).
  - **Curves, surfaces & ornament (`paths`, 32 commands):** 3D NURBS/Bézier/arc curves (`curve3d`), multi-hole sections (`section3d`, `skinloft`), branching `railform` sweeps, surface-conforming `inlaywire`, hierarchical `patharray`, `cagewarp` lattices/bends/shrinks, `bladegrind`, `runecut`, `quillwing`, `gemcut`, `gripwrap` and pixel-calibrated `pathlod`/`pathdetail` ([paths guide](docs/paths.md)).
  - **Organics & non-destructive sculpt (`organics`, 34 commands; `sculpt`, 6 commands):** Linked `landmark`/`bodyring`/`muscle` anatomy, SDF `fleshblend`, localized `dynpatch`, quad-flow `retopostrip`/`wrapskin`, `plating` scales, distance-tiered `groom` hair/fur/fins, `webspar`/`wingweb` membranes, `eyelid`/`organlink`/`skinbridge`/`organcontact` and multi-resolution tangent-space `sculptlayer`/`sculptstroke` ([organics guide](docs/organics.md)).
  - **Physical assemblies & body surfaces (`assemblies`, 63 commands):** Unit-aware `units`/`allowance`/`sized`, `datum`/`hardpoint` frames, constrained `mechanism`/`gearlink`/`sweepjoint`/`partclear`, calibrated `photoguide` reprojection, Class-A `bodypatch`/`panelfit`/`panelgap`/`flange`/`cutwindow`/`windowfit` and `bodymap`/`bodysheet`/`lightleak`/`cabinfit` diagnostics ([assemblies guide](docs/assemblies.md)).
  - **Physical UV, baking & painting (`texturing`, 26 commands):** Live millimeter `tilemap`/`stripmap`, `uvcheck` stretch/density gates, explicit seam/island tools, multi-page UDIM `uvpack`, 10-channel shared-ray `multibake`/`projectioncheck`, native signed `cavity`, 64-layer 3D/UV `stroke` painting, landmark-registered AI `texrepair` and `texkit` review/mip suites ([texturing guide](docs/texturing.md)).
  - **Production rigging & kinematics (`kinematics`, 41 commands):** Separate `controller`/`rigexport` bones, local `jointframe`, mirroring/templates, 2-bone `iksolve` & `splineik`, `aimjoint`/`copyrot`/`twistjoint`, damped collision-aware `secondary` motion, anatomical `retarget`, `geoskin`/brush/mirrored weights, dual-quaternion & corrective `skinbake`, procedural per-hub `wheel` roll, `strainsweep` and velocity-continuous `loopcheck` ([kinematics guide](docs/kinematics.md)).
  - **Optical finishes, layered materials & attached FX (`finishes`, 3; `layers`, 5; `light-fx`, 10):** Independent `emission` and Khronos-extended optical `finish` (anisotropy, clearcoat, transmission, volume, SSS, sheen, iridescence, flakes, triplanar), procedural `layer`/`layerbake` wear stacks, `heightnormal`/`microdisplace`, host/bone/surface `fxbind`, seeded branching `fxpulse`, separated core/spill/bloom `fxglow`/`fxexposure` and per-target `fxmap`/`fxreport` ([finishes](docs/finishes.md) · [attached FX](docs/lighting.md)).
  - **Locked inspection, motion LOD, GPU compute & HDR path tracing (`inspection`, 17; `motion-lod`, 2; `compute`, 1; `offline`, 1):** Repeatable `lookdev` booths, `lockview`/`viewdiff`, pixel/surface `pickview`/`markview`/`probeview` (10 diagnostic heat maps), multi-pass `examine`, pose-preserving `motionlod`/`lodcheck`, `gpucheck` parity audits and progressive seeded CPU HDR `reference` rendering ([inspection](docs/inspection.md) · [rendering & LOD](docs/rendering.md)).
  - **Multi-profile GLB delivery (`profiles`, 2 commands):** `export_cost` and `deliver` (`edit`, `playback`, `joint` rigid-bone batching, and `gpu` with `EXT_mesh_gpu_instancing`, `KHR_mesh_quantization`, `EXT_meshopt_compression`, DDS mip chains and `Fallback.glb`) ([delivery profiles](docs/profiles.md)).
- **Four optional offline CLI workers.** Run `joltcad designflow` ([parametric graphs & auto-repair](docs/designflow.md)), `joltcad precision` ([OpenCASCADE/CadQuery B-rep CAD, STEP, SVG drawings & 3MF](docs/precision.md)), `joltcad interchange` ([multi-format import, Khronos/Blender validation, `.blend` bridge/merge, offline ZIPs & game delivery](docs/interchange.md)), and `joltcad evaluation` ([paired JoltCAD-vs-Blender benchmarking & blind review](docs/evaluation.md)).
- **Performance, binary slimdown & full audit hardening.** Stripped Linux distribution executable slimmed to **~11.5 MiB** (deduplicated embedded fonts, profile-tuned LTO/opt-level, external packaged art, compact 1-byte scalar roughness/metalness maps), copy-on-write undo checkpoints (~3 ms p95 on 268k+ tri assets), compact 32-byte BVH nodes, Rayon-parallel atlas/bake/raster/organic kernels, idempotent MCP `op_id` retry handling, cooperative deadlines/cancellation, and comprehensive bug fixes across core runtime, topology, organics, rigging, assemblies, texturing, rendering, GPU compute, Python workers and Studio Luau scripts.
- **Complete AI API documentation.** [API.md](API.md) now pairs the quickstart contract with a complete 20-group / 420-command catalog, full CLI/MCP/preview/worker reference, and direct AI-workflow comparisons with Blender.

Use `bevel` for fast chamfers and rounded edges on convex solids, `fillet` for selective cage edges, `subsurface` for translucent review, and `"preview":"quick"` for early blocking. Repeated checks and previews reuse results on the same geometry and document.

The following tools remain available from 1.0. Open [the workshop example](examples/workshop.forge) (see [try the workshop](README.md#try-the-workshop)) from a source build or a matching archive.

- **Materials.** Apply linear normal, roughness and metalness maps. Inspect the embedded GLB data and separate Studio channels. Refresh the Studio plugin from the same build.
- **Texturing.** Generate reproducible wear, transfer data maps during UV packing and project high-detail normals onto lower-detail meshes.
- **Modeling.** Define closed indexed meshes, folded leaves and twisted elliptical sweeps. Bend and twist along local Z.
- **Details.** Fit extruded Inter lettering, use text as a boolean cutter, place linked plaque, clock and door assemblies, and generate static levels of detail.
- **AI review.** Save named cameras and compare staged changes to the accepted scene or a local reference. Review changed parts, triangle issues and image differences before accepting. Material-only edits reuse the object table.
- **Lighting.** Use an optional seeded CPU path tracer (`trace` and `reference`) with soft shadows, glossy reflection and indirect light. Interactive preview stays on the raster renderer.

Replay earlier command documents directly. New commands need the matching viewer and MCP binary. Rust callers constructing `Material` literals can use `..Material::default()` for optional fields (`maps`, `subsurface`, `name`, `finish`). Use `Texture::is_grayscale()` to check the byte layout of scalar maps. Offline renders are for inspection. Always verify final materials and performance in Studio Play.


JoltCAD is a local mesh editor for AI-assisted game assets. Start with the [build guide](docs/BUILDING.md), then try the [client walkthrough](docs/ai-clients.md) and [API reference](API.md). Use `./joltcad --version` to check which binary is running.

## Mossbell tools

- Open [Mossbell Station](examples/mossbell.forge) to see a hand-built modular hall and its animated bellhop. Reuse the [layout tools](docs/mapcraft.md) or change the [mascot](docs/mascot.md) while keeping its motions.
- Connected assistants receive six short design cues through the existing MCP tool. Ask for `help craft` or one topic. Use `help camera` to look through the entrance at eye level.
- Check an [AI-painted texture](docs/paintcraft.md) against a fixed UV layout, inspect seams, apply one band to a whole family of panels and [compare the finish](docs/pbr.md) in day and dusk lighting. Export color, metalness, roughness and normal textures.
- Reopen the app and restart your MCP server after updating. Keep PNG originals beside your own project. The Mossbell artwork is embedded and works offline.

## New in 0.11.0

- Connected assistants get a short art checklist. Ask for `help craft`. Use `"preview":"model"` to compare the front and side outlines with solid and finished views in one image.
- Test bending with `strain`. Search existing animations with `match` and bake a transition into a new clip with `joinclip`. Try the [character exercise](docs/rig.md#review-and-join-authored-clips).
- Use `fxcheck` to compare the visual impact of a main effect with the other layers in a shot. Try `fxfocus` in a draft to tone down selected layers. See the [Starwell exercise](docs/effects.md#check-a-visual-cue).

## New in 0.10.0

- Build on an empty document with `start`. Existing work still needs your decision. Accept a reviewed trial with its single-use token.
- Mix editable towers, bridges and portals with named beams, ripples, sparks and lights. See [Starwell](examples/starwell.forge) and [the observatory](examples/observatory.forge).
- Preview four moments together. Recolor, move or retime whole effect groups with `fxedit`.
- Refresh your MCP connection and use the new `JoltCAD.lua` from a fresh Studio export for animated beams and waves. Verify imported visuals in Studio Play. [Commands and examples](docs/effects.md)

## New in 0.9.0

- Launch into a fresh file in `~/JoltCAD/Projects`. Choose **File → Open projects folder** to find your files. The car is available under **Open demo**.
- Set your MCP arguments to just `["mcp"]` to follow the active window. Restart the server once. The pill shows **Connected** at initialization, even before your first edit. Existing work needs a project choice before a new client can change it.
- Compatible GPUs accelerate triangle visibility and key shadows during motion and camera sequences. Use `joltcad gpu` to check the device. The software path remains available.
- Try [The Orchard Dial](examples/rotunda.forge). Use `taper` to create a profile and `pattern` to repeat linked parts or assemblies. Edit the original to update every linked mesh.
- Plain GLB exports now include transparent wall graphics. `glb_check` lists included panels and omitted effects. Use `panels=1.5` to choose a flipbook frame or `panels=off` for the old export. Use a Studio bundle for live effects.

## New in 0.8.4

- Orbit and playback retain native resolution through 4K. Geometry, shadows and layered effects share CPU work across cores. Small panels use filtered image samples.
- Press **Space** to pause the rig, particles and animated images together. Press it again to continue.
- `help workflow` shows how to build a separate project from a local command file in one step. `help shots` explains camera animation and cuts.
- Reopen JoltCAD and restart the MCP server after updating.

## New in 0.8.3

- **Jolting...** stays green while your AI pauses to think, inspect a preview or retry an edit. Each AI client sends `done` after its final checks. The last active client to finish clears the glow.
- Restart the viewer and your AI client's JoltCAD MCP server after updating. If your AI misses the final signal, [ask it to send the completion call](docs/ai-clients.md).

## New in 0.8.2

- While a client uses a JoltCAD tool on your open file, look for **Jolting...**, a lightning bolt and a green outline. The edges of the viewport brighten and dim gently.
- The rainbow **Connected** pill returns after a short pause. Press **Tab** to hide the controls and the glow. Exports stay clean.
- Reopen JoltCAD and restart your AI client’s JoltCAD MCP server after updating.

## New in 0.8.1

- **Connect your AI** becomes **Connected** when an MCP client connects to the open project. A gradient moves around the pill and brightens as your AI works.
- Switch files to see the connection for each document. The indicator resets after the last client exits. Click it to reopen setup, or press **Tab** to hide all controls.
- Restart the viewer and your AI client’s JoltCAD MCP server after updating. See [connection status](docs/ai-clients.md#check-connection-status) for troubleshooting.

## New in 0.8.0

- [Preview a change](docs/contract.md#previewing-a-change) with `trial`. Commit the same batch using the returned revision. A failed check leaves your file untouched.
- [Name a rim](docs/geometry.md#named-edge-loops) and move it while preserving UVs and skin weights. Loft matching concave profiles. Crossing outlines identify both segments.
- [Link wall sections](docs/contract.md#linked-components-and-sockets) and snap matching sockets together. Geometry updates across instances while local colors stay independent. Ordinary copies keep their original shape.
- [Inspect and correct skin weights](docs/rig.md#inspect-and-correct-a-cuff). [Reduce keys](docs/rig.md#reduce-a-clip-and-measure-the-result) into a separate clip and check the worst sampled movement on the animated mesh.

Existing scenes open without migration. A document saved with new commands needs 0.8.0 or later. Update both the viewer and the MCP server before using them. Topology changes require releasing named regions. Sockets align positions and leave angles under your control. Motion checks sample discrete times.

## New in 0.7.0

- The live viewport starts in a perspective view based on Blender’s factory orientation and 50 mm lens. Middle-drag to orbit, Shift + middle-drag to pan, and scroll to zoom. Use **P** to switch to orthographic inspection. PNG, proof and Studio delivery cameras retain their existing behavior.
- Use **File** to open a .forge scene, start a separate R42 demo, or check for updates. The window title follows the selected filename. Linux packages register the JoltCAD icon and launcher. Press **Tab** to hide or show the controls.
- **Connect your AI** copies setup for the active scene. No client files are edited. Restart or reconnect the server after changing the configuration.
- Desktop downloads check for signed updates in the background. Anyone on 0.6.1 or earlier needs [one new download](README.md#desktop-downloads). Read the [update and recovery instructions](docs/BUILDING.md#automatic-updates).

## New in 0.6.1

- The [license](LICENSE) allows free personal and commercial use of JoltCAD. You can sell your original work. The source code, bundled examples and artwork remain proprietary.
- [Get desktop downloads](README.md#desktop-downloads) for Windows x64, Mac with Apple silicon, Mac with Intel or Linux x86-64. Each includes the viewport, MCP server, Studio plugin, examples and command reference.
- Use `./joltcad workspace` or `.\joltcad-cli.exe workspace` to locate the active project.
- The Linux launcher now selects the same default scene from any working directory. Give `view` and `mcp` an explicit path to follow a different file.
- CI exercises the extracted downloads with the MCP SDK, a PNG preview and a Studio export. The Windows app has no publisher signature. Mac apps have local ad hoc signatures only. No Apple notarization is included.

## New in 0.6.0

- Studio mode now uses a 50° perspective camera. The viewport, PNG previews, animations and Studio package share the same fit. Use Solid or Classic for orthographic inspection. Existing Studio scenes open with different framing and shading.
- The preview follows measured sun and moon directions, daylight, twilight and local light falloff. Studio previews use metallic and roughness maps when supported. Edit mode plays animated signs and holograms.
- [Open the native test stage](docs/agent-import.md#compare-with-the-roblox-engine) to orbit a temporary model in Roblox Studio or capture a reference image. Compare it using `./joltcad proof`. These optional operations use the Studio MCP bridge. The regular viewport works offline.
- **Include lighting** additionally sets the lighting style to Realistic, latitude to 41.733333°, environment scales to 1, exposure to 0 and shadow softness to 0.2. This affects the whole place. It remains off by default.
- Local previews estimate appearance. The graphics device, place lighting, reflections, sky, texture compression and particle simulation can change individual pixels. Native frames come from a separate test place. Verify your saved project in Play mode.

## Changes in 0.5.0

- Use the viewport keys **1**, **2**, **3** and **0** for Solid, Studio, Classic and document lighting. Send `help effects` for the [command list](docs/effects.md).
- Set time in an MCP preview with `[azimuth,elevation,seconds]`. Capture a sequence with `frames fx:2 Frames 24 640 480 25 20`. Existing two-number previews still work.
- Import a transparent image, put a flipbook on a wall, float a hologram, add a point light or place fire, smoke and sparks. Keep the PNGs with the source. Older releases cannot replay these new commands.
- Export [Prism Station](examples/prism/Station.forge) for the [Studio plugin](docs/plugin.md) or [AI helper](docs/agent-import.md). The optional preview uses temporary mesh and image data. Keep using the native GLB path for persistent models and animation.
- A detached Studio check built all 193 station MeshParts, 32,440 triangles, two local images, five lights and five emitters plus the wall display and hologram. This verifies instance creation in Edit mode. It does not certify image-level parity, Play mode, saving or publication.

## Changes in 0.4.1

- Undo restores the original text and revision even when a hand-written scene has no trailing newline. Inline comments cannot accidentally become undo boundaries.
- Read-only scene files reject saves. New scenes are private to the owner by default on Unix. Updates respect existing Unix access bits and the process umask.
- Invalid request IDs cannot change a scene. The MCP server reports a line over 1 MiB, discards it and resumes with the next request.
- Moving a pivot now fails if it would flatten or flip a triangle. Subdivision checks the remaining scene budget earlier. An unnecessary decimation keeps shared meshes linked.
- Rigged exports check for triangles lost to rounding in the rest pose. Studio checks include rotated parts whose local axes exceed the size budget. Split meshes still use **20,000 triangles per mesh** by default.
- The launchers handle stale builds and concurrent demo initialization. Packages use staged files, a fresh example scene and SHA-256 checksums. CI tests extracted downloads on Ubuntu 24.04.

## Upgrade safely

Keep your original project and its PNGs together. Extract into a new folder. Try `./joltcad run /path/to/copy.forge 'require;studio_check'` on a copy first. Existing documents keep their extension, commands and history. An edit that previously damaged a face may now fail when replayed. Move the pivot closer to the object or place fine rigged details nearer the origin. Divide oversized parts before delivery.

## What to verify before distribution

| Area | Scope |
|---|---|
| Linux | x86-64 GNU/Linux. Use the Ubuntu 24.04 CI build or compile locally. The current CI build targets Ubuntu 24.04 with glibc 2.39. X11 or XWayland is needed for the viewport. |
| Windows | Portable x64 ZIP. Use `JoltCAD.exe` for the viewer and `joltcad-cli.exe` for commands or MCP. |
| macOS | macOS 13 or newer. Choose the ZIP matching your Mac. The live viewport requires Metal. |
| Roblox | GLB, plugin and effects transfer. Test saved import, scale, seams, textures, animation and performance in Studio before shipping. See the [Studio checklist](docs/studio.md). |
| Blender | Mesh and animation interchange. Advanced shaders, sculpting tools and rig constraints are outside the current editor. |
| Benchmarks | Measures specific scripted edits and builds. The [island comparison](benchmarks/island/) uses different starting inputs. It does not measure total AI generation time. |

Release maintainers should run the [verification steps](docs/BUILDING.md#verify), inspect the archive and checksum, review the repository history and release attachments for private data and clear any third-party promotional assets. Keep the [proprietary license](LICENSE) with the code, original examples and binaries. The [dependency notices](THIRD_PARTY.txt) cover third-party components.
