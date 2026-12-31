# JoltCAD 1.4.0 · AI modeling API

This document is self-contained. Give a new agent the first section for a quick start. Read the reference sections when an operation needs precision. Everything in this file targets the implemented Rust release. Production proposals live separately in PLAN.md.

## Start here

Use `joltcad capabilities` to inspect the installed build without opening a document. In a confirmed MCP session send `capabilities`, then `capabilities fillet` or `capabilities topology 0`. The versioned JSON reports limits, fallback behavior and group examples. `help design` lists the extended modeling signatures and `help COMMAND` retrieves one. Optional Python workers run from the CLI only.

**Pick the tool by the job.** `body` builds a finished animal or person, `tree rock terrain grass plant scatter` nature, `building` a house to walk into, `detail` and `gear` hardware and machine parts. `coat`, `shader` and `print` finish surfaces, `autorig` then `moves` animate, `budget S N` meets a triangle limit as the last step, and `ship` writes the files for an engine. [From idea to game asset](#from-idea-to-game-asset) shows how they fit together.

**Choose the art style first.** Begin a new build with `style realistic`, `semi`, `cartoon`, `lowpoly`, `voxel`, `pixel` or `psx`, taken from the user's words. The reply is the recipe and triangle budget for that look. Block the shapes, give every part a surface with `dress S oak|brick|steel|...`, run `stylecheck` and apply its fixes, then judge a finished picture with `"preview":"photo"`. See [Route a build by art style](#route-a-build-by-art-style) and [Finished pictures and films](#finished-pictures-and-films).

JoltCAD builds textured game meshes, rigs and animation clips. Work in meters, right-handed Z up, front toward −Y. Name every part. Send one `joltcad` MCP call per coherent edit. For a new build, send `start BATCH`. Otherwise send `workspace` alone first. If either reports `project=ask`, ask the user whether to continue the named project or start a new one. Wait for their reply. Only then send `project continue` with the returned revision or `project new` alone. For a blank file you can start immediately. Use `stats;list` to inspect an unfamiliar scene. Keep the returned `rev` for the next write.

After all edits, previews and final checks for the entire request, end the last batch with `;done` or call the `joltcad` MCP tool once with `{"code":"done"}` before reporting completion. Never send it between steps. If abandoning the task, send `{"code":"cancel"}` instead.

```json
{"code":"mat clay C45A33 .1 .34;box tile 1 .65 .08 .02 :clay;array tile 4 1.06 0 0;require 800","preview":[32,25]}
```

On an empty document this creates four rounded tiles, 624 triangles. It fails as a unit if the budget or a structural check fails. A reply starts with `rev=`. Supply just the value after the equals sign in `rev`. The following edit keeps the other tiles intact.

```json
{"code":"reshape tile.2 box 1 .65 .14 .02;move tile.2 0 0 .03;inspect tile.2;check"}
```

- Statements run left to right. Separate by semicolon or newline. `//` comments out the rest of a line. Whitespace separates arguments. Omit punctuation around argument lists. Names are case-sensitive.
- Keep unrelated work separate. For large generated projects use `help workflow` and `build NEW.forge SOURCE.jolt` to validate one local command file. Use `help shots` for a camera sequence with synchronized animation and effects.
- Create with `shape id dimensions... @x,y,z ^rx,ry,rz :material`. Suffixes are optional. Use XYZ degrees and full lengths, except for radii. `copy src dst` creates an independent snapshot. `link src dst` follows geometry changes. `move` adds world distance. `at`, `rotate` and `scale` set absolute values. `array` and `radial` include the source as instance zero and append `.1`, `.2`, etc.
- Try a change with `trial` before the batch. Review the draft and send `accept TOKEN` using the returned token. Use `loops` and `region` for local edits, `links` for shared parts and `drift` before accepting a reduced clip.
- Repeat columns, windows or whole kits with `pattern`. Use `taper` for a rectangular loft. Call `glb_check` before exporting panel artwork.
- Use `help` for signatures, `help lathe` for one, `list` for names, `bounds` for size, `materials` for the palette. Use `source 0` alone for the first 24 commands. Never send raw vertices through the model when a profile will do.
- For game assets use `help game`, `help optimize`, `help atlas` or `help motion` to fetch a small workflow. S means an exact object ID, trailing-star prefix or `*`. Finalize geometry before unwrapping and skinning. Keep a high-detail source. The `character` command simplifies explicitly. The `studio` command preserves detail by partitioning meshes over 20,000 triangles.
- End with `check` to report defects or `require 50000` to reject defects and excess triangles. Review the silhouette with `"preview":[0,0]` and a three-quarter view. Use `export asset.glb` by itself. For Roblox call `studio_check` for the **per-mesh** plan and `studio Delivery` alone to write it. Use a fresh output name.
- A tool error leaves the document unchanged. Fix the numbered command, then retry the complete failed batch. A stale revision means someone else edited the file. Reinspect before retrying. Never clear a user's scene merely to run an example.
- For beams, waves, image panels, holograms, emitters, local lights and Studio preview use `help effects`. A timed PNG accepts `"preview":[25,20,0.5]`. For real Studio frames or live review, see **Compare with the Roblox engine**.
- The desktop is a live viewer. `./joltcad run work.forge 'box base 1 1 .1;check'` uses the identical language. `./joltcad view work.forge` shows the result. Headless operation requires no display or running Blender.

### Why JoltCAD vs Blender (for AI agents)

JoltCAD is engineered from the ground up as a deterministic, fail-closed modeling engine for AI agents. Every feature eliminates a failure mode common when LLMs drive Blender via `bpy` Python scripts:

| Dimension | JoltCAD 1.4.0 | Blender via `bpy` scripting |
|---|---|---|
| **Control interface** | One deterministic stdio MCP tool (`joltcad`) executing **476 commands** across **33 groups** in a uniform, semicolon-batched DSL. Zero hidden selection, cursor or mode state. | Imperative stateful Python API requiring context overrides, active-object selection, and `OBJECT`/`EDIT`/`SCULPT`/`POSE` mode switches that silently corrupt subsequent calls. |
| **Atomicity & safety** | Every batch stages on copy-on-write tables and **rolls back completely** on any error or failed `require` gate. Optimistic `rev=` locking, idempotent `op_id`/`receipt`, `trial`/`accept TOKEN`, and cooperative `deadline_ms`/cancellation are built in. | Partial Python failures leave mutated scenes half-applied with no transactional rollback, no optimistic revision guard, and no native staging token or structured repair diagnostic. |
| **Footprint & speed** | Single stripped native Rust binary (**~21 MiB** Linux distribution build with external art), headless with zero display server or 300+ MB runtime. Instant **~1 ms** cold open; **12.8× faster** median warm edit-save-GLB on 12 matched scripted designs (**2.10 ms vs 26.86 ms**); ~140× faster cold build on the Switch pilot (9.16 ms vs 1,292 ms). | Heavy desktop installation (~300+ MB) with ~1.3 s cold startup per background process and higher warm edit-export latency; requires managing subprocesses or custom resident sockets. |
| **Command compactness** | Declarative commands and procedural recipes keep prompts small (**29 vs 200 tokens** on the 20-plank fixture; **26 vs 4,245 tokens** with `kit`/`fx` recipes; 24 lights in 1 batched call vs 24). | Boilerplate-heavy `bpy`/`bmesh` scripts consume significantly more context tokens per edit and multiply retry cost on syntax or context errors. |
| **Fail-closed verification** | Quantitative checks run *inside* the edit batch and reject defects before commit: `require`, `studio_check`, `glb_check`, `export_cost`, `diagnose`, `intersections`, `uvcheck`, `seamcheck`, `tangentcheck`, `pbrcheck`, `projectioncheck`, `texrepair`, `partclear`, `sweepjoint`, `panelgap`, `joinreport`, `bodydeviation`, `lightleak`, `cabinfit`, `strain`, `strainsweep`, `drift`, `loopcheck`, `ikcheck`, `deformcheck`, `skincheck`, `wheelcheck`, `organcontact`, `fxcheck`, `fxexposure`, `lockview`, `viewdiff`, `probeview`, `examine`. | Agents must write ad-hoc Python audit scripts or rely on repeated visual renders and blind trial-and-error to detect non-manifold cuts, stretched UVs, clipping highlights, or bad loop velocities. |
| **Triangle limits** | `budget S N` brings a whole model to at most N triangles in one command, down to a few hundred. Parts that touch share one skin, small parts move into the picture below them, and spokes, chains and fur become see-through cards. Each attempt is scored against the original and the closest one is kept ([a whole model inside a limit](#a-whole-model-inside-a-limit)). | The Decimate modifier works per object by ratio. Vanishing parts, baking lost detail and building cards are separate manual steps or scripts. |
| **Spatial ground truth** | Plain-text, git-diffable `.forge` command journal with exact meter coordinates (or physical `mm`/`cm`/`in` via `units`/`sized`) and stable names. Instant copy-on-write `undo`/`redo` (~3 ms p95 on 268k+ tri assets). Exact queries (`inspect`, `bounds`, `list`, `pointread`, `pickview`, `probeview`) eliminate spatial guessing: **6/6** correct edits (558 ms median) with coordinates vs **3/6** (1,721 ms) with preview images alone in the local vision-model trial. | Binary `.blend` state hides exact coordinates unless queried via custom Python; spatial hallucination from viewport images alone causes repeated positioning retries. |
| **Game & Roblox delivery** | Turnkey per-mesh 20,000-triangle sealed partitioning (`studio_check`/`studio`), single-joint rigid & playback GLB batching (`deliver` with `edit`, `playback`, `joint`, `gpu` instancing + `snorm16` quantization + `meshopt` compression + DDS mips), MikkTSpace tangents, multi-channel & cavity bakes (`multibake`, `cavity`, `layerbake`), native Roblox FX & offline `JoltCAD.lua` plugin, and target-profile bundles for Roblox, Unity, Unreal, Godot and WebGL (`interchange game`). | Requires manual mesh splitting, custom Python export scripts, third-party add-ons, and manual Roblox/engine prep; no built-in per-mesh 20k sealed splitter or Roblox EditableMesh/FX bridge. |
| **Full 3D + CAD pipeline** | Primitives, polycage topology & selective `fillet`, live CSG, 3D NURBS/Bezier curves/ornaments/arrays, SDF `fleshblend`/sculpt/retopo/groom organics, Class-A `bodypatch` panels & mechanisms, multi-UDIM UVs/paint/projection, layered optical PBR, IK/FK/secondary/wheel/corrective rigs, motion LODs, GPU compute, art style recipes with one-command surfaces, a GPU path tracer with studio and daylight setups (`photo`, `film`), a seeded CPU HDR reference path tracer, plus optional CLI workers for OpenCASCADE B-rep CAD (`precision`), parametric dependency graphs (`designflow`), lossless round-trips (`interchange`), and blind review (`evaluation`). | Broad general-purpose DCC (Geometry Nodes, arbitrary Cycles/EEVEE shader node graphs, compositor, Grease Pencil, VSE), but lacks native B-rep STEP CAD, fail-closed batch contracts, or built-in Roblox delivery. |

**Honest scope & Blender interoperability.** JoltCAD does not embed arbitrary Blender Cycles/EEVEE shader node graphs, Geometry Nodes, Grease Pencil, or video compositing. `photo` and `film` render finished pictures without Blender. When external lookdev, compositing, shaped smoke, hair or artist hand-finishing is needed, `export` outputs standards-compliant glTF 2.0 GLBs (with `KHR_materials_*` extensions, skins, clips, tangents and panels) and `joltcad interchange bridge` / `merge` / `validate` provides bidirectional `.blend` round-trips with explicit loss and conflict reports. See [GLB and Blender handoff](#glb-and-blender-handoff) and [Portable interchange](#portable-interchange).

### Complete 33-group tool map

Read [Complete JoltCAD 1.4.0 tool reference](#complete-joltcad-140-tool-reference) for **every single one of the 476 commands** (exact signatures, arguments, AI call patterns, and concrete advantages vs Blender), plus every CLI subcommand, MCP preview mode, optional Python worker, and Studio bridge.

| # | Capability group | Commands | Scope & representative tools | Deep-dive guide |
|---:|---|---:|---|---|
| 1 | `geometry` | 16 | Primitives, profiles, sweeps, lofts, smooth limbs and curved sheets, extruded Inter text & indexed meshes (`box`, `extrude`, `lathe`, `sweep`, `taper`, `loft`, `limb`, `sheet`, `leaf`, `text`, `mesh`) | [Geometry](#geometry-reference) |
| 2 | `optimization` | 4 | Subdivision, Catmull–Clark smoothing & budget decimation (`subdivide`, `catmull`, `decimate`, `character`) | [Optimization](#surface-refinement-and-triangle-budgets) |
| 3 | `animation` | 21 | Skeletons, rigid/smooth skinning, weight pins, clips, key reduction, drift/strain checks & clip matching (`joint`, `bind`, `skin`, `clip`, `track`, `reduce`, `drift`, `strain`, `match`, `joinclip`, `pack`) | [Rig & motion](#skeletons-skinning-and-animation-packs) |
| 4 | `scene-fx` | 15 | Solid/Classic/Studio lighting, wall panels, flipbooks, holograms, particles, point lights, beams, waves, presets & FX focus (`lighting`, `panel`, `hologram`, `particles`, `light`, `beam`, `wave`, `fx`, `fxcheck`, `fxfocus`, `fxedit`) | [Effects](#lighting-signs-and-effects) |
| 5 | `document` | 81 | Transforms (`at`/`move`/`rotate`/`scale`/`origin`), materials & PBR maps, kits/mascots, links/sockets/patterns, regions, booleans, UVs/trim/paintmaps, queries, sessions & exporters (`mat`, `pbr`, `kit`, `mascot`, `link`, `socket`, `pattern`, `boolean`, `unwrap`, `require`, `trial`, `export`, `studio`, `trace`, `lod`) | [Contract](#joltcad-140--ai-modeling-api) · [Sessions](#discover-commands-recover-edits-and-measure-latency) |
| 6 | `topology` | 43 | Persistent polygon cages, semantic `pick` predicates, face/edge/vertex tools, selective `fillet`, live `cutlive` booleans, weighted normals, `subsurf`, open `membrane` sheets & staged repair (`polycage`, `cage`, `pick`, `face_edit`, `edge_edit`, `vertex_edit`, `fillet`, `cutlive`, `slot`, `diagnose`, `repair`) | [Topology](#editable-topology-and-live-modifiers) |
| 7 | `texturing` | 26 | Physical `tilemap`/`stripmap`, UV stretch/density gates, seam/island editors, UDIM packing, multi-channel projection `multibake`, signed `cavity`, 3D `stroke` painting, registered AI `texrepair` & `texkit` suites | [Texturing](#physical-texture-authoring-and-review) |
| 8 | `kinematics` | 43 | Control/deform rigs, local `jointframe`, limits, mirroring/templates, 2-bone & spline IK, aim/copy/twist constraints, damped `secondary` physics, `retarget`, `geoskin`/weight brushes, dual-quat/corrective `skinbake`, procedural `wheel` roll, `strainsweep` & `loopcheck` | [Kinematics](#motion-authoring-and-checks) |
| 9 | `profiles` | 2 | Pre-export cost breakdowns (`export_cost`) and multi-profile GLB delivery (`deliver`: `edit`, `playback`, `joint`, `gpu` instancing/quantization/meshopt/DDS) | [Delivery profiles](#compact-glb-delivery-and-cost-estimates) |
| 10 | `paths` | 32 | 3D NURBS/Bezier/arc curves, sections, `skinloft`, `railform` sweeps, `inlaywire`, hierarchical `patharray`, `cagewarp` lattices/bends/shrinks, `bladegrind`, `runecut`, `quillwing`, `gemcut`, `gripwrap` & adaptive `pathlod`/`pathdetail` | [Paths & ornament](#editable-paths-surfaces-and-ornament) |
| 11 | `organics` | 34 | Linked `landmark`/`bodyring`/`muscle` anatomy, SDF `fleshblend`, local `dynpatch`, `retopostrip`/`wrapskin`, `plating` scales, `groom` hair/fur/fins, `webspar`/`wingweb` membranes & `eyelid`/`organlink`/`skinbridge`/`organcontact` | [Organics](#organic-surfaces-and-assemblies) |
| 12 | `sculpt` | 7 | Non-destructive tangent-space sculpt layers & brushes (`sculptlayer`, `sculptstroke`, `sculptset`, `sculptbase`, `sculptfreeze`, `sculptbake`, `sculptinfo`; requires `sculpt` feature) | [Organics](#organic-surfaces-and-assemblies) |
| 13 | `assemblies` | 63 | Physical `units`/`allowance`/`sized`, `datum`/`hardpoint` frames, constrained `mechanism`/`gearlink`/`sweepjoint`/`partclear`, locked `photoguide` calibration, Class-A `bodypatch`/`panelfit`/`panelgap`/`flange`/`cutwindow`/`windowfit` & `bodymap`/`bodysheet`/`lightleak`/`cabinfit` | [Assemblies](#physical-assemblies-and-body-surfaces) |
| 14 | `light-fx` | 10 | Host/socket/surface/bone `fxbind`, seeded branching `fxpulse`, separated core/spill/bloom `fxglow`, `fxlens`, `fxexposure` clipping audit & per-target `fxmap`/`fxreport` | [Attached FX](#attached-effects-glow-and-delivery) |
| 15 | `inspection` | 17 | Repeatable `lookdev` lighting booths, `lockview` cameras/crops/cuts/overrides, `viewdiff`, pixel/surface `pickview`/`markview`/`pinview`/`measureview`, diagnostic heat-map `probeview`, `timecheck` & multi-pass `examine` | [Inspection](#locked-inspection-views-and-visual-feedback) |
| 16 | `finishes` | 3 | Independent `emission` (up to 10,000 strength + map) and full optical `finish` (anisotropy, brush, polish, clearcoat, transmission, IOR, volume attenuation, SSS, sheen, iridescence, flakes, triplanar) + `finish_info` | [Finishes](#finish-a-surface-and-preserve-its-identity) |
| 17 | `layers` | 5 | Reusable mask-blended material stacks (`layer`, `layercheck`, `layerbake` with edge/cavity/noise/direction/height/contact/paint masks), `heightnormal` relief & `microdisplace` | [Finishes](#finish-a-surface-and-preserve-its-identity) |
| 18 | `motion-lod` | 2 | Pose-, silhouette-, seam-, and deformation-preserving animated LOD evaluation & export (`lodcheck`, `motionlod`) | [Rendering & LOD](#choose-a-preview-a-reference-render-or-a-lower-detail-model) |
| 19 | `compute` | 1 | Multi-pass CPU vs hardware GPU compute benchmarking and channel-parity audit (`gpucheck`) | [Rendering & LOD](#choose-a-preview-a-reference-render-or-a-lower-detail-model) |
| 20 | `offline` | 1 | Progressive seeded CPU HDR path tracer with edge-aware denoising, `.pfm` linear output & bounded scattering (`reference`; requires `reference` feature) | [Rendering & LOD](#choose-a-preview-a-reference-render-or-a-lower-detail-model) |
| 21 | `style` | 2 | Art style routing with a recipe and budgets, plus a check that names the misses (`style`, `stylecheck`) | [Styles](#route-a-build-by-art-style) |
| 22 | `dress` | 1 | 28 complete surfaces with metric texture coordinates in one command (`dress`) | [Styles](#route-a-build-by-art-style) |
| 23 | `photo` | 3 | Path traced pictures, transparent icons and camera moves on the GPU with automatic framing and light (`photo`, `icon`, `film`) | [Pictures and films](#finished-pictures-and-films) |
| 24 | `intake` | 4 | GLB, FBX and OBJ files from elsewhere, rebuilt as clean light meshes with baked detail, and cuts through existing shapes (`import`, `remesh`, `carve`, `shells`) | [Game assets](#from-idea-to-game-asset) |
| 25 | `autorig` | 4 | Automatic skeletons, skinning and foot-locked clips for people, four-legged animals and birds, hands that hold and reach (`autorig`, `moves`, `hold`, `reach`) | [Game assets](#from-idea-to-game-asset) |
| 26 | `coat` | 7 | Surfaces by formula, printed SVG artwork, painted looks with edge wear and dirt, carved patterns, shaded facets, textures from an image generator (`shader`, `print`, `coat`, `etch`, `facets`, `viewkit`, `viewpaint`) | [Game assets](#from-idea-to-game-asset) |
| 27 | `nature` | 14 | Trees, rocks, ground, planting and fallen leaves with triangle budgets, fur, feathers, hair and embroidered hems (`tree`, `rock`, `terrain`, `ground`, `plant`, `grass`, `litter`, `scatter`, `settle`, `drop`, `mist`, `fur`, `hair`, `hem`) | [Game assets](#from-idea-to-game-asset) |
| 28 | `critic` | 3 | Floating, flickering, buried or lopsided parts found and located (`mistakes`), clothes that the body pokes through (`tuck`), round things whose corners show (`refine`) | [Game assets](#from-idea-to-game-asset) |
| 29 | `ship` | 1 | Atlas, detail levels, convex collision and FBX or GLB for Unity, Unreal, Godot, Roblox and web (`ship`) | [Game assets](#from-idea-to-game-asset) |
| 30 | `details` | 1 | Finished hardware, building parts, props, gear and creature parts (`detail`) | [Details](#surface-hardware-and-controls) |
| 31 | `script` | 7 | Loops, names, formulas, conditions, commands of your own and random numbers in a batch (`let`, `for`, `if`, `def`, `seed`), finished animals and people (`body`) and houses to walk into (`building`) | [Scripts](#scripts-in-a-batch) |
| 32 | `budget` | 2 | A whole model inside a triangle limit that is always met, from PS1 to high poly, with baked pictures and see-through cards (`budget`, `card`) | [Triangle limits](#a-whole-model-inside-a-limit) |
| 33 | `gears` | 1 | Wheels with spokes and tread, roller chains, sprockets, cassettes and brake discs for any machine (`gear`) | [Game assets](#wheels-chains-and-sprockets) |

**Total: 33 groups · 477 signatures · 476 unique commands** (plus 4 offline CLI Python workers: [designflow](#designflow--parametric-recipes-and-protected-revisions), [precision](#optional-precision-cad), [interchange](#portable-interchange), [evaluation](#offline-comparison-and-blind-review); the [Studio MCP agent](#send-a-preview-directly-to-studio); and the offline [Studio plugin](#joltcad-for-roblox-studio)).

### First result in one call

For an early proportion check, send `{"code":"start box seat 1 .6 .1;bevel seat .02","preview":"quick"}`. The 320 × 256 draft uses interactive shading at [32,22] with fewer shadow samples. Use the full preview for final appearance. The session remembers one committed preview up to 1 MiB. Changing the scene or preview parameters forces a new render. Trials and reference comparisons always render separately. Repeated checks reuse topology validation while still applying the requested triangle budget.

A fresh build can use `{"code":"start kit arch portal palette=dusk;fx glow gate 0 0 0;lighting studio 18","preview":[18,12,0,1.5]}`. The server checks under the write lock that the document is blank, or that you confirmed it earlier, and appends `require`. This works with any ordinary edit batch. It cannot replace a document or run standalone operations. If the user confirms an existing project, drop `start` and include `require` in your normal revision-checked edit.

The hall recipe is described under Modular game environments. For the other three kits use `kit ID tower|portal|bridge [at=x,y,z] [yaw=degrees] [scale=1] [palette=dawn|jade|dusk] [accent=RRGGBB]`. Options use literal `key=value` tokens in any order. Tower takes `tiers=2` (1–4). Its foot has radius 2.5 m with a floor at 0.6 m and tiers 2.4 m tall. Portal takes `radius=1.5` (1–5 m) and faces −Y. Its opening spans twice the radius with an apex 2 m plus radius above the base. Bridge takes `spans=2` (1–6). Its deck runs along X at height zero with length 5 m per span and width 2.6 m. Piers descend 2.4 m. Scale 0.05–100, rotate around Z and translate, in that order. Default origin and yaw are zero. The default palette is dawn. Use a new ID of up to 32 characters. The kit adds named `ID.*` parts, links and five materials. An occupied part or material prefix aborts the batch. Edit generated parts with ordinary commands and inspect actual IDs with `list ID.`.

### Review a design

Initialization and the tool description contain a short art checklist. Ask for `help craft` or one area with `help model`, `help acting`, `help clarity`, `help map`, `help mascot`, `help texture`, `help trim` or `help pbr`. MCP edits and trials can append tips for a mesh above 20,000 triangles, a looping track whose explicit end pose differs from its start, or effects hidden in Solid. The loop test compares absolute quaternion dot below 0.99999 or translation over 1 mm, allowing root travel. Tips leave the scene untouched. Revision and accept tokens stay on the first line.

Use `{"code":"stats","preview":"model"}` for one 640 × 512 PNG. The upper row shows orthographic front and right silhouettes without shadows or effects. The lower row pairs a solid three-quarter view with the saved lighting mode from the same direction. Studio perspective and effects may change the framing. The pose follows `pose`, or samples `play` at zero. A model sheet requires geometry. A failed preview rolls back the edit.

Block in large shapes first. Check whether gaps, limbs and the outline still read at thumbnail size. Inspect extreme poses before committing texture detail. Keep enough geometry around joints. Separate a silhouette problem from a surface problem by comparing the two rows. This follows the stages in [Blender Studio's Rain project](https://studio.blender.org/training/stylized-character-workflow/5d528ea95621b81baba49741/).

### Core verbs at a glance

Ask `capabilities` for the current build's groups, target fallbacks and workload limits. Use `capabilities GROUP` for the extended signatures or `help COMMAND` for one operation. See [sessions and retries](#discover-commands-recover-edits-and-measure-latency) for request IDs, deadlines, cancellation, timing and paged changes.

Brackets mark optional values with defaults. Supply values only. Choose one of the alternatives separated by a vertical bar. Full construction rules and triangle counts are under Geometry reference.

```text
text id width height depth WORDS... [curve=6] (Inter, XY, extrusion Z, curve=2 for small letters in games)
mesh id x,y,z[,u,v] ... / i,j,k ... (closed, zero based)
leaf id length width fold arc [steps=16]
sweep id radiusX radiusY twistDegrees sides x,y,z x,y,z ...
box id x y z [bevel=0 [segments=3]]
cylinder id radius depth [sides=32]
cone id bottom_radius top_radius depth [sides=32]
sphere id radius [sides=32 [rings=16]]
torus id major_radius minor_radius [sides=48 [tube_sides=12]]
extrude id depth [smooth] x,y x,y x,y ...
lathe id sides [smooth] radius,z radius,z ... (outline from the bottom up, flats and hollow walls allowed)
tube id radius sides [smooth] x,y,z x,y,z ... (last point = first point closes a ring)
taper id z,w,d[,x,y] z,w,d[,x,y] ... (ascending z)
loft id [smooth] z:x,y:x,y:x,y z:x,y:x,y:x,y ... (ascending z, matched simple rings. smooth, here and in extrude, lathe and tube: one curve through a few points, a point twice stays a corner: car body, hull, helmet, vase, window, rim)
limb id sides x,y,z,r[,high] x,y,z,r[,high] ... [up=x,y,z|from=x,y,z] (smooth through all points and radii, round ends, r=0 is a tip: body, leg, neck, tail, horn, branch, bottle. r,high = half width across and half height)
sheet id thickness row row ... (row = x,y,z/x,y,z/.., same count, smooth both ways, a point twice is a hard corner: wing, cloth, awning, sail, ear, car panel)
subdivide id [levels=1 [crease=180]]
catmull id [levels=1 [crease=180]]
decimate S target|50% [polish=1]
character id [target=20000 [polish=1]]
joint id parent|- x y z (first root at 0 0 0)
bind id|prefix* joint
skin id|prefix* radius [joint...]
unbind id|prefix*
weights region
pin region joint=weight [joint=weight...]
unpin region
clip name seconds [loop|once]
key clip joint second rx ry rz [dx dy dz]
track clip joint t,rx,ry,rz[,dx,dy,dz] ...
unkey clip joint second
reduce clip new [degrees=.08 [mm=.2 [protect_second...]]]
drift clip candidate [fps=48 [max_mm]]
strain clip [second [max_percent]]
match source cut target|@pack [fade=.2 [fps=30]]
joinclip new source cut target|@pack [fade=.2 [fps=30]]
pack name clip...
rig [joint]
clips
packs
keys clip [joint]
lighting solid|classic
lighting studio [clock=14 [brightness=2 [ambient=646978]]]
panel id target front|back|left|right|top|bottom file.png [opacity=1 [cols rows fps]]
hologram id file.png x y z width height [RRGGBB=FFFFFF [cols rows fps]]
particles id fire|smoke|sparks x y z [rate [life [speed [size [RRGGBB [sprite.png]]]]]]
light id x y z RRGGBB range [brightness=1]
beam id x1 y1 z1 x2 y2 z2 width RRGGBB [end_width [end_RRGGBB [bend=0 [speed=0 [opacity=1]]]]]
wave id x y z radius RRGGBB [width [duration=1 [delay=0 [period=0 [opacity=1]]]]]
fx id gate|beacon|fountain|halo x y z [scale=1 [RRGGBB]]
fxcheck id|prefix* [second=0 [az=32 el=25]]
fxfocus primary support [factor=.35]
fxedit id|prefix*|* move dx dy dz | speed factor | tint RRGGBB
asset file.png image_id|-
unfx id|prefix*|*
effects [id]
assets [offset]
append @x,y,z ^rx,ry,rz :mat to shapes/copy. Z up, m, XYZ degrees
pbr material|@S rough.png|- metal.png|- normal.png|-
pbrcheck S [strict]
subsurface material weight radius_m [RRGGBB=FFFFFF]
mat name RRGGBB [metal=0 [rough=.48 [oak|linen|brushed|checker|mossTeal|file.png]]]
at|move|rotate|scale id x y z (absolute except move)
camera id eyeX eyeY eyeZ targetX targetY targetZ lens_mm sensor_mm width height [EV] | camera id auto|PART[*] [view=hero lens=60 size=1600x1200 pad=.07 ev=0]
cameras [id]
bake low high size cageMeters [padding=4] (project tangent normals to low UVs)
maps mat normal.png rough.png metal.png (use - to omit a channel)
wear mat seed size amount (seeded brushed wear on plain material)
paint id mat
uv id u v [du dv] (relative)
bevel id|prefix* radius [segments=3] (convex solids, 1..16)
deform id bend|twist degrees (along local Z)
shade id|prefix* angle_degrees (0 flat)
reshape id shape args...
copy src dst [@x,y,z] [^rx,ry,rz] [:mat]
link src dst [@x,y,z] [^rx,ry,rz] [:mat]
kit id tower|portal|bridge|plaque|door|clock|hall [key=value ...]
mascot id [restyle] [key=value ...]
viewpoint eyeX,Y,Z targetX,Y,Z fovDegrees | off
pattern src|prefix* dest line|grid|ring|path args...
links id
unlink instance
socket id name type fx fy fz (local bounds fractions 0..1)
sockets id
snap child socket parent socket
unsnap child
loops id x|y|z min|max|level
region name id x|y|z min|max|level [seedX,seedY,seedZ]
region_info [name]
offset region dx dy dz
unregion name
mirror src dst x|y|z | S x|y|z (every part of S, copies are NAME.m)
array src total dx dy dz (incl src, copies src.1, src.2, ...)
radial src total [arc=360] (world Z, incl src)
boolean target union|difference|intersect tool ... (consumes the tools, takes lists: holes.*)
delete id ...
list [prefix] [offset]
inspect id
bounds [id|prefix*]
materials [name]
origin id x y z (world pivot, bake local offset)
require [triangle_budget] (abort if check flags issues)
check [triangle_budget]
stats
capabilities [group|command [offset]] (versioned JSON)
help [command] (also design/preview/run/view/workspace/workflow/shots/mcp/game/motion/atlas/optimize/effects/craft/model/acting/clarity/map/mascot/texture/trim/pbr/mossbell/camera)
unwrap S [size=1024 [padding=4]]
paintmap S texture.png [padding=4 [size]]
seamcheck S [max_delta]
trim S|@id material row rows [repeat=1 [padding=2]]
uvflip id u|v|both [island index...]
play clip
pose clip second
rest
glb_check [panels=SECONDS|panels=off] [target=glb|studio|frames|trace|static] [fx=S] [offset=N]
studio_check [limit=20000]
Session commands (alone)
workspace [look subject ..] (MCP: realistic vehicle, semi person clip. The manual comes cut to that job)
project continue|new (MCP only, continue needs rev)
build NEW.forge SOURCE.jolt
trace camera NEW.png samples seed [lightRadius=.1]
lod selector NEW_FOLDER targetTris ... (static GLBs)
shots folder fps width height t,az,el,zoom[,panX,panY] ...
start batch... (MCP only, blank or confirmed project + automatic require)
trial batch... (preview edits without saving)
accept token (MCP only, save last draft on its original revision)
resume token #N command ... (MCP only, correct single commands of the batch that failed with this token, #+ adds one)
source [offset]
changes [@token] [offset [limit=32]]
receipt OP_ID
export name.glb [clip|@pack] [panels=SECONDS|panels=off] [fps=1..240] [images=png|jpeg]
studio folder [limit=20000 [clip|@pack]]
uvkit S folder [size=1024 [padding=4]]
frames clip|fx:SECONDS folder [fps=24 [width height [az el]]]
undo (rev required)
redo (session only, rev required)
clear (rev required)
Use prefix* with at/move/rotate/scale/paint/delete. Separate by ; or newline. // comment.
```

## Migrating a 0.3 project

The executable, Cargo package and MCP tool are now named `joltcad`. Replace `tesseralto` in paths, tool calls and Rust imports. Start the updated server on the same document and refresh the MCP tool list. If you installed 0.4 in a new folder, keep the original absolute scene path to preserve your edits. Files retain their `.forge` extension and journal.

## Migrating a 0.2 project

1. Rebuild with `cargo build --locked --release`. The current launcher is `./joltcad`. Replace `./codex-forge` with `./codex-joltcad` for the optional Codex launcher.
2. Update the MCP command path from `forge` to `joltcad` and change calls to use the advertised tool name `joltcad`. Keep the `mcp` argument and your existing scene path. Restart the client and refresh its tool list. Embedded Rust callers now import `joltcad::Scene` in place of `forge_cad::Scene`.
3. Open the original `.forge` file in place with its texture files. The document extension, undo marker and `forge.uvkit.v1` interchange identifier remain stable. Large scenes saved with 0.3 may exceed the limits in older builds.

For world-scale projects use the file as a shared source and send compact edits to named parts. A document may be 4 MiB while the maximum size of a single `code` argument stays at 64 KiB. A compact `stats` or `require` request can inspect the full scene. For a new generated model, use `build` to avoid splitting large sources across requests.

## Exact wire and file contract

### MCP

Launch `joltcad mcp PATH.forge` once as a local subprocess. Direct stdout is reserved for one UTF-8 JSON-RPC 2.0 object per line. Negotiate MCP 2025-11-25 via `initialize`, send `notifications/initialized`, then `tools/list` and `tools/call`. Compatible basic requests also accept versions 2024-11-05, 2025-03-26 and 2025-06-18. Supports `ping`. There is one tool and no HTTP port, remote service, prompts, resources or access to other programs. [Scripts](#scripts-in-a-batch) in a batch only unfold into commands. Requests execute serially. No cancellation of an active mesh computation. EOF stops the process.

```json
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"joltcad","arguments":{"code":"stats;list"}}}
```

**Task lifetime.** The first ordinary tool call opens a task for this connection and file. Pauses, failed edits and retries keep it open. End it with `done` or `cancel`, alone or as the last command of a batch. These MCP controls are idempotent and cannot be combined with `replace`. They return `rev=HEX task=done` or `rev=HEX task=cancel` using the last session revision, without reading the file, editing it or changing undo history. Neither interrupts a running computation. Disconnecting ends only that client's task. Discovery, ping, workspace and project selection do not begin a task. Before the first document load the revision field on a finish reply is `none`.

| Argument | Type and effect |
|---|---|
| `code` | Required string, ≤65,536 UTF-8 bytes. Empty input returns stats. One batch, or [several steps](#discover-commands-recover-edits-and-measure-latency) of edits and file outputs that may end in `done`. |
| `rev` | Optional string of 16 lowercase hex digits from the last response. Equality precondition checked against current document text before execution, including reads. Required for clear, undo and replace. |
| `replace` | Boolean, default false. With true, compile the batch from an empty scene, discard old history on success and commit only new edits. Requires at least one edit. Back up the old source first. |
| `op_id` | Optional retry ID for this operation. Use `receipt ID` to recover a result. |
| `deadline_ms` | Optional integer wall time from receipt, from 1 to 3,600,000 milliseconds. |
| `metrics` | Optional boolean. Returns stage durations in `structuredContent.timings`. |
| `client_ms` | Optional object containing measured generation, transport, queue, return or user-to-send durations. See [timing fields](#discover-commands-recover-edits-and-measure-latency). |
| `preview` | Optional `"draft:CAMERA:SECONDS"` for [low-cost shading](#choose-a-preview-a-reference-render-or-a-lower-detail-model), `"inspect:LOCK:PASS"` for a [locked inspection](#locked-inspection-views-and-visual-feedback), `"quick"` for a 320 × 256 orbit at [32,22], `"review:CAMERA"` or `"review:CAMERA:reference.png"` for a comparison strip (see Saved views), `"model"` for a model review, `"material"` for day, dusk and data maps, `"view"` for the saved viewpoint, `{"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}` for a fixed camera, or [azimuth, elevation] in degrees or [azimuth, elevation, seconds] with a finite, nonnegative time. Use [azimuth, elevation, start, end] for four equally spaced samples on a 2 × 2 sheet, left to right, top to bottom, including endpoints. Require 0 ≤ start < end. Otherwise time defaults to zero. Adds one opaque PNG, 640 × 512 except for quick, draft, inspection and comparison strips, after staging and before publication. Default is text only. Invalid angles or time cancel the batch. |

A successful scene call returns `result.content[0].text` containing `rev=HEX` and either query output or stats. The optional second block has `type=image`, `mimeType=image/png` and base64 `data`. Render this using the client's image channel. Feeding base64 back as plain text is wasteful. Tool failures return `isError=true` with text. RPC errors include −32700 for bad JSON, −32600 for invalid requests, −32601 for unknown methods and −32602 for unknown tool. Use string or integer request IDs. Omit the ID for notifications, which do not execute edits. Keep each frame within 1 MiB including the newline. An oversized line is discarded through the next newline with error −32600. The session stays open. Don't assume a timed-out write failed. Read the revision and source before replaying a relative operation.

### CLI

Run from the application directory. On Windows, substitute `.\joltcad-cli.exe` for `./joltcad` and keep `JoltCAD.exe` for the graphical viewer. On macOS, use the executable launcher beside the app. Every platform starts each new window in a fresh blank file under `~/JoltCAD/Projects` unless given a specific scene. Explicit paths are relative to the caller's directory. Use `cargo build --release --locked` for source builds.

| Command | Meaning |
|---|---|
| `./joltcad` | Create a fresh project in a new viewport. Select File → Open demo to load the car. |
| `./joltcad capabilities [GROUP_OR_COMMAND [OFFSET]]` | Inspect this build’s supported commands and limits as JSON. |
| `./joltcad gpu` | Probe the hardware adapter with a visibility and shadow draw. |
| `./joltcad update [--check]` | Official downloads only. Verify the release record and stage an update for next launch. With `--check`, check availability without downloading the package. |
| `./joltcad workspace` | Print the active project path, or the headless path if no window is open. |
| `./joltcad view [SCENE.forge]` | Watch the named document or start a fresh one. |
| `./joltcad proof SCENE.forge FRAME.png [--camera ID] [--check]` | Open a split comparison window against a local reference or Studio capture, or print headless `meanAbsoluteRgbError` with `--check`. |
| `./joltcad mcp [SCENE.forge]` | Persistent local standard I/O server. Follows the last focused window unless given a path. |
| `./joltcad run SCENE.forge [--rev HEX [--replace]] CODE` | One session request. Quote the code as one argument, or use `-` to read stdin. Prints the text result. Errors go to stderr and exit nonzero. |
| `./joltcad build NEW.forge SOURCE.jolt` | Validate and create a new project. The CLI accepts `-` for UTF-8 commands on stdin. |
| `./joltcad shots IN.forge NEW_FOLDER fps width height KEY KEY ...` | Render a camera sequence using saved playback and lighting. See Camera sequences. |
| `./joltcad render IN.forge NEW.png CAMERA_ID` | Render a new PNG from a saved `camera` ID. |
| `./joltcad render IN.forge NEW.png [width height [azimuth elevation [seconds]]]` | Output a new PNG from an orbit angle or the saved `viewpoint`. Defaults 1280 × 960, 32°, 25°, time zero. |
| `./joltcad export IN.forge NEW.glb [clip\|@pack] [panels=SECONDS\|panels=off] [fps=1..240] [images=png\|jpeg]` | Write the whole evaluated scene with selected animation(s) or all by default. No existing file is overwritten. |
| `./joltcad studio IN.forge NEW_FOLDER [limit [clip\|@pack]]` | Partition for Studio and write a local delivery folder with one GLB per clip or one static GLB. Studio mode or attached effects add Effects.json and the native effects importer. |
| `./joltcad uvkit IN.forge 'S' NEW_FOLDER [size [padding]]` | Write aligned UV painting references for a selector. |
| `./joltcad frames IN.forge CLIP NEW_FOLDER [fps [width height [az el]]]` | Render a camera-stable PNG sequence. Use fx:SECONDS instead of a clip name for timed effects with the current scene playback. |
| `./joltcad designflow\|precision\|interchange\|evaluation [args...]` | Launch one of the four optional offline Python 3.11+ CLI workers (parametric recipes, OpenCASCADE B-rep CAD, portable interchange, or paired evaluation). |
| `./joltcad --version` / `-V` | Print the installed engine version (`joltcad 1.4.0`). |
| `./joltcad help [topic]` | Show grammar or a signature. `-h` and `--help` show full help. |

### Find the active file

When local paths are needed, send `{"code":"workspace"}` alone. The session returns `rev=HEX` followed by JSON with `scene` (absolute path), `launcher` (local CLI executable) and `version`. The caller will see local paths, which may include a username. Keep them out of shared logs. Pass paths as separate arguments. Avoid hardcoding a numbered update folder. The top-level CLI `joltcad workspace` prints the last focused viewport’s document. With no viewport, a default headless server uses `~/JoltCAD/Projects/Headless.forge`.

MCP includes `summary` for existing files with totals and up to six object or effect names. It adds `routing` (active or pinned) and `project` (blank, ask or confirmed). A server started with a specific path is pinned. A default server follows the last focused viewport. After switching files, refresh `workspace` before sending edits. A new MCP connection to a nonempty document requires explicit confirmation before modifying it. Queries, trials and separate outputs leave the source intact.

- When `project` is `ask`, show the user the filename and ask whether to continue it or start a fresh project. Do not select on the user's behalf.
- To continue after their approval, send `{"code":"project continue","rev":"HEX"}` with the current revision. A stale revision requires a fresh check. Every new connection checks again.
- To start fresh, send `{"code":"project new"}`. This creates another blank numbered file and opens it in the active viewport. Headless and explicitly pinned sessions switch only their own MCP target. Inspect the new path in the reply.
- The client presents the question. The server checks the revision and command. File locks coordinate local writers. CLI and direct Rust edits do not use the MCP consent step.

### Create a separate project

Use `build NEW.forge SOURCE.jolt` as a standalone MCP or session call. Both arguments are sibling filenames in the active project directory. Use ASCII letters, numbers, period, underscore or hyphen, up to 128 characters with no leading period. The source must be a regular UTF-8 file up to 4 MiB. Write it locally and send only the two filenames. The CLI accepts explicit paths. Place all referenced PNGs beside the **new** project.

The engine evaluates up to 65,536 scene commands from an empty scene. Use the ordinary scene language, without session commands. At least one edit is required. JoltCAD enforces the same final mesh checks as `require`, strips comments and queries, and atomically publishes the edit log as a new file. Existing destinations are refused. The initial build has no undo marker. Keep the generator as editable source. Further edits use normal undo history.

A successful MCP call returns `rev=ACTIVE created_rev=NEW` followed by the mesh report. The connected file, revision and undo history stay unchanged. The CLI response starts at `created_rev`. Open the new document explicitly with `joltcad view NEW.forge` or start `joltcad mcp NEW.forge` for continued editing. For example, save `box part 2 1 1;require` as `assembly.jolt`, then send `{"code":"build Assembly.forge assembly.jolt"}`. Use a fresh name for each build. Omit `preview` and `replace` for both `build` and `shots`.

### Language and state

Commands use lowercase verbs. Names use 1–64 ASCII letters, digits, underscore, dot or hyphen. Separate namespaces for materials and objects. New objects require unused IDs. There is no hidden selection or cursor. Transforms remain independent until you attach sockets. Joints have explicit parents. Identifiers and numeric tuples have no spaces. Numbers parse as finite f32 with magnitude ≤1,000,000 unless a narrower range is given. Decimal and exponent notation work. Integer counts use unsigned base 10. Optional arguments always trail required ones. Brackets indicate syntax only.

A geometry command creates a sealed local mesh with position, normal, UV and triangle indices. The scene stores an independent translation, rotation, scale and material name per object. The default matrix is identity. A point maps to world space as `T · Rz · Ry · Rx · S · p` using column vectors. Positive rotations follow the right-hand rule. All rotations use degrees. Scale precedes rotation. Scale and rotation act about the local origin. Positions are limited to ±1,000,000 per axis. Rounding becomes visible far from the origin. Use realistic dimensions near zero.

Scene limit is 32,768 objects, 2,000,000 displayed triangles including copies, 512 materials including default and 256 MiB of unique decoded texture bytes across named materials (one byte per roughness or metalness pixel, three for color or normals). When painting needs more, the largest generated pictures are halved and the reply says so. Input documents hold at most 4 MiB and 65,536 nonempty commands. Query text within a batch is limited to 32 KiB. Edits are staged on a copy of the object and material tables. Existing geometry and textures are reference-counted. An ordinary copy detaches when edited. Explicit links follow their source mesh. Material updates by name propagate to all users. Successful edits append a normalized line to the scene with a reserved `// forge:batch` marker. The marker occupies its own line. For sources without a trailing newline, a second reserved line `// forge:no-eol` lets undo restore the exact text and revision. Read-only scenes reject edits. On Unix, new scene files default to owner-only access and edits preserve existing mode bits subject to the process umask. Queries and input comments are omitted from new lines. Human-authored comments elsewhere remain. A hand-written file is a replayable program. Keep session-only commands out of it.

The document is the authority. Cooperative writers use a sibling `.forge.lock` advisory lock, compare source again before commit and sync the staged file before renaming it. A busy writer returns a retryable error. Ordinary text editors can race this protocol. Use one writer when possible. The revision is a noncryptographic FNV-1a fingerprint of the source bytes. It is neither an authorization token nor a version counter. Reverting text can restore an older revision. Keep external images immutable and version filenames because the revision excludes their contents. Changing an image in place requires reloading the session and refreshing the viewer. Use a trusted working directory, especially for imported programs and textures.

## Previewing a change

Prefix any ordinary batch with `trial` to evaluate it against the open document. Include before and after queries in the same call. The answer gives the **unchanged** revision, trial stats and query results. An optional `preview` shows the draft. This leaves scene state, saved text, undo history and playback untouched. Trial is a session prefix. It cannot wrap `replace`, file outputs or other session commands. The word counts wherever it stands in the batch.

```json
{"code":"trial bounds bay;reshape bay box 2.4 .2 3;bounds bay;links bay;require","preview":[32,25]}
```

On MCP, an editable draft returns `accept TOKEN`. Send that exact command to revalidate the saved instructions and commit them in one undo step. No need to regenerate the batch. Only one draft is retained per connection. Another trial, a successful edit, an observed source change, switching projects, `done`, `cancel` or disconnect clears it. Queries alone have no draft. Tokens cannot authorize work on an unconfirmed project. `resume TOKEN` is different: it corrects a batch that [failed](#discover-commands-recover-edits-and-measure-latency). Accept checks staged artwork against the draft. Keep existing image files immutable as described above. On the CLI, repeat the batch without `trial` using the returned `rev`. If the document changed, read the new revision and inspect the affected objects before trying again. A failed guard discards the batch. Queries and guards run at submission time and are omitted from the saved program.

## Edits

In the table, `S` is an exact object ID or a pattern: `leg*`, `*.leg`, `arm*.bolt`. `*` alone means all objects, and commas join several, as in `leg*,arm,*.bolt`. Empty matches fail. Matching is literal, case-sensitive and sorted by ID. Every other object argument requires one exact name.

| Syntax | Operation and constraints |
|---|---|
| `at S x y z` | Set each world origin to the same point. A prefix here collapses spacing. Use move to preserve spacing. |
| `move S dx dy dz` | Add a world-space displacement, regardless of rotation or scale. |
| `rotate S x y z` | Replace each local XYZ orientation about its own origin. To orbit copies around world Z, use radial. |
| `scale S x y z` | Replace local multipliers. Each magnitude must be 0.00001–1,000,000. Negative entries reflect axes. Nonuniform scaling also stretches bevels. |
| `origin id x y z` | Relocate the pivot to world coordinates without moving visible vertices. Bakes the inverse-transformed offset into local positions. Each result coordinate must stay within ±1,000,000. A pivot edit that collapses or reverses a triangle fails atomically. UVs and normals stay fixed. A later reshape builds around this new origin. |
| `reshape id shape args...` | Replace one mesh using the generator's arguments after its ID. Preserve object name, transform and material. Discard old UV edits, shading edits, pivot offsets inside the mesh and boolean cuts. No suffixes. |
| `copy src dst [@x,y,z] [^rx,ry,rz] [:mat]` | Snapshot the source. Share geometry until changed. Optional suffixes replace individual fields. Scale always carries over. |
| `mirror src dst axis`, `mirror S axis` | Reflect the entire posed object across the world plane perpendicular to x, y or z through zero. Keep the source. Implemented with a reflected translation, conjugated rotation and one negative scale factor. Without `dst`, every part of `S` gets a copy named `NAME.m`. |
| `array src total dx dy dz` | Create total−1 copies in world space at source + i × step for i=1…total−1. Names are src.1, src.2, etc. Total 2–32,768. Duplicate names or exceeded limits roll back the batch. |
| `radial src total [arc=360]` | Same naming and count. Rotate position and orientation about world Z by i × arc / total degrees. Upper endpoint excluded. Negative arcs reverse direction. Offset the source from the axis first. |
| `boolean target mode tool ...` | Combine distinct objects as transformed closed solids. Modes `union`, `difference` (target minus tool), `intersect`. Several tools and patterns such as `holes.*` work one after the other. Consume the tools on success. Target retains transform, name and material. See details below. |
| `delete S ...` | Remove matched objects and panels attached to them. Copies linked to a deleted source keep their shape and are named in the reply. Materials and world-space effects remain defined. |

### Procedural assemblies

Use `pattern src dest LAYOUT` for one independent part or `pattern kit.* dest LAYOUT` for a set. The original is placement zero. Further IDs are `dest.1`, `dest.2` and so on. For a prefix selector, append a dot and the matched suffix. For example `kit.cap` becomes `row.1.cap` with `pattern kit.* row line 4 2 0 0`. Generated objects follow the original mesh and sockets. Each has its own transform and material assignment. Pattern creation omits rig bindings, attachments and effects. Use `unlink` to detach an individual copy.

| Layout | Placement |
|---|---|
| `line total dx dy dz` | Add the nonzero step times the placement index to each source position. |
| `grid nx ny dx dy [dz]` | Repeat on X then Y, with X changing fastest. Each repeated axis needs a nonzero step. With `dz` the rows climb, so `grid 4 3 .5 0 .4` fills a wall. |
| `ring total [arc=360 [cx,cy,cz]]` | Rotate positions and orientations around Z through the chosen center, default origin. Step is arc divided by total, so the endpoint is excluded. Nonzero arc within ±360°. |
| `path total x,y,z ...` | Trace offsets from an implicit 0,0,0 through 1–512 points. Equally space by total path length and include the end. Keep orientation. Adjacent points must be more than 0.000001 m apart. |

Use at least two placements including the original, up to the scene limits of 32,768 objects and two million triangles. Name collisions, invalid IDs or excessive totals reject the whole batch. For a new layout, delete just the generated prefix and repeat the source. In the following example a single shape edit changes all eight shafts.

```text
taper kit.shaft 0,.45,.45 2,.32,.32
box kit.cap .55 .55 .12 @0,0,2.06
pattern kit.* row grid 4 2 2 4
reshape kit.shaft taper 0,.52,.52 2,.32,.32
links kit.shaft
require
```

### Linked components and sockets

A `copy` is a snapshot. A `link` follows a single source. Here three wall sections expand from 6 to 9 meters. The center stays at the origin and one end stays red.

```text
mat red B64832
box bay 2 .2 3
socket bay left wall 0 .5 .5
socket bay right wall 1 .5 .5
link bay west :red
link bay east
snap west right bay left
snap east left bay right
links bay
reshape bay box 3 .2 3
sockets west
bounds
require
```

| Command | Behavior |
|---|---|
| `link src dst [@x,y,z] [^rx,ry,rz] [:mat]` | Use an independent source. Copy its starting transform and material and follow its mesh, including UVs, shading and local edits. Each instance has its own transform, material assignment and rig binding. All triangles count against the scene budget. |
| `links id` | Show the source and sorted instance IDs for either a source or an instance. Check this before a shared edit. |
| `unlink instance` | Keep its current geometry and sockets as a snapshot. Existing socket attachments stay active. |
| `socket id name type fx fy fz` | Add a typed anchor to a source and its links. Each fraction runs from 0 at the local mesh minimum to 1 at the maximum on that axis. A midpoint uses .5. Use distinct names, up to 64 per object. Types follow object ID rules. |
| `sockets id` | List socket names, types, world positions and any parent connection. |
| `snap child socket parent socket` | Align two sockets of the same type by translation. Replace the child’s previous attachment. The child keeps its own rotation and scale. Solves parent first after geometry or transform changes. A cycle, invalid coordinate or gap over 1 mm cancels the batch. |
| `unsnap child` | Disconnect and keep the current transform. Use before `at` or `move` on a child. |

Edit geometry through the source. Detach before changing a shared pivot or unwrapping an atlas. Delete all dependents with the source or detach them first. Socket placement uses the rest mesh. Rig animation does not solve socket constraints. Export bakes the resulting mesh and transform. Keep the `.forge` document to revise the connections.

### Boolean behavior

The pure Rust boolmesh backend receives world-space triangles, merges coincident positions, corrects reflected winding and computes in double precision from f32 inputs. Limit 20,000 input triangles per operand. Empty, invalid or failed solids cause a tool error. Nearly coincident faces, self-intersection, very thin features and tangent contact can fail. Extend a through-cutter beyond both faces. Duplicate the cutter first if it is needed again. Output is triangulated back in target-local coordinates. It receives flat normals and dominant-axis planar UVs, one repeat per local unit. Old UV seams and custom normals do not survive. Reapply `shade` and `uv` as needed. Check the cut visually.

```text
box plate 2 1 .2 .025
cylinder hole .18 .4 48 @.48,0,0
mirror hole other x
boolean plate difference hole
boolean plate difference other
shade plate 35
require 2000
```

### Materials, normals and UVs

| Syntax | Semantics |
|---|---|
| `mat name RRGGBB [metallic=0 [roughness=.48 [texture]]]` | Define or replace a named opaque material. Optional leading # on six sRGB hex digits. Convert channels to linear RGB. Both factors are 0–1. Omitted texture removes any old one. Built-in `default` starts at linear RGB (.65,.65,.65), metal 0, roughness .48. |
| `paint S name` | Assign an existing material to each whole object. Split parts for multiple finishes. |
| `uv id u v [du dv]` | Set each existing UV to (oldU × u + du, oldV × v + dv). Both offsets default to zero. Repeated operations compound. Negative multipliers flip. Zero collapses a dimension. Results must stay within ±100,000,000. |
| `shade id degrees` | Rebuild split normals from local geometry. Zero makes flat faces. Up to 180 blends incident triangles at exactly coincident points whose normal is within the threshold of the current face. Corner angles weight the sum. Maximum 1,024 incident corners. Preserves UVs and triangle count. |

Texture is one of the twelve built-in images from `help mossbell`, `oak`, `linen`, `checker`, `brushed` or a sibling PNG basename. Procedural patterns are deterministic 512 × 512 grayscale color multipliers. Oak has lengthwise grain, linen has a woven pattern, checker has 8 × 8 squares and brushed has fine striations. Patterns do not create displacement or normal maps. PNG input must be a regular, nonsymlink file up to 64 MiB with each side ≤4,096. Use opaque 8-bit RGB, opaque RGBA or grayscale. Palette inputs expand before checking. Animated PNGs are unsupported. Basenames use the ID character set, ≤128 bytes, may not start with a dot and must end with lowercase .png. Sampling repeats. Use white `FFFFFF` to preserve image albedo. Color tint multiplies decoded texture in linear light. Preview lighting is approximate.

## Queries and quality gates

Queries see all preceding edits in a batch. They are silent on replay of a saved session log. Multiple answers appear in order, one per line. A query before a later edit describes the intermediate state. The revision always refers to the final committed text.

| Syntax | Response |
|---|---|
| `stats` | Object, triangle and material counts, including unused materials. Also the default reply for edit-only batches. |
| `list [prefix [offset=0]]` | Up to 32 lexicographically sorted IDs starting with prefix. Use `list * 32` for page two. Ellipsis means more. Empty pages say (empty). |
| `inspect id` | Name, material, triangle count, world origin, XYZ Euler decomposition, scale and exact sampled world bounds. Equivalent Euler triples can differ around singularities. |
| `bounds [id or prefix*]` | World axis-aligned minimum, maximum and size over transformed mesh vertices. Defaults to all. An empty selection fails. |
| `materials [name]` | All material names or one linear color, metallic, roughness and texture dimensions including the active data maps. Use source for the image name. |
| `check [budget=2000000]` | Stats plus flagged object count, number of triangles over budget and the first eight offending objects. Reports only. |
| `require [budget=2000000]` | Same checks, but a flag or excess triangles rejects the entire batch. Put it last. |
| `glb_check [panels=SECONDS] [target=TARGET] [fx=S] [offset=N]` | Report the output method, motion and losses for each effect and animation. Targets include GLB (default), Studio, frames, trace and static. Use lowercase target names. GLB samples panels at zero by default. Use `panels=off` to omit all panel quads. See `fxmap` for explicit alternatives. |
| `help [topic]` | Compact syntax or one signature. Additional topics include render, preview, run, mcp, view, workspace, game, optimize, motion, effects, atlas, craft, model, acting, clarity and texture. |

`edges` counts local undirected edges without exactly one directed edge each way after welding exact matching positions, including signed zero. `degenerate` counts zero-area local triangles. `uv0` counts zero-area UV triangles. Validation caches shared meshes within one query. These checks do not certify physical fit, self-intersections, UV overlap, texel density, flipped whole shells, outward orientation, surface finish or manufacturing readiness. The camera fits every scene. Use bounds to verify scale.

## Standalone session operations

Pass exactly one of these as the entire code string. For file and folder outputs omit preview and replace. No trailing semicolon, extra comment or batch. The same document stays open after completion.

| Syntax | Effect |
|---|---|
| `source [offset=0]` | Return up to 24 noncomment source statements, at most 32 KiB. Ellipsis means more. Offset is a zero-based statement index. |
| `studio folder [limit [clip\|@pack]]` | Write a Studio bundle. Default 20,000 triangles per mesh. |
| `uvkit S folder [size [padding]]` | Write a UV kit using the current UVs. Defaults 1,024 pixels, 4 pixels of padding. |
| `frames clip folder [fps [width height [az el]]]` | Write a PNG sequence. Use fx:SECONDS as the clip to sample timed effects. Defaults 24 fps, 640 × 640, 32°, 18°. |
| `export new.glb [clip\|@pack] [panels=SECONDS\|panels=off] [fps=1..240] [images=png\|jpeg]` | Write a self-contained binary glTF beside the document. Same basename rules as textures, with .glb extension. Requires a nonempty scene, a new name and filesystem hard-link support. Cannot combine with preview or replace. |
| `undo` | Requires current rev. Remove the last server-appended batch. A retained checkpoint can restore it directly. Older entries replay the prefix. A hand-written source with no marker has nothing to undo. |
| `redo` | Requires current rev and the same live session. A new saved edit or external reload discards redo history. |
| `clear` | Requires current rev. Permanently empty the document, including its undo history. Default material returns. |

A successful replace starts fresh history. Undoing that first replacement empties the scene. It does not recover the pre-replace file. Use separate documents or version control for long-lived revisions.

## Mapping Blender knowledge

| Blender habit | JoltCAD equivalent or boundary |
|---|---|
| Set Dimensions, apply scale, bevel | Specify full sizes at creation. Use `bevel` on a simple convex solid or `fillet` on selected edges of a cage, loft, extrusion or cut result. Keep scale at one for circular profiles. |
| Edit mode, edge loops and modifiers | Use `cage`, `pick`, `face_edit`, `edge_edit`, `vertex_edit`, `cutlive` and `subsurf`. Use `cage_face` and `boundaries` to inspect the result. |
| Extrude, spin, sweep and bridge loops | Use `extrude`, `lathe`, `sweep` or `loft`. For editable curves and sections use `curve3d`, `section3d` and `skinloft`. |
| Linked duplicate, Array and Mirror | `link` and `pattern` retain geometry links. `copy`, `array`, `radial` and `mirror` create snapshots with shared named materials. |
| Set Origin, object transforms | `origin`, `at`, `move`, `rotate` and `scale`. A global mirror plane passes through world zero. |
| Smooth by angle, UV Mapping and Principled BSDF | Use `shade`, `uv`, `mat`, `pbr`, `finish` and `emission`. Use a checker before authored textures. |
| Subdivision Surface and Decimate | Use `subsurf` on cages or `catmull` and `subdivide` on meshes. Test `lodcheck` before exporting a posed `motionlod` level. |
| UV unwrap, layout export and image texture | `unwrap`, `uvkit` and `paintmap`. Check density, padding and seams with `uvcheck` and `seamcheck`. |
| Bake high-to-low details | `bake` projects tangent normals onto the receiver UVs. For multiple channels or an explicit cage, set `bakepair`, inspect `projectioncheck` and use `multibake` or `texkit`. Use `cavity` for local edge response. |
| Sculpt and retopology | `sculptlayer` and `sculptstroke` edit a displacement stack in sculpt-enabled builds. `flowguide`, `retopostrip` and `wrapskin` rebuild surface flow. |
| Material nodes | `layer`, `layercheck` and `layerbake` compile supported masks and material channels. Arbitrary Blender node graphs remain external. |
| Armatures, weight groups, IK and actions | `joint`, `bind`, `skin`, `geoskin`, `weightedit`, `weightbrush`, `clip`, `key`, `track`, `iksolve`, `splineik`, `secondary`, `wheel`, `retarget`, `pack` and `play`. Solvers write editable keys. Rerun them when their inputs change. |
| Hair, fur, scales and soft anatomy | `landmark`, `bodyring`, `muscle`, `fleshblend` (SDF), `plating`, `groom`, `wingweb`, `eyelid` and `skinbridge` keep controls linked and validate contact/strain automatically. |
| NURBS, curves, lattices and hard-surface panels | `curve3d`, `section3d`, `skinloft`, `railform`, `inlaywire`, `patharray`, `cagewarp`, `bodypatch`, `panelfit`, `panelgap`, `mechanism`, `sweepjoint` and `photoguide`. |
| Lookdev, rendering and inspection passes | `lookdev`, `lockview`, `viewdiff`, `probeview`, `pickview`, `examine`, `trace`, `photo`/`icon`/`film` (GPU path tracer), `reference` (progressive HDR CPU path tracer) and `gpucheck`. |
| Exact B-rep CAD, STEP and 3MF | Optional `joltcad precision` worker (CadQuery / OpenCASCADE B-rep solids, SciPy sketch constraint solver, STEP, SVG drawings, 3MF). |
| Round-trip editing and target packaging | `export`, `studio`, `deliver` (`edit`/`playback`/`joint`/`gpu`) and `joltcad interchange` (`import`, `validate`, `bridge`, `merge`, `pack`, `game`). |

The same design reasoning carries over. Blender Python, modifiers, training data and material nodes do not automatically transfer, though `joltcad interchange bridge` / `merge` supports controlled parameter and mesh round-trips. No model training or external AI service is bundled with JoltCAD.

## From idea to game asset

Whole-job commands for assets that end up in a game. Each replaces a chain of smaller steps, takes plain options, and writes ordinary meshes, textures, skeletons and clips that every other command can edit further.

| Job | Commands |
| --- | --- |
| Use a model from elsewhere | [`import`, `remesh`, `shells`](#models-from-elsewhere) |
| Trees, rocks, ground | [`tree`, `rock`, `terrain`, `plant`, `grass`, `litter`, `scatter`, `drop`](#nature) |
| A whole map with streets and houses | [`terrain`, `building`, `scatter along=`, `settle`, `ship engine=roblox`](#whole-maps) |
| Any surface you can describe | [`shader`](#surfaces-by-formula) |
| Posters, screens, labels, side art | [`print`](#printed-artwork) |
| Animals and people to start from | [`body`](#animals-and-people) |
| Fur, wool, feathers, manes, plumes | [`fur`, `hair`](#fur-feathers-and-hair) |
| Wear, relief, ready looks | [`coat`, `etch`](#finished-surfaces) |
| Textures painted by an image generator | [`viewkit`, `viewpaint`](#ai-painted-textures) |
| Carved detail on a light mesh | [`sculptstroke` along a path, `sculptbake`](#sculpted-detail) |
| Skeleton and animation | [`autorig`, `moves`](#skeleton-and-animation) |
| Review | [`mistakes`, `refine`, `tuck` and the review previews](#review) |
| Files for an engine | [`ship`](#ship-to-an-engine) |

```text
start style cartoon;terrain land hills size=16 path=-8,0/0,1/8,0:1.4;tree oak oak height=5;rock stone boulder size=1.2;scatter oak,stone wood on=land count=14 gap=2 path=-8,0/0,1/8,0:3;grass turf on=land count=1500
ship Wood engine=godot
```

### Models from elsewhere

```text
import dog dog.glb height=.9
remesh dog 6000 name=pup texture=1024
```

`import id FILE.glb|FILE.fbx|FILE.obj` reads a file beside the document and stands it on the ground. `height=` or `size=` sets its size in metres and `turn=` its direction. `join=off` keeps the parts of the file apart, `place=keep` its position. Embedded and adjacent textures come along, reduced to `texture=`. A file from an image-to-3D generator is the typical case: one dense surface with holes and loose bits. Skeletons and clips are not taken over, and the reply says so. Use `autorig` for a new one.

`remesh id triangles` makes a clean light mesh from any surface or group: closed, with evenly flowing faces, unwrapped, with color, normals, roughness and metalness baked from the original. Fine parts get more triangles than flat ones unless `even=1`. `symmetry=auto` mirrors what is nearly mirrored. `solid=` decides whether open sheets get a thickness, `blend=m` melts parts into each other, and `detail=` sets the grid it reads the form with. `focus=head*,hair/hand*:3` gives the places around these parts a grid three times finer and more of the triangles, so a face and fingers stay crisp on a light body. A place can also be `x,y,z,radius`, several are separated by `/`, and with `symmetry=x` the other side comes along. `name=` keeps the original beside the result. `shells` lists the separate pieces of a mesh with their size and holes.

### Nature

`tree ID oak|birch|pine|palm|willow|cherry|cypress|bush|dead` grows a trunk, branches and leaves as one mesh with one texture. `height=` sets the trunk height and `tris=` the triangle budget. Palms grow curved ringed trunks, coconuts and arching fronds with separate leaflets. Use at least 700 triangles for a palm. The default low-poly palm uses up to 1500. `form=` picks the look: `leafy` for realistic and painted scenes, with cards cut to the outline of real twigs and leaves, `puffy` rounded crowns, `facet` low poly and `voxel` blocks. By default it follows the [art style](#route-a-build-by-art-style). `season=`, `leaves=`, `spread=` and `tint=` vary it, `seed=` makes another one. In winter, pine boughs collect uneven caps of snow and bare trees carry thin ridges on their thicker branches. This works with `facet`, `puffy` and `leafy` and keeps the tree in one mesh.

`bend=0..1` makes trunk and branches crooked, `roots=0..1` swells the foot into buttresses, and `moss=.5` or `moss=.5:8f9c78` hangs tufts of long and short strands below the branches as `ID.moss`, within the triangle budget. A `cypress` is the tree of the swamp: a high bare trunk on broad roots, flat tiers of leaves and moss.

`rock ID boulder|slab|cliff|pillar|pebbles|crystal` breaks a body along planes, carves ledges, cracks and hollows into it and bakes the finer relief into a normal map. The low poly style keeps the plain broken faces, and `look=strata` or another look paints them. `size=` takes metres or `x,y,z`, `look=` any `coat` surface, `sharp=` runs from river stone to fresh break.

`terrain ID hills|mountains|dunes|island|canyon|plain` makes ground with a matching painted texture. `path=x,y/x,y:width` levels and paints a way, `flat=x,y,radius` a building site, `water=z` adds a water surface. `detail=` sets the cells along the long side. Dunes have a long windward slope, a shorter slip face and ripples in the normal map. Low detail broadens the crests. In the low poly style every face has one color, and `detail` starts at 40.

`pond=x,y,radius[,depth]` cuts an irregular basin after paths and flats, darkens the bank and adds shallow and deep water in `ID.water`. The center is local to the terrain. Leave room around it for the bank. Radius is at least 1/48 of the long side. Depth defaults to 21% of the radius and can run from .001 m to the radius. The grid gets at least eight cells per radius. On sand the ground water keeps a ring of grass around the pond. A pond replaces the sea on an island. Choose either `pond=` or `water=`.

`mist ID` makes things of air from a few soft see-through cards. `kind=ground` lays long banks over water or grass, `size=x,y,z` says how wide and how high they lie. `kind=smoke` and `kind=steam` rise from `at=` to the height `size=m` and drift with `wind=x,y`. `kind=glow` is the halo around a lamp. `thick=` sets how much they hide.

```text
mist fog size=11,7,.5 at=0,0,.1;mist stack kind=smoke size=2.4 at=0,0,3;mist lamp kind=glow size=.6 tint=ffb45a at=1,-1,1.4
```

`base=METRES` puts the ground on a solid block of soil and stone, ready as a diorama. `base=METRES:rock` hangs a rock below it, for a floating island. `edge=round` cuts the land to a disc, `edge=natural` to an uneven outline with bays and points. Land and block are one closed piece: ledges step out of its walls, soil with stones shows under the turf, and grass, sand or snow lies wherever it is flat enough. Canyons, mountains and islands are carved this way without a block too. `theme=desert` has banded layers of sandstone, the others gray rock. In the low poly, voxel, pixel and psx styles the block is a part of its own, `ID.base`. Water gets sides where the block is cut.

```text
terrain camp plain size=10 height=.4 base=.8 edge=natural
terrain isle hills size=12 height=1.5 base=6:rock edge=round @0,0,8
```

`plant ID reeds|cattails|fern|grass|agave|lily|flowers|mushroom` makes one mesh per plant, sharing a texture across kinds. Separate kinds with commas to alternate them. `size=` scales the plant in metres (diameter for a lily pad). Use `at=x,y,z` to place one, `radius=` for a patch, or `on=SURFACE count=N` to spread them over a mesh. With both `at=` and `on=` the ground sets the height. `gap=` sets the minimum spacing. The command reports how many fit. `shore=on` follows the waterline, and lilies float on the water. Both find the ground that has some by themselves when `on=` is left out.

```text
terrain land dunes size=15 height=2 detail=50 pond=.6,-1.7,2.8 base=1 edge=natural
tree palm palm height=4 @-2,-1,0
drop palm on=land
plant bank cattails,reeds,fern,agave,flowers shore=on count=40 gap=.24
plant pads lily count=12 gap=.4
```

`grass ID on=SURFACE` plants tufts of cut-out blades as one mesh. `flowers=0..1` mixes blossoms in. `scatter SRC,SRC2 NAME on=SURFACE count=N` places linked copies that share their mesh, on the slope and height you allow, with `gap=` between them, away from `clear=` parts and `path=`. A source not used before becomes the first copy, so nothing is left lying at the origin. `keep=on` leaves it. `drop S on=SURFACE` sets existing parts down on the ground.

`litter ID on=SURFACE kind=leaves near=oak,wall*` covers ground with fallen `leaves`, `petals`, `needles`, `straw`, `scraps` or `chips` as one mesh. They lie in drifts against and under the `near=` parts and thin out in the open. Low poly crowns are made of many faces of one size in neighboring colors, from red to gold in autumn. `heap=` is how strongly they gather. `tree .. fruit=C0392B,18` hangs fruit in a crown, and `terrain .. slope=12` tilts the land by that many degrees up to the back, so that a hillside climbs behind the scene.

### Whole maps

From 60 metres on, `terrain` lays its ground out in tiles. The picture stays at about one centimetre per pixel at any size, paths and shores run smooth, and gentle slopes have no bumps to trip over. Keep the length under about 250 metres.

```text
style realistic
terrain land dunes size=200 height=9 pond=0,14,16 path=-95,-60/-40,-36/0,-24/45,-30/95,-8:6 theme=desert
building a adobe
building b adobe size=9.5,7 floors=2 tint=e3c49c
building t tower cover=clay at=-40,58 on=land
scatter a.*,b.* homes on=land count=14 along=-95,-60/-40,-36/0,-24/45,-30/95,-8:6 gap=4
tree palm palm height=8
rock stone boulder size=1.6
scatter palm trees on=land count=60 gap=3 at=0,14 radius=36
scatter stone stones on=land count=80 gap=2
```

`building ID KIND` makes a finished house to walk into: `cottage`, `timber`, `brick`, `adobe`, `villa`, `cabin`, `shop`, `barn` or `tower`, with real openings in the walls, floors, stairs, windows, lamps and a roof. `size=w,d`, `floors=`, `roof=gable|hip|flat`, `cover=`, `wall=`, `tint=`, `trim=`, `accent=`, `door=`, `window=`, `chimney=`, `porch=` and `pitch=` change it. The front looks along -Y, the parts are `ID.*` and the door leaf is `ID.leaf`. `open=on` swings it into the room. Windows and lamps are light versions, `fine=1` gives full ones for a house seen from close up. With `at=x,y on=LAND` the house stands on the ground and the ground is made level under it.

`scatter` keeps off water, the road of the ground, houses, trunks and its own copies. `clear=off` turns that off. `along=x,y/x,y:width` lines both sides of a way, `side=left` or `side=right` one of them, `set=` metres back from its edge. Houses face the way, keep their size and stand level: the ground is cut and filled under them. `level=on|off` decides that for other things. `face=x,y` turns copies to a place. `settle S on=LAND at=x,y turn=30` puts a whole group down as one thing in the same way, such as a stall or a statue on its base.

For Roblox send `ship Town engine=roblox`. See [maps for Roblox](#a-map-for-roblox).

### Wheels, chains and sprockets

`gear` makes the moving parts that take the longest by hand. The axle runs along X, the front is -Y.

```text
gear front wheel at=0,-.6,.37 r=.37 width=.055 tread=gravel spokes=28
gear rear wheel at=0,.43,.37 r=.37 width=.055 tread=gravel spokes=28 hub=.065
gear ring sprocket at=-.045,0,.3 teeth=32 bore=.07
gear cog sprocket at=-.045,.43,.37 teeth=17
gear c chain wheels=0,.3,32/.43,.37,17 x=-.045
gear brake disc at=.03,-.6,.37 r=.09
```

The chain runs around the sprockets in the order given and takes whole links. A tensioner that pushes from outside has `-1` after its teeth. Motorcycle chains use `pitch=.015875`. `cassette cogs=51,45,39,33,28,24,21,18` stacks sprockets toward -X. Each part is separate, so one joint for each axle turns the wheel: `bind front.* AxleFront`. Finish with `budget * 5000` when the machine has a [triangle limit](#a-whole-model-inside-a-limit).

### Finished surfaces

`coat S LOOK` gives selected parts one shared, fully painted texture set that knows the form: paint chips at outer edges, dirt collects in seams and runs down from ledges and bolts, the foot of a thing is dirtier than its top, moss and snow lie on top.

```text
coat hull* worn-paint tint=C8642A wear=.6
coat step moss=.5 side=top radius=.6 at=0,0,.3
coat blade keep grime=.4
```

There are 35 looks: `worn-paint`, `clean-paint`, `enamel` (glossy under a clear coat), `rusty-metal`, `battle-steel`, `dark-iron`, `bronze`, `gold`, `planks`, `fine-wood`, `veneer` (varnished, both halves of a face mirror each other), `old-wood`, `painted-wood`, `bark`, `raw-rock`, `strata` (banded sandstone), `mossy-stone`, `old-stone`, `snowy-rock`, `brickwork`, `marble`, `concrete`, `plaster`, `terracotta`, `ceramic` (glazed), `sand`, `soil`, `verdigris` (old copper), `leather`, `hide`, `skin`, `cloth`, `parchment` (old paper), `plastic`, `rubber`, and `keep`, which adds wear to what is there. Wood grain, bark and brushed metal run along each part, also along bent ones. `scale=` widens or tightens the pattern. `coat looks` lists them. `wear`, `chips`, `rust`, `grime`, `dust`, `moss`, `snow`, `drips` and `fade` run from 0 to 1. Values that you leave out come from the look. `keep` starts from wear .5, grime .4 and fade .3. Clear parts such as glass stay as they are when they are selected with others. Parts share one picture, and near the texture limit it is made smaller instead of failing. `under=recipe:RRGGBB` picks what shows through the chips, `rim=` how far wear reaches from an edge. Paint goes at corners and edges first and stays on the faces. For painted metal `coat S worn-paint tint=` does the paint, the steel below and the use in one command. `keep` on rough materials without `under=` rubs the edges pale, as on stone, wood and cloth.

Six or more parts of the same shape, such as shingles, planks and wall stones, each get a slightly different shade and hue the first time they are coated. `vary=0..1` sets how far they differ and also works on any other selection, `vary=0` keeps them alike. `moss=.4:8DB04A` picks the color of the moss and `dust=.3:C9A878` that of the dust.

`carve S KIND` goes further than a normal map: it fuses the selected parts into one closed skin, cuts the pattern into the real shape and bakes the rest, so the outline of a cliff, a trunk or an elephant is no longer smooth. `bark` and `roots` run along limbs, `strata` steps out in ledges, `rock` breaks into blocks, `stone` wears down, `hide` wrinkles, `folds` hang like cloth, and `height=FORMULA` takes a formula from 0 to 1 in the grammar of `shader`. `depth=` and `size=` are metres and follow the size of the thing when left out. `name=` names the result, which replaces the parts. Paint it afterwards. In the low poly style it keeps flat facets and bakes nothing, so `carve cliff strata depth=.3 size=.7 tris=2000` followed by `coat cliff strata scale=1.6` gives layered cliffs.
```text
limb trunk .5,.42,.36,.3 0,0,0/.05,0,1/-.05,.05,2/.1,0,3;limb bough .22,.15,.08 0,0,2.2/.7,.1,2.9/1.3,.1,3.1
carve trunk,bough bark name=tree tris=9000;coat tree bark moss=.4
```
`etch S KIND` cuts relief into the texture set of a part: patterns over the whole skin (`scales`, `feathers`, `pebbles`, `hammered`, `studs`, `pores`, `scratches`, `wrinkles`, `cracks`, `veins`, `splits`, `fur`, `bark`, `rock`, `weave`, `plates`, `bands` for belly plates, `panels`, `patches` for the fields of a giraffe or dry mud, `rosettes` for a leopard, `stripes` for a zebra or tiger), or a line along `path=` or around `ring=z:1.2` (`groove`, `ridge`, `crease`, `seam`, `stitches`, `rivets`, `scar`, `weld`). `size`, `depth` and `gap` are metres. `size=.4:.1` makes `patches`, `rosettes`, `pebbles` and `scales` large on the trunk and small on thin limbs. `stripes` run across the trunk and every limb and join at the shoulders, `size=` is one dark and one pale stripe together and `gap=` the pale one. `flow=` is the direction that scales, feathers and fur point. `fur` paints strands: each tuft takes the color at its root, so markings end in hair instead of a clean line. `glow=` lights the marks, for runes and lava cracks. `vary=0..1` gives every scale, feather, pebble or plate a color of its own. `panels` lays out plates of uneven sizes with thin seams and screws in the corners of the larger ones, for hulls, armor and machines. The silhouette and triangle count stay the same.

`facets S` is the finish for low poly: every flat face gets its own shade, a little warmer on top and darker toward the ground (`ground=`). Textured, clear and glowing parts are left alone.

`coat`, `etch` and `shader` take the same area options: `at=x,y,z/..` with `radius=`, `side=top|bottom|front|back|left|right`, `height=z0,z1`, `color=RRGGBB` for parts of that color, `off=x,y,z,r` for a place to leave out (several with `/`), and `mirror=x`.

### Surfaces by formula

`shader S name=formula ..` works out the color, gloss and relief of every texel, like a fragment shader or a Blender node graph, and stores the result in ordinary PBR maps. The grammar is GLSL.

```text
box wall 1.6 .2 1.2 .01 2 @0,0,.6
shader wall t=brick(uv,.22,.08) m=smoothstep(.004,.011,t.x) f=fbm(p*40) color=mix(#8d8a82,ramp(t.y,#7e3b28,#a5553a,#8d4530)*(1+.25*f),m) rough=.9 height=.006*m+.0012*f*m
```

A command holds as many steps as you like, on one line or several, and later steps use earlier ones. `f(x)=..` makes a function. These names set the result:

| Output | Meaning |
|---|---|
| `color` | What you see, `#RRGGBB` or `vec3` 0 to 1. |
| `rough`, `metal` | 0 to 1. |
| `height` | Relief in metres. It becomes a normal map. The reply names the lowest and highest value and warns when it is too steep. |
| `glow` | Emitted color. |
| `mask` | 0 to 1, where the command acts at all. |

Outputs you leave out stay as they are, so several shaders, `coat keep`, `etch` and `print` lie on top of each other.

| Input | Meaning |
|---|---|
| `p`, `q` | Place in the world in metres, and 0 to 1 across the selection. |
| `o`, `w` | Place from the middle of each part, turned with it, and the same as 0 to 1. |
| `uv` | Metres across and up on the side a texel faces. |
| `n`, `flow` | Outward direction, and the direction along the surface set with `flow=`. |
| `cavity`, `edge` | 0 to 1 in seams and hollows, and on outer edges. |
| `id` | A random number for each part. |
| `grain` | Place in metres with `z` along the part, also when it is bent or a grown limb. For wood, bark and brushed metal. |
| `side` | The outward direction in the frame of `grain`, so boards lie square on every face of a turned part. |
| `line`, `along` | Distance to and way along `path=x,y,z/..` or `ring=z:HEIGHT`. |
| `color`, `rough`, `metal`, `glow` | The present surface. |

Next to the usual GLSL functions there are `noise`, `fbm`, `ridge`, `cells` (distance to the border, random number, distance to the center), `hash`, `brick`, `tiles`, `warp`, `stretch`, `rot`, `seg`, `box`, `ramp`, `hsv`, `hue`, `sat`, `gray`, `on(PARTS)`, real stuff such as `oak(p)`, `leather(p)`, `fabric(p)`, `steel(p)` or any other plain `dress` recipe, and four masks of use at the right size for the thing: `wear(k)`, `chips(k)`, `scratches(k)` and `cracks(k)` with `k` from 0 to 1. The stuff functions give three numbers: `x` the tone around 1, `y` the height in metres and `z` the roughness, so `w=oak(p) color=#6b4426*w.x height=w.y rough=w.z` is a finished wood that you can go on to paint, stripe or stain. All patterns are solid, so they need no UVs and run across parts without a seam. `help shader` explains each and brings 8 surfaces to adapt: mushroom cap, mossy bricks, lava, scaly skin, tiger stripes, racing stripes, hull plates and striped canvas. For wood, metal, leather, stone and cloth `coat` is richer and one word.

A pattern that is written once for a seed is the same on every run. `lowpoly` takes `coat`, `shader` and `print` in a softer, painted form, for old stone, wood and labels. `voxel`, `pixel` and `psx` refuse them, as they do not use such maps.

### Printed artwork

`print S OPTIONS DRAWING` lays layered artwork on a surface. The drawing is SVG, written in the command or taken from a `FILE.svg` or `FILE.png` beside the document.

```text
box sign .9 .04 .5 .01 2 @0,0,1
print sign from=front wear=.3 fade=.2 <svg viewBox='0 0 180 100'><rect width='180' height='100' fill='#14304f'/><rect x='5' y='5' width='170' height='90' fill='none' stroke='#f3d9a0' stroke-width='3'/><text x='90' y='54' text-anchor='middle' font-size='36' font-weight='900' fill='#f3d9a0'>HARBOR</text><text x='90' y='78' text-anchor='middle' font-size='13' letter-spacing='3' fill='#e4672f'>FISH AND SALT</text></svg>
```

- **Place.** The drawing fills the widest side, or the sides in `from=front,left`. `at=x,y,z size=w,h` puts it anywhere as a decal, `turn=` turns it, `curve=z` wraps a can or pipe. Parts in front keep it off, as with a real print.
- **Age.** `wear=` chips and scuffs it, `fade=` lets the sun take the colors, `relief=` presses it in, `rough=` and `metal=` make foil or enamel.
- **Light.** `glow=` turns it into a screen, neon or a lit marquee. Thin lines also light the surface beside them, `halo=0..1` sets how much.
- **Fit.** The reply says how much of the drawing falls beside the part or lies under another one.
- **Text.** Set in Inter with any `font-weight`, `font-stretch='condensed'`, italics, outlines, `letter-spacing` and `textLength`. `font-family='serif'` and the finer `'display'` suit books, shop signs, old labels and engraved plates. `font-family='pixel'` is a 5 by 7 dot font for screens. Text that runs over the border is named in the reply.
- **Sprites.** `<pixels x= y= width= rows='..A..|.ABA.' A='#f00' B='#fff'/>` draws pixel art from rows of letters.
- **Ornament.** `<scroll x= y= width= height= fill=/>` is a vine with spirals, leaves and flowers for friezes, locks and frames, `<key ../>` a Greek key, `<rosette cx= cy= r= petals=8 fill=/>` a flower in a circle and `<compass cx= cy= r= fill= light=/>` the rose of a chart. With `relief=.001 metal=1` they become inlay or carving, with a negative relief an engraving.
- **Runes.** A negative relief together with `glow=` cuts the drawing in and lights it from within: brightest along the bottom of each stroke, dim at its walls, and the light wells up in the dark cracks of bark or stone around it (`relief=-.012 glow=5 halo=.7`).
- **Rough edges.** `ragged='3'` on a shape or a `<g>` lets its outline wander by about three units of the drawing, with wide bays and small ones along them. A coast, torn paper, peeling plaster or a rust stain then needs only a few points. The push depends on the place alone, so two countries that share a border still meet.
- **By hand.** `ink=0..1` redraws the picture with a pen: lines wander, washes pool and the paper shows, for maps, charts and old books. `oil=0..1` lays it on in thick strokes of a brush, for paintings.
- **SVG.** Gradients, clips, masks, patterns, dashes, blur and shadow filters work. Linked pictures are never loaded.

Where nothing is drawn the surface stays. A drawing on a picture shared with a large model gets a picture of its own when it would have too few pixels, `own=on|off` decides it. `help print` has side art, a game screen, a warning label, hazard stripes and a gauge to adapt.

### Animals and people

`body ID KIND` builds a finished creature in natural proportions: one closed skin with muscles under it, eyes in their sockets with lids, nose, claws or hooves, and a painted coat with short hair where the animal has it. It faces −Y and stands on z = 0. A mantis, beetle, ant or spider is built of shell plates and a bird or griffin is covered in rows of feathers. These, the reptiles, the fish and the small animals come with their joints and the clips `Walk` or `Swim`, `Idle` and `Attack`, or `Fly` for what has feathers.

```text
style realistic
body cat tiger h=.95 at=-1.2,0,0
body rex wolf h=.8 at=1.2,0,0
autorig rex,rex.* quadruped
```

| Kind | Skin | Options beside `h`, `build`, `tris`, `skin`, `at` |
| --- | --- | --- |
| `tiger` `lion` `leopard` `panther` `housecat` `wolf` `fox` `dog` | `beast` | `len neck leg muzzle ear tail mane=0..2 jaw=0..1 ear_drop=1 tail_curl=1`, colors `main second pale dark` |
| `horse` `deer` `cow` `pig` `sheep` `goat` `elephant` `giraffe` `zebra` `rhino` | `hoof` | `len neck leg muzzle ear tail mane=0..2 horns=0..2 jaw=0..1 spots=1 hair`, colors `main second pale dark` |
| `bear` | `bear` | `hump muzzle neck ear panda`, colors `main tip dark muzzle_col` |
| `dragon` | `scale` | `legs neck tail span fold horn snout jaw`, colors `main belly membrane accent` |
| `human` | `plain` | `heads sex=m\|f age face smile gaze hands=grip handle wear hair beard hat`, colors `tone lip brow suit gloves main second trim` |
| `tortoise` `raptor` `crocodile` `lizard` | `reptile` | `neck leg tail jaw sea variant=iguana\|gecko\|komodo scales rig`, colors `main second belly shell seam` |
| `shark` `dolphin` `whale` `fish` `octopus` `ray` | `fish` | `len tail fin jaw rig`, colors `main second belly dark` |
| `rabbit` `frog` `monkey` `penguin` `rat` `snake` | `small` | `ear tail leg rig`, colors `main second belly dark` |
| `eagle` `owl` `crow` `parrot` `griffin` | `bird` | `span fold=0..1 neck leg tail crest beak face=eagle\|owl rig`, colors `main second tip beak feet` |
| `mantis` `beetle` `ant` `spider` | `chitin` | `legs claws wings horns eyes shine rig`, colors `main second joint` |

These options change the shape or the paint further. Numbers are 1 when left out, unless a value is given here:

| Option | For | What it does |
| --- | --- | --- |
| `len` `neck` `leg` `tail` `ear` | most animals | Length of the trunk, neck, legs, tail or ears |
| `muzzle` `snout` `beak` | mammals, dragon, birds | Length of the face |
| `jaw=0..1` | all with a mouth | Opens it |
| `span` `fold=0..1` `wings` | birds, dragon, insects | Wing span, how far the wings are closed, size of insect wings |
| `horn` `horns` `claws` `legs` | dragon and reptiles, hoofed animals and insects | Size. `legs=2` on a dragon makes a wyvern |
| `fin` `sea=1` | fish, tortoise | Size of the fins, flippers instead of feet |
| `face=oval` `smile=.28` `gaze=0` `gazeV=0` | human | Shape of the face, mouth, where the eyes look to the side and up |
| `tone` `lip` `brow` | human | Colors of skin, lips and brows |
| `pale` `dark` `belly` `feet` | animals | Colors of the light parts, dark marks, belly and feet |
| `membrane` `accent` `shell` `seam` | dragon, reptiles | Colors of wing skin, horns and spikes, shell plates and the lines between them |
| `scales` `shine` | reptiles, insects | Strength of the scales, gloss of the shell |
| `res` | all | Side of the texture in pixels |

Everyday names bring their own options: `cat kitten lioness puma jaguar shepherd retriever husky pony unicorn stag elk doe fawn calf bull highland piglet lamb grizzly blackbear polarbear panda wyvern turtle seaturtle dinosaur trex alligator iguana gecko komodo hawk falcon raven snowyowl gryphon bunny toad chimp mouse cobra greatwhite humpback clownfish manta man woman`. Whatever you write yourself still counts, as in `body f husky h=.5`.

`eye=RRGGBB` colors the eyes of any of them. `help body` lists every option with its value when left out.

`h` is the height at the shoulder for animals, the full height for people and small animals, and the length for fish and whales. A stag stands nearly twice that with its antlers. `mane=0..2` makes a mane or the ruff of a stag longer and denser, `hair=RRGGBB` colors the mane of a horse. The other numbers stretch a feature, and most are 1 for the animal of the table: `lion mane=0` is a lioness, `dog ear_drop=1` a retriever and `dog tail_curl=1` a husky, `horse h=1.1 leg=.85 build=1.2` a pony, `horse horns=1` a unicorn, `deer horns=0` a doe, `deer h=.6 horns=0 spots=1` a fawn, `cow horns=2` has the wide horns of a longhorn and `cow mane=2` the long coat of highland cattle. `bear` is a grizzly, `bear h=.92 build=.9 hump=.12 main=1a1818 tip=262322 dark=100f0f muzzle_col=7b5a3c` a black bear, `bear h=1.22 hump=.1 muzzle=1.18 neck=1.35 ear=.72 main=ebe4d6 tip=f5f2ea dark=d7cebc muzzle_col=e8e1d2` a polar bear, `bear h=.8 build=1.14 muzzle=.68 neck=.82 panda=1` a panda. `dragon jaw=.5` roars with its wings spread, `dragon fold=.82 jaw=0` rests with folded wings, and `dragon legs=2` is a wyvern that walks on its wings. `skin=off` leaves the skin plain for a `shader` of your own. People stand with their arms a little out. `heads=5` is a stylized figure, `heads=3.5` a chibi. The body is `ID` and the rest `ID.eye.l`, `ID.nose`, `ID.claw.*`, so `fur ID coat`, `coat ID.claw.*` and `autorig ID,ID.*` work at once.

A person is dressed and groomed in the same command:

```text
body hero human heads=6 sex=m wear=tunic main=2f6b4a second=3a2a20 hair=braid:8a4a22
body boss human build=1.2 sex=m wear=trench hair=slick:2a1a10 beard=moustache hat=fedora:2b2b30
autorig hero,hero.* human
moves Idle,Walk
```

| Option | Styles |
| --- | --- |
| `wear` | `trench suit robe armor casual dress tunic overalls uniform tactical apron space`, colors `main second trim`. `uniform` takes `front=frogs\|single\|double`, `apron` takes `vest=1` |
| `hair` | `buzz short slick curly bob long ponytail bun braid spiky` |
| `beard` | `stubble short full moustache wizard` |
| `hat` | `fedora wizard hood cap helmet crown straw top beanie hard cowboy pirate shako peaked combat chef space`. `shako` takes `plume=0`, `space` takes `visor=up` |

`hair`, `beard` and `hat` take a color as `STYLE:RRGGBB`. A beard and the brows follow the color of the hair. Everyday words work too, such as `wear=hoodie`, `wear=knight`, `wear=police`, `wear=blacksmith` or `wear=astronaut hat=astronaut`. Garments are parts of their own, `hero.coat`, `hero.belt`, `hero.boot`, so any of them can be changed, painted or deleted. Skin that no pose shows is left out. Without `wear=` a person has a fitted shirt and shorts (`suit=` colors them), as a base for clothes from `sheet` and `limb` parts.

`gloves=RRGGBB` puts on thin gloves with seams. `hands=grip` closes both hands round a handle of `handle=` meters radius (.018), ready for [`hold`](#skeleton-and-animation).

An insect, a reptile, a bird, a fish or a small animal needs no `autorig` and no `moves`: `body bug mantis;export bug.glb` holds the clips already, and `swing` or `track` adds to them. `at=` or `rig=off` builds it as a still figure for a scene, without joints.

Send `body` again with the same ID and other options and the new body takes the place of the old one, with its joints. Parts of your own that hung on those joints are named in the reply.

The recipe unfolds into ordinary commands when it is sent. The saved file has only those, and every part of them can be changed.

### Fur, feathers and hair

`fur S NAME` grows a coat of cut-out cards over a finished body. It takes its colors from the surface under it, so markings are painted first with `shader`.

```text
sphere body .4 32 20 @0,0,.45
shader body s=smoothstep(.45,.55,fract(p.y*5+.18*fbm(p*6))) color=mix(#2a1a12,#d9792b,s) rough=.8
fur body coat length=.05
```

`kind=fur|wool|spikes|feathers`. `length=` is metres, `lift=` runs from lying flat to standing up, `flow=` is the way it runs, to the tail by default. Hair is shorter where the body is thin, on legs, ears and muzzle, unless `even=on`. Eyes, lids, nose, claws, hooves, teeth and beak of the body stay free by themselves when their names say so, `clear=PARTS` chooses others and `clear=off` none. Leave `width=`, `vary=` and `tris=` alone at first, wide or uneven locks look like leaves. `side=top`, `height=` and `at=` with `radius=` limit it to a crest or a patch. `tip=` colors the ends. Fur and spikes paint hair on the skin below unless `ground=off`. For a short coat, a horse or a cow, `etch S fur` alone is enough and adds no triangles.

For birds use `fur body,head,wing* plumage kind=feathers length=.06 flow=down clear=eye*,beak tris=8000`. Each vane follows the skin in overlapping staggered rows. The texture adds a shaft, barbs and a pale edge. Paint the bird first. `vary=` controls color and length variation, `width=` the full card width and `lift=` the tip lift. Upright birds default to downward flow. Names containing head or chest get shorter feathers, wing or tail longer ones. Use `even=on` for one base size. Tight budgets increase the size for coverage. Feathers keep the original paint underneath by default.

`hair ID root=..` places locks from one point or along a line: `kind=hair` for manes, tails and beards, `feather` for one feather, `plume` for a bunch, `brush` for a helmet crest. `fall=` is the direction and `length=` the length, one for all or one for each root point. `droop=` lets it hang, `on=BODY` lays it on the skin.

Give the coat, the mane and the tail to `autorig` with the body. Each tuft then follows its root, whole. `help fur` lists ready commands.

### AI-painted textures

```text
viewkit dragon* Views
viewpaint dragon* Painted.png views=6 relief=.4
```

`viewkit S NEW_FOLDER` writes one sheet with all sides of the model, and a prompt for an image generator. Paint over the sheet, save it beside the document and lay it on with `viewpaint`. Sides that no view shows are filled from their surroundings. `view=AZ,EL` lays on a single concept picture instead. `relief=` reads depth from the painting, `even=on` matches the brightness of the views.

### Sculpted detail

`sculptstroke` takes a path of points and `taper=`, so one command draws a brow, a vein or a fold. Work on a fine `sculptlayer`, then `sculptbake object` turns the fine levels into normal and shade maps on the light base mesh. See [sculpt layers](#sculpt-layers).

### Skeleton and animation

```text
autorig fox* quadruped
moves Walk,Run,Idle speed=1.2
```

`autorig S` finds legs, arms, head, tail and wings of a standing figure, places the joints and binds all parts with weights measured through the body, so that a leg never pulls on its neighbour. A long coat or a skirt over the legs is no obstacle, and it follows them. Under the clothes of `body` it still knows the figure, so any outfit gets exact joints. `auto` picks between `human`, `quadruped` and `bird`. A human in a T or A pose works best. `stiff=` keeps hard parts such as eyes and armor in one piece. `names=r15` uses Roblox joint names. If a joint lands wrong, repeat the command with `joint=Name:x,y,z`.

`moves all` or a list of `Idle`, `Walk`, `Run`, `Attack`, `Hit`, `Jump`, `Cheer`, `Death`, `Fly` adds clips made for the proportions of this body. Feet stay put while they touch the ground, and loops close. A body on thick legs, such as an elephant, walks slower and lifts its feet less. Look at a clip with `"preview":"clip:Walk"`, which puts eight moments into one picture, and check bends with `strain CLIP`.

`hold BODY r|l PARTS` puts a tool, a weapon or a stick into a closed hand and binds it there. Build the thing anywhere, upright. The command finds the opening of the fist, takes the part called `grip`, `handle`, `hilt`, `shaft` or `stick`, or else the thin round piece, points the far end past the thumb and turns blades and axe heads away from the wrist.

```text
body guard human sex=m wear=armor hands=grip handle=.014
cylinder sword.grip .014 .12 @1,0,1;box sword.guard .2 .03 .025 .008 2 @1,0,1.07;box sword.blade .045 .008 .75 .002 1 @1,0,1.45
hold guard r sword.*
autorig guard,guard.* human;moves Idle,Attack
```

`grip=PART` names what the hand closes round, as for a bucket or a pistol, `at=0..1` how far along it, `turn=` spins the thing in the hand and `flip=on` lets it point backward. It works before `autorig` and after it.

`reach r|l|both x,y,z|PART` keeps a hand at a place through the clips `Idle`, `Walk` and `Run`, or the ones of `clip=`. The arm bends to fit and the place moves with the chest, `with=world` leaves it where it is. `point=` is the direction in which the held thing points, `elbow=down|out|up|back` where the elbow goes. A part as the goal takes the hand along with whatever carries that part, so a second hand finds the front of a rifle:

```text
body scout human sex=f wear=casual hands=grip handle=.016
box gun.stock .04 .26 .11 .012 2 @2,.2,1;box gun.fore .045 .3 .05 .012 2 @2,-.28,1.02;box gun.body .042 .34 .08 .008 2 @2,-.05,1.03;cylinder gun.grip .017 .11 @2,.05,.95 ^-20,0,0
hold scout r gun.* grip=gun.grip
autorig scout,scout.* human;moves Idle,Walk
reach r -.12,-.2,1.22 point=0,-.35,1 elbow=out
reach l gun.fore point=0,-1,0
```

Send it after `moves`, and `swing Idle LowerArm_R,Hand_R 8,0,0 cycles=4` on top for a beat, a hammer or a wave.

### Review

`mistakes` lists what is probably wrong, worst first: floating parts, small gaps, surfaces that flicker because they share a plane, parts buried in others, clothes that the body pokes through, nearly symmetric pairs that do not match, uneven spacing, faces turned inside out and textures at different scales. The first look at a build runs it by itself.

`hem S` trims the open edges of cloth in one line: a cape, coat, sleeve, sail, flag, awning or rug. The band folds over the edge, lies on the folds, turns the corners and follows the rig of the cloth. The narrow ones are `braid`, `plain` and a twisted `cord`, the broad ones carry `stars`, `diamonds`, `zigzag`, `waves`, `greek`, `leaves` or `dots` worked in thread between two borders. `tint=` is the color of the thread, `under=` the ground of the pattern, a darker shade of the cloth without it. `edges=bottom|top|sides` picks some of the edges.

```text
hem cape,coat style=stars width=.03 tint=E6B85A
hem sleeve* style=braid edges=bottom
```

`refine S` rounds what should be round. It finds the rings, arches, wires and outlines whose corners show, starts with the worst and leaves real corners, bevels and miters as they are. It adds up to 60% more triangles, `tris=N` sets another limit and `tol=` the distance from the true curve.

`tuck PARTS in=COVERS` draws a body, a shirt or a lining in until none of it shows through the robe, hood or boot over it, and leaves the rest of its shape alone. `gap=` is the distance it keeps, a few millimetres are enough. `cut=on` instead takes away the faces nobody can see from any side, so nothing comes through when the figure moves, and the triangles go where they show.

```text
tuck torso,sleeve in=robe,cape
```

| `preview` | Shows |
| --- | --- |
| `photo` | Front, back and two close-ups of the busiest places, path traced |
| `near:PART,PART` | Path traced close-ups of up to six parts |
| `marks` | The scene with numbered mistakes and a close-up of each |
| `changed` | Before and after, cropped to what the batch touched |
| `ref:PICTURE.png` | Your model beside a reference from the same side, with outline and color differences measured. `ref:PICTURE.png:35,20` fixes the side |
| `clip:Walk` | Eight moments of an animation, the upper row from the side, the lower one from the front. `clip:Idle,Walk,Run:60,10` shows several, with the direction to look from |
| `final` | Front, back, side and three close-ups, path traced, and the open mistakes as text |

A good round is `photo`, a list of the five things that look cheapest, one batch that fixes them all, then `near:` on the parts that carry the picture.

### Ship to an engine

`ship NEW_FOLDER` turns a scene into files that an engine takes in without further work. Send it alone.

```text
ship Crate engine=unity
ship Hero hero* engine=unreal lods=1,.5,.2 clip=@base
ship Village engine=any atlas=2048 pivot=base
```

Leaves, grass and other cutouts keep a material of their own named `NAME_cutout`, to be drawn from both sides with alpha clipping. Trees collide at the trunk and not at the crown.

It joins parts, gives them one shared picture set, makes coarser copies for the distance and convex shapes for physics, names everything the way the engine expects and writes a `README.txt` with the import steps. The scene does not change.

| `engine=` | Files |
| --- | --- |
| `any` | GLB and FBX, `_LOD1` and `_LOD2` files, a `_collision` file, separate PNGs |
| `unity` | One FBX with `_LOD0`, `_LOD1`, .. inside, a `_collision` FBX, PNGs with metalness and smoothness in one picture |
| `unreal` | FBX with `UCX_` shapes, `_LOD1` and `_LOD2` files, one `orm` picture, normals turned for DirectX |
| `godot` | One GLB with `-convcolonly` and `-colonly` nodes. Godot makes its own detail levels |
| `roblox` | One GLB with meshes under 20,000 triangles and pictures of 1,024 pixels. A scene with ground or many copies becomes [a map](#a-map-for-roblox). For native lights and effects use [`studio`](#roblox-studio-delivery) |
| `web` | GLB with small pictures and detail levels |

| Option | Meaning |
| --- | --- |
| `S` | Parts to ship, everything by default |
| `name=` | Name of files, mesh and material. The folder name by default |
| `format=glb\|fbx\|both` | Overrides the choice of the engine |
| `atlas=1024` | Size of the shared pictures, or `keep` for the materials as they are. Plain colors become swatches in one tiny picture. Parts with tiling or much larger pictures keep their own |
| `lods=3` | Number of detail levels, or shares such as `1,.5,.2` |
| `collision=auto` | `hull` for several convex shapes that leave doorways open, `box`, `mesh` or `none`. `auto` takes hulls, and a light mesh for ground |
| `hulls=12` | Most convex shapes per mesh |
| `merge=off` | One mesh per part. Joined by default, except heavy copies, which share one mesh |
| `limit=` | Most triangles per mesh |
| `pivot=base` | Moves the origin to the middle of the footprint |
| `clip=` | One clip or `@pack` instead of all |

Rigged parts stay bound at every detail level. Effects such as particles are left out.

`export NEW.fbx` writes a single FBX with embedded pictures, skeleton and clips, `export NEW.glb` the same as GLB. FBX files are binary 7.4 in centimetres.

#### A map for Roblox

With `engine=roblox` a scene that has ground or many linked copies is shipped as a place to play in, not as one asset. `map=on` or `map=off` decides it by hand.

```text
ship Town engine=roblox
ship Town engine=roblox spawn=12,-30
```

| File | What it holds |
| --- | --- |
| `Town.glb` | Every house, tree and rock once, and the ground in pieces of about 56 metres with pictures of 2,048 pixels |
| `Town.rbxmx` | A builder with the place of every copy |
| `README.txt` | The three steps below |

1. In Studio choose File, Import 3D and `Town.glb`. Leave Merge Meshes off. The unit does not matter.
2. Right-click Workspace, Insert from File, `Town.rbxmx`.
3. Enter `require(workspace.TownMap)()` in the command bar.

The builder places all copies as Models that can be moved by hand and adds what a game needs:

- Collision from plain blocks inside the walls. Doorways and rooms are open, windows are closed. Rocks collide as their hull, trees at the trunk, grass and bushes not at all.
- A floor of wedges about five centimetres below the ground, in the material that suits its color, so footsteps sound right. The ground that is seen is laid onto it.
- An invisible spawn on the road near the middle, or at `spawn=x,y`, and invisible walls around the ground.
- Roblox water in ponds and seas, to swim in.
- A light in every lamp, and doors that swing open for players who come near.

One undo takes it back. After a new export, repeat the three steps: the old map moves to ServerStorage as `Town_Previous`, the meshes stay there as `Town_Kit`. The place's own lighting is not changed. The builder names other spawns and a leftover baseplate. Turn both off by hand if they are in the way.

## Route a build by art style

Name the look before the first shape. JoltCAD answers with the working order, triangle budgets and finishing commands that suit it, then holds the build to them.

```json
{"code":"start style realistic;box crate .6 .4 .4 .01 3 @0,0,.2;dress crate planks;stylecheck","preview":"photo:auto:quality=draft"}
```

`style NAME` is one command in an ordinary batch. The reply carries the recipe, so no separate help call is needed. The choice is stored with the document and shown by `workspace`. Change it at any time with another `style`, or remove it with `style off`. Existing parts keep their materials until they are dressed again.

| Style | Everyday words it also accepts | Prop / character / scene triangles | What changes |
| --- | --- | --- | --- |
| `realistic` | photoreal, lifelike, cinematic, archviz | 60,000 / 80,000 / 1,500,000 | Rounded edges, full color, roughness, metal and normal maps, filmic picture |
| `semi` | stylized, hand painted, Fortnite, Overwatch | 15,000 / 25,000 / 500,000 | Pushed proportions, broader and richer paint, softer relief |
| `cartoon` | toon, anime, Pixar, chibi, cute | 8,000 / 15,000 / 250,000 | Few soft masses, fat bevels, at most 8 flat colors |
| `lowpoly` | flat shaded, faceted, papercraft | 800 / 1,500 / 60,000 | Hard facets, one flat color for each part, painted stone, wood and labels where age or print matters |
| `voxel` | Minecraft, blocky, LEGO, studs | 3,000 / 3,000 / 250,000 | Boxes on one grid, no bevels or free rotation |
| `pixel` | pixelated, 8bit, 16bit, HD-2D | 1,200 / 1,500 / 80,000 | 16 texels for each metre, 16 color ramps, outlined low resolution picture |
| `psx` | PS1, PlayStation, N64, retro 3D, 90s | 300 / 700 / 6,000 | 48 texels for each metre, dithered tiles, 320 × 240 picture in 15 bit color |

Case, spaces and dashes do not matter. "PS1-style" and "low poly" both work. If the user names no look, pick the one their words suggest and say which you picked. `help psx` prints a recipe without opening a document.

### Finished surfaces in one command

```text
dress table oak
dress wall* brick wear=.6
dress hull paint tint=2F6B8A scale=.5
dress floor cobble texels=32
```

`dress S RECIPE` writes the material and the texture coordinates together. One recipe drives color, roughness, metalness and relief from a single height field, so mortar is recessed, rougher and paler in the same place. Texture size follows real metres on every part. Wood grain follows the longer side, and bricks, tiles and roof courses stay level on a turned or sloping part.

Some looks come from light alone and need no picture or texture coordinates: `dress S glass`, and frosted, liquid, water, ice, gem, lens, velvet, satin, wax, porcelain, lacquer, car-paint, chrome, silver, gold, brass and foil. They take `tint=RRGGBB`, `rough=` and `name=`.

`dress S feather` and `dress S foliage` lay a quill with barbs or a leaf with veins along the longest side of each part, from `tint=` to `tip=`. Made for `leaf` parts: brows, face discs, crests, wing tips and plants. All parts of one command share one picture.

Recipes are planks, oak, bark, brick, blocks, cobble, concrete, plaster, tiles, roof, marble, granite, rock, steel, iron, rust, paint, copper, leather, fabric, rubber, plastic, asphalt, dirt, sand, grass, snow and scales. `dress recipes` lists each with its tile width and default color.

| Option | Meaning |
| --- | --- |
| `tint=RRGGBB` | Base color. Variation, dirt and wear follow it |
| `scale=1` | Feature size, .01 to 100 |
| `wear=.35` | Chips, stains, scratches and rust from 0 to 1. Defaults to .15 outside `realistic` |
| `relief=1` | Normal map strength. 0 leaves it out |
| `texels=N` | Texels for each metre with a small palette, in any style |
| `size=1024` | Map resolution, 16 to 2048. Realistic work steps down to 512 and 256 as the texture budget fills |
| `grain=auto` | `u` or `v` turns the texture by hand |
| `seed=1` | Another variation of the same recipe |
| `name=ID` | Names the material for later `mat`, `finish` or `wear` commands |

Equal settings share one material and one set of maps. Finish the shape first, because a later bevel or boolean rebuilds the coordinates. For painted artwork, decals or atlases use [UV painting](#paint-a-unique-prop-or-reuse-a-wall-texture) and [physical texture work](#physical-texture-authoring-and-review) instead.

### Find what breaks the look

`stylecheck [S]` measures the parts and returns the misses that matter, largest first, with names and a command for each. When a fifth of the surface is dark brown or dark blue enough to swallow its grain and ornament, it names those parts and lighter tones for them. It also names the largest bare face on each side with its width and a place for the first part. Parts from `detail` count as finished.

```json
{"fix":["flat untextured surface: table leg1 leg2. dress S recipe","razor-sharp edges: crate. bevel ID radius 3, or rebuild the box with a radius"],"match":47.0,"next":"apply the first fixes, then stylecheck","style":"realistic"}
```

`match` falls as misses cover more of the visible area. It measures technique, not taste, so finish by looking at a [photo](#finished-pictures-and-films). Run it before the final check, apply the first fixes, then run it again.

## Finished pictures and films

`photo` renders a finished picture with JoltCAD's own path tracer. It needs no lights, camera or other program.

```text
photo auto Hero.png
photo Front Hero.png quality=final size=1920x1080 fstop=2.8 focus=face
film orbit Turntable.mp4 4 fps=24 size=1280x720
icon sword* Sword.png outline=8
icon each Icons size=256
film Wide,Middle,Close Reveal.mp4 6 clip=walk sky=day shutter=.5
photo Harbor Dawn.png sky=day fog=200
```

The working pictures `preview=photo` and `near:` of realistic scenes use `plain`, so colors chosen there hold in an engine. Send each command alone. Files go beside the document and existing names are refused. While working, ask for `"preview":"photo"` or `"preview":"photo:CAMERA:quality=draft:sky=day"` in the same call as an edit. Previews are 960 × 720 unless `size=` says otherwise and are limited to 2 megapixels.

| Option | Meaning |
| --- | --- |
| camera | A saved camera, `auto` to frame the whole scene, or a part such as `chest*` to frame it where it stands. Wide ground may run out of the picture |
| `view=` `lens=60` `pad=.07` | Direction, lens in millimetres and free edge of an automatic camera. `view` takes `hero`, `front`, `back`, `left`, `right`, `top`, `bottom`, `iso`, `low` or `AZIMUTH,ELEVATION` |
| `bg=scene` | `none` for a transparent PNG, `RRGGBB` for one color, `CENTER:EDGE` for a round gradient |
| `quality=good` | `draft` 32 samples, `good` 128, `final` 512, `max` up to 4,096. Bounces are 4, 6, 8 and 12 |
| `sky=auto` | `studio` softboxes, `soft` bright light from all around, `day` sun and sky at the `lighting studio CLOCK` hour, `FILE.hdr` panorama beside the document, or `scene` for your own lights only. `auto` picks `day` once a clock is set, otherwise `studio` |
| `look=auto` | Follows the [art style](#route-a-build-by-art-style). `film` filmic, `plain` the same without extra contrast, as most programs show a model, `neutral` keeps flat colors true, `soft`, `flat`, `toon` stepped light with ink lines, `pixel` and `psx` low resolution |
| `size=WxH` | 16 to 4,096 on each side, up to 8 megapixels. A camera keeps its own size by default |
| `fstop=0` `focus=` | Lens blur. Focus on a part or a distance in metres, otherwise on the camera target |
| `floor=auto` | A studio sweep or ground under the scene. `off`, `on` or `RRGGBB` |
| `fog=off` | `fog=40` hides what lies 40 metres away. `fog=40:C8D8FF` tints it. The haze fills a layer from the ground to a little above the scene and the camera, carries shadows and light shafts, and glows around lamps and windows |
| `shutter=0` | Motion blur, as the share of a frame that the shutter stays open. Film cameras use `.5`. In a `photo` it applies to a playing `clip` and `fps=` sets the length of a frame |
| `ev=0` | Exposure in stops |
| `clip=` `time=` | The pose to show, and where a film starts |
| `samples=` `bounces=` `noise=` | Override the quality. `noise` stops early on tiles below that error |
| `denoise=on` | `off` shows the raw samples |
| `lamp=.1` | Radius of point lights in metres |
| `scatter=single` | `walk` traces light inside wax, skin and similar materials |
| `hdr=off` | `on` also writes linear light to `NAME.pfm` |
| `device=auto` | `gpu`, `compute` or `cpu` forces one path |
| `seed=1` | Another set of random samples |

`film` takes the same options plus `fps=24`, for up to 3,600 frames. It moves smoothly through the named cameras, or circles the scene with `orbit`. A name ending in `.mp4` writes H.264 video through [ffmpeg](https://ffmpeg.org/), which must be installed. Any other name makes a folder of frames numbered from `0000.png`.

### Icons and single objects

`icon` renders parts of a scene alone on a clear background, turned to a three-quarter view and framed to fill the picture. Use it for inventories, shops, buttons and store art. The scene stays as it is, so every item of a game can live in one document.

```text
icon sword* Sword.png                            one picture
icon sword*,shield,potion* Icons                 a folder with sword.png, shield.png and potion.png
icon each Icons size=256 fit=same                one picture for every group of names
icon each Sheet.png size=256                     all of them on one sheet
icon sword* Sword.png roll=-35 outline=8 glow=24:FFD040
icon chest* Chest.png shadow=on clip=open time=.8
icon coin* Coin.png look=pixel size=64
```

`each` groups parts by the text before the first `.`, `_` or `-`, so `chest_lid` and `chest_body` become one icon. It skips the ground they stand on. Bones, clips, holograms, beams and particles that belong to a part come with it.

| Option | Meaning |
| --- | --- |
| `size=512` | One number for a square, or `WxH` |
| `view=hero` | Any view from the table above, or the name of a saved camera |
| `outline=PX` | A solid edge like a sticker, white unless a color follows: `outline=8:201040` |
| `glow=PX` | Light that fades out around the subject, `glow=24:FFD040` |
| `shadow=off` | `on` or a strength from 0 to 1. A soft contact shadow under the subject, stored in the transparency |
| `roll=0` | Tilts the picture in degrees. Swords and wands often look best at 30 to 45 |
| `pad=.06` | Free edge as a share of the picture. Outline and glow get their own room on top |
| `fit=each` | `same` uses one distance for the whole set, so a ring stays smaller than a shield |

Everything `photo` offers also works here, such as `quality`, `look`, `ev`, `clip` and `bg`. Icons start with `sky=soft`, an 85 mm lens and 128 samples. Clear pixels next to the subject carry its color, so game engines show no dark seam when they scale the picture. `photo` and `film` accept `bg=none` as well. A clear film needs a folder of frames, since MP4 has no transparency.

Check an icon inside the conversation with `"preview":"icon:sword*:outline=8"`. Several subjects share one sheet, such as `"preview":"icon:each"`.

Icons of one set are prepared and compressed side by side while the graphics card traces one after another. On the machine below, 64 icons took 2.4 s at 512 × 512 and 1.2 s at 256 × 256 with 128 samples and denoising, including program start. On a processor without a usable card, `shadow` is left out.

In the desktop window **F12** saves the current view as a finished picture beside the document. **Shift+F12** does the same with a clear background.

### How the work is shared

The graphics card traces rays with its ray tracing units through Vulkan or DirectX 12. Macs and cards without those units use a compute shader and a tree built on the processor. The processor poses the next film frame, packs geometry, layers particles and beams, maps color and compresses images while the card keeps tracing. Without a usable card the same scene and light go through the [offline integrator](#choose-a-preview-a-reference-render-or-a-lower-detail-model) on the processor. That path is far slower and leaves out `fstop`, `fog` and `shutter`.

A graphics driver can stop work that takes it too long. JoltCAD checks that every step really ran. If one did not, `device=auto` renders the picture on the processor and `device=gpu` reports an error. Camera and multi-view previews use the quick renderer when there is no graphics card or when sampling one view would take it more than ten seconds.

Tests compare all three paths on opaque, coated and glowing scenes. Average difference in linear light is below 0.4%.

The denoiser runs in JoltCAD's own GPU kernels. Its trained weights come from [Intel Open Image Denoise](https://www.openimagedenoise.org/) under the Apache 2.0 license.

### Measured against Cycles

Blender 5.2.2 with OptiX and JoltCAD rendered the same GLB, camera and panorama with 6 bounces and denoising. Times are the best of three alternating runs on a Ryzen 7 7800X3D and RTX 4070 while another program used part of the card. Errors are relative mean squared error against each renderer's own converged picture.

| Scene | Samples | JoltCAD | Cycles, warm | Error, JoltCAD / Cycles |
| --- | ---: | ---: | ---: | --- |
| Character with glass, 130,000 triangles | 32 | 0.21 s | 0.87 s | 0.00095 / 0.00079 |
| | 128 | 0.44 s | 2.14 s | 0.00039 / 0.00032 |
| Harbor, 639,000 triangles | 32 | 0.44 s | 2.15 s | 0.0020 / 0.0021 |
| | 128 | 0.80 s | 4.44 s | 0.00096 / 0.00086 |

Both start from a loaded project. From a saved project to a finished PNG with 32 samples, including program start, the character took 0.76 s against 3.2 s and the harbor 0.71 s against 9.6 s. Blender's figure includes importing the GLB. A saved .blend file would open faster. The first picture after installing or updating a graphics driver adds one or two seconds of shader setup.

The tracer spends its rays where they help. A tree over all lights finds the lamps that matter at each point, and every 8 × 8 block of pixels learns during the first passes how many sun, sky and lamp rays are worth their cost. While a film plays, geometry that stands still stays on the card. A shutter splits the samples of a frame over up to 32 poses and moves the camera without steps.

### Limits

- Hair strands and light focused by curved glass onto other surfaces are not simulated. Use [GLB export](#glb-and-blender-handoff) for a renderer that has them.
- Fog is even throughout its layer. Smoke with a shape of its own is not simulated.
- Film frames are independent. Use `quality=good` or better if fine texture shimmers.

## Discover commands, recover edits and measure latency

Use the [project handshake](#joltcad-140--ai-modeling-api) before editing. A resident MCP connection keeps the current document and its recent checkpoints in memory. Use a fresh document for a separate design. The tool remains usable with only a `code` argument.

### Ask the running build

The first `workspace` reply in a connection includes `manual`, every signature in every group with a craft guide, the common style guides and worked examples in one block (~40 KB). Say what you are about to make and it comes cut to that job, about 40% shorter: `workspace realistic vehicle`, `workspace semi person clip`, `workspace cartoon land animal`. The first word is the look (`realistic semi cartoon lowpoly voxel pixel psx`), the others are the subjects (`person animal land vehicle machine weapon prop building room clip`, or everyday words for them such as `tiger` or `car`). What is left out is named at the end. Words it does not know change nothing. `style NAME` does not repeat a guide that the manual held. Read it once and build from it; do not page through `capabilities GROUP` afterward just to discover command names, since that repeats the same text one page at a time and costs a round trip per page.

```text
capabilities fillet
capabilities topology 0
help fillet bevel cavity
```

Use `capabilities` queries for one group's limits or a specific command's exact signature. `help` accepts several topics in one call (`help fillet bevel cavity`); an unrecognized topic returns inline instead of failing the rest of the batch. The CLI also accepts `joltcad capabilities` with the same arguments. The versioned JSON index shares signatures with `help`. Its first page includes enabled groups, limits, target behavior, compiled features, fallback effects and the installation status of optional worker scripts. A script being present says nothing about its Python packages. Check it with the CLI before relying on it.

Use a group name to page through up to 16 signatures per request. Follow the returned `next` offset. A command lookup returns its own signatures or `available=false`. Group smoke steps run in order on a blank project. `help design` covers the extra modeling commands. Use the narrower form when supplying context to a model.

### Recover from a failed batch without resending it

A batch is atomic. If command 2 of 7 is wrong, nothing is saved. The server keeps the whole batch, reads on past the mistake and lists every other mistake that does not follow from an earlier one, up to eight:

```text
start box a 1 1 1;box b 1 1;fillet a .1 bogus=1;box c 1 1 1;move c 0 0 2;box d 1 1
command 2 (box b 1 1): usage: box id x y z [bevel=0 [segments=3]]
command 3 (fillet a .1 bogus=1): unknown option 'bogus'
command 6 (box d 1 1): usage: box id x y z [bevel=0 [segments=3]]
earlier: #1 box a 1 1 1
resume=181d681aee3c598d (nothing saved yet, the other commands are kept). Send only corrections by number: ...
```

`earlier` lists the commands that made or changed the parts in question, so nobody has to count. Send the corrections and nothing else:

```text
resume 181d681aee3c598d #2 box b 1 1 1;#3 fillet a .1;#6 box d 1 1 1
```

Commands after a number replace that command, so `#2 box b 1 1 1;move b 2 0 0` puts two in its place. `#3` with nothing after it drops the command. The corrected batch runs as one atomic edit. If something is still wrong, the reply has new numbers and a new token. Without a number, the text replaces the failed command and everything after it. A token holds for one revision. The last four failed batches stay correctable, and `#+ COMMAND` adds one to the end. An edit from elsewhere invalidates it, and sending the whole batch again always works. Batches begun with `start` or `trial` keep that meaning.

A corrected batch goes on from the last good state before the first change, so painting that took seconds is not done again. The result is the one a batch without the mistake would have had. A batch that read a picture from a file starts over, since the file may have changed.

#### Repairs

Some mistakes have one sensible answer. MCP batches apply it and name it in the reply after `mended:`. The saved file holds the commands that ran. When five or more surfaces or parts went as asked, one line counts them, so the lines that remain are worth reading.

| Mistake | Repair |
| --- | --- |
| Another edit on a part with live cuts or fillets | `cage_apply` or `cage_release` first |
| `bind` to the root joint | A new child joint `ROOT_body` at the origin |
| `delete` of a part that copies follow | `unlink` for the copies, they keep their shape |
| `decimate` below what seams allow | `budget` at the same limit |
| `scatter` where nothing fits | A smaller `gap=` and a steeper `slope=` |
| `fillet` or `bevel` wider than the part allows | 90% of the reported safe radius |
| `bevel` on a part that is not convex | `fillet` with the same radius |
| Baking or painting before `unwrap` | `unwrap` at the requested size |
| `paint` with a recipe name such as `iron` | `dress` with that recipe |
| `stripmap` on uneven sections | `tilemap` at the same scale |
| Cutter faces that touch the part | The cutter grows by 0.15 to 0.55% |
| `loft` rings out of order | Sorted by height |
| `dress` or a cut on a linked copy | `unlink` first |
| `array` or `radial` with one copy | Skipped |
| `delete` of parts that are not there | The rest is deleted |
| `preview` as a command | Skipped, it is a field beside `code` |
| `check ID` | `check` of the whole scene |
| A pond wider than its hollow | The largest radius that fits |
| `reshape` of a linked copy | Its source takes the shape, all copies follow |
| Part names with spaces between them for `coat`, `dress`, `etch`, `facets` or `mat` | One list with commas |
| Several places in one `ring=` | One line for each |
| `tube`, `limb` or `lathe` points joined with `/` | Points with spaces |

A query that finds nothing, such as `bounds` of a missing part, reports that in place and does not undo the edits beside it. `require`, every `...check` and `strict` still do.

### Several steps in one request

Edits, files and the end of the task may share one MCP request:

```json
{"code":"start style cartoon;box crate .6 .6 .6;dress crate planks;stylecheck;icon crate Crate.png;studio Parts;done","preview":"photo"}
```

Steps run in order. The preview shows the scene after the last edit. If a step fails, the ones before it stay done and the reply lists what has not run. `op_id` and `replace` need a single step.

### Review a small change

For exact placement, ask for `inspect ID` first. Use the returned transform and bounds. Reserve image input for checks such as alignment in a particular view, silhouettes or a reflected highlight. A saved trial preview can be reused on acceptance when the revision, commands, camera and timing agree.

1. Send the changed commands in a single `trial` with the expected `rev`. Request a quick preview if the change needs a visual check.
2. Read `changes @TOKEN` with the token issued by the trial. The response includes the base revision, total, changed IDs, reused mesh count and next offset. `changes @TOKEN 32 16` starts at item 32 and requests 16 IDs.
3. Send `accept TOKEN` once with the original revision and an operation ID. A new trial supersedes the old one. A changed file or mismatched artwork invalidates acceptance.
4. Use `changes` without a token to compare with the retained previous revision. The default page contains 32 IDs and the maximum is 128. This query describes added, removed, transformed, re-meshed or resurfaced parts. Check animation, cameras and effect changes with their own queries. Rebuilt but equivalent parts can appear as changes.

On a tool error, inspect `structuredContent.diagnostic`. It supplies a category, repair hint and the available command index, feature, item, corner, edge, unit and tolerance. Fields without evidence are null. An excessive convex bevel reports `limit_m`. Retry a smaller radius on the named part with a fresh ID. A revision conflict requires inspecting the current workspace before retrying.

### Interruptions and receipts

The following is a sample MCP tool argument object. Substitute the current revision and an existing part ID.

```json
{
  "code": "move housing .002 0 0",
  "rev": "REPLACE_WITH_CURRENT_REVISION",
  "op_id": "adjust-17",
  "deadline_ms": 3000,
  "metrics": true,
  "client_ms": {"generation": 194, "transport": 8}
}
```

- Choose a unique `op_id` of 1–64 ASCII letters, digits, periods, underscores or hyphens. Avoid a leading period. Retry the exact request with the same ID. Timing fields and deadlines may change. A different command or revision with the same ID conflicts. A replay reports the recorded outcome and revision. It does not regenerate a previous image.
- Query `receipt adjust-17` on its own after a disconnect. The connection holds up to 128 recent outcomes for the selected document. Journaled edits also carry hashed operation markers. A saved marker can be recovered after restart while its batch still exists. Undo, clear, replacement or manual history edits can remove markers. Queries, errors, cancellations, undo, redo and separate file deliveries rely on connection-local outcomes. After an unknown result inspect the revision and any output folder before issuing another operation.
- `deadline_ms` accepts 1–3,600,000 and starts when the complete request frame arrives, including queue time. Use the MCP `notifications/cancelled` notification with the JSON-RPC request ID. The optional MCP `_meta.progressToken` receives phase notifications. Jobs check for cancellation cooperatively. An in-flight kernel or system call may finish first. A cancellation arriving after atomic publication cannot roll back that publication.
- The reader accepts frames up to 1 MiB and queues up to 16 requests. Evaluation and commits stay serial. Scene commands are still limited to 64 KiB. Use `build` for larger generated files. Send task completion controls alone.

### Read timings without collecting content

`metrics=true` adds `structuredContent.timings` to the response. `elapsed_us` measures server time from receipt through response preparation. `phases_us` groups time by the phases visited, including opening, revision checks, parsing, evaluation, validation, preview, export, publication, history and encoding. `cache` describes the session and `preview_hit` records actual image reuse. Rejected, cancelled, expired and replayed calls are recorded too.

A client can supply measured `client_ms` durations named `generation`, `transport`, `queue`, `return` and `user_to_send` in the range 0–86,400,000 ms. Omit unknown durations. Avoid adding overlapping intervals. The server cannot infer model generation time or when the user first saw a frame. The desktop reports reload-to-frame and, when recent, file-write-to-frame latency in separate viewer events.

Timing rows are local and best effort. They contain no command text, paths, part IDs, operation IDs, image bytes or prompts. JoltCAD rolls its own `JoltCAD/timings.jsonl` at about 2 MiB in the platform cache directory. On Linux this is under the XDG cache or `~/.cache`, on macOS under `~/Library/Caches` and on Windows under local app data. Set `JOLTCAD_TIMINGS=off` to disable persistence. A custom `.jsonl` destination accepts only an empty file or a recognized timing stream and stops appending at the limit.

### Bound interactive memory

The saved command journal remains authoritative. Recent checkpoints share geometry, materials and cameras. Immutable mesh identities cache topology results and local socket extents. A material edit can reuse solved skin weights. Geometry, attachment transforms and binding changes invalidate the relevant inputs. During a batch, repeated primitive dimensions reuse construction work. Each separate object keeps independent geometry. Use `link` for an intentional instance.

A cached undo or draft acceptance checks the content of sibling PNGs read by the scene. Unchanged images avoid a full replay. Changed or uncertain dependencies trigger a fresh evaluation. The `replay_artwork` phase identifies this work on acceptance. If the reviewed artwork changed, review a new trial. Missing or evicted checkpoints fall back to replay. Redo retains removed suffixes within the current session.

The history keeps at most 16 entries in each direction with an estimated 48 MiB shared budget for retained scenes. Set `JOLTCAD_HISTORY_MIB=0` to force replay, or lower the budget to 1–48. It is an estimate for checkpoints, not a process memory limit. The session may retain a committed PNG and an exact trial PNG up to 1 MiB each. Changing the trial body, camera, time or revision prevents inappropriate reuse. Image-reading trials and external review references bypass trial reuse.

## Scripts in a batch

A batch can hold loops, names, formulas, conditions, commands of your own and random numbers. The script unfolds into plain commands before anything runs, so the saved `.forge` file has no script in it, opens in any version and replays the same.

```text
start style realistic
mat stone 8a8378 0 .9
let rows=6, n=9
def block(x,z,w=.38) {
  box b.{x:.2f}.{z:.2f} {w} .2 .14 .015 @{x},{rnd(.008)},{z} ^0,0,{rnd(1.5)} :stone
}
for r in 0..rows {
  for i in 0..n { block(i*.4 + .2*(r%2), .07+r*.15, rnd(.34,.39)) }
}
```

54 stones, none of them alike, from 330 characters.

### Names and formulas

- `let r=.4, tones=[oak,walnut]` names values. `r=.4` alone does the same, `r+=.1` changes one.
- `{...}` anywhere in a command writes the value of a formula: `cylinder post.{i} {r/2} {h} @{cosd(a)*2},0,{h/2}`. `{a,b,c}` writes `a,b,c`. `{i:02}` pads with zeros and `{x:.2f}` sets the digits. Other numbers have up to five.
- Operators are `+ - * / // % **`, `== != < > <= >=`, `and or not`, `in`, `a if test else b` and `test ? a : b`.
- Functions are `sin cos tan asin acos atan atan2` in radians, `sind cosd` in degrees, `sqrt abs min max floor ceil round int sign fract mod pow exp log hypot deg rad`, `mix(a,b,t) clamp(x,a,b) step smoothstep noise(x,y,z)`, `len sum range enumerate zip str`, `append(L,x)` for a list with one more item, and `pi`, `tau`.
- A list is `[1,2,3]` or `[oak,walnut]` and may go over several lines. `L[i]` starts again past the end, so `tones[i]` always has an answer. `[1,2]+[3,4]` adds item by item.
- A name nobody set is a word inside a list, a function or a call, as in `pick(rusty-metal,worn-paint)`. In a formula of its own it is a mistake. Quotes make a word of anything: `'a b'`. Values go into words with braces, in quotes or without: `let P=f"tail{i}", Q=arm.{i:02}.l`.

### Blocks

- `for i in 0..12 { ... }` counts from 0 to 11. `0..=12` includes the end, `0..2 step .25` and `range(0,2,.25)` set the step, `for i 12 { ... }` is the short form.
- `for m in [oak,ash] { ... }`, `for a,b in [[1,oak],[2,ash]] { ... }`, `for i,m in enumerate(tones) { ... }` or just `for i,m in [oak,ash]`. A list may hold patterns of parts: `for s in [rope.*,cap*]`.
- `if test { ... } else if other { ... } else { ... }`. `break` and `continue` work in loops.
- `def leg(x,y,h=.7) { ... }` makes a command of your own. Call it as `leg(.4,.3)` or `leg .4 .3 h=.8`. Values that it sets stay inside. A def may call itself, up to 40 deep. A def with the name of a command, such as `def box(id,w) { ... }`, uses that command inside.
- Names and defs stay for later calls in the same connection. They are gone after a restart. The parts are not.

### Creatures

`body rex tiger h=.95` runs one of the recipes on board, which are written in this language. See [Animals and people](#animals-and-people). `building hut cottage size=7,6` does the same for houses, see [whole maps](#whole-maps).

### Random numbers

`rnd()` lies in 0 to 1, `rnd(a)` in -a to a, `rnd(a,b)` in a to b. `randint(a,b)` includes both ends. `pick(a,b,c)` or `pick(L)` takes one, `shuffle(L)` mixes a list. The numbers depend on `seed N` and on the place of the command in the batch, so a corrected batch keeps the shapes you saw.

### Mistakes

A block with its body is one command and has one number. A mistake names that number, the round of the loop and the finished command. What fails in every round is told once:

```text
command 3 at i=0 (bevil c.0 .01): unknown command bevil, use help (and 3 more like it)
command 5 called by #6 (cylinder leg.1 .05 -1 @1,0,.5): expected a positive length, got -1
```

[Resume](#discover-commands-recover-edits-and-measure-latency) with the whole block: `resume TOKEN #3 for i in 0..4 { ... };#5 def leg(x) { ... }`.

A batch unfolds to at most 20,000 commands and 2 MiB. Files that are written, `photo`, `export` and the like stay outside of blocks. Style sheets in a `print` drawing keep their braces.

## Complete JoltCAD 1.4.0 tool reference

This chapter documents **every single tool** in JoltCAD: all **476 scene and session commands** (477 signatures across **33 capability groups**), all **CLI subcommands**, all **MCP arguments and preview modes**, all **4 optional offline Python CLI workers**, and the **Roblox Studio bridges**. Every group includes its exact signatures, typical AI batch pattern, and the concrete advantages over driving Blender with `bpy` Python scripts.

### Conventions, limits and build features

- **Coordinate system & units.** Right-handed **Z up**, front toward **−Y**, **meters** for lengths (or physical `mm`/`cm`/`in` in unit-aware `assemblies` commands), **XYZ degrees** for rotations (`T · Rz · Ry · Rx · S · p`), full dimensions except where a parameter says `radius`.
- **Syntax.** Lowercase verbs, whitespace-separated tokens, `;` or newline between statements, `//` line comments. `[arg=default]` marks an optional argument. `a|b` selects one literal option. `S` selects an exact object ID, trailing-star prefix (`leg*`), or `*`. Creation commands and `copy`/`link` accept optional trailing suffixes `@x,y,z ^rx,ry,rz :material`.
- **Atomicity.** Every batch runs on staged copy-on-write tables. Any syntax error, geometric failure, budget overflow, or failed `require`/strict check rolls back the entire batch and leaves the `.forge` file untouched.
- **Engine limits** (queryable live via `capabilities`): `4 MiB` `.forge` source (`65,536` commands), `64 KiB` single MCP `code` payload, `32,768` objects, `2,000,000` displayed triangles, `512` materials, `256 MiB` decoded textures (`JOLTCAD_TEXTURE_MIB`), `48 MiB` undo checkpoint budget (`JOLTCAD_HISTORY_MIB`), `32 KiB` query reply text, `20,000` default Studio triangles per mesh, `1,048,576` draft preview pixels.
- **Compile-time features** (`compiled` in `capabilities` JSON): `gpu` (Vulkan/DX12/Metal hardware visibility, shadow, draft & compute passes; falls back to CPU), `reference` (progressive HDR CPU path tracer `reference`; falls back to `trace`), `sculpt` (non-destructive tangent-space `sculpt*` layers; falls back to cage edits/`dynpatch`), `embedded-art` (embedded Mossbell textures; distribution builds load them from the adjacent `assets/mossbell` folder).

#### Master capability group index

| # | Group ID | Signatures | Verbs | Feature gate | Deep-dive guide | Smoke test |
|---:|---|---:|---:|---|---|---|
| 1 | `geometry` | 16 | 16 | Core | [Geometry](#geometry-reference) | `box sample 2 1 .2 .025;require` |
| 2 | `optimization` | 4 | 4 | Core | [Optimization](#surface-refinement-and-triangle-budgets) | `box sample 1 1 1;catmull sample 1;require` |
| 3 | `animation` | 21 | 21 | Core | [Rig & motion](#skeletons-skinning-and-animation-packs) | `joint base - 0 0 0;clip nod 1;track nod base 0,0,0,0 1,5,0,0;keys nod base` |
| 4 | `scene-fx` | 16 | 15 | Core | [Effects](#lighting-signs-and-effects) | `lighting studio 14;fx aura gate 0 0 0;effects` |
| 5 | `document` | 78 | 81 | Core | [Contract](#joltcad-140--ai-modeling-api) · [Sessions](#discover-commands-recover-edits-and-measure-latency) | `box sample 1 1 1;move sample .1 0 0;check` / `undo` / `redo` / `changes` |
| 6 | `topology` | 43 | 43 | Core | [Topology](#editable-topology-and-live-modifiers) | `box plate 2 1 .2;cage plate;pick plate rim edge z:max;picked plate rim` |
| 7 | `texturing` | 26 | 26 | Core | [Texturing](#physical-texture-authoring-and-review) | `box plate 2 1 .2;unwrap plate 128;uvcheck plate size=128` |
| 8 | `kinematics` | 43 | 43 | Core | [Kinematics](#motion-authoring-and-checks) | `joint base - 0 0 0;jointaxes base` |
| 9 | `profiles` | 2 | 2 | Core | [Delivery profiles](#compact-glb-delivery-and-cost-estimates) | `box panel 2 1 .1;export_cost playback` |
| 10 | `paths` | 32 | 32 | Core | [Paths & ornament](#editable-paths-surfaces-and-ornament) | `curve3d guide line 0,0,0 1,0,0;curveinfo guide` |
| 11 | `organics` | 34 | 34 | Core | [Organics](#organic-surfaces-and-assemblies) | `landmark hip - 0,0,1;anatomycheck hip` |
| 12 | `sculpt` | 7 | 7 | `sculpt` | [Organics](#organic-surfaces-and-assemblies) | `sphere head 1 16 8;sculptlayer brow head;sculptinfo brow` |
| 13 | `assemblies` | 63 | 63 | Core | [Assemblies](#physical-assemblies-and-body-surfaces) | `units mm;allowance gap 2mm .1mm;unitvalue $gap m` |
| 14 | `light-fx` | 10 | 10 | Core | [Attached FX](#attached-effects-glow-and-delivery) | `fxlens 1 on;fxreport glb` |
| 15 | `inspection` | 17 | 17 | Core | [Inspection](#locked-inspection-views-and-visual-feedback) | `lookdev paint strip;viewlooks paint` |
| 16 | `finishes` | 3 | 3 | Core | [Finishes](#finish-a-surface-and-preserve-its-identity) | `mat steel 808890 .9 .22;finish steel coat=.4;finish_info steel` |
| 17 | `layers` | 5 | 5 | Core | [Finishes](#finish-a-surface-and-preserve-its-identity) | `mat a 556677;mat b DDBBAA;box p 2 1 .1 :a;unwrap p 128;layer worn a b edge=1;layercheck worn p 128` |
| 18 | `motion-lod` | 2 | 2 | Core | [Rendering & LOD](#choose-a-preview-a-reference-render-or-a-lower-detail-model) | `sphere body .2 16 8;lodcheck body 150 rest error_mm=80` |
| 19 | `compute` | 1 | 1 | `gpu` (CPU fallback) | [Rendering & LOD](#choose-a-preview-a-reference-render-or-a-lower-detail-model) | `box p 1 1 1;camera c 0 -3 1 0 0 0 45 36 64 48;gpucheck c backend=cpu runs=1` |
| 20 | `offline` | 1 | 1 | `reference` | [Rendering & LOD](#choose-a-preview-a-reference-render-or-a-lower-detail-model) | `sphere ball .5 12 8;camera c 0 -3 1 0 0 0 45 36 48 36` / `reference c proof 1 17` |
| 21 | `style` | 2 | 2 | Core | [Styles](#route-a-build-by-art-style) | `style realistic;box crate .6 .4 .4 .01 3;dress crate planks size=64;stylecheck` |
| 22 | `dress` | 2 | 1 | Core | [Styles](#route-a-build-by-art-style) | `box crate .6 .4 .4 .01 3;dress crate planks size=64;dress recipes` |
| 23 | `photo` | 3 | 3 | `gpu` or `reference` | [Pictures and films](#finished-pictures-and-films) | `box p 1 1 1;camera c 0 -3 1 0 0 0 45 36 64 48` / `photo c proof.png samples=2 size=64x48` |
| 24 | `intake` | 4 | 4 | Core | [Game assets](#from-idea-to-game-asset) | `box body .4 .3 .3;box head .25 .25 .25 @0,-.2,.2;remesh * 800 name=pet texture=128;shells pet` |
| 25 | `autorig` | 4 | 4 | Core | [Game assets](#from-idea-to-game-asset) | `box body .3 .7 .3 @0,0,.6; … ;autorig * quadruped` |
| 26 | `coat` | 9 | 7 | Core | [Game assets](#from-idea-to-game-asset) | `box a .4 .4 .4;coat a worn-paint res=128;etch a rivets ring=z:.1 width=.03 res=128;coat looks` |
| 27 | `nature` | 14 | 14 | Core | [Game assets](#from-idea-to-game-asset) | `terrain land hills size=8 detail=24 res=128;tree oak oak height=2 tris=300;drop oak on=land` |
| 28 | `critic` | 3 | 3 | Core | [Game assets](#from-idea-to-game-asset) | `box a 1 1 1 @0,0,.5;box b .4 .4 .4 @0,0,1.25;mistakes` |
| 29 | `ship` | 1 | 1 | Core | [Game assets](#from-idea-to-game-asset) | `box crate 1 1 1;box lid 1 1 .1 @0,0,.6` / `ship Crate engine=unity` |
| 30 | `details` | 1 | 1 | Core | [Surface hardware and controls](#surface-hardware-and-controls) | `box wall .4 .1 .4;detail k knob at=0,-.05,0;require` |
| 31 | `script` | 7 | 7 | Core | [Scripts](#scripts-in-a-batch) | `let n=3;for i in 0..n { box p.{i} .3 .1 {1+rnd(.05)} @{i*.32},0,.5 }` |
| 32 | `budget` | 2 | 2 | Core | [Triangle limits](#a-whole-model-inside-a-limit) | `sphere a .3 32 16;box b .1 .1 .1 @.3,0,0;budget * 200;sphere c .1 8 6 @1,0,0;card c` |
| 33 | `gears` | 1 | 1 | Core | [Game assets](#wheels-chains-and-sprockets) | `gear w wheel r=.3 spokes=24;gear c chain wheels=0,.3,32/.4,.35,16` |

---

### Group 1 · `geometry` (16 commands)

Creates closed, outward-wound, UV-mapped solids directly from parametric specifications. Deep-dive: [Geometry reference](#geometry-reference).

**Why JoltCAD beats Blender here:** Every primitive accepts full meter dimensions, optional `@pos ^rot :mat` placement, and produces sealed manifold UVs in one single-line token—no `bpy.ops.mesh.primitive_*_add` cursor dependence, no manual `Apply Scale` before beveling, no `bmesh` face-winding surprises, and 7× fewer prompt tokens on typical multi-part builds.

```text
mat oak 8B5A2B 0 .62 oak;box top 1.6 .8 .05 .01 :oak @0,0,.75;lathe leg 24 .03,0 .04,.35 .025,.72 :oak @-.7,-.3,0;require
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `text` | `text id width height depth WORDS... [curve=6] (Inter, XY, extrusion Z, curve=2 for small letters in games)` | Extrudes fitted Inter-Medium lettering as a sealed solid in XY along Z; supports boolean cutting and signage. `curve` is the number of steps for each bend, so 2 makes signs with far fewer triangles. |
| `mesh` | `mesh id x,y,z[,u,v] ... / i,j,k ... (closed, zero based)` | Builds a closed indexed triangle mesh with explicit UV coordinates; validated for manifoldness and non-degeneracy. |
| `leaf` | `leaf id length width fold arc [steps=16]` | Generates a thin closed organic blade/leaf with lengthwise arc and transverse V-fold; ideal for foliage and petals. |
| `sweep` | `sweep id radiusX radiusY twistDegrees sides x,y,z x,y,z ...` | Sweeps a closed elliptical cross-section along a 3D polyline with progressive axial twist; great for conduits and cables. |
| `box` | `box id x y z [bevel=0 [segments=3]]` | Creates an axis-aligned box with full dimensions `x y z` and optional built-in edge bevel (`bevel`, `segments`). |
| `cylinder` | `cylinder id radius depth [sides=32]` | Creates a capped Z-axis cylinder of given `radius` and full `depth`. |
| `cone` | `cone id bottom_radius top_radius depth [sides=32]` | Creates a cone or frustum along Z; set `top_radius` to `0` for a sharp apex. |
| `sphere` | `sphere id radius [sides=32 [rings=16]]` | Creates a UV sphere of given `radius` with configurable longitude `sides` and latitude `rings`. |
| `torus` | `torus id major_radius minor_radius [sides=48 [tube_sides=12]]` | Creates a sealed torus in XY around the Z axis. |
| `extrude` | `extrude id depth [smooth] x,y x,y x,y ...` | Triangulates a simple 2D polygon (concave supported) and extrudes it along Z by `depth`. `smooth` rounds the outline into one curve. |
| `lathe` | `lathe id sides [smooth] radius,z radius,z ... (outline from the bottom up, flats and hollow walls allowed)` | Revolves an outline of `radius,z` points around local Z into a sealed solid. List it from the bottom up the outside, then down the inside for cups and rings. Flat steps and undercuts are fine as long as the outline does not cross itself. |
| `tube` | `tube id radius sides [smooth] x,y,z x,y,z ... (last point = first point closes a ring)` | Sweeps a circular cross-section along a 3D polyline with sealed end caps. A path that ends where it starts becomes a ring without caps, for rims, rails and gunwales. |
| `limb` | `limb id sides x,y,z,r[,high] x,y,z,r[,high] ... [up=x,y,z\|from=x,y,z]` | One smooth body through every point and radius, with round ends. `r,high` are half the width across and half the height. Radius 0 at an end makes a tip. The way to build bodies, legs, necks, tails, horns, roots and handles. For flat ones such as straps, petals and locks of hair, `up=` is the direction the high side faces all along, and `from=` a place it faces away from, like the middle of the head. |
| `sheet` | `sheet id thickness row row ...` | A curved solid skin through rows `x,y,z/x,y,z/...` of points. A row with fewer points is filled up along its way. A point given twice is a hard corner, a row that stays in one point makes a fan. For wings, cloth, awnings, ears and body panels. |
| `taper` | `taper id z,w,d[,x,y] z,w,d[,x,y] ... (ascending z)` | Lofts rectangular stations (`z`, width `w`, depth `d`, optional center offset `x,y`) into tapered columns/pillars/housings. |
| `loft` | `loft id [smooth] z:x,y:x,y:x,y z:x,y:x,y:x,y ... (ascending z, matched simple rings)` | Connects matched simple 2D rings (including concave profiles) across ascending Z levels into a sealed loft. `smooth` curves the body around the rings and from one to the next. |

---

### Group 2 · `optimization` (4 commands)

Refines silhouette smoothness or reduces triangle counts cleanly to target game budgets. Deep-dive: [Surface refinement and triangle budgets](#surface-refinement-and-triangle-budgets).

**Why JoltCAD beats Blender here:** Decimation and Catmull–Clark smoothing preserve watertightness, check remaining scene budgets up front, keep shared meshes linked when a reduction is unnecessary, and let AI hit exact game/Roblox triangle budgets in one atomic call without modifier-stack ordering pitfalls.

```text
box hero .6 .4 .8;catmull hero 2 45;character hero 12000 1;require 15000
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `subdivide` | `subdivide id [levels=1 [crease=180]]` | Subdivides triangles uniformly (1–4× per level) while holding sharp edges above `crease` degrees; checks budget early. |
| `catmull` | `catmull id [levels=1 [crease=180]]` | Applies Catmull–Clark smoothing with optional crease-angle preservation; ideal for stylized silhouettes. |
| `decimate` | `decimate S target\|50% [polish=1]` | Quadric-error simplifies a mesh down to `target` triangles, several parts to that many together, or to a share of what they have, while preserving silhouette and optional normal/edge polish. |
| `character` | `character id [target=20000 [polish=1]]` | Game-character budget simplifier tuned for articulated assets and Roblox's 20,000-triangle per-mesh cap. |

---

### Group 3 · `animation` (21 commands)

Core skeletal rigging, binding, keyframe/track authoring, key reduction, bending checks, and clip transition blending. Deep-dive: [Skeletons, skinning and animation packs](#skeletons-skinning-and-animation-packs).

**Why JoltCAD beats Blender here:** Skeletons, skinning, weight pins, and keyframe tracks live in plain text with no Pose/Edit/Weight-Paint mode juggling. Built-in `strain`, `drift`, `match`, and `joinclip` mathematically check skin stretch, verify lossy key reduction in millimeters, and locate optimal transition frames automatically—tasks requiring hundreds of lines of custom `bpy` math in Blender.

```text
joint root - 0 0 0;joint spine root 0 0 .9;bind torso spine;clip idle 2 loop;track idle spine 0,0,0,0 1,0,0,8 2,0,0,0;strain idle 1 15;pack core idle
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `joint` | `joint id parent\|- x y z (first root at 0 0 0)` | Defines a skeleton joint at world rest position `(x,y,z)` under `parent` (or `-` for root). |
| `bind` | `bind id\|prefix* joint` | Rigidly binds matched meshes to one joint (100% weight). Takes a list such as `door,bolt*`. |
| `skin` | `skin id\|prefix* radius [joint...]` | Computes smooth distance-falloff skin weights (up to 4 influences/vertex) across all or listed joints. |
| `unbind` | `unbind id\|prefix*` | Removes rig bindings from matched objects while keeping their rest geometry. |
| `weights` | `weights region` | Queries the exact joint weight distribution across vertices in a named `region`. |
| `pin` | `pin region joint=weight [joint=weight...]` | Explicitly overrides and pins normalized joint weights for a named vertex `region` (persists across split normals/UVs). |
| `unpin` | `unpin region` | Releases pinned weight overrides on `region` so automatic skinning resumes. |
| `clip` | `clip name seconds [loop\|once]` | Declares a named animation clip with positive duration and playback mode (`loop` default or `once`). |
| `key` | `key clip joint second rx ry rz [dx dy dz]` | Inserts or updates one local XYZ degree rotation (and optional meter translation) keyframe on `clip`. |
| `track` | `track clip joint t,rx,ry,rz[,dx,dy,dz] ...` | Sets an entire joint keyframe track in one compact statement (sorted timestamps). |
| `unkey` | `unkey clip joint second` | Deletes the keyframe on `joint` at `second` in `clip`. |
| `reduce` | `reduce clip new [degrees=.08 [mm=.2 [protect_second...]]]` | Creates a key-reduced copy `new` of `clip` within angular/linear error tolerances while preserving protected times and markers. |
| `drift` | `drift clip candidate [fps=48 [max_mm]]` | Measures worst world-space vertex displacement (mm) between `clip` and `candidate`; fails batch if `max_mm` is exceeded. |
| `strain` | `strain clip [second [max_percent]]` | Measures maximum skin edge stretch and compression. Without `second` it sweeps the whole clip and names the worst moment. Aborts the batch if over `max_percent`. |
| `match` | `match source cut target\|@pack [fade=.2 [fps=30]]` | Searches `target` clip or `@pack` for the lowest-error pose/velocity transition time from `source` at `cut`. |
| `joinclip` | `joinclip new source cut target\|@pack [fade=.2 [fps=30]]` | Bakes a smooth blended transition from `source` (at `cut`) into the best-matched point of `target`/`@pack` as clip `new`. |
| `pack` | `pack name clip...` | Groups named clips into an ordered animation pack (`@name`) for `export`, `studio`, `match` and `joinclip`. |
| `rig` | `rig [joint]` | Inspects the full joint hierarchy or one joint's parent, rest pivot and bound objects. |
| `clips` | `clips` | Lists all defined animation clips, durations, loop modes and key totals. |
| `packs` | `packs` | Lists all defined animation packs and their ordered clip lists. |
| `keys` | `keys clip [joint]` | Dumps keyframe times and poses for `clip` (all joints or a specific `joint`). Long clips answer with one line per joint first. |

---

### Group 4 · `scene-fx` (15 commands / 16 signatures)

Scene lighting presets, wall signs/flipbooks, floating holograms, particles, point lights, beams, waves, layered FX kits, and visual-focus measurement. Deep-dive: [Lighting, signs and effects](#lighting-signs-and-effects).

**Why JoltCAD beats Blender here:** Real-time game VFX (flipbooks, holograms, particle emitters, beams, shockwaves, and Roblox Studio sun/moon clock lighting) are first-class declarative objects that preview live, export natively to Roblox Studio via `Effects.json`/`JoltCAD.lua`, AND quantify visual hierarchy via `fxcheck`/`fxfocus` so support effects never drown out the hero cue.

```text
lighting studio 18 2.2;fx portal gate 0 0 0 1 FF7929;light lamp 0 -.6 2.2 FFAA55 6 2.5;fxcheck portal.* .5;effects
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `lighting` | `lighting solid\|classic` | Selects orthographic `solid` clay/shaded inspection or `classic` studio-lit orthographic mode. |
| `lighting` | `lighting studio [clock=14 [brightness=2 [ambient=646978]]]` | Enables 50° perspective Roblox-matched Studio sun/moon lighting at `clock` hours (`0–24`), `brightness` and hex `ambient`. |
| `panel` | `panel id target front\|back\|left\|right\|top\|bottom file.png [opacity=1 [cols rows fps]]` | Mounts an alpha PNG decal or animated sprite-sheet flipbook onto an object's face (survives GLB as unlit quad & Studio as SurfaceGui). |
| `hologram` | `hologram id file.png x y z width height [RRGGBB=FFFFFF [cols rows fps]]` | Places a floating tinted billboard/flipbook hologram in world space. |
| `particles` | `particles id fire\|smoke\|sparks x y z [rate [life [speed [size [RRGGBB [sprite.png]]]]]]` | Creates a deterministic particle emitter (`fire`, `smoke` or `sparks`) with custom rate, lifetime, speed, size, tint and sprite. |
| `light` | `light id x y z RRGGBB range [brightness=1]` | Places a colored point light with falloff `range` (meters) and `brightness` (up to 16 active lights). |
| `beam` | `beam id x1 y1 z1 x2 y2 z2 width RRGGBB [end_width [end_RRGGBB [bend=0 [speed=0 [opacity=1]]]]]` | Spans an animated energy beam between two 3D points with taper, color gradient, bend arc and traveling-band speed. |
| `wave` | `wave id x y z radius RRGGBB [width [duration=1 [delay=0 [period=0 [opacity=1]]]]]` | Emits an expanding circular ripple/shockwave ring with timed duration, delay and optional repeating period. |
| `fx` | `fx id gate\|beacon\|fountain\|halo x y z [scale=1 [RRGGBB]]` | Spawns a cohesive multi-layer VFX preset (`id.*` beams, waves, particles and lights) in one token. |
| `fxcheck` | `fxcheck id\|prefix* [second=0 [az=32 el=25]]` | Measures visual coverage and energy ratio of the primary effect vs supporting FX layers at `second`. |
| `fxfocus` | `fxfocus primary support [factor=.35]` | Scales down supporting FX intensities/glows by `factor` so the primary visual cue reads clearly. |
| `fxedit` | `fxedit id\|prefix*\|* move dx dy dz \| speed factor \| tint RRGGBB` | Batch-translates, retimes (`speed`) or recolors (`tint`) matched effects in place. |
| `asset` | `asset file.png image_id\|-` | Maps a local effect PNG basename to a permanent Roblox `rbxassetid://` ID (or `-` to clear) for `studio` delivery. |
| `unfx` | `unfx id\|prefix*\|*` | Removes matched effects and any `light-fx` bindings/overrides attached to them. |
| `effects` | `effects [id]` | Lists all scene effects or prints full parameters for one effect `id`. |
| `assets` | `assets [offset]` | Lists all effect PNG references and their mapped Roblox asset IDs (paged). |

---

### Group 5 · `document` (81 commands / 78 signatures)

Core transforms, materials/PBR maps, procedural kits/mascots, linked instances, sockets, planar loops/regions, CSG booleans, UV/trim/paintmap tools, queries, quality gates, session controls, and exporters. Deep-dive: [Contract](#joltcad-140--ai-modeling-api), [Sessions](#discover-commands-recover-edits-and-measure-latency), [Atlas](#uv-atlases-and-ai-texture-painting), [Mapcraft](#modular-game-environments), [Mascot](#original-mascot-characters), [Paintcraft](#paint-a-unique-prop-or-reuse-a-wall-texture), [PBR](#review-a-surface-under-changing-light), [Studio](#roblox-studio-delivery), [View](#viewport-and-image-inspection), [Exchange](#glb-and-blender-handoff).

**Why JoltCAD beats Blender here:** Every scene query (`inspect`, `bounds`, `list`, `materials`, `check`, `require`, `studio_check`, `glb_check`, `changes`), transactional workflow (`start`, `trial`, `accept`, `undo`, `redo`, `receipt`), and delivery (`export`, `studio`, `uvkit`, `frames`, `shots`, `lod`, `trace`) speaks the exact same grammar with zero Python boilerplate, deterministic revision hashes, and atomic rollback on failure.

```text
start kit hall hall theme=play wear=2;mascot bell look=eerie @0,-2,0;studio_check;require 50000
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `pbr` | `pbr material\|@S rough.png\|- metal.png\|- normal.png\|-` | Attaches scalar roughness/metalness and +Y tangent normal PNGs to a named material or every material used by `@S`. |
| `pbrcheck` | `pbrcheck S [strict]` | Audits roughness/metalness/normal channel coverage, range and format on `S`; `strict` fails on warnings. |
| `subsurface` | `subsurface material weight radius_m [RRGGBB=FFFFFF]` | Enables translucent subsurface scattering weight (`0–1`), radius (m) and tint for material preview and offline trace. |
| `mat` | `mat name RRGGBB [metal=0 [rough=.48 [oak\|linen\|brushed\|checker\|mossTeal\|file.png]]]` | Creates or updates a named PBR material (sRGB hex converted to linear RGB, built-in procedural or sibling PNG). A PNG with transparency becomes a cutout. |
| `at`, `move`, `rotate`, `scale` | `at\|move\|rotate\|scale id x y z (absolute except move)` | Sets world origin (`at`), adds world delta (`move`), sets absolute XYZ Euler degrees (`rotate`), or sets local scale (`scale`; supports `prefix*`). |
| `camera` | `camera id eyeX eyeY eyeZ targetX targetY targetZ lens_mm sensor_mm width height [EV] \| camera id auto\|PART[*] [view=hero lens=60 size=1600x1200 pad=.07 ev=0]` | Saves a calibrated perspective camera (`id`), or one that fits itself to the scene or to parts, for `render`, `trace`, `reference`, `lockview`, `draft:` and `review:`. |
| `cameras` | `cameras [id]` | Lists all saved cameras or prints full parameters for camera `id`. |
| `bake` | `bake low high size cageMeters [padding=4] (project tangent normals to low UVs)` | Projects high-poly surface normals onto `low`'s active UVs within `cageMeters` and attaches the baked normal map. |
| `maps` | `maps mat normal.png rough.png metal.png (use - to omit a channel)` | Assigns normal, roughness and metalness PNG maps to `mat` in `normal rough metal` order (`-` clears/omits). |
| `wear` | `wear mat seed size amount (seeded brushed wear on plain material)` | Synthesizes deterministic procedural edge/surface brushed wear textures on a plain material. |
| `paint` | `paint id mat` | Assigns existing material `mat` to `id` (or `prefix*` selector). |
| `uv` | `uv id u v [du dv] (relative)` | Compounds a relative UV scale `(u,v)` and optional offset `(du,dv)` onto `id`'s active UVs. |
| `bevel` | `bevel id\|prefix* radius [segments=3] (convex solids, 1..16)` | Fast chamfer/rounding on all edges of a convex solid; reports exact `limit_m` on failure (use `fillet` for selective/concave cages). |
| `deform` | `deform id bend\|twist degrees (along local Z)` | Applies smooth bend or twist deformation along local Z while keeping the mesh closed. |
| `shade` | `shade id\|prefix* angle_degrees (0 flat)` | Recomputes angle-weighted split normals (`0` = flat faceted, up to `180` = fully smooth). |
| `reshape` | `reshape id shape args...` | Regenerates `id`'s mesh from a `geometry` verb while preserving its name, transform and material. |
| `copy` | `copy src dst [@x,y,z] [^rx,ry,rz] [:mat]` | Snapshots `src` as independent object `dst` (shares mesh until edited; optional transform/material overrides). |
| `link` | `link src dst [@x,y,z] [^rx,ry,rz] [:mat]` | Creates a live instance `dst` sharing `src`'s mesh, UVs, shading and sockets with independent transform/material/rig binding. |
| `kit` | `kit id tower\|portal\|bridge\|plaque\|door\|clock\|hall [key=value ...]` | Generates a complete editable multi-part architectural/prop kit (`id.*` linked parts + 5 materials) in one command. |
| `mascot` | `mascot id [restyle] [key=value ...]` | Builds or restyles a fully rigged, UV-mapped, animated stylized mascot character while keeping its clips intact. |
| `viewpoint` | `viewpoint eyeX,Y,Z targetX,Y,Z fovDegrees \| off` | Sets or clears the document's saved first-person/interior camera used by `"preview":"view"` and default `render`. |
| `pattern` | `pattern src\|prefix* dest line\|grid\|ring\|path args...` | Repeats one object or a whole `prefix*` assembly as linked instances along a line, 2D grid, ring, or 3D path. |
| `links` | `links id` | Reports the master source and sorted linked instance IDs for any member of a link family. |
| `unlink` | `unlink instance` | Detaches a linked instance into an independent snapshot while keeping its current mesh and socket attachments. |
| `socket` | `socket id name type fx fy fz (local bounds fractions 0..1)` | Adds a typed snap anchor at local bounding-box fractions `(fx,fy,fz)` (propagates to all links of `id`). |
| `sockets` | `sockets id` | Lists all sockets on `id` with types, world coordinates and active parent snaps. |
| `snap` | `snap child socket parent socket` | Translates `child` so matching-type sockets align cleanly (re-solves on geometry changes; rejects cycles or >1 mm gap). |
| `unsnap` | `unsnap child` | Removes `child`'s socket parent constraint while keeping its current world transform. |
| `loops` | `loops id x\|y\|z min\|max\|level` | Discovers planar edge loops on `id` along axis `x\|y\|z` at `min`, `max` or a numeric local coordinate. |
| `region` | `region name id x\|y\|z min\|max\|level [seedX,seedY,seedZ]` | Saves a named planar vertex/loop region on `id` for `offset`, `pin`, `weights`, `geoskin`, `weightedit`, or `corrective`. |
| `region_info` | `region_info [name]` | Lists all named regions or prints object, vertex count and bounds for `name`. |
| `offset` | `offset region dx dy dz` | Translates vertices in `region` in local coordinates while preserving UVs, normals and skin weights. |
| `unregion` | `unregion name` | Deletes a named region (required before incompatible topology edits). |
| `mirror` | `mirror src dst x\|y\|z \| S x\|y\|z` | Reflects across the world plane through zero perpendicular to `x`, `y` or `z`. With only an axis every part of `S` gets a mirrored copy named `NAME.m`. |
| `array` | `array src total dx dy dz (incl src, copies src.1, src.2, ...)` | Creates `total-1` linear copies (`src.1`..`src.N`) stepped by `(dx,dy,dz)` in world space. |
| `radial` | `radial src total [arc=360] (world Z, incl src)` | Creates `total-1` radially orbited copies around world Z across `arc` degrees. |
| `boolean` | `boolean target union\|difference\|intersect tool ...` | Exact double-precision solid CSG (`boolmesh`, ≤20k tris/operand); consumes `tool` on success (use `cutlive` for non-destructive cuts). |
| `delete` | `delete S ...` | Deletes parts and the panels attached to them. Takes lists such as `a b,c*`. Linked copies of a deleted source keep their shape. |
| `list` | `list [prefix] [offset]` | Returns up to 32 lexicographically sorted object IDs matching `prefix` from `offset`. |
| `inspect` | `inspect id` | Returns exact material, triangle count, world origin, XYZ Euler rotation, scale and tight world bounds for `id`. |
| `bounds` | `bounds [id\|prefix*]` | Computes exact world-space AABB `min`, `max` and `size` across the scene or selector. |
| `materials` | `materials [name]` | Lists all material names or prints linear RGB, metallic, roughness and map dimensions for `name`. |
| `origin` | `origin id x y z (world pivot, bake local offset)` | Relocates `id`'s pivot to world `(x,y,z)` without moving visible geometry; rolls back if precision flattens/flips any face. |
| `require` | `require [triangle_budget] (abort if check flags issues)` | Fail-closed quality gate: aborts and rolls back the entire batch on open edges, degenerate triangles, zero UVs, or budget overrun. |
| `check` | `check [triangle_budget]` | Non-aborting audit reporting object/triangle/material counts, flagged defects and budget overrun. |
| `stats` | `stats` | Returns compact scene counts (`objects`, `tris`, `mats`). |
| `capabilities` | `capabilities [group\|command [offset]] (versioned JSON)` | Queries machine-readable schema-v1 JSON of all compiled groups, signatures, limits, fallbacks and CLI workers. |
| `help` | `help [command] (also design/preview/run/view/workspace/workflow/shots/mcp/game/motion/atlas/optimize/effects/craft/model/acting/clarity/map/mascot/texture/trim/pbr/mossbell/camera)` | Returns compact syntax, one command signature, or any of the 25 built-in workflow and art-direction topic guides. |
| `unwrap` | `unwrap S [size=1024 [padding=4]]` | Auto-unwraps and packs non-overlapping atlas UVs for `S` and generates aligned base textures. |
| `paintmap` | `paintmap S texture.png [padding=4 [size]]` | Applies a custom or AI-painted sibling PNG onto `S`'s existing UV layout with bleed padding. |
| `seamcheck` | `seamcheck S [max_delta]` | Quantifies color discontinuities across UV seam edges (optional `max_delta` fail-closed threshold). |
| `trim` | `trim S\|@id material row rows [repeat=1 [padding=2]]` | Maps an architectural trim-sheet horizontal band (`row` of `rows`) across `S` or all links of `@id` in one call. |
| `uvflip` | `uvflip id u\|v\|both [island index...]` | Mirrors U, V, or both on all or selected UV islands to fix inverted painted decals/text. |
| `play` | `play clip` | Sets active viewport/preview animation clip for timed renders and sequences. |
| `pose` | `pose clip second` | Holds the scene rig statically at `clip` time `second` for inspection and modeling checks. |
| `rest` | `rest` | Returns the scene rig to its rest/bind pose. |
| `glb_check` | `glb_check [panels=SECONDS\|panels=off] [target=glb\|studio\|frames\|trace\|static] [fx=S] [offset=N]` | Preflight inventory reporting exactly what each effect and clip keeps, freezes, approximates or omits for `target`. |
| `studio_check` | `studio_check [limit=20000]` | Plans per-mesh Roblox Studio sealed cuts (`≤limit` tris/mesh, ≤2,048 studs/axis) without writing files. |
| `workspace` | `workspace [look subject ..] (MCP: realistic vehicle, semi person clip. The manual comes cut to that job)` | Standalone session query returning `rev`, active `scene` path, `launcher`, `version`, `project` (`blank`/`ask`/`confirmed`), `routing` and summary. |
| `project` | `project continue\|new (MCP only, continue needs rev)` | Standalone MCP handshake confirming edits on an existing scene (`project continue` + `rev`) or opening a fresh blank project (`project new`). |
| `build` | `build NEW.forge SOURCE.jolt` | Standalone call validating a sibling command file (up to 4 MiB / 65,536 cmds) with `require` and atomically creating `NEW.forge`. |
| `trace` | `trace camera NEW.png samples seed [lightRadius=.1]` | Standalone seeded CPU path-traced still PNG from saved `camera` with soft shadows, reflections and indirect light. |
| `lod` | `lod selector NEW_FOLDER targetTris ... (static GLBs)` | Standalone generator writing static decimated LOD GLBs for each triangle budget in `targetTris ...` into `NEW_FOLDER`. |
| `shots` | `shots folder fps width height t,az,el,zoom[,panX,panY] ...` | Standalone renderer capturing a multi-keyframe timed camera animation sequence as PNGs into `folder`. |
| `start` | `start batch... (MCP only, blank or confirmed project + automatic require)` | MCP prefix verifying the open project is blank or confirmed under write lock and auto-appending `require` to the batch. |
| `trial` | `trial batch... (preview edits without saving)` | Session prefix evaluating a batch (with queries/previews) without mutating disk; MCP returns a single-use `accept TOKEN`. |
| `accept` | `accept token (MCP only, save last draft on its original revision)` | Standalone MCP commit revalidating and saving the last `trial` draft in one undo step without resending commands. |
| `resume` | `resume token #N command ... (MCP only, correct single commands of the batch that failed with this token, #+ adds one)` | Corrects a failed batch without resending it. `#14 CMD;CMD;#31 CMD` replaces commands by number, `#40` alone drops one, `#+ CMD` adds one to the end. The rest is taken from the failed batch and all of it runs as one atomic edit on the same revision. A batch begun with `start` keeps its automatic `require`. |
| `source` | `source [offset]` | Standalone query paging up to 24 non-comment journal statements (≤32 KiB) from statement `offset`. |
| `changes` | `changes [@token] [offset [limit=32]]` | Standalone query listing added/removed/re-meshed/transformed/resurfaced IDs vs previous revision or trial `@token`. |
| `receipt` | `receipt OP_ID` | Standalone query recovering the committed/error status and revision of a prior `op_id` call (including across restarts for saved batches). |
| `export` | `export name.glb [clip\|@pack] [panels=SECONDS\|panels=off] [fps=1..240] [images=png\|jpeg]` | Standalone binary glTF 2.0 export (meshes, PBR/extensions, MikkTSpace tangents, skins, animations and panel snapshots). The reply reads the written file back: parts, triangles, materials, pictures, bones and clips. |
| `studio` | `studio folder [limit=20000 [clip\|@pack]]` | Standalone Roblox Studio delivery folder: auto-split ≤`limit` sealed GLBs, per-clip exports, `TextureNNN.png`, `manifest.json`, `Effects.json`, `JoltCAD.lua` and `WeldStatic.luau`. |
| `uvkit` | `uvkit S folder [size=1024 [padding=4]]` | Standalone export of aligned UV wireframe, island ID, ambient-shading and color painting templates for external/AI painting. |
| `frames` | `frames clip\|fx:SECONDS folder [fps=24 [width height [az el]]]` | Standalone camera-stable PNG frame sequence renderer for a rig `clip` or timed effects (`fx:SECONDS`). |
| `undo` | `undo (rev required)` | Standalone copy-on-write undo removing the last server-appended batch and restoring exact journal bytes & revision. |
| `redo` | `redo (session only, rev required)` | Standalone session redo re-applying the most recently undone batch. |
| `clear` | `clear (rev required)` | Standalone destructive reset emptying the document and undo history back to the default material. |

---

### Group 6 · `topology` (43 commands)

Persistent polygon/n-gon cages with holes, semantic predicate selections, local face/edge/vertex tools, universal selective fillets, live non-destructive booleans, per-face material slots, weighted normals, live Catmull–Clark subdivision, open thickenable sheets, and quarantined staged mesh repair. Deep-dive: [Editable topology and live modifiers](#editable-topology-and-live-modifiers).

**Why JoltCAD beats Blender here:** Blender's `bmesh`/Edit-Mode API forces brittle index tracking across mode toggles and silently destroys selections when modifiers evaluate. JoltCAD uses **persistent face/edge/vertex IDs (`fN`, `eA-B`, `vN`)**, **re-evaluating semantic predicates** (`edges=rim:reveal`, `boundary:lid and angle:30`), **dry-run previews** (`edit_preview`, `cut_preview`, `repair_preview`), and **atomic live stacks** where invalid fillets report exact `limit_m` bounds and failed booleans preserve the prior valid surface.

```text
mat copper CC6622 .6 .2;box panel 6 5 1;cylinder lamp 1.2 1 20 @0,0,.65;cutlive panel reveal difference lamp slot=copper;fillet panel .08 4 edges=rim:reveal;move lamp .25 .3 0;intersections panel;require
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `cage_apply` | `cage_apply id` | Freezes active subdivision, live cuts and modifiers into a new clean control cage and releases cutters. |
| `cage_release` | `cage_release id [flatten]` | Converts cage back to an ordinary display mesh (`flatten` acknowledges dropping extra slots/corner attrs). |
| `normal_transfer` | `normal_transfer id source [maxDistance [faces]]` | Samples world-space smooth shading normals from `source` onto `id` (fails if any point exceeds `maxDistance`). |
| `repair_stage` | `repair_stage newID from source \| solid\|sheet vertices / polygons` | Clones an object or raw polygon soup into an isolated repair draft outside display and export. |
| `diagnose` | `diagnose id [offset]` | Audits a cage or repair draft for duplicates, loose verts, T-junctions, non-manifold edges, flips, slivers, holes and self-intersections. |
| `repair_preview` | `repair_preview draft operation arguments` | Simulates one repair step and reports exact issues added/removed without mutating `draft`. |
| `repair` | `repair draft drop faces \| loose vertices \| weld vA vB \| junction edge vertex \| orient face \| flip face \| fill edge \| move vertices dx dy dz` | Executes one targeted, ID-addressed repair operation on `draft`. |
| `repair_back` | `repair_back draft` | Toggles/undoes the most recent operation inside `draft`. |
| `repair_apply` | `repair_apply draft [@x,y,z] [^rx,ry,rz] [:mat]` | Promotes a clean, defect-free `draft` into a live scene object (rejects if issues remain). |
| `repair_discard` | `repair_discard draft` | Deletes an unneeded repair draft cleanly. |
| `face_edit` | `face_edit id inset\|extrude\|recess\|poke\|subdivide\|bridge\|rip faces [values...] [region\|individual] [slot=material]` | Performs local face modeling (inset, normal extrude, stepped recess, poke, local subdivide, bridge or rip) with optional side-band `slot`. |
| `edge_edit` | `edge_edit id loopcut eA-B t \| split edges t \| knife fN vA\|eA-B:t vC\|eC-D:t \| bisect faces axis level \| rotate eA-B \| dissolve edges \| fill edges [mat]` | Performs local edge topology edits (quad loop cut, split, face knife, planar bisect, diagonal rotate, dissolve, hole fill). |
| `vertex_edit` | `vertex_edit id move vertices dx dy dz \| merge vertices distance \| slide vertices +/-axis fraction \| constrain vertices +/-axis level` | Moves, merges (≤4,096 verts), edge-slides or plane-constrains selected vertices safely. |
| `edit_preview` | `edit_preview id face\|edge\|vertex operation selection [values...]` | Runs any local face/edge/vertex edit on a throwaway copy and returns triangle counts and affected IDs. |
| `polycage` | `polycage id solid\|sheet x,y,z ... / i,j,k[,l][\|hole...] ... (or i:u:v per corner)` | Constructs an explicit n-gon/hole cage as a closed `solid` or open `sheet` with optional per-corner UVs. |
| `membrane` | `membrane id depth\|off [inside\|center\|outside] [rim=material]` | Solidifies an open `sheet` cage by offsetting thickness `depth` and closing all outer and hole rims. |
| `boundaries` | `boundaries id [offset]` | Lists open boundary edge chains on a cage/sheet (paged). |
| `subsurf` | `subsurf id preview sculpt export (0..5)` | Configures non-destructive Catmull–Clark levels (`0–5`) independently for preview, sculpt and delivery export. |
| `cage_level` | `cage_level id preview\|sculpt` | Switches the active display level of a `subsurf` cage between `preview` and `sculpt`. |
| `subsurf_info` | `subsurf_info id` | Queries configured subdivision levels, crease counts and evaluated face/triangle counts. |
| `corner_crease` | `corner_crease id vertices weight` | Sets Catmull–Clark vertex sharpness weight (`0–1`) on selected vertices. |
| `normals_weighted` | `normals_weighted id areaExponent angleExponent [limitDegrees=180] \| off` | Computes face-area and corner-angle weighted normals for crisp hard-surface bevel highlights. |
| `face_strength` | `face_strength id faces strength` | Multiplies face-normal influence (`0–10,000`) in weighted-normal blending (e.g. hold flat panels crisp). |
| `cage` | `cage id [planes\|quads\|triangles]` | Promotes an existing mesh into a persistent editable cage by merging coplanar `planes` (default), pairing `quads`, or keeping `triangles`. |
| `cage_info` | `cage_info id [faces\|edges\|vertices [offset]]` | Inspects cage counts and pages persistent face (`fN`), edge (`eA-B`) or vertex (`vN`) IDs. |
| `cage_face` | `cage_face id fN [offset]` | Reports source face, generating owner, material slot and per-corner attributes for face `fN`. |
| `pick` | `pick id name face\|edge\|vertex predicate [or\|and\|minus predicate ...] [invert]` | Creates a named selection (`@name`) via composable spatial, normal, material, owner, rim, loop, ring, angle, sharp or weighted predicates. |
| `picked` | `picked id name [offset]` | Inspects the resolved IDs in selection `@name` before applying an edit. |
| `unpick` | `unpick id name` | Deletes named selection `name` on cage `id`. |
| `slot` | `slot id faces material\|-` | Assigns a per-face material slot (exported as multi-primitive GLB with `joltSlot`/`joltFaceIds`; `-` restores base inheritance). |
| `slot_bake` | `slot_bake id [size=1024 [padding=4]] \| off` | Registers an opaque PBR atlas bake recipe so multi-slot/vertex-colored cages deliver cleanly as a single Studio surface. |
| `crease` | `crease id edges weight` | Sets Catmull–Clark edge crease weight (`0–1`) on selected cage edges. |
| `sharp` | `sharp id edges on\|off` | Marks or clears hard shading split edges on a cage. |
| `bevel_weight` | `bevel_weight id edges weight` | Assigns per-edge fillet width multipliers (`edges=weighted` restricts `fillet` to weighted edges). |
| `fillet` | `fillet id\|prefix* radius\|off [segments=3] [edges=angle:30] [measure=radius\|width] [profile=.5] [end=flat\|arc] [inner=flat\|arc] [outer=arc\|flat] [harden=on\|off] [slot=material]` | Non-destructive universal edge fillet/chamfer on extrusions, lofts, boolean rims and cages; reports exact `limit_m` on collapse. |
| `fillet_edit` | `fillet_edit id [segments=N] [radius=R\|width=W] [fillet options...]` | Updates individual parameters of an existing `fillet` modifier in place (`slot=-` restores inheritance). |
| `fillet_info` | `fillet_info id` | Queries selected/concave edge counts, junctions and local collapse radius limit for `fillet`. |
| `intersections` | `intersections id` | Scans display triangles for self-intersections and coplanar overlaps (returns up to 32 offending face pairs). |
| `cutlive` | `cutlive id feature union\|difference\|intersect cutter [slot=material] [map=source\|planar]` | Adds a live, re-evaluating CSG boolean feature using `cutter` (auto-hidden from renders/export; preserves corner attrs & cut-wall `slot`). |
| `cutstack` | `cutstack id feature up\|down\|remove \| apply` | Reorders, removes, or permanently bakes live boolean features on `id`. |
| `cut_preview` | `cut_preview id feature union\|difference\|intersect cutter [slot=material] [map=source\|planar]` | Dry-runs a live boolean cut and checks manifold/tangent validity without modifying the scene. |
| `cuts` | `cuts id` | Lists all live boolean features on `id` in evaluation order with cutter names and status. |
| `corner_attr` | `corner_attr id fN vN uv\|color\|mask\|weights\|normal values...` | Sets per-corner UV, linear `COLOR_0`, `_JOLT_MASK`, 4-component `_JOLT_WEIGHTS` or explicit normal on face `fN`, vertex `vN`. |

---

### Group 7 · `texturing` (26 commands)

Physical-scale UV mapping, distortion/density gates, explicit seam/island manipulation, multi-page UDIM packing, multi-channel high-to-low projection baking, signed native cavity baking, 3D/UV layered stroke painting, landmark-registered AI texture repair, and distance mip filtering. Deep-dive: [Physical texture authoring and review](#physical-texture-authoring-and-review).

**Why JoltCAD beats Blender here:** Blender's UV/baking workflow requires juggling image datablocks, Cycles Shader Node active-image selection, UV Editor context overrides, and manual cage exports. JoltCAD provides **physical millimeter-scaled mapping (`tilemap`/`stripmap`)**, **fail-closed stretch/density/tangent gates (`uvcheck`, `tangentcheck`, `projectioncheck`)**, **10-channel shared-ray projection (`multibake`/`texkit projection`)**, **native signed cavity (`cavity`)**, and **landmark-locked AI texture repair (`texrepair`)** that mathematically prevents external image editors from corrupting untouched regions.

```text
box blade .08 .012 .8;tilemap blade 64;uvcheck blade size=1024 strict;unwrap blade 1024 4;cavity blade 1024 4;tangentcheck blade strict;require
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `texrepair` | `texrepair id edited.png allowed.png [landmarks=auto\|x,y,r\|...] [shift=0] [seam=max_delta]` | Registers an externally/AI-edited PNG via NCC landmark tracking, copies only pure-white `allowed.png` pixels, and optionally gates `seamcheck`. |
| `stroke` | `stroke id layer fill\|path\|clone\|vertex\|project args... [opacity=1] [stencil=mask.png] [island=id] [faces=f,...] [blend=normal] \| hide\|show\|remove\|opacity value` | Authors non-destructive layered UV/3D decal, path, clone, fill or vertex paint (up to 64 layers; `stroke id flatten` bakes). |
| `strokes` | `strokes id` | Lists active paint layers, blend modes, opacities and pixel budgets on `id`. |
| `bakepair` | `bakepair name low high [cage=id] [group=name] \| bakepair name off` | Registers a named high-to-low projection bake pair (optional custom `cage` and interference-filtering `@group`). |
| `projectioncheck` | `projectioncheck pair\|@group size distance_mm [back=mm] [range=mm] [padding=4] [samples=1\|4\|9] [rays=8] [skew=0] [backface=reject\|flip] [channels=all]` | Dry-runs projection rays and reports miss counts, wrong-surface hits, neighbor interference and face IDs before baking. |
| `multibake` | `multibake pair\|@group size distance_mm [channels=normal,color,roughness,metallic] [projection options]` | Shares ray samples across channels to bake and install standard PBR textures (rejects on missed samples). |
| `uvdensity` | `uvdensity S group multiplier` | Assigns named relative texel-density groups so hero regions get higher packing priority than hidden undersides. |
| `uvreserve` | `uvreserve id island on\|off` | Locks a packed UV island's rectangle across subsequent `uvpack` updates so existing painted artwork stays valid. |
| `uvbudget` | `uvbudget S size texels_mm [set=1] [padding=4] [mip=0] [pages=1] [keep=on] [overlap=reject\|identical] [tiles=off]` | Plans single- or multi-page/UDIM (`tiles=on`) UV layout and reports coverage, waste, under-resolved islands and stacked copies. |
| `uvpack` | `uvpack S size texels_mm [set=1] [padding=4] [mip=0] [pages=1] [keep=on] [overlap=reject\|identical] [tiles=off]` | Commits the planned UV packing onto secondary UV channel `set` (preserving active set 0 until activated). |
| `uvislands` | `uvislands id [offset]` | Pages UV island indices, names, starting faces, corner counts and UV bounds (24 per page). |
| `uvname` | `uvname id island name\|-` | Gives a UV island a human-readable stable name (or `-` to clear before stitching). |
| `uvseam` | `uvseam id face,edge ... \| clear` | Marks explicit triangle-edge seam chains for `uvcut`. |
| `uvpin` | `uvpin id vertex ... \| clear` | Pins UV vertices so `uvedit ... relax` holds them stationary. |
| `uvcut` | `uvcut id [du dv]` | Splits UV islands along marked `uvseam` chains and shifts separated pieces by `(du,dv)` (default `+1 U`). |
| `uvstitch` | `uvstitch id stationaryFace,edge` | Sews the neighboring UV island seamlessly onto `stationaryFace,edge`. |
| `uvedit` | `uvedit id island align u\|v face,edge \| straighten v0 v1 v2 ... \| relax iterations \| move du dv \| rotate degrees \| mirror u\|v` | Performs deterministic UV island alignment, edge-chain straightening, physical-length spring relaxation, or transforms (rejects folds). |
| `tangentcheck` | `tangentcheck S [strict]` | Audits MikkTSpace tangent handedness splits, negative world frames and collapsed UV triangles (`strict` aborts). |
| `tangentfix` | `tangentfix S` | Automatically splits vertices with conflicting tangent handedness for artifact-free normal mapping. |
| `normaly` | `normaly S flip` | Flips the green (+Y/−Y) channel of selected normal maps without mutating unselected material users. |
| `tilemap` | `tilemap S repeat_mm[,v_mm]\|freeze [frame=object\|world\|surface] [anchor=x,y,z] [angle=0] [offset=u,v] [set=0]` | Assigns live physical millimeter-scale tiling (or `freeze`s coordinates) independent of object scaling. |
| `stripmap` | `stripmap S repeat_mm[,v_mm]\|freeze [axis=z] [seam=0] [anchor=seam\|segment] [angle=0] [offset=u,v] [set=0]` | Maps ring-structured strips/blades by true cumulative perimeter and rail arc length with zero longitudinal stretch. |
| `uvset` | `uvset S save\|use\|drop channel_1_to_7` | Manages up to 7 auxiliary UV channels per mesh (`save`, activate with `use`, or `drop`). |
| `uvcheck` | `uvcheck S [size=W[xH]] [set=0] [scale=1] [limit=1.25] [min=1] [grain=equal\|u,ratio\|v,ratio] [band=z,min,max] [normal=y,.65] [island=id] [strict]` | Computes area-weighted singular-value stretch and physical texels/mm density (`strict` aborts on stretch or low density). |
| `cavity` | `cavity S size radius_mm [recess=.55] [ridge=.18] [falloff=2] [padding=4] \| cavity S off` | Bakes and installs native signed geometric recess/crest cavity shading into UV space (`off` restores original albedo). |
| `texkit` | `texkit cavity\|projection\|pages\|channels\|repair\|mips\|review\|flat S NEW_FOLDER [options]` | Standalone kit exporter writing full review/baking suites (10-channel projections, UDIM pages, multi-UV `channels.glb`, AI repair packets, alpha-preserving mip chains, calibrated physical-scale sheets). |

---

### Group 8 · `kinematics` (43 commands)

Production rigging, local joint axes, control vs deform export separation, mirroring/templates, 2-bone & spline IK, aim/copy/twist constraints, damped secondary physics with collisions, anatomical retargeting, geodesic/brush/mirrored weight painting, dual-quaternion & corrective twist skinning with portable helper baking, procedural rolling wheels, full-clip strain sweeps, and velocity-continuous loop audits. Deep-dive: [Motion authoring and checks](#motion-authoring-and-checks).

**Why JoltCAD beats Blender here:** Blender armatures mix edit-bone rolls, pose constraints, driver dependency cycles, and unverified exports. JoltCAD separates controls from export bones (`controller`/`rigexport`), bakes deterministic solvers directly into editable keys with hard millimeter/degree error gates (`ikcheck`, `retargetcheck`, `wheelcheck`, `deformcheck`, `strainsweep`, `loopcheck`), computes exact per-hub wheel roll from travel (`wheel`), and exports portable helper bones for dual-quaternion/corrective deformation (`skinbake`) without needing custom engine shaders.

```text
joint root - 0 0 0;joint mount root .8 -1.5 .39;joint spin mount .8 -1.5 .39;cylinder rim .39 .14 32 @.8,-1.5,.39 ^0,90,0;bind rim spin;clip drive 2 once;track drive root 0,0,0,0 2,0,0,0,0,-4.9,0;wheel drive spin .39 axis=x error=.1;wheelcheck drive;skincheck *
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `controller` | `controller joint parent x y z` | Adds a non-deforming control joint excluded from automatic skinning and omitted from `rigexport deform\|minimal`. |
| `jointframe` | `jointframe joint y_axis up_axis roll_deg [originX,Y,Z]` | Sets explicit local bone axes (+Y along bone, +Z up, roll degrees) that round-trip cleanly into Blender/glTF. |
| `jointaxes` | `jointaxes joint` | Inspects a joint's world axes, control/deform role, rotation limits and rest pivot. |
| `jointlimit` | `jointlimit joint minX,Y,Z maxX,Y,Z \| off` | Enforces local XYZ Euler degree bounds (`±180°`) across authored keys, IK, secondary motion and retargeting. |
| `rigmirror` | `rigmirror first find replace x\|y\|z [new_parent]` | Mirrors an entire bone subtree across world X/Y/Z plane, renaming via `find`→`replace` and reflecting axes/limits. |
| `rigtemplate` | `rigtemplate name first` | Captures a reusable bone subtree (hierarchy, axes and limits) as a named template. |
| `rigstamp` | `rigstamp template parent prefix originX,Y,Z [scale]` | Instantiates a saved `rigtemplate` under `parent` with name `prefix`, pivot and optional uniform scale. |
| `rigexport` | `rigexport deform\|minimal` | Selects whether GLB/Studio export includes all deform bones (`deform`) or prunes unweighted leaf branches (`minimal`). |
| `iksolve` | `iksolve clip first end target pole [space=world\|parent\|joint] [blend=1] [fps=60] [error=mm] [flips=count]` | Solves analytic 2-bone IK onto `target` with `pole` plane and writes keys; fails if `error` or `flips` is exceeded. |
| `ikcheck` | `ikcheck clip first end target [space=world\|parent\|joint] [fps=60] [error=mm] [flips=count]` | Independently verifies reach error (mm) and bend-plane flips (>90°) along `clip`. |
| `splineik` | `splineik clip first end guide... [space=world\|parent\|joint] [fps=60] [blend=1] [error=mm] [flips=count]` | Solves a multi-bone chain along a Catmull–Rom spline through 2–64 moving/static guides preserving exact bone lengths. |
| `aimjoint` | `aimjoint clip joint local_axis target [space=world\|parent\|joint] [blend=1] [fps=60]` | Swings `joint`'s `local_axis` to point continuously at `target` across `clip`. |
| `copyrot` | `copyrot clip joint source [space=world\|local\|parent\|joint] [blend=1] [fps=60]` | Copies orientation from `source` in world, local, parent or arbitrary joint reference space. |
| `twistjoint` | `twistjoint clip joint source local_axis fraction [blend=1] [fps=60]` | Extracts unwrapped axial twist from `source` and drives a helper bone by `fraction` (`−1..1`) to prevent candy-wrapper collapse. |
| `secondary` | `secondary clip joint hz damping [tip=child] [fps=120] [preroll=8] [seed=0] [noise=m] [floor=z] [radius=m] [sphere=joint,r] [max=m] [tolerance=.01]` | Bakes deterministic implicit-spring secondary motion (tails, cloth, manes) with periodic loop matching, floor and sphere collision constraints. |
| `retarget` | `retarget source new src=dest... [space=local\|world] [twist=src,axis,fraction] [lock=src,pole] [follow=src] [fps=60] [error=mm] [drift=mm]` | Retargets animation between different skeleton proportions with length scaling, contact IK `lock`s, sibling `follow` and marker preservation. |
| `retargetcheck` | `retargetcheck source candidate src=dest... [space=local\|world] [twist=src,axis,fraction] [lock=src,pole] [follow=src] [fps=60] [error=mm] [drift=mm]` | Measures peak contact error, segment stretch, angular deviation and joint drift up to 240 Hz after retargeting. |
| `solveinfo` | `solveinfo clip` | Prints the most recent solver/secondary/retarget residual report stored on `clip`. |
| `marker` | `marker clip id second` | Places a named animation event marker (preserved through `reduce`/`retime` and exported in GLB `extras.markers`). |
| `unmarker` | `unmarker clip id` | Removes a named event marker from `clip`. |
| `markers` | `markers clip` | Lists all named event markers and timestamps on `clip`. |
| `posekeep` | `posekeep id clip second [joint...]` | Saves a reusable pose library entry from `clip` at `second` (all joints or selected subset). |
| `poseapply` | `poseapply id clip second [blend=1]` | Applies a saved pose library entry into `clip` at `second` with optional `blend` (`0–1`). |
| `poselist` | `poselist` | Lists all saved pose library entries (up to 128). |
| `curvekey` | `curvekey clip joint start end ease\|in\|out\|hermite [out_tangent in_tangent] [fps=60]` | Resamples a track segment with cubic easing (`ease`/`in`/`out`) or explicit angular+linear `hermite` tangents. |
| `retime` | `retime clip new start end duration_factor [arc=joint] [fps=60]` | Scales an interval's duration (shifting later keys & markers) with optional constant-speed `arc=joint` redistribution. |
| `actionlayer` | `actionlayer base layer new add\|mix blend [joints=a,b] [fps=60]` | Combines two matching clips via additive deltas (`add`) or blended interpolation (`mix`), optionally per joint subset. |
| `swing` | `swing clip joint[,joint..] rx,ry,rz [dx,dy,dz] [cycles=1] [phase=0] [lag=.1] [grow=1] [mirror=x\|x,.5] [stroke=.5]` | Adds one smooth swing to a chain of joints. Each joint follows `lag` of a cycle after the one before, `grow` scales its size, `mirror=x` moves the opposite joints too (`x,.5` half a cycle later) and `stroke` is the share of the cycle spent on the way down. |
| `pulse` | `pulse clip joint[,joint..] rx,ry,rz [dx,dy,dz] at=s,s.. [dur=.2] [hold=0] [lag=0] [mirror=x]` | Adds a move out and back at each moment in `at`: blinks, glances, nods, ear flicks. A pulse may run over the end of a loop. |
| `breathe` | `breathe clip joint cycles rx,ry,rz dx,dy,dz [fps=60]` | Superimposes integer-cycle sinusoidal breathing/idle rotation and translation onto `clip`. |
| `geoskin` | `geoskin object radius joint=region... [barrier=region] [mask=region]` | Computes geodesic-distance smooth skin weights along mesh connectivity so touching limbs never bleed weights across `barrier`. |
| `weightedit` | `weightedit object normalize\|prune min_weight\|smooth passes amount [mask=region] [barrier=region]` | Normalizes, prunes weak influences, or 1-ring smooths skin weights locally inside `mask` without crossing `barrier`. |
| `weightbrush` | `weightbrush object joint worldX,Y,Z radius strength [mask=region]` | Paints (`strength > 0`) or erases (`strength < 0`) influence for `joint` within a world-space spherical brush. |
| `weighttransfer` | `weighttransfer source target [mirror=x\|y\|z] [map=source,dest] [limit=mm] [mask=region]` | Transfers smooth weights by nearest world point with optional mirror reflection and joint-name remapping (e.g. `.L`→`.R`). |
| `skinmode` | `skinmode object dual\|linear\|clear` | Switches smooth skinning between volume-preserving dual-quaternion (`dual`), standard `linear`, or clears both mode & correctives. |
| `corrective` | `corrective region joint axis start_deg end_deg dx,dy,dz` | Adds a twist-angle-driven corrective displacement on `region` in `joint`'s rest basis (up to 32 per skin). |
| `skinbake` | `skinbake object helper_prefix [fps=60] [error=.1] [quant=steps]` | Registers a portable helper-bone export bake approximating dual-quaternion/corrective deformation within `error` mm (≤256 total bones). |
| `deformcheck` | `deformcheck object clip [fps=120] [error=mm]` | Measures peak/RMS vertex error and enclosed volume change comparing `dual`/corrective skin vs linear or baked helper skin. |
| `skincheck` | `skincheck S` | Validates bindings, influence indices, normalization, finiteness and 4-slot packing across `S`. |
| `wheel` | `wheel clip spindle radius_m [axis=x] [error=.1] [extent=m] [slip=0] [lift=t0,t1] [drive=t0,t1,degrees] [phase=0]` | Integrates exact per-hub signed travel into rolling rotation keys with optional slip, air-time `lift` and powered `drive`. |
| `wheelcheck` | `wheelcheck clip [spindle]` | Independently reintegrates hub travel and verifies baked wheel turns, key counts and interpolation error (rechecked on GLB export). |
| `strainsweep` | `strainsweep clip [fps=24] [target=S] [fold=S] [stretch=%] [compression=%] [flips=count] [volume=%] [contact=A,B] [gap=mm] [penetration=mm]` | Sweeps every frame, key and endpoint checking edge stretch/compression, flipped faces, volume loss and inter-part contact/penetration. |
| `loopcheck` | `loopcheck clip [fps=60] [linear=mm/s] [angular=deg/s] [pose=mm] [angle=deg] [accel=m/s2] [alpha=deg/s2] [tip=joint,x,y,z]` | Verifies both endpoint pose match AND one-sided hierarchical linear/angular velocity & acceleration continuity (including tip lever arms). |

---

### Group 9 · `profiles` (2 commands)

Pre-export submission/byte cost analysis and multi-profile optimized GLB delivery (`edit`, `playback`, `joint`, `gpu`). Deep-dive: [Compact GLB delivery and cost estimates](#compact-glb-delivery-and-cost-estimates).

**Why JoltCAD beats Blender here:** Blender's glTF exporter forces manual object joining (destroying part hierarchy) or ships hundreds of unbatched draw calls. JoltCAD's `deliver` compiles **non-destructive delivery profiles** directly from the authored scene—batching 1,480 vehicle parts into 72 joint-aware meshes or 1,750 dragon parts into 26 skinned meshes—with optional `EXT_mesh_gpu_instancing`, `KHR_mesh_quantization` (`snorm16`), `EXT_meshopt_compression`, DDS DX10 mip chains, lossless `Fallback.glb`, and exact triangle-to-source-part `ranges.json`.

```text
export_cost joint Drive by=prefix;deliver RoadTest joint Drive cache=on
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `deliver` | `deliver folder edit\|playback\|joint\|gpu [clip\|@pack] [panels=SECONDS\|off] [cell=meters] [keep=S,...] [limit=triangles] [weld=on\|off] [cache=on\|off] [quant=none\|snorm16] [compression=none\|meshopt] [textures=png\|dds]` | Standalone delivery exporter writing profiled `Model.glb`, `ranges.json`, `manifest.json` (plus `Fallback.glb` & DDS mips for `gpu`) into `folder`. |
| `export_cost` | `export_cost [edit\|playback\|joint\|gpu] [clip\|@pack] [deliver options] [by=prefix\|object] [filter=S] [offset=0]` | In-memory preflight comparing encoded GLB/bundle bytes, vertex compaction, cache misses and estimated draw submissions across profiles. |

---

### Group 10 · `paths` (32 commands)

Live 3D NURBS/Bézier/B-spline/arc curves, multi-hole 3D sections, landmark-aligned skin lofts, multi-branch swept profiles, surface-conforming inlays, hierarchical pattern arrays, cage warps, precision ornament/weapon generators (`bladegrind`, `runecut`, `quillwing`, `gemcut`, `gripwrap`), and screen-size-calibrated adaptive LODs. Deep-dive: [Editable paths, surfaces and ornament](#editable-paths-surfaces-and-ornament).

**Why JoltCAD beats Blender here:** Curves, sections, rail sweeps, inlays, and arrays stay parametrically linked to their source splines—updating one `curvept` or `arrayrule` deterministically rebuilds every dependent mesh, engraving, and nested array without Geometry Nodes spaghetti. Built-in `pathdetail`/`detailmask`/`pathlod` quantitatively measure sub-pixel feature visibility at 64/256/1024 px and automatically bake micro-grooves/stitches into low-poly LODs while rejecting missed texels.

```text
mat steel 91ABC0 .85 .24;mat gold F9D677 .9 .16;bladegrind blade length=.8 width=.074 height=.012 style=hollow fuller=.022 depth=.002 :steel;curve3d rune line -.004,0,.12 .004,0,.16 -.004,0,.2;runecut blade rune face=both width=.002 depth=.0008 wallmat=gold;grindslice blade .4;require
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `curve3d` | `curve3d id line\|bezier\|bspline\|nurbs x,y,z[,w] ... [closed=off degree=3 knots=u,...] \| arc centerXYZ startXYZ axisXYZ [angle=360]` | Defines an editable 3D curve (up to 512 controls, rational NURBS weights, clamped knots, or exact 3D circular arc). |
| `curvept` | `curvept id zero_based_index x,y,z[,weight] [smooth]` | Edits one control point/weight (with `smooth` Bézier handle mirroring) and rebuilds all dependent sweeps/lofts/arrays. |
| `curveknot` | `curveknot id zero_based_index value` | Adjusts a spline knot value in place and regenerates consumers. |
| `curvejoin` | `curvejoin id start\|end source start\|end c0\|g1\|c1` | Snaps a destination curve endpoint to `source` with exact `c0` position, `g1` tangent, or `c1` derivative continuity. |
| `curveinfo` | `curveinfo id [point i\|span i\|distance meters\|fraction s\|parameter t]` | Queries control counts, arc length, or exact world point/tangent at any index, distance, fraction or parameter. |
| `section3d` | `section3d id x,y[:label] ... [/ hole...] [origin=x,y,z normal=x,y,z axis=x,y,z] \| x,y,z[:label] ...` | Defines a 3D oriented 2D contour with up to 15 holes and optional `:label` landmarks for aligned lofting. |
| `sectionpt` | `sectionpt id contour_index point_index x,y` | Moves one local vertex in a section contour and rebuilds dependent `skinloft`/`patharray` consumers. |
| `sectioninfo` | `sectioninfo id [point contour_index point_index]` | Inspects section frame, landmark labels and local/world vertex coordinates. |
| `skinloft` | `skinloft id section section ... [guide=path rails=label:path,... start=x,y,z end=x,y,z tension=1 steps=1 repeat=1] [:mat]` | Lofts 2–64 multi-hole sections with landmark alignment, centerline `guide`, up to 16 `rails` and tangent `tension`. |
| `pathset` | `pathset id [layer_index] key=value ... (use key=- to clear)` | Updates options on a path generator or `cagewarp` modifier layer (stack of up to 8 layers) and regenerates live. |
| `pathinfo` | `pathinfo id` | Inspects generator parameters, modifier stack layers, current status and baked LOD projection metrics. |
| `pathdetach` | `pathdetach id` | Freezes evaluated geometry and detaches it from curve/section regeneration. |
| `pathlod` | `pathlod src new edit\|render\|delivery [chord=m turn=deg importance=1 pixels=n span=m pixel=.5 camera=id bake=size cage=m grooves=keep\|map opaque=on]` | Evaluates an adaptive-tolerance LOD copy (with optional camera-distance projection & detail-map normal/albedo baking). |
| `edgelevel` | `edgelevel src new radius edit\|render\|delivery [chord=m turn=deg importance=1 pixels=n span=m pixel=.5 camera=id]` | Builds a quality/pixel-error-calibrated convex bevel copy (`1–16` segments) without modifying `src`. |
| `pathdetail` | `pathdetail id [span=m sizes=64,256,1024]` | Estimates feature widths in pixels at given render spans to catch sub-pixel noise before delivery. |
| `detailmask` | `detailmask src new pixels [span=m] [@x,y,z ^rx,ry,rz]` | Generates a color-coded readability preview copy (red <1 px, amber 1–2 px, green ≥2 px). |
| `arrayrule` | `arrayrule rule count` | Defines or updates a shared integer count rule driving one or more linked `patharray` instances. |
| `patharray` | `patharray id src\|group.* path curve\|boundary section\|panel section\|radial\|surface host count=n\|rule=name\|spacing=m [factor=n margin=m footprint=m gap=m skip=i,j avoid=x,y,z,r\|... variants=obj,... seed=n align=on]` | Creates nested hierarchical linked arrays along curves, section boundaries/panels, radial rings or host surfaces with clearance & seeded variants. |
| `arraytune` | `arraytune id key=value ...` | Updates layout rules, spacing, skips or seed of a live `patharray` in place. |
| `arrayitem` | `arrayitem id ordinal skip=on\|variant=id\|offset=x,y,z\|rotate=x,y,z\|scale=n\|mat=name ... \| reset` | Applies persistent per-instance overrides (position, rotation, scale, variant, material or skip) surviving count changes. |
| `arrayinfo` | `arrayinfo id` | Inspects active placement counts, rules, exclusions and overrides for a `patharray`. |
| `arrayrelease` | `arrayrelease id` | Converts a `patharray` into ordinary linked objects. |
| `cagewarp` | `cagewarp id lattice\|bend path\|shrink host\|taper\|twist\|squash\|stretch [axis=z grid=3,3,3 controls=i,j,k:dx,dy,dz\|... angle=45 factor=1.25 symmetry=x freeze=base,rim falloff=0:0,1:1 anchors=x,y,z,r\|... strength=1]` | Stacks live non-destructive lattice, curve-bend, surface-shrinkwrap, taper, twist, or volume-preserving squash/stretch modifiers with symmetry and frozen borders. |
| `pathpop` | `pathpop id (remove last modifier)` | Pops the last `cagewarp` modifier off `id`'s stack and re-evaluates cleanly. |
| `runecut` | `runecut id path[,path...] [face=front\|back\|both\|top\|bottom\|left\|right kind=v\|u width=.002 depth=m wall=m margin=m copies=1 offset=x,y,z wallmat=mat enamel=mat core=mat]` | Cuts genuine recessed V/U engravings along crossing strokes on planar faces with wall-thickness safety checks and independent wall/enamel/core slots. |
| `gripwrap` | `gripwrap id [length=.16 width=.035 height=.028 taper=.83 pitch=.016 overlap=m roll=m stitch=.006 thread=m hole=m seam=90 sides=n threadmat=mat holemat=mat edgemat=mat] [:mat]` | Generates a closed tapered helical leather wrap with rolled overlap relief, physically spaced stitches and recessed needle holes. |
| `gemcut` | `gemcut id [diameter=.032 sides=12 crown=35 table=.54 girdle=m pavilion=41 prongs=4 claw=m bezel=m gap=m metal=mat fallback=mat opaque=off] [:mat]` | Builds a faceted gemstone (crown, table, girdle, pavilion), fitted bezel and facet-aligned prongs (optional `opaque=on` fallback). |
| `bladegrind` | `bladegrind id [length=.82 width=.074 height=.012 fuller=m depth=m edge=m ridge=m point=.79 style=flat\|hollow\|convex polish=mat land=mat floor=mat repeat=1] [:mat]` | Parametrically generates a closed flat, hollow, or convex ground blade with fuller, micro-bevel edge, tip taper and separate finish lands. |
| `grindslice` | `grindslice id distance_fraction` | Reports the analytic cross-section dimensions of a `bladegrind` at normalized `distance_fraction`. |
| `quillwing` | `quillwing id [count=1 length=.21 width=.043 height=.007 hand=right\|left spread=24 overlap=.34 layer=m asym=.11 bend=m arc=m marks=8 markwidth=m crest=mat trough=mat chase=mat] [:mat]` | Generates 1–16 overlapping asymmetric closed feathers with spine curvature, barb chases and crest/trough/chase slots. |
| `railform` | `railform id path[,branch...] [shape=oval\|ribbon\|chisel profiles=0:ring,...,1:ring width=.01 height=.01 roll=0 bank=0 taper=1 twist=0 rails=left,right up=x,y,z branch=.65 start=flat\|round\|tip end=flat\|round\|tip caplen=m sides=n steps=1 repeat=1] [:mat]` | Sweeps variable-width/profile shapes along branching curves with rotation-minimizing frames, rail guides and flat/round/tip caps. |
| `inlaywire` | `inlaywire id path[,branch...] host [axis=0,0,-1 faces=i,j-k embed=.0005 wall=.0001 clearance=0 keepout=x,y,z,r\|... reach=m width=.01 height=.01 shape=oval start=flat end=flat] [:mat]` | Projects and embeds filigree/trim wires directly onto a curved `host` solid with wall, edge-clearance and keep-out sphere validation. |

---

### Group 11 · `organics` (34 commands)

Parametric anatomical landmarks and muscles, signed-distance implicit blending (`fleshblend`), localized adaptive subdivision (`dynpatch`), guide-based retopology & wrapping, persistent surface-rooted scales/plates, distance-tiered hair/fur/fin grooming, finger-spar wing membranes, and linked eye/lid/jaw/sleeve assemblies with motion contact gates. Deep-dive: [Organic surfaces and assemblies](#organic-surfaces-and-assemblies).

**Why JoltCAD beats Blender here:** Sculpting, Voxel Remesh, Shrinkwrap, Particle Hair, and Rigging in Blender are destructive, disconnected stages—changing a creature's torso proportions forces manual re-sculpting, re-retopologizing, and re-grooming. In JoltCAD, `landmark` → `bodyring` → `muscle` → `flowguide` → `plating`/`groom`/`patchlink`/`eyelid` stay **barycentrically linked**: shifting one anatomical landmark updates muscles, scales, fur roots, eyelids and skin weights in order, while `flowcheck`, `webcheck`, `organfit` and `organcontact` prove zero clipping across the full animation clip.

```text
landmark hip - 0,0,0;landmark chest hip 0,0,1;bodyring r0 hip .32 .25;bodyring r1 chest .26 .2;muscle torso 16 r0 r1 volume=.25;flowguide spine torso path 0,.25,.1 0,.2,.9;plating scales torso spine 12 .12 shape=scale;orginfo torso;require
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `landmark` | `landmark name parent\|- x,y,z [rx,ry,rz]` | Defines an anatomical rest frame (`-` = world root) driving muscles, spars and mounted organs. |
| `bodyring` | `bodyring name landmark rx ry [roll=deg] [support=m]` | Defines an elliptical anatomical cross-section at `landmark` with optional `roll` and bend-support rings. |
| `muscle` | `muscle id sides ring ring ... [volume=m3] [:mat]` | Sweeps 2–128 anatomical `bodyring` stations with optional enclosed `volume` target constraint. |
| `anatomycheck` | `anatomycheck landmark\|ring` | Queries world coordinates, axes and radii of a landmark or cross-section. |
| `fleshblend` | `fleshblend id cell smooth base +mass\|!sharp\|-socket\|~carve ... [zone=x,y,z,r] [protect=mask,...] [crease=60] [relax=1] [reproject=0] [budget=250000] [:mat]` | Signed-distance implicit surface union/cut (`+` smooth union, `!` sharp union, `-` hard cut, `~` smooth cut) with localized `zone`, protected masks, crease preservation and reprojection. Up to 31 operands. |
| `flowguide` | `flowguide name host path\|loop x,y,z x,y,z ...` | Snaps 2–256 barycentric surface guide points onto `host` that track proportion changes and subdivision. |
| `guideinfo` | `guideinfo name [point]` | Queries barycentric triangle anchors and world coordinates of `flowguide` points. |
| `patchmask` | `patchmask name host x,y,z radius [strength=1] [invert=off]` | Anchors a radial surface protection/exclusion mask used by `fleshblend`, `sculptstroke`, `plating` and `groom`. |
| `dynpatch` | `dynpatch id x,y,z radius levels [edge=m] [detail=source cage=m] [color=pixels] [weights=keep\|detail] [strict=on\|off]` | Locally refines triangles inside a sphere (1–5 passes) with closed boundary transitions, optional high-detail projection, color baking and skin transfer. |
| `patchcheck` | `patchcheck id` | Reports local triangle growth, transition count, projection hits/misses and baked color coverage for `dynpatch`. |
| `retopostrip` | `retopostrip id host sides guide guide ... [bands=1] [poles=x,y,z/x,y,z] [mirror=x\|y\|z] [cage=m] [uv=source\|keep] [:mat]` | Builds clean deformation-ready quad-flow topology across 2–64 surface guides with optional mirror seam snap and UV/skin projection. |
| `wrapskin` | `wrapskin low high cage [uv=source\|keep] [normal=on] [weights=on]` | Conforms a clean `low` mesh onto a dense `high` mesh within `cage` distance while transferring UVs, normals and skin weights. |
| `wrapinfo` | `wrapinfo low` | Reports snap distances, UV fallback counts and seam splits for `wrapskin`. |
| `flowcheck` | `flowcheck low high [clip intervals]` | Compares `low` vs `high` across a posed clip for surface distance, 72-direction orthographic silhouette error, volume delta and edge compression. |
| `plating` | `plating id host guide count width [end=m] [rows=1] [spacing=1\|start,end] [curve=.6] [direction=deg\|start,end] [overlap=.15\|start,end] [height=.12] [shape=plate\|scale] [avoid=mask,...] [:mat]` | Grows staggered rows of closed armor plates or curved organic scales along a surface guide inheriting root skin weights. |
| `rootinfo` | `rootinfo id index` | Inspects one row-major growth root's active flag, barycentric anchor, tangent, width, curvature and skin status. |
| `groom` | `groom id host guide count length width [tip=m] [end=m] [rows=1] [spacing=1\|start,end] [curve=.6] [comb=x,y,z] [combend=x,y,z] [clump=0\|start,end] [twist=deg\|start,end] [curl=0\|start,end] [density=1] [fade=density] [seed=1] [avoid=mask,...] [cut=4,15] [distance=m] [:mat]` | Generates combed, clumped, curled, twisted hair/fur/fin strands along a surface guide with 3 distance LOD tiers (`cut` thresholds). |
| `groomcomb` | `groomcomb id index x,y,z length \| reset` | Overrides comb direction and length on a single strand root (or resets it). |
| `groomlod` | `groomlod id distance` | Switches a `groom` mesh explicitly to its ribbon, card, or shell tier for viewing/export at `distance` meters. |
| `groomcheck` | `groomcheck id [az el]` | Audits all 3 `groom` tiers for covered samples, average overdraw, silhouette deviation, mesh bytes and skin influences. |
| `webspar` | `webspar id radius landmark landmark ... [joint=name] [:mat]` | Creates a cylindrical wing/fin bone spar along 2–64 landmarks with optional joint binding. |
| `wingweb` | `wingweb id along across thickness spar spar ... [pretension=0] [camber=m] [scallop=0] [fold=m] [ribs=0] [rib=m] [veins=3] [vein=m] [:mat]` | Spans a thick physical wing/fin membrane across 2–16 spars with camber, pretension, scalloped trailing edge, ribs and veins. |
| `webcheck` | `webcheck id [clip intervals] [limit=20] [gap=.0001] [strict=off]` | Tests membrane attachment gap, face inversions and edge strain across a wing-beat clip (`strict=on` aborts on violation). |
| `organlink` | `organlink child parent\|@landmark x,y,z [rot=x,y,z] [pivot=x,y,z] [axis=x,y,z] [angle=deg] [inherit=on]` | Mounts an organ/jaw/limb onto a parent object or `@landmark` with hinge axis, angle and optional skin inheritance. |
| `organhinge` | `organhinge child degrees` | Rotates an `organlink`-mounted child around its local hinge axis in rest space. |
| `patchlink` | `patchlink child host x,y,z [lift=m] [rot=x,y,z] [inherit=on]` | Anchors a child part (claws, horns, eyes) barycentrically to a deforming surface point on `host` with optional normal `lift`. |
| `eyelid` | `eyelid id eye upper\|lower openingDeg thickness [gap=.0005] [blink=0] [sides=24] [bands=8] [:mat]` | Wraps a thick fitted upper or lower eyelid shell around a spherical/ellipsoidal `eye` with clearance `gap`. |
| `eyeblink` | `eyeblink eye fraction` | Adjusts rest blink closure (`0` open to `1` fully closed) across both lids mounted on `eye`. |
| `skinbridge` | `skinbridge id loopA loopB thickness [steps=4] [bulge=m] [:mat]` | Generates a flexible skin sleeve bridging two closed `flowguide` loops with interpolated coordinates and joint weights. |
| `organfit` | `organfit id [clip intervals] [gap=.0001] [angle=.1] [strict=off]` | Audits pivot gap and orientation alignment on mounted organs or seam gaps on `skinbridge` sleeves across motion. |
| `organcontact` | `organcontact first second [clip intervals] [min=m] [max=m] [strict=off]` | Measures exact min/max separation, crossings and interior penetration depth between two organs across a clip (`strict=on` aborts). |
| `orginfo` | `orginfo id` | Queries generator parameters, signed volume delta (for `fleshblend`), UV fallback counts and mesh stats for an organic object. |
| `orgsync` | `orgsync id` | Refreshes all organic dependents after a direct scene edit (`move`, `scale`, `bind`) on host `id`. |
| `orgrelease` | `orgrelease id` | Detaches an organic object from its generator while keeping its current mesh and weights. |

---

### Group 12 · `sculpt` (7 commands · feature `sculpt`)

Non-destructive multi-resolution tangent-space sculpt layers with 8 brush types, mask protection, plane mirroring, and posed-space sculpting. Deep-dive: [Organic surfaces and assemblies](#organic-surfaces-and-assemblies).

**Why JoltCAD beats Blender here:** Blender's Sculpt Mode requires viewport mouse strokes, breaks vertex order or loses rig compatibility under Dyntopo, and lacks built-in non-destructive sculpt layers. JoltCAD stores every `sculptstroke` as a **sparse tangent-space offset layer** (`sculptlayer`, levels 0–3) that **tracks moving base proportions (`sculptbase`)**, supports **posed-space sculpting (`pose=clip,t`)** inverted back to rest, respects `patchmask` and `mirror`, and can be muted/blended (`sculptset`) at any time with zero risk to skin bindings.

```text
sphere head 1 16 8;patchmask eye head -1,0,0 .35;sculptlayer brow head 1;sculptstroke brow inflate 1,0,0 .45 .25 mirror=x mask=eye;sculptinfo brow;require
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `sculptlayer` | `sculptlayer name object [level=0]` | Creates a named sparse sculpt layer on `object` at subdivision level `0–3` (up to 64 layers/object; preserves base). |
| `sculptstroke` | `sculptstroke layer grab\|clay\|smooth\|flatten\|inflate\|crease\|scrape\|pinch x,y,z[/x,y,z/..] radius strength [dir=x,y,z] [mask=name,...] [mirror=x\|y\|z] [taper=0..1] [pose=clip,t]` | Records one deterministic brush stroke (`strength` −1..1), or a whole line along a path of points that thins out with `taper`, with optional `mask`, world plane `mirror`, or posed-frame `pose` editing. |
| `sculptset` | `sculptset layer on\|off\|amount` | Enables (`on`=1), mutes (`off`), or scales (`0..2`) a sculpt layer and re-evaluates from the base (muting all restores exact base). |
| `sculptbase` | `sculptbase object sx,sy,sz \| from shape` | Scales the underlying sculpt base or swaps in a matching-connectivity base mesh while transporting all layer details in tangent frames. |
| `sculptfreeze` | `sculptfreeze object` | Bakes the active sculpt stack into ordinary static geometry and releases the layer stack. |
| `sculptbake` | `sculptbake object [size=1024] [shade=.3]` | Turns the fine levels into normal and shade maps of the low-poly base, so carved detail costs no triangles. |
| `sculptinfo` | `sculptinfo layer` | Reports displaced vertex count, level, active amount and base/displayed triangle counts for `layer`. |

---

### Group 13 · `assemblies` (63 commands)

Physical engineering units and tolerances, oriented work planes and snap/pivot queries, constrained mechanical linkages with swept collision detection, sealed photo-reference camera calibration, Class-A Bézier/Coons body surface panels with G0/G1/G2 continuity, uniform panel gaps, flanges/gaskets/windows/cabin ergonomics, and zebra/curvature/light-leak surface inspection. Deep-dive: [Physical assemblies and body surfaces](#physical-assemblies-and-body-surfaces).

**Why JoltCAD beats Blender here:** Blender has no native G2 surface continuity solver, no uniform physical panel-gap trimmer, no swept kinematic collision verifier, no calibrated photo-reprojection error checker, and no quantitative light-leak raycaster. JoltCAD puts all 63 automotive/product/mechanical assembly tools directly inside the same atomic DSL so AI can verify **3 mm ± 0.2 mm panel gaps across 50 stations (`panelgap ... strict`)**, **exact door swing clearance (`sweepjoint`)**, **camera reprojection RMS (`reproject`)**, and **cabin sightlines (`throughglass`/`lightleak`)** programmatically before committing a single edit.

```text
units mm;allowance gap 3 .2;bodypatch hood 16 16 2mm -1,-1,0 0,-1,0 -1,1,0 0,1,0;bodypatch fender 16 16 2mm .005,-1,0 1,-1,0 .005,1,0 1,1,0;panelfit fender:u0 hood:u1 g2 gap;panelgap fender:u0 hood:u1 gap 50 strict;require
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `units` | `units [m\|mm\|cm\|in] (physical commands only, bare legacy lengths stay in meters)` | Queries or sets default physical units for assembly commands without altering stored meters or legacy commands. |
| `unitvalue` | `unitvalue length m\|mm\|cm\|in` | Converts any literal length or `$allowance` into the target unit and reports its tolerance. |
| `allowance` | `allowance name length tolerance (use $name as a length)` | Stores a named physical nominal dimension + tolerance usable as `$name` or as a clearance rule in `panelfit`/`panelgap`/`windowfit`. |
| `sized` | `sized box\|cylinder\|sphere\|cone\|torus\|move\|at\|rotate\|origin id args... (unit-aware)` | Executes core shape/transform commands with physical unit suffixes (`mm`, `cm`, `m`, `in`, `$allowance`). |
| `partsize` | `partsize S [unit [frame]]` | Measures exact extents of `S` projected onto `world` or a named `datum` frame in the chosen unit. |
| `datum` | `datum name originXYZ xAxisXYZ normalXYZ` | Creates a named oriented 3D work plane/coordinate frame (`normal` = +Z, projected `xAxis` = +X). |
| `onframe` | `onframe id datum localXYZ [rx,ry,rz]` | Positions and orients `id` in `datum`'s local coordinates. |
| `turnabout` | `turnabout S datum angleDeg` | Rotates selection `S` by `angleDeg` around `datum`'s normal through its origin. |
| `pointread` | `pointread point\|local\|vertex\|edge\|face\|nearest\|curve\|path\|boundary\|planes\|pierce args...` | Queries exact world meter coordinates of any geometric feature (vertex, triangle edge/face barycentric, nearest point, curve/boundary fraction, 3-plane or line-plane intersection). |
| `snappoint` | `snappoint id point\|local\|vertex\|edge\|face\|nearest\|curve\|path\|boundary\|planes\|pierce args...` | Translates `id`'s origin cleanly to any `pointread` geometric feature. |
| `pivotref` | `pivotref id point\|local\|vertex\|edge\|face\|nearest\|curve\|path\|boundary\|planes\|pierce args...` | Relocates `id`'s local pivot to any geometric feature without moving visible geometry. |
| `hardpoint` | `hardpoint name object\|- localXYZ xAxisXYZ axisXYZ` | Attaches a named mechanical mounting frame to `object` (or world `-`) for `mechanism` mates. |
| `hardpointinfo` | `hardpointinfo name` | Reports the current evaluated world pose of `hardpoint`. |
| `unport` | `unport name` | Deletes an unused `hardpoint`. |
| `mechanism` | `mechanism id fixed\|hinge\|slider childPort parentPort [min max [initial=0]]` | Connects `childPort` to `parentPort` via a fixed, rotating hinge (deg) or translating slider (m) joint with hard limits. |
| `unmount` | `unmount id` | Disconnects a `mechanism` while leaving the child at its current pose. |
| `gearlink` | `gearlink follower driver ratio [offset=0]` | Couples `follower = driver * ratio + offset` (validates every dependent limit automatically). |
| `ungear` | `ungear follower` | Removes a `gearlink` coupling while keeping the follower's current position. |
| `drivejoint` | `drivejoint id value` | Sets a `mechanism` joint to `value` (propagating through `gearlink` chains and checking limits). |
| `explodejoint` | `explodejoint id parentLocalXYZ` | Applies a reversible exploded-view offset in the parent mount frame (`0,0,0` reassembles). |
| `jointstate` | `jointstate id` | Reports current joint value, limits, world pose and mate residual. |
| `partclear` | `partclear S T [minimum=0]` | Computes exact nearest-triangle clearance (`surface_mm`, `gap_mm`) and solid containment between disjoint selections `S` and `T`. |
| `sweepjoint` | `sweepjoint id from to intervals movingS obstacleS [minimum=0]` | Sweeps a `mechanism` across `[from, to]` with adaptive subdivision and reports the first colliding pair, angle bracket and witness points. |
| `photoguide` | `photoguide id front\|side\|rear\|threequarter camera [image.png\|- [mask.png\|-]]` | Creates a reference photo calibration view tied to a saved camera and optional sibling image + silhouette mask PNGs. |
| `refpoint` | `refpoint name object\|- xyz` | Defines a 3D landmark (world or object-local) for photo calibration and ruler verification. |
| `correspond` | `correspond guide point x_px y_px sigma_px fit\|test` | Records a 2D pixel observation + uncertainty (`fit` for solving, `test` for held-out validation) of a `refpoint`. |
| `rulerref` | `rulerref id pointA pointB length sigma fit\|test` | Records a physical target distance + uncertainty between two landmarks (`fit` or `test`). |
| `refscale` | `refscale fit` | Solves inverse-variance weighted global scale from `fit` rulers (leaves exported mesh size untouched). |
| `calibview` | `calibview guide lens\|radial\|pose\|full` | Solves camera focal length (`lens`), +k1 distortion (`radial`), 6-DOF extrinsics (`pose`), or all 8 (`full`) from `fit` correspondences. |
| `sealguide` | `sealguide guide [sha256]` | Freezes calibration, observations, scale and verified input PNG digest so subsequent sessions cannot drift. |
| `photoinfo` | `photoinfo guide` | Reports intrinsics, extrinsics, scale, lock state and SHA-256 input digest of `photoguide`. |
| `metricerror` | `metricerror ruler` | Reports raw vs calibrated physical distance and signed millimeter error on `ruler`. |
| `markpixel` | `markpixel guide point` | Projects current 3D `refpoint` into `guide`'s calibrated pixel coordinates. |
| `reproject` | `reproject guide [test\|fit\|all [offset=0]]` | Computes pixel RMS/max reprojection error, sigma-normalized error, mask misses and paged per-point residuals. |
| `bodypatch` | `bodypatch id nu nv thickness xyz... (4, 9 or 16 controls, U fast) [:mat]` | Creates a closed thickened Bézier body panel (2×2, 3×3 or 4×4 control net) with addressable `:u0`/`:u1`/`:v0`/`:v1` boundaries. |
| `bodypoint` | `bodypoint id index xyz` | Moves one control point on `bodypatch` and automatically re-solves all dependent fits, blends, trims, flanges and gaskets. |
| `bodyfill` | `bodyfill id nu nv thickness u0 u1 v0 v1 (body:edge or @path) [:mat]` | Builds a thickened Coons patch spanning 4 panel edges or `@curve` paths (corners must meet within 0.001 mm). |
| `scanbody` | `scanbody id hostS datum width height reach nu nv thickness [:mat]` | Ray-scans a grid of front hits from `datum` onto `hostS` into a fresh editable `bodypatch` snapshot. |
| `bodyblend` | `bodyblend id body:edge body:edge steps thickness g1\|g2 [:mat]` | Generates a quintic `g1` tangent or `g2` curvature-continuous bridge panel between two separate boundaries. |
| `panelround` | `panelround id body:edge body:edge startRadius endRadius steps thickness [:mat]` | Trims two meeting panels at a corner and inserts a variable-radius circular fillet strip. |
| `panelfit` | `panelfit follower:edge master:edge g0\|g1\|g2 [allowance]` | Adjusts `follower`'s boundary to `g0`/`g1`/`g2` continuity with `master`, optionally cutting back to uniform physical `allowance` gap. |
| `paneltrim` | `paneltrim id u0\|u1\|v0\|v1 width [endWidth]` | Cuts back a panel boundary by constant or linearly tapered physical `width`. |
| `joinreport` | `joinreport body:edge body:edge [stations=50 [az=32 el=25]]` | Measures peak gap (mm), normal angle mismatch (deg), curvature jump (1/m) and reflection-vector jump across a panel seam. |
| `panelgap` | `panelgap body:edge body:edge allowance [stations=50 [strict]]` | Samples uniform arc-length stations across a seam against physical `allowance` (`strict` aborts on any out-of-tolerance station). |
| `panelat` | `panelat id u v` | Samples exact world position and normal on `bodypatch` at normalized `(u,v)` (rejects inside window cutouts). |
| `bodyinfo` | `bodyinfo id` | Inspects panel control points, tessellation, cutouts and dependent children. |
| `bodyrelease` | `bodyrelease S` | Detaches body panels from construction history while preserving evaluated geometry. |
| `flange` | `flange id body:edge width angleDeg thickness [:mat]` | Extrudes a bent return flange along a panel edge (`0°` outward, positive inward). |
| `offsetskin` | `offsetskin id body offset thickness [:mat]` | Creates an inner lining/backing skin offset along surface normals (preserving window openings). |
| `cutwindow` | `cutwindow body u0 v0 u1 v1 [rebateLip depth] (grid indices)` | Cuts a closed rectangular aperture with optional stepped mounting rebate lip into a `bodypatch`. |
| `windowfit` | `windowfit id body allowance thickness [seatGap=0] [:mat]` | Generates curved glazing fitted to `body`'s cutout with exact perimeter `allowance` and rebate `seatGap`. |
| `gasket` | `gasket id body:edge body:edge radius sides [:mat]` | Routes a sealed rubber seal/gasket tube centered along the gap between two panel edges. |
| `stitchrail` | `stitchrail id body:edge pitch stitchLength radius [:mat]` | Generates up to 2,048 evenly pitched physical interior seam stitches along an edge. |
| `seattracks` | `seattracks id datum length gauge width height [:mat]` | Creates paired cabin seat rails with built-in `id.left.slide` and `id.right.slide` hardpoints. |
| `bodymap` | `bodymap S zebra\|lines\|curvature\|sections\|deviation az el [referenceS\|- [range=3mm]]` | Produces a 64×64 text diagnostic map + quantitative summary for reflection lines, curvature, height sections or depth deviation. |
| `bodysheet` | `bodysheet NEW_FOLDER S az el [referenceS\|- [range=3mm [size=512]]] (alone)` | Standalone exporter writing `zebra.png`, `lines.png`, `curvature.png`, `sections.png`, optional `deviation.png` and `review.json`. |
| `bodydeviation` | `bodydeviation S reference [tolerance=0.2mm]` | Computes one-way vertex-to-surface error against `reference` and reports the worst world witness point. |
| `bodycomb` | `bodycomb id u\|v row [gain=10mm [offset=0]]` | Returns paged signed normal curvature comb stations (1/m) and whisker base/tip coordinates along a U or V grid row. |
| `bodysection` | `bodysection S datum [offset=0]` | Slices meshes with `datum` plane and reports paged intersection segments, open ends, branches and coplanar faces. |
| `clipreport` | `clipreport camera [threshold=254]` | Counts display-clipped pixels (any-channel and all-channel ≥ `threshold`) in a saved camera render. |
| `lightleak` | `lightleak S datum width height reach nx ny [strict]` | Casts an `nx × ny` ray grid from `datum` to detect seam holes/light leaks and estimate open area (`strict` aborts on any miss). |
| `cabinfit` | `cabinfit glassS surroundS trimS backingS maxFloat` | Checks glazing-to-surround contact and detects floating trim pieces exceeding `maxFloat` from their backing. |
| `throughglass` | `throughglass camera cabinS glassS [samples=48]` | Counts clear geometric sightlines from `camera` through glazing panes onto cabin parts (flags opaque glazing). |

---

### Group 14 · `light-fx` (10 commands)

Host/socket/surface/bone FX attachment, deterministic branching energy pulses, physically separated core/spill/bloom glow controls, HDR clipping diagnostics, and explicit per-target effect delivery mapping (`glb`, `studio`, `frames`, `trace`, `static`). Deep-dive: [Attached effects, glow and delivery](#attached-effects-glow-and-delivery).

**Why JoltCAD beats Blender here:** Blender's Compositor Glare and particle/beam setups do not export to glTF or Roblox Studio and give AI zero numeric feedback on highlight clipping. JoltCAD attaches beams/lights/sparks directly to moving bones or smoothly skinned triangles (`fxbind`), drives synchronized deterministic arcs (`fxpulse`), measures exact core contrast & clipping ratios in daylight vs midnight (`fxexposure`), and compiles portable animated glTF ribbons/flipbooks/sequences (`fxmap`) or native Roblox Studio runtime effects (`fxreport`) with explicit loss disclosure.

```text
fxbind arc socket blade tip;fxpulse arc 175 3 .06 .3 .25 .5 1.4;fxglow arc 2 .4 1;fxlens 0 on;fxexposure arc .25;fxmap arc glb ribbon 16 1;fxreport glb
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `fxbind` | `fxbind S object id \| socket id name \| surface id triangle u v \| bone joint [keep]` | Attaches effects `S` to a rigid object, socket, deformed mesh triangle `(u,v)` frame, or skeleton `bone` (`keep` preserves rest world coordinates). |
| `fxunbind` | `fxunbind S` | Detaches `S` back to its authored local/world coordinates. |
| `fxpulse` | `fxpulse S seed [branches=2 [drift=.025 [flicker=.25 [impact [period=0 [taper=1]]]]]] \| off` | Drives deterministic seeded lightning forks (`0–6`), drift, flicker and continuous periodic impact pulses (`off` disables). |
| `fxglow` | `fxglow S core spill bloom [radius=8 [knee=.68 [focus=1 [range=1.5]]]] \| off` | Separates linear visible `core` intensity, reflected point-light `spill`/`range` and soft lens `bloom`/`knee`/`focus`. |
| `fxlens` | `fxlens EV [on\|off]` | Sets enhanced-effect exposure (`−12..+12` stops) and global bloom toggle without altering mesh materials. |
| `fxsample` | `fxsample S [second=0 [clip]]` | Returns JSON of evaluated world origin, synchronized pulse gain, active host binding, beam end and spill light state at `second`. |
| `fxpath` | `fxpath beam [second=0 [clip]]` | Returns ordered world coordinates and widths of `beam`'s main stroke and every fork branch at `second`. |
| `fxexposure` | `fxexposure S [second=0 [EV [az=32 el=25]]]` | Renders daylight and midnight plates (bloom off & on) to report `peak_linear`, `clipped_area` and core-to-neighbor luminance `contrast`. |
| `fxmap` | `fxmap S glb\|studio\|frames auto\|omit\|native\|still [second]\|ribbon [fps seconds]\|flipbook\|sequence [fps seconds]` | Configures explicit per-target delivery for `S` (e.g. `glb ribbon` crossed strips, `glb sequence` animated emissive cards, `glb native` `KHR_lights_punctual`, or `studio native`). |
| `fxreport` | `fxreport glb\|studio\|frames\|trace\|static [S [offset]]` | Audits exact keep/bake/approximate/omit status, lost features and fallback recipes for every effect on the chosen target. |

---

### Group 15 · `inspection` (17 commands)

Repeatable lookdev lighting booths with color charts, locked review views (crops, section planes, material overrides, turntable/shutter timing), revision diffing, pixel-to-triangle picking, persistent surface pins & measurements, 10 diagnostic heat-map probes, animation timestamp synchronization checks, and multi-pass contact-sheet inspection. Deep-dive: [Locked inspection views and visual feedback](#locked-inspection-views-and-visual-feedback).

**Why JoltCAD beats Blender here:** Visual iteration in Blender suffers from moving viewport cameras, uncalibrated lighting changes, and zero pixel-to-surface feedback back to the AI. JoltCAD's `lookdev` + `lockview` freeze film gate, lighting, exposure, and crop across revisions; `viewdiff` isolates whether a change came from camera, lighting, material or geometry; `pickview`/`markview`/`probeview` let AI click any pixel `(x,y)` and receive exact source object, triangle, UV, thickness, curvature, strain, stretch, overdraw or seam diagnostics plus repair hints; and `examine` renders up to 20 diagnostic passes into one labeled sheet.

```text
lookdev booth strip rotate=12 chart=on;lockview hero cam1 full look=@booth samples=8 seed=11;markview seam1 hero point 145,96 note=check_bevel;probeview hero curvature @seam1;viewdiff hero
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `lookdev` | `lookdev id scene\|studio\|daylight\|strip [rotate=deg] [ev=EV] [transform=neutral\|srgb\|filmic] [area\|strip\|card=az,el,distance,width,height,radiance,RRGGBB] [chart=on\|off]` | Defines a repeatable lighting booth (`scene`/`studio`/`daylight`/`strip`, up to 8 custom area/strip/black-card reflectors, tone curve and optional 24-patch color chart). |
| `viewlooks` | `viewlooks [id]` | Lists saved `lookdev` lighting profiles or dumps JSON parameters for `id`. |
| `lockview` | `lockview id camera full\|profile\|detail\|turntable [look=scene\|studio\|daylight\|strip\|@id] [size=WxH] [crop=x,y,w,h] [clip=id\|rest] [t=second] [frames=N] [duration=s] [samples=N] [temporal=N] [shutter=0..1] [seed=N] [ev=EV] [rotate=deg] [transform=neutral\|srgb\|filmic] [fx=on\|off] [mat=S:material] [cut=x,level,+] [isolate=S] [focus=mark] [zoom=factor] [budget=20000] [texels=1024]` | Freezes a repeatable inspection setup (camera, crop, section `cut`, `isolate`, temporary `mat` overrides, lookdev booth, shutter/motion frames and thresholds). |
| `unlockview` | `unlockview id` | Deletes a locked inspection view. |
| `viewlocks` | `viewlocks [id]` | Lists all locked inspection views or dumps JSON settings for `id`. |
| `viewdiff` | `viewdiff lock [otherLock]` | Compares `lock`'s captured baseline against current scene (or `otherLock`) separating camera, light, material, pose and geometry fingerprint changes. |
| `probeview` | `probeview lock stretch\|density\|flipped\|thickness\|curvature\|strain\|overdraw\|seams\|aliasing\|budget x,y\|@mark [layer=N] [frame=N]` | Measures one of 10 quantitative diagnostics at pixel `x,y` or saved `@mark` (returns exact numeric value, unit, threshold, flag, source face and repair hint). |
| `pickview` | `pickview lock point\|edge\|face\|region\|lasso x,y ... [layer=N\|through] [frame=N]` | Ray-picks pixel(s) in `lock` (including multi-layer `layer=N` or `through` transparency) and returns exact hit objects, triangles, edges and world coordinates. |
| `markview` | `markview id lock point\|edge\|face\|region\|lasso x,y ... [layer=N\|through] [note=words] [frame=N]` | Saves a persistent fingerprint-guarded surface mark (`@id`) from a pixel/region/lasso pick that tracks transforms and skinning. |
| `pinview` | `pinview id object triangle baryB baryC geometryFingerprint [note]` | Records a direct surface pin from known triangle + barycentric weights + geometry fingerprint (also written by desktop **I** + **Ctrl+M**). |
| `remarkview` | `remarkview id note` | Updates the short text note (≤160 bytes) attached to saved mark `id`. |
| `unmarkview` | `unmarkview id` | Removes saved mark `id`. |
| `viewmarks` | `viewmarks [id [lock [frame]]]` | Lists saved marks or returns world point, UV, triangle, note, projected pixel and visibility in `lock`. |
| `markfaces` | `markfaces id [offset]` | Pages (128/page) the exact `(object, triangle)` pairs recorded in a region/lasso mark `id`. |
| `measureview` | `measureview id [otherID] [lock=id] [frame=N]` | Returns selected triangle area, edge length, or exact 3D vector and meter distance between two saved marks. |
| `timecheck` | `timecheck lock` | Verifies aligned half-open timestamps across raster, trace and effect evaluation for `lock`'s frame sequence. |
| `examine` | `examine NEW_FOLDER lock [passes=quick,trace,native,fx,highlights,ids,normal,depth,mask.MARK,markup.MARK,object.S,stretch,density,flipped,thickness,curvature,strain,overdraw,seams,aliasing,budget] [frame=N] [cache=on\|off] [verify=on\|off] [reference=file.png]` | Standalone inspector writing individual pass PNGs, labeled contact sheet, optional 24-patch chart and machine-readable manifest into `NEW_FOLDER`. |

---

### Group 16 · `finishes` (3 commands)

Independent material identity, HDR surface emission, and physically based optical surface controls with native Khronos glTF 2.0 extensions. Deep-dive: [Finish a surface and preserve its identity](#finish-a-surface-and-preserve-its-identity).

**Why JoltCAD beats Blender here:** Instead of constructing fragile, unvalidated Cycles/Principled BSDF node trees in Python, one flat `finish` statement configures anisotropy + brush direction maps, grayscale polish maps, clearcoat layers, volume transmission + IOR + Beer–Lambert attenuation, multi-channel SSS, cloth sheen, thin-film iridescence, metallic flakes and triplanar scale—preserving distinct material IDs across GLB exports (`KHR_materials_emissive_strength`, `ior`, `transmission`, `volume`, `anisotropy`, `clearcoat`, `sheen`, `iridescence`) with zero node-socket wiring errors.

```text
mat glass DDF3FF 0 .045;finish glass transmission=.95 ior=1.52 thickness=.006 attenuation=80CBEF distance=.08;mat rune 41BFFF;emission rune 41BFFF 4;finish_info glass
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `emission` | `emission material\|S RRGGBB strength [map.png\|-] \| off` | Sets independent linear emission (`0–10,000` strength, optional sRGB mask PNG) exported via `KHR_materials_emissive_strength` and sampled by `reference`. |
| `finish` | `finish material\|S key=value ... \| off (anisotropy angle brush polish coat coat_rough coat_normal coat_map alpha cutout cutoff opacity transmission ior thickness thickness_map attenuation distance scatter membrane sheen sheen_rough iridescence film_nm flakes grain triplanar)` | Updates optical surface parameters incrementally on `material` (`off` resets them and keeps `emission`). `cutout=PNG` leaves holes for leaves, fences and lace. |
| `finish_info` | `finish_info material` | Reports active optical factors, decoded map byte usage, Khronos extension exports and target delivery warnings. |

---

### Group 17 · `layers` (5 commands)

Reusable procedural material-blending recipes (wear, rust, dust, contact grime, edge chipping), grayscale height-to-normal conversion, and guarded geometry microdisplacement. Deep-dive: [Finish a surface and preserve its identity](#finish-a-surface-and-preserve-its-identity).

**Why JoltCAD beats Blender here:** Procedural weathering in Blender lives inside non-portable Cycles node trees that must be manually rigged for image baking per channel. JoltCAD's `layer` combines edge, cavity, seeded noise, world direction, height ramp, object-contact proximity and painted mask channels into one compact recipe, predicts dirty objects & memory via `layercheck`, and bakes synchronized albedo/roughness/metallic/normal/emission maps atomically via `layerbake`.

```text
mat paint 23566E .25 .45;mat metal ABBDC5 .92 .22;box door .8 .05 1.8 :paint;unwrap door 512 4;layer chipped paint metal edge=1.5 radius_mm=5 noise=.45 frequency=28 seed=7;layercheck chipped door 512 4;layerbake chipped door 512 4;require
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `layer` | `layer name baseMat detailMat [amount=1 edge=0 cavity=0 radius_mm=1 noise=0 frequency=20 direction=x,y,z height=z0,z1 contact=id,mm paint=file.png material=id seed=0]` | Defines a reusable procedural material blend recipe (up to 128 recipes) mixing `baseMat` and `detailMat` through geometric & painted masks. |
| `layerbake` | `layerbake name S size [padding=4]` | Bakes a `layer` recipe (`64–4096` px) across `S`'s UVs into aligned color, roughness, metalness, normal and emission maps. |
| `layercheck` | `layercheck name S size [padding=4]` | Dry-runs `layerbake` reporting dirty object IDs, cache reuse, decoded output bytes and rebuild cost. |
| `heightnormal` | `heightnormal material height.png strength [repeat\|clamp]` | Converts a grayscale height PNG into a tangent-space normal map (`strength` −64..64) without adding triangles. |
| `microdisplace` | `microdisplace id height.png distance_m [levels=0 [mid=0.5]]` | Displaces mesh silhouette along welded normals from `height.png` (optional subdivision; rolls back on face inversion or coordinate overflow). |

---

### Group 18 · `motion-lod` (2 commands)

Pose-, silhouette-, seam-, and deformation-preserving multi-level LOD generation for rigged and static assets. Deep-dive: [Choose a preview, a reference render or a lower detail model](#choose-a-preview-a-reference-render-or-a-lower-detail-model).

**Why JoltCAD beats Blender here:** Blender's Decimate modifier ignores skeletal animation, destroying joint silhouettes, UV seams, and corrective deformation masks when a character moves. JoltCAD's `lodcheck` and `motionlod` evaluate every candidate edge collapse **across actual sampled clip poses and saved cameras**, enforcing hard millimeter surface error, pixel silhouette error, and pop-mm thresholds while protecting seams, emitting materials and effect anchors.

```text
lodcheck wing 8000 hover samples=17 cameras=front,side error_mm=2 pixels=1 pop_mm=2;motionlod wing WingLODs 12000,8000 hover samples=17 cameras=front,side error_mm=2 pixels=1 pop_mm=2
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `motionlod` | `motionlod S NEW_FOLDER targetsCSV clip\|rest [samples=9 cameras=A,B error_mm=2 pixels=1 pop_mm=2 sharp=35 keep=A,B*]` | Standalone generator writing up to 6 strictly decreasing LOD GLBs (`Level0.glb`..) + `levels.json` while gating posed surface, silhouette and pop error. |
| `lodcheck` | `lodcheck S target clip\|rest [motionlod options]` | Batchable preflight validating one target triangle count against all pose, camera and deformation thresholds before export. |

---

### Group 19 · `compute` (1 command · `gpu` with CPU fallback)

Multi-pass hardware GPU vs CPU parity verification and per-pass timing diagnostics. Deep-dive: [Choose a preview, a reference render or a lower detail model](#choose-a-preview-a-reference-render-or-a-lower-detail-model).

**Why JoltCAD beats Blender here:** Rather than silently producing driver-dependent viewport artifacts or crashing headless servers without OpenGL/CUDA, JoltCAD runs deterministic CPU fallback everywhere and verifies hardware Vulkan/DX12/Metal compute kernels against CPU within `0.001` per channel (including upload/readback cost) via one query.

```text
gpucheck hero hover .25 backend=auto runs=5
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `gpucheck` | `gpucheck camera [clip time] [backend=auto\|cpu\|gpu] [runs=5]` | Benchmarks 8 compute/render passes (skinning, culling, material, lighting, AO, transparency, post, fused frame) and checks GPU-vs-CPU parity (`backend=gpu` requires hardware). |

---

### Group 20 · `offline` (1 command · feature `reference`)

Progressive seeded CPU HDR path tracer with finite area/emissive light sampling, nested volume refraction/absorption, bounded translucent scattering, edge-aware A-buffer denoising, and linear `.pfm` output. Deep-dive: [Choose a preview, a reference render or a lower detail model](#choose-a-preview-a-reference-render-or-a-lower-detail-model).

**Why JoltCAD beats Blender here:** Produces deterministic, headless, reproducible linear-light HDR reference plates (`linear.pfm`, `raw.png`, `beauty.png`, progressive pass PNGs, `manifest.json`) directly from a locked inspection crop or saved camera with zero Blender Cycles setup, zero GPU driver variance, and strict work-budget caps.

```text
reference @hero SteelProof 128 1701 every=32 bounces=6 denoise=on scatter=walk
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `reference` | `reference camera\|@lock NEW_FOLDER samples seed [bounces=6 every=N denoise=off radius=.1 scatter=single\|walk time=0 frame=0]` | Standalone progressive CPU HDR path tracer writing `linear.pfm`, `raw.png`, `beauty.png`, optional interval passes and `manifest.json` atomically into `NEW_FOLDER`. |

---

### Group 21 · `style` (2 commands)

Art style routing. The first command of a new build. Deep-dive: [Route a build by art style](#route-a-build-by-art-style).

**Why JoltCAD beats Blender here:** Blender leaves an agent to remember what a PlayStation prop or a realistic close-up needs. JoltCAD answers one word with the working order and budgets, applies the matching surface treatment and picture settings, and measures what still breaks the look.

```text
style psx;box wall 4 .2 2.6 @0,0,1.3;dress wall brick;stylecheck
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `style` | `style realistic\|semi\|cartoon\|lowpoly\|voxel\|pixel\|psx \| off` | Sets the document's look and returns its recipe. Accepts everyday words such as `photoreal`, `anime`, `minecraft` or `ps1`. Alone it repeats the recipe. |
| `stylecheck` | `stylecheck [S]` | Read-only JSON with `match` from 0 to 100 and up to a handful of `fix` lines, largest visible area first, each naming parts and a command. |

---

### Group 22 · `dress` (1 command / 2 signatures)

Complete procedural surfaces with matching color, roughness, metalness, relief and texture coordinates. Deep-dive: [Finished surfaces in one command](#route-a-build-by-art-style).

**Why JoltCAD beats Blender here:** One line replaces a node graph, UV projection, scale matching and a bake. The result is ordinary texture maps, so it survives GLB and Roblox export.

```text
dress table oak;dress wall* brick wear=.6;dress hull paint tint=2F6B8A
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `dress` | `dress S recipe [tint=RRGGBB] [scale=1] [wear=.35] [relief=1] [seed=1] [size=1024] [texels=per_metre] [grain=auto\|u\|v] [name=material] \| glass\|water\|velvet\|wax\|chrome.. [tint=RRGGBB] [rough=] [name=] \| feather\|foliage [tint= tip=RRGGBB]` | Dresses the selected parts in the current style. Run it after the shape is final. The second form makes surfaces of light alone, without pictures: glass frosted liquid water ice gem lens velvet satin wax porcelain lacquer car-paint chrome silver gold brass foil. `feather` and `foliage` lay a quill with barbs or a leaf with veins along each part, all on one picture. |
| `dress` | `dress recipes` | Lists the 28 recipes and the 18 looks of light alone. |

---

### Group 23 · `photo` (3 commands · feature `gpu` or `reference`)

Finished path traced pictures, transparent icons and camera moves. Deep-dive: [Finished pictures and films](#finished-pictures-and-films).

**Why JoltCAD beats Blender here:** No export, light rig, camera or render settings are needed. On two measured scenes a picture took a fourth to a fifth of the time of Cycles with OptiX at the same samples and similar error, and the whole trip from project to PNG was 4 to 13 times faster.

```text
photo auto Hero.png quality=final fstop=2.8
icon each Icons size=256 outline=6
film orbit Turntable.mp4 4 shutter=.5
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `photo` | `photo [camera\|auto\|PART[*]] NEW.png [quality=good sky=auto look=auto size=WxH time=0 clip=NAME focus=part\|m fstop=0 ev=0 floor=auto bg=scene view=AZ,EL lens=60 pad=.07 fog=off\|METRES[:RRGGBB] shutter=0 samples=N noise=0 denoise=on bounces=N lamp=.1 scatter=single seed=1 hdr=off device=auto]` | Standalone. Writes one new PNG beside the document, and over MCP the reply shows it. `help photo` lists every option. |
| `icon` | `icon PART[*][,PART..]\|each NEW.png\|NEW_FOLDER [size=512 view=hero bg=none outline=PX[:RRGGBB] glow=PX[:RRGGBB] shadow=off roll=0 pad=.06 lens=85 fit=each and any photo option]` | Standalone. Renders parts alone on a clear background, framed to fill the picture. A folder gets one PNG per subject, a `.png` name gets one picture or a sheet. |
| `film` | `film camera[,camera...]\|orbit NEW.mp4\|NEW_FOLDER seconds [fps=24 and any photo option]` | Standalone. Writes a video or numbered frames of a camera glide or orbit, with clips and effects playing. `shutter=.5` adds motion blur. |

---

### Group 24 · `intake` (4 commands)

Models from other programs, scans and image-to-3D generators. Deep-dive: [Models from elsewhere](#models-from-elsewhere).

**Why JoltCAD beats Blender here:** Retopology, unwrapping and a high to low bake are one command with a triangle budget. The result is closed and keeps the look of the original.

```text
import dog dog.glb height=.9;remesh dog 6000 name=pup texture=1024
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `import` | `import id FILE.glb\|FILE.fbx\|FILE.obj [height=m\|size=m] [turn=deg] [at=x,y,z] [texture=1024] [join=off] [place=ground\|keep]` | Reads a file beside the document with its materials and textures and stands it on the ground. No skeletons or clips. |
| `carve` | `carve id\|prefix* bark\|roots\|rock\|strata\|stone\|hide\|folds\|height=FORMULA [depth=m] [size=m] [tris=10000] [texture=2048] [seed=1] [name=id]` | Real relief in the shape: fuses the parts, cuts bark, ledges, cracks, wrinkles or folds into the skin, makes a light mesh and bakes the rest. |
| `remesh` | `remesh id\|prefix* triangles [name=id] [texture=1024\|off] [blend=m] [symmetry=auto\|x\|off] [solid=auto\|on\|off] [detail=224] [even=0] [focus=PART*\|x,y,z,r:3]` | `focus=head*,hand*:3` keeps a face and fingers crisp on a light body. New closed mesh with evenly flowing faces, unwrapped, with color, normal, roughness and metal baked from the original. |
| `shells` | `shells id\|prefix*` | Read-only. Separate pieces of a mesh with size, triangles and open edges. |

---

### Group 25 · `autorig` (4 commands)

Skeletons and clips for people, four-legged animals and birds. Deep-dive: [Skeleton and animation](#skeleton-and-animation).

**Why JoltCAD beats Blender here:** Finding joints, measuring weights through the body and animating with feet that stay on the ground take two commands. No marker placement or weight painting.

```text
autorig fox* quadruped;moves Walk,Idle;strain Walk
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `autorig` | `autorig id\|prefix* [auto\|human\|quadruped\|bird] [soft=.6] [stiff=auto\|on\|off] [names=plain\|r15] [detail=112] [joint=Name:x,y,z]` | Fits joints and binds the parts. Repeat with `joint=` to correct one. |
| `moves` | `moves all\|Idle,Walk,Run,Attack,Hit,Jump,Cheer,Death,Fly [speed=1] [stride=1] [energy=1] [prefix=]` | Adds clips made for this body, with locked feet and closed loops. Needs `autorig`. See them with `"preview":"clip:Walk"`. |
| `hold` | `hold BODY r\|l PARTS [grip=PART] [at=0..1] [turn=deg] [flip=on]` | Puts a tool, weapon or stick into a closed hand (`body ID human hands=grip`) and binds it to the hand joint, before or after `autorig`. |
| `reach` | `reach r\|l\|both x,y,z\|PART [clip=Idle,Walk] [point=x,y,z] [elbow=down\|out\|up\|back] [with=chest\|world\|JOINT]` | Keeps a hand at a place through a clip: a wheel, a drum, the front of a rifle in the other hand. After `moves`. |

---

### Group 26 · `coat` (7 commands / 9 signatures)

Painted looks and carved patterns that know the form, and textures from an image generator. Deep-dive: [Finished surfaces](#finished-surfaces).

**Why JoltCAD beats Blender here:** Edge wear, dirt in seams and relief are one command on one shared texture set, instead of a node graph, an unwrap and four bakes.

```text
coat hull* worn-paint tint=C8642A wear=.6;etch hull rivets ring=z:.4 width=.02
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `coat` | `coat S worn-paint\|rusty-metal\|old-wood\|mossy-stone\|leather\|..\|keep [tint=RRGGBB] [under=recipe:RRGGBB] [wear= chips= rust= grime= dust=k[:RRGGBB] moss=k[:RRGGBB] snow= drips= fade= 0..1] [vary=0..1] [scale=1] [relief=1] [rim=m] [res=auto] [seed=1] [AREA]` | Whole look with wear on edges and dirt in seams. `keep` adds wear to the present material, `under=steel` names what shows where the paint is gone. Without `res` a large selection gets up to six pictures of equal sharpness. |
| `coat` | `coat looks` | Lists the 35 looks. |
| `etch` | `etch S scales\|feathers\|fur\|pebbles\|patches\|rosettes\|stripes\|pores\|wrinkles\|veins\|cracks\|scratches\|hammered\|studs\|bark\|rock\|weave\|plates\|bands\|panels [size=m\|BIG:SMALL] [depth=m] [gap=m] [flow=x\|y\|z\|down\|x,y,z] [tint=RRGGBB] [glow=RRGGBB] [shade=.5] [vary=0..1] [amount=1] [res=1024] [seed=1] [AREA]` | Relief over the skin without new triangles. `vary=` gives every scale its own color, `bands` makes belly plates. `patches`, `rosettes` and `stripes` are markings, and `size=.4:.1` makes them large on the trunk and small on thin limbs. |
| `etch` | `etch S groove\|ridge\|crease\|seam\|stitches\|rivets\|scar\|weld path=x,y,z/x,y,z/..\|ring=z:1.2 [width=m] [depth=m] [gap=m] [mirror=x]` | Relief along a line or around the part. `AREA` is `at=x,y,z/.. radius=m off=x,y,z,r side=top\|bottom\|front\|back\|left\|right height=z0,z1 color=RRGGBB mirror=x`. |
| `shader` | `shader S name=formula .. [res=1024] [seed=1] [AREA]` | Color, gloss, relief and glow of every texel by formula in GLSL grammar. Noise, cells, bricks, wood grain, seams and edges of the model included. `help shader` has 8 surfaces. |
| `print` | `print S [from=front\|back\|left\|right\|top\|x,y,z] [at=x,y,z size=w[,h]] [curve=z] [turn=deg] [wear=0..1] [fade=0..1] [glow=0..50 halo=.4] [rough=] [metal=] [relief=m] [ink=0..1] [oil=0..1] [res=] <svg viewBox='0 0 W H'>..</svg> \| FILE.svg \| FILE.png` | Layered SVG artwork as a poster, label, screen or side art, worn, faded, glowing or embossed. `<scroll>`, `<key>`, `<rosette>` and `<compass>` are ready ornament. `ragged='3'` on a shape or `<g>` makes its outline a coast or a tear. `ink=` draws it by hand on paper, `oil=` in brush strokes. Glowing lines light the surface around them, `halo=0` stops that. Cut in with `relief=-.012 glow=5 halo=.7` they become runes whose light wells up in the cracks nearby. The reply says how much falls beside the part or lies under another one. `help print` has drawings to adapt. |
| `facets` | `facets S [vary=.35] [hue=.35] [ground=.25] [seed=1]` | Low poly: every flat face gets its own shade, warmer on top and darker toward the ground. Leaves textured, clear and glowing parts alone. |
| `viewpaint` | `viewpaint S PICTURE.png [views=6\|4 \| view=auto\|AZ,EL] [relief=0..1] [fill=on] [even=on] [res=1024] [AREA]` | Lays a painted `viewkit` sheet or one concept picture onto the model. |
| `viewkit` | `viewkit S NEW_FOLDER [views=6\|4] [tile=512]` | Standalone. Sheet of all sides with a prompt for an image generator. |

---

### Group 27 · `nature` (14 commands)

Trees, rocks, ground and planting with triangle budgets. Deep-dive: [Nature](#nature).

**Why JoltCAD beats Blender here:** A forest takes one batch and about a second, stays inside its budget and ships as ordinary meshes. Blender needs add-ons or a Geometry Nodes graph, and then a bake.

```text
terrain land hills size=16 path=-8,0/8,0:1.4;tree oak oak height=5;scatter oak wood on=land count=12 gap=2 path=-8,0/8,0:3
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `tree` | `tree ID oak\|birch\|pine\|palm\|willow\|cherry\|cypress\|bush\|dead [height=m] [seed=1] [season=summer\|spring\|autumn\|winter] [leaves=0..2] [spread=1] [bend=0..1] [roots=0..1] [moss=0..1[:RRGGBB]] [form=leafy\|puffy\|facet\|voxel] [tint=RRGGBB] [fruit=RRGGBB[,18]] [tris=7000] [at=x,y,z]` | One mesh, one texture. Palms grow arching ribs and separate leaflets. Other leafy crowns use cutouts. The form follows the style unless given. `fruit=C0392B,18` hangs 18 apples in the crown as `ID.fruit`. |
| `rock` | `rock ID boulder\|slab\|cliff\|pillar\|pebbles\|crystal [size=m\|x,y,z] [seed=1] [look=raw-rock\|mossy-stone\|snowy-rock\|..] [tint=RRGGBB] [sharp=.5] [tris=600] [res=auto] [at=x,y,z]` | Rests on the ground, carved with ledges and cracks, fine relief in the normal map. |
| `terrain` | `terrain ID hills\|mountains\|dunes\|island\|canyon\|plain [size=40\|x,y] [height=m] [slope=deg] [seed=1] [detail=96] [path=x,y/x,y/..:width] [flat=x,y,radius/..] [water=z\|pond=x,y,r[,depth]] [theme=grass\|desert\|snow\|rock\|moss] [base=m\|m:rock] [edge=square\|round\|natural] [res=auto] [at=x,y,z]` | Ground with paths and flats. `slope=` tilts the land up to the back, a hillside for a village or a vineyard. A pond cuts a basin and adds `ID.water`. `base=` makes land and a soil block one carved piece for a diorama, or with `:rock` the hanging rock of a floating island. |
| `plant` | `plant ID reeds\|cattails\|fern\|grass\|agave\|lily\|flowers\|mushroom[,..] [on=SURFACE] [shore=on] [count=1] [size=m] [gap=m] [at=x,y,z] [radius=m] [seed=1]` | Alternate comma-separated kinds on one shared texture. `shore=on` follows the bank and `lily` floats on the water. Both find the ground that has water without `on=`. |
| `grass` | `grass ID on=SURFACE [count=2000] [height=.3] [flowers=0..1] [tint=RRGGBB] [at=x,y,z/..] [radius=m] [slope=35] [clear=ID,..] [seed=1]` | Tufts as one mesh, blades cut from a texture. `flowers=` mixes blossoms in. |
| `fur` | `fur S NAME [kind=fur\|wool\|spikes\|feathers] [length=m] [width=m] [lift=0..1] [vary=0..1] [flow=x\|y\|down\|x,y,z] [tint=RRGGBB] [tip=RRGGBB] [curl=0..1] [tris=14000] [side=top] [height=z0,z1] [at=x,y,z/..] [radius=m] [clear=PARTS\|off] [even=on] [ground=on\|off] [res=1024] [seed=1]` | Follows the paint and rig. Pointed clumps in the colors below them, short on thin parts, with hair painted on the skin. Eyes, lids, nose, claws, hooves, teeth and beak stay free when named so. Overlapping feather rows on birds. |
| `hair` | `hair ID root=x,y,z/x,y,z/.. [fall=x,y,z/..] [length=m/..] [kind=hair\|feather\|plume\|brush] [on=BODY] [width=m] [count=] [thick=m] [spread=0..1] [droop=0..2] [wave=0..1] [tint=RRGGBB] [tip=RRGGBB] [tris=3000] [seed=1]` | Mane, tail, beard, crest, plume or a single feather. |
| `hem` | `hem S [width=m] [style=braid\|plain\|cord\|stars\|diamonds\|zigzag\|waves\|greek\|leaves\|dots] [tint=RRGGBB] [under=RRGGBB] [edges=all\|bottom\|top\|sides] [res=1024]` | Braid, cord or an embroidered band along the open edges of capes, coats, sleeves, sails, flags and rugs. It follows the folds and the rig of the cloth, which keeps its own surface. Each part gets `ID.hem`, a second `hem` replaces it. |
| `scatter` | `scatter SRC\|prefix.*[,SRC2,..] NAME on=SURFACE count=N [scale=.8,1.2] [gap=m] [slope=35] [tilt=0..1] [sink=m] [at=x,y/..] [radius=m] [height=z0,z1] [path=x,y/x,y/..:width] [along=x,y/x,y/..:width] [side=both\|left\|right] [set=m] [face=path\|x,y] [clear=ID,..\|off] [level=on\|off] [keep=on] [seed=1]` | Linked copies on a surface that keep off water, the road, houses, trunks and each other. `along=` lines both sides of a way. Houses stand level, the ground is cut and filled under them, and face the way. A new source becomes the first copy unless `keep=on`. |
| `settle` | `settle S [on=LAND] [at=x,y] [turn=deg] [level=on\|off] [sink=m]` | Puts a whole group down as one thing and makes the ground level under it. |
| `litter` | `litter ID on=SURFACE [kind=leaves\|petals\|needles\|straw\|scraps\|chips] [near=PARTS] [count=1400] [size=m] [heap=.5] [tint=RRGGBB,..] [slope= clear= path= .. as scatter]` | Fallen leaves, petals, needles, straw, scraps or chips as one mesh. They gather in drifts against and under the `near=` parts and thin out in the open. |
| `mist` | `mist ID [kind=ground\|smoke\|steam\|glow] [size=m\|x,y\|x,y,z] [thick=0..1] [tint=RRGGBB] [wind=x,y] [count=] [at=x,y,z] [seed=1]` | Soft see-through cards: banks of mist over water, a plume of smoke or steam, the halo of a lamp. They fade out before their edge, so no outline shows. |
| `drop` | `drop S on=SURFACE [sink=m] [tilt=0..1]` | Puts existing parts down on a surface. |
| `ground` | `ground S x,y ...` | Read-only heights of a surface at places seen from above, as `x,y,z` ready for `at=`. |

---

### Group 28 · `critic` (3 commands)

A second pair of eyes. Deep-dive: [Review](#review).

**Why JoltCAD beats Blender here:** The program measures what an agent overlooks in a picture and names the part, the distance and the direction.

```text
box a 1 1 1 @0,0,.5;box b .4 .4 .4 @0,0,1.25;mistakes
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `mistakes` | `mistakes [S] [top=10]` | Read-only. Floating, gaps, flicker, poking through cloth, buried, lopsided, uneven, inside out and texture scale. `"preview":"marks"` shows them. |
| `tuck` | `tuck PARTS in=COVERS [gap=m] [cut=on]` | Draws what lies below in until none of it shows through its clothes, hood or cover. Moves only the vertices that come through and those around them. `cut=on` removes the faces that are hidden from everywhere and moves nothing, unless `gap=` is there too. |
| `refine` | `refine S [tris=N] [tol=m] [angle=31]` | Rounds the rings, arches, wires and outlines whose corners show, worst first, and leaves real corners alone. Adds up to 60% more triangles, `tris=` sets the limit. |

---

### Group 29 · `ship` (1 command)

Files that an engine takes in as they are. Deep-dive: [Ship to an engine](#ship-to-an-engine).

**Why JoltCAD beats Blender here:** Atlas, joining, detail levels, convex collision, engine names, channel packing and FBX axes are one command. In Blender each is a script or an add-on of its own.

```text
ship Crate engine=unity
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `ship` | `ship NEW_FOLDER [S\|*] [engine=any\|unity\|unreal\|godot\|roblox\|web] [name=asset] [format=glb\|fbx\|both] [atlas=1024\|keep] [lods=3\|1,.5,.2] [collision=auto\|hull\|box\|mesh\|none] [hulls=12] [merge=on\|off] [limit=triangles per mesh] [pivot=keep\|base] [clip=NAME\|@pack] [map=auto\|on\|off] [spawn=x,y]` | Standalone. Keeps the scene unchanged and writes meshes, pictures and import notes. A map with `engine=roblox` stores each house, tree and rock once, with a `.rbxmx` that places every copy with collision, spawn, edge walls, water, lamps and doors. |

---

### Group 30 · `details` (1 command)

`detail ID KIND at=x,y,z[/..] [w=m] [face=SIDE] [turn=deg] [on=S] [free=1] [lod=low] [OPTIONS] [:main,metal,dark,accent]` mounts hardware, glazing, moss, carvings and stocked furniture. Use `clutter theme=garage way=shelf` between two points or `strap on=S` through points in travel order. Copies share one object per finish. Use `detail kinds` for sizes and options. See [Surface hardware and controls](#surface-hardware-and-controls) for corner sets, rows, printed controls, machinery, free runs and wheel centers.

---

### Group 31 · `script` (7 commands)

Loops, names, formulas, conditions, macros and random numbers. Deep-dive: [Scripts](#scripts-in-a-batch).

**Why JoltCAD beats Blender here:** The same variety as a `bpy` script in a fraction of the text, with every mistake of the batch reported at once and corrected by number. The saved project holds plain commands.

```text
let tones=[oak,walnut];for i in 0..7 { box plank.{i} .14 {1.9+rnd(.04)} .03 .004 @{i*.145},0,0 ^0,0,{rnd(.4)} :{tones[i]} }
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `building` | `building ID cottage\|timber\|brick\|adobe\|villa\|cabin\|shop\|barn\|tower [size=w,d] [floors=N] [at=x,y] [turn=deg] [on=LAND] [roof=gable\|hip\|flat] [cover=thatch\|wood\|clay\|slate] [pitch=deg] [wall=plaster\|brick\|planks\|blocks\|..] [tint=RRGGBB] [trim=RRGGBB] [accent=RRGGBB] [door=plank\|panel\|arched\|shop] [window=cottage\|arched\|gothic] [open=on] [lit=1] [chimney=0\|1] [porch=0\|1] [h=storey m]` | A finished house to walk into: rooms, floors, stairs and real openings. The front looks along -Y, parts are `ID.*`, the door is `ID.leaf`. `on=` levels the land under it. |
| `let` | `let NAME=VALUE[,NAME=VALUE ..] (then {NAME} or any formula {r*2+.1} in every later command, also in the next calls: box b.{i} {w} .2 {h/2}. {a,b,c} writes a,b,c and {i:02} {x:.2f} set the digits. Lists [oak,walnut], [[0,1],[2,3]] and L[i], past the end it starts again. sin cos sind cosd (degrees) atan2 sqrt abs min max floor round clamp mix smoothstep noise(x,y,z) len a if c else b, + - * / // % **)` | Names a value for all later commands and calls. |
| `for` | `for NAME in 0..12 { COMMANDS } (counts 0 to 11. Also 0..=12, 0..2 step .25, range(a,b,s), [oak,walnut], a,b in [[1,oak],[2,ash]], i,x in enumerate(L), nested, break, continue. The block is one command)` | Repeats a block. Rounds may differ by formula, list or dice. |
| `if` | `if TEST { COMMANDS } else { COMMANDS } (== != < > and or not in)` | Runs one of several blocks. |
| `def` | `def NAME(a,b=.2) { COMMANDS } (your own command, call it as NAME(1,.3) or NAME 1 b=.3, it stays for later calls. def lift(x) = .1*sin(x) is a function for {lift(i)})` | A command of your own with defaults, or a function of your own. |
| `body` | `body ID ant\|bear\|beetle\|cow\|crocodile\|crow\|deer\|dog\|dolphin\|dragon\|eagle\|elephant\|fish\|fox\|frog\|giraffe\|goat\|griffin\|horse\|housecat\|human\|leopard\|lion\|lizard\|mantis\|monkey\|octopus\|owl\|panther\|parrot\|penguin\|pig\|rabbit\|raptor\|rat\|ray\|rhino\|shark\|sheep\|snake\|spider\|tiger\|tortoise\|whale\|wolf\|zebra (or husky pony bull trex gecko wyvern hawk ..) [h=m] [skin=..] [at=x,y,z] [build= ..] (finished: one skin ID, parts ID.*, front -Y, feet on z=0. human takes heads=7.5 (5 is stylized) sex=m\|f age= hands=grip wear=trench\|suit\|robe\|armor\|casual\|dress\|tunic\|overalls\|uniform\|tactical\|apron\|space main=RRGGBB second= trim= hair=short:RRGGBB beard= hat=. help body lists all. Then autorig ID,ID.*, moves. Insects, reptiles, birds, sea and small animals bring joints and clips: Walk or Swim, Idle, Attack or Fly)` | A tiger, wolf, horse, cow, elephant, stag, bear, dragon, crocodile, shark, frog or person as one closed skin, an eagle, owl or griffin in rows of feathers, or an insect or spider of shell plates, with eyes, lids, nose, claws and a painted coat, ready for `autorig`. [Options of each](#animals-and-people). |
| `seed` | `seed N (other dice: rnd() is 0..1, rnd(a) -a..a, rnd(a,b) a..b, randint(a,b), pick(a,b,c), shuffle(L). Same seed, same result)` | Sets the dice. |

---

### Group 32 · `budget` (2 commands)

A model inside a limit of triangles. Deep-dive: [Triangle limits](#a-whole-model-inside-a-limit).

**Why JoltCAD beats Blender here:** One command takes a finished model of any number of parts to the number asked for, with new texture coordinates, baked pictures and see-through cards. In Blender this is a decimate modifier for each part, a hand-made low model, an unwrap, cages and a bake.

```text
budget * 5000;require 5000
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `budget` | `budget S triangles [texture=1024\|off] [sheet=needed\|all] [cards=on\|off] [focus=PART*:3]` | At most this many triangles for the selection, always. Call it once, last. Names, joints and clips stay. The reply names what was left out. |
| `card` | `card S [axis=auto\|x\|y\|z] [sides=1\|2] [texture=256] [name=ID]` | Replaces parts with one flat see-through picture of them. For spokes, fences, chains, grilles, leaves. |

---

### Group 33 · `gears` (1 command)

Moving parts for a machine of your own. Deep-dive: [Wheels, chains and sprockets](#wheels-chains-and-sprockets).

**Why JoltCAD beats Blender here:** The chain finds its own way around the sprockets and tensioners with whole links, and spokes are laced to the hub. In Blender each needs an add-on or an array on a hand-drawn curve.

```text
gear front wheel at=0,-.6,.37 r=.37 width=.055 tread=gravel spokes=28;gear c chain wheels=0,.3,32/.43,.37,17 x=-.045
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `gear` | `gear ID wheel\|sprocket\|chain\|disc\|cassette [options] [lod=high\|mid\|low] [at=x,y,z] (axle along X, parts ID.*. wheel r=.35 width=.05 tread=slick\|gravel\|knobby\|street spokes=32 hub=.055 wire=.0011 tint=RRGGBB. chain wheels=y,z,teeth/y,z,teeth[,-1] x=0 pitch=.0127. sprocket teeth=32 pitch=.0127 thick=.003 bore=.05. disc r=.09 style=bicycle\|motor. cassette cogs=51,45,39 step=.0036)` | Parts in full detail with their materials. `budget` afterwards turns spokes and chains into flat pictures where that looks better. |

---

### Complete CLI subcommand and environment reference

Every command runs from the single native executable (`./joltcad` on Linux/macOS, `.\joltcad-cli.exe` on Windows; `JoltCAD.exe` / `JoltCAD.app` for GUI launch).

| CLI command | Arguments & behavior |
|---|---|
| `joltcad` | Opens a fresh blank project in `~/JoltCAD/Projects` inside the live viewport. |
| `joltcad view [SCENE.forge]` | Launches live viewport watching `SCENE.forge` (or a new blank file). Shortcuts: **1/2/3/0** lighting, **P** perspective/ortho, **F** fit, **Space** pause motion, **I** + **Ctrl+M** inspect & pin, **H** heat maps, **Tab** hide UI. |
| `joltcad mcp [SCENE.forge]` | Starts persistent local stdio MCP JSON-RPC 2.0 server. Follows the last focused viewport unless pinned to `SCENE.forge`. |
| `joltcad run SCENE.forge [--rev HEX [--replace]] CODE` | Executes one atomic edit/query batch or standalone session command. Pass `-` for `CODE` to read up to 64 KiB from stdin. |
| `joltcad build NEW.forge SOURCE.jolt` | Validates a local command file (or `-` stdin, up to 4 MiB / 65,536 commands) with `require` and atomically writes `NEW.forge`. |
| `joltcad export IN.forge NEW.glb\|NEW.fbx [clip\|@pack] [panels=SECONDS\|panels=off] [fps=1..240] [images=png\|jpeg]` | Writes a self-contained FBX or glTF 2.0 GLB (meshes, PBR/Khronos extensions, tangents, skins, clips, optional panel snapshots). Refuses existing targets. |
| `joltcad studio IN.forge NEW_FOLDER [limit=20000 [clip\|@pack]]` | Partitions meshes over `limit` into sealed pieces (≤2,048 studs/axis) and writes a complete Roblox Studio delivery folder (`Model.glb` or per-clip GLBs, `TextureNNN.png`, `manifest.json`, `Effects.json`, `JoltCAD.lua`, `WeldStatic.luau`, `Import.txt`). |
| `joltcad uvkit IN.forge SELECTOR NEW_FOLDER [size=1024 [padding=4]]` | Writes aligned UV wireframe, island, shading and base templates for external/AI texture painting. |
| `joltcad render IN.forge NEW.png CAMERA_ID` | Renders a new PNG using saved `camera` `CAMERA_ID`. |
| `joltcad render IN.forge NEW.png [width height [azimuth elevation [seconds]]]` | Renders a new PNG from the saved `viewpoint` (when ≤2 options) or orbit angles (defaults `1280 960 32 25 0`). |
| `joltcad shots IN.forge NEW_FOLDER fps width height t,az,el,zoom[,panX,panY] ...` | Renders a timed multi-keyframe camera animation PNG sequence with synchronized playback and FX. |
| `joltcad frames IN.forge CLIP\|fx:SECONDS NEW_FOLDER [fps=24 [width height [az el]]]` | Renders a camera-stable PNG sequence for a rig clip or timed effects (`fx:SECONDS`). |
| `joltcad proof SCENE.forge FRAME.png [--camera ID] [--check]` | Opens interactive 3-mode split comparator (1=reference, 2=JoltCAD, 3=mouse split) against a local reference or Studio capture; `--check` runs headless and prints `meanAbsoluteRgbError`. |
| `joltcad gpu` | Probes hardware adapter with a live visibility and shadow draw test. |
| `joltcad capabilities [group\|command [offset]]` | Prints schema-v1 JSON of compiled groups, signatures, limits, fallbacks and optional CLI workers without opening a document. |
| `joltcad workspace` | Prints the active focused viewport's `.forge` path (or `~/JoltCAD/Projects/Headless.forge`). |
| `joltcad update [--check]` | Official downloads only: verifies Ed25519 release record and stages a signed update (`--check` queries only). |
| `joltcad designflow [args...]` | Dispatches to the offline parametric recipe & dependency-graph worker (`scripts/designflow.py`). |
| `joltcad precision [args...]` | Dispatches to the offline OpenCASCADE/CadQuery B-rep CAD & STEP/3MF worker (`scripts/precision.py`). |
| `joltcad interchange [args...]` | Dispatches to the offline format import, Khronos/Blender validation, `.blend` bridge/merge, ZIP archive & game-delivery worker (`scripts/interchange.py`). |
| `joltcad evaluation [args...]` | Dispatches to the offline paired JoltCAD-vs-Blender benchmark, gate & blind human-review worker (`benchmarks/comparison/evaluation.py`). |
| `joltcad help [topic]` / `-h` / `--help` | Prints CLI usage, core grammar, one command signature, or workflow topic (`design`, `craft`, `game`, `motion`, `atlas`, `optimize`, `effects`, `camera`, `mossbell`, etc.). |
| `joltcad --version` / `-V` | Prints engine version (`joltcad 1.4.0`). |

#### Environment variables

| Variable | Effect |
|---|---|
| `JOLTCAD_GPU=off` | Forces CPU execution for visibility, shadows, drafts and compute passes. |
| `JOLTCAD_TEXTURE_MIB=1..256` | Caps unique decoded texture bytes in MiB (default `256`). |
| `JOLTCAD_HISTORY_MIB=0..48` | Caps estimated copy-on-write undo checkpoint cache in MiB (`0` forces journal replay; default `48`). |
| `JOLTCAD_TIMINGS=off` | Disables local rolling `JoltCAD/timings.jsonl` persistence (or set a custom `.jsonl` path). |
| `JOLTCAD_NO_UPDATE=1` | Disables background update checks for fully offline desktop sessions. |
| `JOLTCAD_NO_DESKTOP=1` | Skips per-user Linux desktop launcher registration. |
| `JOLTCAD_PYTHON` | Absolute path to a Python 3.11+ interpreter (e.g. a venv with CadQuery/Pillow) used by the 4 CLI workers. |
| `JOLTCAD_BIN` | Overrides the JoltCAD executable path used inside the Python workers. |
| `RAYON_NUM_THREADS` | Bounds the native parallel worker thread pool for mesh, texture, validation and ray jobs. |

---

### Complete MCP protocol, envelope and preview-mode reference

Launch `joltcad mcp [SCENE.forge]` over local stdio. Protocol: newline-delimited UTF-8 JSON-RPC 2.0 (≤1 MiB/frame, up to 16 queued serial requests). Negotiates MCP `2025-11-25` (also accepts `2024-11-05`, `2025-03-26`, `2025-06-18`). Supports `initialize`, `notifications/initialized`, `notifications/cancelled`, `ping`, `tools/list`, `tools/call` (one tool: `joltcad`) and `_meta.progressToken` phase updates.

#### Project handshake and task lifecycle

1. **Start blank or inspect existing:** Send `{"code":"start BATCH"}` for a guaranteed-blank build (auto-appends `require`), or `{"code":"workspace"}` first to inspect `project` (`blank`, `ask`, `confirmed`), `routing` (`active` or `pinned`) and `rev`.
2. **Existing-project guard (`project=ask`):** Ask the user whether to continue the named file or start fresh. Only after their reply send `{"code":"project continue","rev":"HEX"}` or `{"code":"project new"}` alone.
3. **Stage, inspect & commit:** Prefix risky edits with `trial ...` (returns `accept TOKEN` on unchanged `rev`), inspect `changes @TOKEN` or previews, then send `{"code":"accept TOKEN","rev":"HEX","op_id":"..."}` to commit atomically.
4. **Close task once at end:** After all edits, previews and final checks for the entire user request, end the last batch with `;done` or send `{"code":"done"}` (or `{"code":"cancel"}` if abandoning). Never send between intermediate steps.

#### All 8 MCP tool arguments

| Argument | Type | Effect & constraints |
|---|---|---|
| `code` | `string` (required, ≤65,536 B) | Semicolon/newline-separated batch, optionally followed by file outputs and `done` as [further steps](#discover-commands-recover-edits-and-measure-latency), or one standalone session operation. Empty string returns `stats`. |
| `rev` | `string` (16 lowercase hex) | Optimistic concurrency precondition checked against on-disk bytes before execution (required for `undo`, `redo`, `clear`, `replace`, `project continue`). |
| `replace` | `boolean` (default `false`) | Recompiles `code` from an empty scene, discarding prior history on success (requires `rev` and ≥1 edit). |
| `op_id` | `string` (1–64 safe ASCII) | Idempotent operation ID. Same `(op_id, request)` replays recorded outcome without duplicating writes; retryable pre-commit errors (`document busy`, `cancelled`, `deadline exceeded`, `active project changed`) allow clean retry. Recover after disconnect via `receipt OP_ID`. |
| `deadline_ms` | `integer` (`1..3600000`) | Cooperative wall-clock timeout from frame arrival (including queue time). |
| `metrics` | `boolean` (default `false`) | Appends `structuredContent.timings` (`elapsed_us`, `phases_us`, `cache`, `preview_hit`) with zero PII/content leakage. |
| `client_ms` | `object` | Optional client-measured durations (`generation`, `transport`, `queue`, `return`, `user_to_send`, `0..86400000` ms) logged alongside server phases. |
| `preview` | `string \| array \| object` | Appends one opaque PNG as a native MCP `image/png` block after staging and before commit (failed preview rolls back the batch). See all 18 modes below. |

On error, MCP returns `isError: true` plus `structuredContent.diagnostic` containing structured `category`, `repair` hint, failing command index, feature, item, corner/edge, `limit_m`, unit and tolerance.

#### All 18 MCP preview modes

| `preview` value | Resolution | What it renders & when to use it |
|---|---|---|
| `"quick"` | 320 × 256 | Fast interactive orbit at `[32°, 22°]` with fewer shadow samples. Best for early blockout & proportion checks. |
| `"photo"` | 1240 × 1120 | Front, back and two close-ups of the busiest places in one path traced picture. The normal way to judge a build. |
| `"near:PART[*][,PART..]"` | 620 × 560 for each part | Path traced close-ups of up to six parts, for a second look after a fix. |
| `"photo:CAMERA[:option=value...]"` | 960 × 720, or `size=` up to 2 MP | One path traced picture with automatic framing, light and the look of the document's style, for example `photo:auto:quality=draft:sky=day`. |
| `"icon:PART[*][,PART..][:option=value...]"` | 512 × 512, or 256 × 256 each for several | Parts alone on a plain background as a game icon. `icon:each` shows every group of names on one sheet. |
| `"changed"` | 640 × 512 | Before and after, cropped to the parts the batch touched. |
| `"marks"` | 640 × 440, plus close-ups | The scene with numbered mistakes and a close-up of each. |
| `"ref:PICTURE.png[:AZ,EL]"` | 960 × 480 | The model beside a reference from the same side, with measured differences. |
| `"clip:NAME[,NAME..][:AZ,EL]"` | 1560 wide, tiles shaped like the body | Eight moments of one clip, or six of each of up to six clips, in the same frame and with their times. From the side unless you give a direction. |
| `"final"` | 1860 × 1120 | Front, back, side and three close-ups, path traced, and the open mistakes as text. |
| `"model"` | 640 × 512 | 4-panel orthographic model sheet: top row = front & right silhouettes (no shadows/FX); bottom row = solid three-quarter & saved-lighting three-quarter. |
| `"material"` | 640 × 512 | 4-panel PBR review sheet: Studio daylight, Studio dusk, roughness map and metalness map. |
| `"view"` | 640 × 512 | Renders from the scene's saved `viewpoint` (eye-level interior/player perspective). |
| `"draft:CAMERA"` or `"draft:CAMERA:SECONDS"` | Saved camera (≤1M px) | Low-cost shaded pose check (omits shadows/FX/optics; auto-selects verified GPU above 65,536 px). |
| `"review:CAMERA"` or `"review:CAMERA:reference.png"` | Strip | Side-by-side comparison strip contrasting staged/trial geometry against accepted scene or a local reference PNG. |
| `"inspect:LOCK:PASS"` or `"inspect:LOCK:PASS:FRAME"` | Lock size/crop | Renders any single `examine` pass (e.g. `trace`, `highlights`, `curvature`, `thickness`, `stretch`, `markup.MARK`) for locked view `LOCK`. |
| `[az, el]` or `[az, el, seconds]` | 640 × 512 | Orbit view at azimuth `az°` (`0` = front −Y, `90` = +X), elevation `el°` (`90` = top +Z), at optional animation/FX time `seconds`. |
| `[az, el, start, end]` | 640 × 512 | 2×2 timed contact sheet sampling 4 equally spaced instants from `start` through `end` (`0 ≤ start < end`), left-to-right, top-to-bottom. |
| `{"eye":[x,y,z],"target":[x,y,z],"fov":55}` | 960 × 768 | Path traced from a one-off perspective camera, without saving a camera to the `.forge` journal. |

---

### Complete optional CLI workers and Studio bridges reference

The four optional Python 3.11+ CLI workers stay outside the core Rust binary (keeping the core engine self-contained and lightweight) and never connect to the focused viewport or MCP server. Each refuses overwriting existing outputs.

#### 1. `joltcad designflow` (`scripts/designflow.py`) · [Designflow guide](#designflow--parametric-recipes-and-protected-revisions)

Parametric JSON recipes, dimensional formulas, dependency graphs, approval baselines, branches/merges, intent-based feature selection, and bounded automated repair sweeps. Requires standard-library Python 3.11+ only.

- **Subcommands (9):** `schema` (print JSON vocabulary), `selftest`, `example` (`guard` or `library`), `seal` (pin versioned library hashes), `init` (create `.jdesign`), `run` (single JSON request or `batch`), `serve` (hot persistent stdin loop up to 1,024 requests with warm caches), `export` (`.jolt`, `.forge`, `.glb`, `.json`, reference `.png`), `preview` (contact sheet, `--mask`, `--compare` diff, full-res crop).
- **Why vs Blender:** Gives AI a typed parameter/formula dependency graph with protected baselines (`only` edit scoping, word-scored `resolve` + mask-verified `apply`, bounded `propose` sweeps with `auto_repair`, and git-like `branch`/`checkpoint`/`merge`/`restore`) instead of hand-editing brittle Python generator scripts.

#### 2. `joltcad precision` (`scripts/precision.py`) · [Precision CAD guide](#optional-precision-cad)

Exact double-precision boundary-representation (B-rep) CAD solids via optional CadQuery/OpenCASCADE (`OCP`), SciPy 2D constraint-solved sketches, engineering drawings, STEP assemblies, and 3D-printable 3MF derivatives (`Trimesh`/`Manifold`/`lib3mf`).

- **Subcommands (6):** `example` (write two-eye link JSON without CAD deps), `solve` (solve 2D sketch constraints with Jacobian rank, DOF & minimal conflict isolation), `inspect` (measure exact B-rep area, volume, centroid, mass, face IDs on JSON or STEP), `build` (export `model.step`, A3 third-angle `drawing.svg`, `bom.csv`, `model.glb`, `model.jolt`, `print.3mf`, `report.json` with `--set`, `--suppress`, `--only`), `print` (prepare manifold/thickness/overhang-checked 3MF print derivative from GLB/STL), `selftest`.
- **Why vs Blender:** Blender is purely polygonal and cannot author exact analytic/rational NURBS B-reps, solve dimensioned 2D geometric constraint equations with DOF/conflict diagnosis, or output native STEP assemblies and dimensioned engineering drawings.

#### 3. `joltcad interchange` (`scripts/interchange.py`) · [Interchange guide](#portable-interchange)

Offline multi-format import with explicit loss receipts, independent 3-tool validation (pinned Khronos `gltf-validator` + `@gltf-transform/core` + Blender round-trip), bidirectional Blender `.blend` parameter bridge/3-way merge + Alembic `.abc` cache, immutable content-addressed project ZIPs (full & delta), target-specific game bundles, and streamable multi-section assemblies beyond 4 MiB.

- **Subcommands (15):** `inspect` (plan glTF/GLB/OBJ/STL/PLY import with loss/blocker list & `accept` SHA-256), `import` (`--cages`, `--finishes`, `--exact-weights`, `--shell-mm`, `--snapshot-only`), `validate` (Khronos + glTF Transform + Blender round-trip + `--against`/`--ranges`/`--optimized` silhouette IoU/RMSE check), `bridge` (generate `.blend` with editable `jolt_*` custom properties + optional `--alembic`), `merge` (3-way merge `.blend` edits back into native `.jolt`/`.forge`/`.glb` preserving comments/clips and emitting conflict snapshots), `assets` (transitive dependency & license audit), `pack` / `unpack` (full or `--base` delta offline ZIP with `--thumbnail`, `--bake-maps`, `--rebuild`), `game` / `game-check` (detached delivery bundles with per-target budgets, pivots, colliders & markers for Roblox/Unity/Unreal/Godot/WebGL), `index` / `load` / `edit` (streamable content-addressed multi-section assemblies), `example`, `selftest`.
- **Why vs Blender:** Replaces error-prone manual import/export checklists with SHA-256-verified loss reports, automated 3-tool validation, conflict-safe Blender round-tripping, and offline content-addressed archival.

#### 4. `joltcad evaluation` (`benchmarks/comparison/evaluation.py`) · [Evaluation guide](#offline-comparison-and-blind-review)

Preregistered offline JoltCAD-vs-Blender comparison, performance/footprint regression gating, and counterbalanced blind human visual review across 12 matched fixtures (3 development + 9 held-out). Standard-library Python 3.11+.

- **Subcommands (9):** `plan`, `run` (cold & warm resident trials across `model`/`native`/`shared`/`helper` routes), `summarize`, `gate` (5% binary / 10% counter regression gates on engine runs or `joltcad.clocks.v1` traces), `clocks` (4 separated clocks: `prompt_to_preview`, `edit_to_accepted`, `generator_to_model`, `generator_to_image`), `phases` (offline `timings.jsonl` analyzer), `blind` (offline randomized HTML/CSV review packets), `score` (10,000-resample bootstrap scoring), `self-test`.

#### 5. Roblox Studio direct agent (`scripts/studio_agent.py`) & offline plugin (`JoltCAD.lua`)

- **`scripts/studio_agent.py`** ([Studio direct preview guide](#send-a-preview-directly-to-studio)): Connects a local shell agent to the official Roblox Studio MCP server (`list_roblox_studios`, `get_studio_state`, `execute_luau`, `screen_capture`). Supports detached Edit-mode verification (`--bundle`, reports `parts`/`triangles`/`materials.pbr`/`inserted: false`), explicit temporary insertion (`--insert`), interactive 5–600 s live orbit inside `scripts/JoltCADStage.rbxlx` (`--live`), and real Roblox engine screenshot capture (`--native FRAME.png --view AZ EL SECONDS`) paired with `joltcad proof SCENE.forge FRAME.png --check`. Never uploads or publishes.
- **`JoltCAD.lua`** ([Roblox Studio plugin guide](#joltcad-for-roblox-studio) · [Editable effects guide](#editable-effects-in-roblox-studio)): Offline Studio plugin assembled from `StudioMotion.luau`, `StudioEffects.luau`, `StudioPreview.luau` and `StudioPlugin.luau` (shipped in every release archive and Studio delivery folder). Provides **Preview** (local `EditableMesh` + `EditableImage` + `SurfaceAppearance` + live Edit-mode FX without any Roblox upload), **Apply FX** (attaches permanent `SurfaceGui`/`Beam`/`ParticleEmitter`/`PointLight` and client motion player to an imported native Model), and **Include lighting** (one-shot opt-in Realistic Studio lighting sync). Includes **`WeldStatic.luau`** for one-undo physical welding of static multi-piece imports.

## Geometry reference

Each command builds **one closed triangle mesh in local coordinates**. Use meters in a right-handed frame with +Z up. The object origin stays at local `0,0,0`. Box, cylinder, cone, sphere and torus are centered there. Extrude keeps the supplied XY positions, lathe keeps the supplied heights, and loft and tube keep all supplied coordinates. This matters for rotation and scale.

Append `@x,y,z` for world position, `^rx,ry,rz` for XYZ rotation in degrees or `:material` for an existing material. Omit them for the origin, zero rotation and `default`. Supply each once at most, in any order, after all shape arguments. Use a new object ID. To replace only the local mesh, use `reshape id shape args...` without suffixes. This rebuilds normals and UVs too.

### Signatures

Brackets mark trailing optional positional arguments. The value after `=` is the default. Type only the value. Each comma-separated point or colon-separated section must be one token. The final ellipsis means that more points or sections can follow.

```text
box      id x y z [bevel=0 [segments=3]]
cylinder id radius depth [sides=32]
cone     id bottom_radius top_radius depth [sides=32]
sphere   id radius [sides=32 [rings=16]]
torus    id major_radius minor_radius [sides=48 [tube_sides=12]]
extrude  id depth [smooth] x,y x,y x,y ...
lathe    id sides [smooth] radius,z radius,z ...
tube     id radius sides [smooth] x,y,z x,y,z ...   (last point = first point closes a ring)
taper    id z,width,depth[,x,y] z,width,depth[,x,y] ...
loft     id [smooth] z:x,y:x,y:x,y z:x,y:x,y:x,y ...
limb     id sides x,y,z,r[,high] x,y,z,r[,high] ...
sheet    id thickness row row ...   (row = x,y,z/x,y,z/...)
```

Lengths are positive unless a zero is explicitly allowed. Coordinates can be negative. Inputs are finite 32-bit floats with absolute value at most 1,000,000. Counts are integers. Every `sides` value is 3–512. Model near the origin with dimensions large enough to survive rounding. The builder rejects collapsed triangles, triangles facing against their average normal, and collapsed or flipped UV triangles.

### Bevel an existing solid

Use `bevel id radius [segments=3]` before painting. The radius is in local meters. One segment gives a flat chamfer and 2–16 segments round the edges. For example, `cylinder cap .3 .18 32;bevel cap .025 4;require` softens the rim and the vertical edges. On a link family, edit the source. The operation preserves transforms and materials, rebuilds normals and planar UVs, and updates linked copies. Run `unwrap` for a unique atlas.

The tool offsets face planes on closed convex meshes with three planes meeting at each corner. It accepts up to 4,096 input triangles and 258 planes. Concave shapes, oversized radii, collapsed patches, pinned weights and active regions can prevent a bevel. For a new rectangular part, the built-in box radius is cheaper and has a dedicated UV layout. For subdivision surfaces, use `catmull` or `subdivide` instead.

### Working examples

These lines can be submitted together on an empty scene. Their nominal triangle counts total **2,860**.

```text
box panel 2 1 .2 .04 3 @-4,-3,0
cylinder post .35 2 24 @0,-3,0
cone shade .8 .35 1 32 @4,-3,0
sphere globe 1 @-4,0,0
torus ring .9 .15 @0,0,0
extrude angle .4 0,0 2,0 2,.4 .4,.4 .4,2 0,2 @3,-1,0
lathe vase 32 .5,0 .8,.7 .3,1.4 .35,1.5 @-4,3,0
tube rail .06 12 0,0,0 0,0,1 1,0,1 1,0,0 @0,3,0
loft taper 0:-1,-1:1,-1:1,1:-1,1 2:-.5,-.5:.5,-.5:.5,.5:-.5,.5 @4,3,0
check
```

### Smooth limbs and sheets

`limb` runs one smooth body through every point and swells or narrows to every radius. Two numbers per point give half the width across the path and half the height. Ends are round, and radius 0 at an end makes a tip. Straight even stretches get no extra rows, bends get as many as the sides need. A bend that is tighter than its own thickness is narrowed there.

`sheet` is a curved solid skin through rows of points. All rows have the same number of points. A point given twice in a row is a hard corner. A row whose points are all the same makes a fan, such as a wing that opens from its wrist.

```text
limb horn 10 0,0,0,.05 0,.06,.18,.035 0,.02,.34,0 :bone
limb thigh 16 .1,0,.9,.1,.16 .16,-.04,.6,.08,.12 .16,.06,.3,.05
mirror thigh x
sheet awning .02 -1,0,2.2/0,0,2.3/1,0,2.2 -1,-.6,2/0,-.6,2.1/1,-.6,2 -1,-1.1,1.7/0,-1.1,1.8/1,-1.1,1.7
```

For a creature draw every part as a limb, add the other side with `mirror S x`, then melt all of it into one skin with `remesh b.* 12000 name=body blend=.05`. The result is ready for `etch`, `coat` and `autorig`.

### Curves through a few points

Write `smooth` before the points of `loft`, `extrude`, `lathe` or `tube`, and one curve runs through all of them. A point given twice stays a corner. The curve gets as many steps as it needs, and the surface is shaded smooth up to 40 degrees.

```text
lathe vase 32 smooth 0,0 .3,0 .3,0 .5,.4 .2,.9 .3,1.1 @-2,0,0
extrude window .02 smooth -.6,0 .6,0 .7,.2 .5,.5 -.4,.52 -.62,.25 ^90,0,0
tube rim .02 10 smooth .5,-1,.5 0,-1,.9 -.5,-1,.5 0,-1,.1 .5,-1,.5
loft hood smooth 0:.7,0:.7,0:.68,.5:.4,.75:0,.8:-.4,.75:-.68,.5:-.7,0:-.7,0 1:.65,0:.65,0:.62,.45:.38,.7:0,.76:-.38,.7:-.62,.45:-.65,0:-.65,0 1.5:.45,0:.45,0:.42,.35:.25,.5:0,.55:-.25,.5:-.42,.35:-.45,0:-.45,0 @2,0,0 ^90,0,0
```

A smooth `loft` curves around its rings and from one ring to the next. Eight points per ring and four or five rings make the cabin of a car, a hull, a helmet or the head of a robot. `boolean` cuts windows into it. A smooth `lathe` that starts or ends on the axis meets it level, as a dome does. Give that point twice for a sharp tip. A circle needs eight points.

### How the shapes work

| Command | Shape, constraints and shading | Triangles |
|---|---|---|
| `box` | Full X, Y, Z dimensions. Bevel is a radius in `[0, min(x,y,z)/2)`. Zero keeps sharp edges. With a bevel, 1 segment produces flat chamfers, 2–32 produce rounded edges and spherical corner patches. Bounds are preserved. | 12 sharp, otherwise `12 + 24s + 8s²` for s segments |
| `cylinder` | Z axis, full depth, smooth wall with flat end caps. | `4n − 4` |
| `cone` | Radius at −depth/2 followed by radius at +depth/2. Either can be zero for a tip. Both positive give a frustum. Smooth wall, flat cap at each nonzero end. | `2n − 2` with a tip, otherwise `4n − 4` |
| `sphere` | UV sphere with n longitude intervals and 2–256 latitude intervals from south pole to north pole. Smooth radial normals. | `2n(rings − 1)` |
| `torus` | Centerline radius R in XY and circular tube radius r. Require R > r > 0. Outer radius R + r, inner radius R − r. Tube sides 3–256. Smooth radial tube normals. | `2n × tube_sides` |
| `extrude` | A single simple XY polygon, 3–512 points, either winding. Extends from −depth/2 to +depth/2. Concave outlines work. Omit the repeated closing point. Corners on a straight side are dropped. Holes, touching edges, crossings and points that double back are invalid. Hard side edges and flat caps. | `4p − 4` |
| `lathe` | Revolve 2–512 radius and height pairs around Z. List them along the surface from the bottom up. Flat steps and undercuts are allowed. For a hollow part go up the outside and down the inside, ending on the axis for a cup (`lathe cup 32 0,0 .4,0 .5,1 .45,1 .35,.05 0,.05`) or beside the start for an open ring. A zero radius is allowed only at an endpoint, with at least one positive radius in the profile. The outline may not cross itself. Ends close automatically. Smooth around each band, sharp at profile breaks. | `2n(p − 1) − nt + (2 − t)(n − 2)` for t tips |
| `tube` | Sweep a circular section along 2–512 open polyline points. Flat caps, smooth sides. Each section lies normal to the bisector of adjacent unit tangents. The first and last sections follow their end segments. The first and last points must differ. The frame rotates minimally between successive tangents. | `2np − 4` |
| `taper` | Connect 2–128 rectangular rings in strictly ascending Z. Supply positive full widths and depths and optionally each ring’s XY center (defaults to 0,0). Example `taper mast 0,.8,.8 2,.4,.4,.1,0 3,.35,.35`. Uses the same capped geometry, UVs and validation as a four-corner loft. | `8 × (rings − 1) + 4` |
| `loft` | Connect 2–128 simple XY sections in ascending Z. Each section has the same 3–128 vertices in matching order and winding. Corners may be straight and may bend the other way in the next section if no side passes through another. Uses planar triangles with flat normals and closes both ends. | `2 × sections × vertices_per_section − 4` |
| `limb` | Smooth curve through 2–257 points with a radius, or half width and half height, at each. The width lies level and across the path. Round caps reach past an end by its radius, radius 0 makes a tip. Rows are added only where the curve needs them. Too tight a bend is narrowed. | Depends on the curve, `2 × sides` per row |
| `sheet` | Smooth surface through 2–256 rows of points with a thickness centered on it. Smooth front and back, flat rim. Creases sharper than smooth shading can show become hard edges. | Depends on the curve, 12 when flat |

Here n is `sides` and p counts supplied points. Both `tube` and `lathe` require `n × p ≤ 65,536`. Revolved profiles start at +X and advance toward +Y. Choose multiples of four around full circles and even latitude counts to sample the principal extrema exactly.

#### Troubleshooting

- **Loft twists too far.** Pair matching corners first. Each corresponding edge pair must turn less than 90°. After conversion to counterclockwise winding, matching corners must both turn inward or both turn outward. The cross product with the next edge in the opposite ring must retain that turn. Concave sections also check for contact between nonadjacent side strips. Add a matching intermediate section or change the starting vertex.
- **Folded tube.** Keep successive points distinct, avoid reversals and choose a radius smaller than the bend clearance. A valid local triangle check does not guarantee global clearance between distant parts of a path. Inspect tight bends visually.
- **Unexpected cap or wall.** Lathe and tube generate solid volumes. For a hollow profile, model a separate cutter and use `boolean target difference cutter`. For an exact circular loop use `torus`.
- **Visible facets.** Shading changes normals. Increase the relevant side, ring or segment count to improve the silhouette. For a circular section of radius R, the maximum chord deviation at n sides is `R × (1 − cos(π/n))`.

### Named edge loops

Use a named loop to revise a cap, cuff or reveal without rebuilding the rest of the object. This example makes a tapered L-shaped part. Submit each numbered step as one request.

1. `loft wall 0:0,0:3,0:3,1:1,1:1,3:0,3 1:0,0:2,0:2,.8:.8,.8:.8,2:0,2;loops wall z max`
2. `region rim wall z max;region_info rim`
3. `trial region_info rim;offset rim 0 0 .002;region_info rim;require`
4. With the same revision, send `offset rim 0 0 .002;require`. The rim rises from 1 to 1.002 m. Send `undo` with the new revision to restore it.

`loops id axis level` finds closed loops of **existing** edges in a local X, Y or Z plane. Use lowercase `x`, `y` or `z` and `min`, `max` or a coordinate in meters. A triangle with exactly two vertices in the plane contributes its edge. This skips cap diagonals. The plane tolerance is 0.000001 m. Each result lists unique points, stored vertices including seam copies, incident triangle count, bounds and one seed. Extrude and loft report crossing segment numbers starting at one.

`region name id axis level [seedX,seedY,seedZ]` saves exactly one loop on an independent object or link source. If a hollow part has two rims, copy the desired seed triple from `loops` without the `seed=` prefix. It must match a point within 0.000001 m. Ambiguous, missing, open or branching selections fail. Use `region_info` to list names and `region_info name` for current local bounds. Combined region storage is limited to six million vertex references.

`offset name dx dy dz` translates the whole loop in local meters. Scale affects world distance. The operation moves every split copy together, preserves triangle indices and UVs, and updates affected normals within their existing smoothing groups. It rejects coincident destinations, collapsed faces and faces turned by 90° or more. Check distant surfaces visually for intersections. This operation translates an existing loop and cannot create a new cut.

A named region follows further offsets even when the loop leaves its original plane. Translation, rotation, scale, material and UV edits preserve selection. Mesh replacement, deletion, subdivision, decimation, shading rebuilds and unwrapping require releasing affected selections with `unregion name` first. Reselect on the new mesh. Releasing a region keeps previous edits and weight corrections. For a smooth skin, use `unpin name` first to release the correction as well.

### UV layout and topology

UV origin is the top-left of the image. U increases rightward, V downward. Normals point outward and exterior triangles wind counterclockwise. UV seams, hard edges and poles can give multiple vertices the same position. Weld by position for connectivity checks while preserving split attributes for rendering.

- Box uses a 3-column by 2-row atlas. Columns are X, Y and Z face pairs. Positive faces occupy the top row. The vertical walls run upright. Each edge and corner patch projects into an adjoining face cell. A narrow strip is reserved even for small bevels to keep UV triangles distinct.
- Sphere U follows longitude, V runs from the north pole to the south. Torus U runs around Z, V decreases through a complete tube turn starting at the outer equator.
- Extrude, lathe, tube and loft reserve V from 0 to 0.25 for caps, with the lower or starting end on the left. Side walls use V from 1 to 0.25. Extrude U follows perimeter from the first vertex, counterclockwise. Lathe and tube U follow section angle, with V proportional to profile or path distance. Loft U advances equally per edge and V follows height.
- These are deterministic starter charts with no padding for texture baking. Check seams and texel scale with a checker material. Use `uv` for tiling and offset. For authored textures that require a particular unwrap, inspect the exported model before relying on the mapping.

### Shaped parts and fitted lettering

Use the regular placement suffixes on each of these builders. All create closed meshes. Use `reshape` to replace geometry while keeping its placement and material.

| Command | Behavior |
|---|---|
| `mesh ID x,y,z,u,v ... / i,j,k ...` | Indexed mesh with top-left UVs, outward triangles and zero-based indices. Split seams by repeating a position with another UV. Requires closed, consistently wound edges and nonzero UV and geometric areas. Starts flat shaded. |
| `sweep ID rx ry twist sides x,y,z x,y,z ...` | Transport an elliptical section along an open polyline. The twist in degrees accumulates with distance. Use intermediate points around bends. |
| `leaf ID length width fold arc [steps]` | Thin closed blade along Z. Positive fold raises the central ridge. Arc is the displacement along local Y. Steps range from 2 to 127, default 16. |
| `deform ID bend⎮twist degrees` | Bend toward local X or twist about Z by up to ±360°. The lowest Z stays fixed. Subdivide first for smooth curvature. Repeated edits accumulate. |
| `text ID width height depth STOCK ROOM [curve=6]` | Centered XY lettering with extrusion along Z. `curve=2` keeps small letters light for games. Fit the bundled Inter outlines within both limits. Up to 64 characters. Spaces and underscores both give a space. Missing glyphs fail. For engraving, overlap a solid with this mesh and use `boolean solid difference ID`. |
| `kit NAME plaque⎮door⎮clock` | Front faces −Y. Use at, yaw, scale, palette and accent as for architecture. The clock accepts hour=1..12. |

Replace both lines on a copy of the workshop scene with `reshape sign.title text .49 .073 .004 STOCK;reshape sign.subtitle text .49 .073 .004 ROOM;require`. The screws, arch and lettering pivots remain fixed.

## Surface hardware and controls

Use `detail` once per kind and finish. It finds the mounting face, builds the parts and joins all copies by material. A row of forty steel bolts costs one object.

```text
mat paint 547582 .23 .36
box panel .48 .1 .34 .008 2 @0,0,.17 :paint
detail screws screw corners=panel inset=.021
detail meter gauge at=-.12,-.05,.23 value=.71 unit=PSI
detail input keypad at=.105,-.05,.195
detail trim knob at=-.16,-.05,.105/-.08,-.05,.105 n=3
detail power cable at=-.14,.05,.22/.14,.05,.22 on=panel sag=.07
detail cooling vent at=0,.05,.235 w=.098 on=panel
require
```

### Placement

```text
detail ID KIND at=x,y,z[/x,y,z/..] [w=m] [face=front|back|left|right|top|bottom|x,y,z] [turn=deg] [on=S] [free=1] [seed=1] [lod=low] [OPTIONS] [:main,metal,dark,accent]
detail ID KIND corners=S [face=front] [inset=m] ...
detail ID cable|hose|pipe|rope at=start/end[/via/..] [w=m] [on=S] ...
detail kinds
```

- Give approximate world points in meters. Each lands on the nearest triangle. `on=S` limits the search, useful after adding the first parts. A miss beyond two widths or 50 mm, whichever is larger, reports a suggested point. A wide base can extend down to meet a curved shell. Choose a locally flat mounting area when possible.
- Up follows world Z, or +Y on a horizontal panel. `face=` selects the facing side and sets the outward direction. As in `print`, front is −Y and left is +X. `turn=` spins the whole part about its outward axis. An option named `angle` belongs to the mechanism.
- A slash separates up to 512 positions. Give two points and `n=2..512` for an evenly spaced row including both ends. `corners=S` uses the four corners of the selection bounds in the face plane. The default inset is two widths. `corners=W,H at=x,y,z` places four around that point, W and H meters apart. Set `seed=` to vary fastener turns or `angle=` to fix them.
- For cable and hose, give both endpoints first, then up to 32 free world points in travel order. Use `at=-.2,0,0/.2,0,0/0,-.18,.05` to pass through a guide. Only the ends snap. Sag is the additional drop in meters. It defaults to 18% of the distance between fitting tips for cable and 14% for hose. Separate the mounts by at least 2.1 widths, or six widths for two 90° elbows. Supply guides around intervening objects. The line follows its end normals and has no general obstacle routing.
- `w` scales all dimensions together. Sizes below are in millimeters for reference. Enter meters, for example `w=.035`. Set `h` for an independent height where listed. `lod=low` simplifies profiles and omits secondary hardware. Flags take 0 or 1. `detail kinds` and `help detail` return the same compact list.

#### Machinery and runs

Use `free=1` with `at=` for exact coordinates, even in an empty scene. The default orientation is front. Omit `on=` and `corners=` in this mode. With no mount, main uses the default material unless you supply one. For a stand-alone engine, stack or mast, use `face=top` to stand it upright. Axles, propellers and barrels point along the face normal.

Piston, spring, strut, pipe, chain, rope, ladder and railing take two endpoints. Each snaps independently within a quarter width, up to 50 mm. Otherwise it stays in place. Use `on=S` to require a match or `free=1` to skip both searches. A piston spans pin centers, a spring or strut spans seat faces, and a ladder spans the midpoints between its rails. Use `face=` to aim the pins, strut web or ladder front. Railing points are the first and last post feet. The posts stay vertical. Spacing is approximate so each flight divides evenly.

For pipe and rope give both ends first, followed by guides in travel order. Pipe trims each corner to a tangent arc. The copper-like finish uses the accent slot. Leave 2.6 widths of straight pipe for the optional handwheel. Rope and chain hang toward −Z. Sag defaults to 13% of horizontal span. Explicit sag is split among spans and tapers to zero on vertical runs. Loops extend beyond the rope ends. Chain and track allow up to 512 links or shoes. Longer runs cost more triangles, especially chains and tracks.

Wheel and track use exact axle centers by default. `w` is the tire diameter on a wheel and the shoe width on a track. Give the track two to 34 coplanar centers in any order and the common wheel radius `r`. Set `face=` perpendicular to the wheel plane. The track wraps the outer centers and leaves interior rollers inside the loop.

```text
detail ram piston at=0,0,.12/.68,0,.41 w=.085
detail feed pipe at=0,.5,0/.82,.5,.5/0,.5,.5 valve=1 free=1
detail bogies wheel style=roller at=0,1,.3/1.4,1,.3 n=3 w=.6 h=.25
detail belt track at=0,1,.3/1.4,1,.3 w=.29 r=.3
```

### Parts

| Kind | Default mm | Options and defaults |
|---|---:|---|
| screw | 12 | `style=cross/slot/hex/dome`, `angle`, `recess=1`, `finish=metal/dark` |
| bolt | 13 | `style=hex/flange/socket`, `angle`, `nut=0`, `finish=metal/main` |
| rivet | 9.5 | `style=blind/solid/flush`, `paint=0` |
| washer-stack | 16 | `split=0`, `nut=0`, `angle`, `finish=metal/dark` |
| knob | 28 | `style=skirted/drum/chickenhead`, `angle=35`, `ribs=16/12/0`, `cap=metal/dark` |
| dial | 44 | `style=bevel/flat`, `angle=0`, `steps=10/12/24`, `arc=270/360`, `labels` |
| button | 30 | `style=flush/projecting/guarded/estop`, `shape=round/square`, `lit=0`, `pressed=0` |
| keypad | 72 × 86 | `h`, `rows=4` (2–6), `cols=3` (2–5), `lit=0`, `style=bezel/flush`, `labels` |
| switch | 12 | `state=up/mid/down`, `style=bat/flat/paddle`, `guard=0`, `boot=0` |
| lever | 32 × 140 | `h`, `angle=22` (−35 to 35), `style=ball/tbar/paddle`, `gate=slot/boot/bare` |
| handle | 120 | `style=round/flat/recessed`, `grip=1`, `flange=0`, `d` for projection |
| t-handle | 120 × 96 | `h`, `open=0`, `turn=0`, `lock=1`, `style=dish/surface` |
| latch | 28 × 110 | `h`, `open=0`, `style=wire/blade/rubber`, `padlock=0` |
| hinge | 60 × 75 | `h`, `knuckles=5/3/7`, `angle=0` (0–180), `style=butt/strap/weld` |
| lock | 22 | `style=pin/tubular/quarterturn`, `turn=0`, `escutcheon=0`, `finish=metal/dark` |
| vent | 150 × 150 | `h`, `slats=6` (3–12), `angle=42` (25–55), `dir=down/up`, `frame=flange/flush` |
| grille | 160 × 80 | `h`, `style=slots/holes/mesh`, `count=7` (3–20), `shape=rect/round`, `frame=bezel/flush` |
| fan | 120 | `blades=7/5/9`, `guard=wire/stamped/none`, `spin=0`, `shape=square/round` |
| gauge | 68 | `value=.62` (0–1), `unit=BAR/PSI/TEMP`, `mount=panel/bottom`, `lit=0`, `labels` |
| lamp | 146 | `lit=0`, `style=round/rect/beacon`, `hood=0`, `guard=0` |
| port | 20 | `pins=4/3/7`, `flange=square/round`, `cap=0`, `style=gx16/bnc/usb` |
| cable | 12 | `sag`, `boots=both/start/none/eye`, `style=smooth/ribbed/coiled`, `color=dark/accent` |
| hose | 20 | `sag`, `elbow=0/45/90`, `armor=0`, `style=rubber/braided` |
| clamp | 20 | `style=saddle/pclip/twin`, `liner=1`, `bolts=hex/screw`, `standoff=0` (up to half a width) |
| buckle | 33 | `style=siderelease/roller/cam`, `strap=1`, `open=0`, `finish=dark/metal` |
| foot | 50 × 44 | `h` (0.5–1.8 widths), `tilt=0`, `style=pad/bumper/boltdown`, `pad=dark/metal` |
| caster | 75 | `swivel=0`, `brake=0`, `style=swivel/fixed/twin`, `mount=plate/stem` |
| plug | 32 | `style=nema/eu/uk/iec`, `plugged=1`, `angle=straight/90`, `color=dark/accent` |
| panel | 400 × 288 | `h`, `style=raised/inset/armor`, `insert=none/louver/label` |
| hatch | 600 × 726 | `shape=rect/round`, `h` for rect, `handle=wheel/recessed`, `window=0`, `lit=0` |
| piston | 80 | pin centers at least 3.5 widths apart |
| spring | 90 | `coils=6` (3–12), `shock=0`, `cage=0` for three guide rods and collars |
| shoe | 180 | Plate center, `profile=square/round`, `face` points along the post |
| eyebolt | 60 | Washer center, `face` sets the shank direction |
| strut | 100 | `profile=round/square/I`, `holes` for square and I (on for I) |
| pipe | 60 | `style=steel/copper-like`, `valve=0` |
| chain | 32 | `sag`, at least 2.5 widths between ends |
| rope | 20 | `sag`, `style=rope/wire`, `loops=0`, `eyes=0` |
| ladder | 450 | `spacing` (0.62 widths) |
| railing | 50 | `h` (21 widths), `spacing` (23 widths) |
| wheel | 650 | `h` tire width, `style=car/truck/tractor/cart/scooter/wagon/roller` |
| track | 350 | `r` (0.92 widths) |
| gear | 180 | `teeth=18` (8–40) |
| exhaust | 120 × 516 | `h`, `style=slant/flap` |
| propeller | 600 | `blades=3/4/5`, `style=ship/air` |
| engine | 700 | `style=v/inline` |
| thruster | 450 | `lit=1` |
| antenna | 100 | `style=whip/dish/array` |
| cannon | 180 × 1008 | `h` |
| grab | 80 | `style=ring/eye/hook` |
| window | 1000 | `h`, `style=cottage/shop/arched/gothic/round`, `lit=0`, `shutters=0` |
| door | 1100 × 2200 | `h`, `style=plank/panel/arched/shop`, `window=0` (1 for shop), `lit=0` |
| shingles | 3000 × 2160 | `h`, `style=wood/slate/clay/thatch`, `rows=7` (2–20), `cols=12` (3–24), `ridge=0`, `edge=0` |
| stones | 900 | `h`, `style=quoin/arch/patch` |
| beam | 160 | two ends |
| chimney | 700 × 1610 | `h`, `style=brick/stone`, `pots=2` (1–3) |
| awning | 2400 | `d` for projection (1116) |
| sign | 850 | `style=board/shield/round` |
| lantern | 270 | `style=wall/hanging/standing`, `lit=0` |
| flowerbox | 900 | wall mount |
| column | 650 × 3510 | `h`, `style=doric/ionic/broken` (broken defaults to 2.45 widths high) |
| finial | 200 | `style=spire/ball/cross/crocket` |
| fence | 120 × 1020 | two ends, `h`, `style=picket/rail/iron` |
| stairs | 1200 | two landings, `style=stone/wood`, `steps` (2–48, automatic near 175 mm rise) |
| ornament | 240 | `style=rosette/scroll/crest/lionhead/border` (two ends for border) |
| barrel | 600 | top. Riveted hoops and a bung |
| crate | 650 | top. Braced faces with iron corner straps |
| sack | 420 | top. Gathered neck and knotted drawstring |
| basket | 400 | top |
| pot | 300 | top |
| jar | 180 | top |
| bottle | 92 | top |
| candle | 70 | top, `lit=1`. Melted rim and wax pool |
| fire | 750 | `style=hearth/campfire/torch/brazier/candle`, `n` (1–12), `logs` (0–6) |
| logs | 800 | `rows=2` (1–4) |
| bread | 390 | `style=braid/loaf/baguette/croissant/bun/pretzel`, `seeds` (on for braid, bun and pretzel) |
| crag | 4000 | `h`, `d`, `facets` (8–48), `snow=0` (0–1) |
| peak | 8000 | Same as crag, with a sharper summit |
| cliff | 4000 | Same as crag, with matching ends along X |
| icicles | 1200 | Edge midpoint, `h`, `count=15` (2–36) |
| waterfall | 2000 | Lip midpoint, `style=water/frozen`, `h` drop, `d` downstream distance |
| books | 290 | top, `style=stack/row`. Spines face −Y |
| produce | 420 | top, `style=bread/apples/vegetables` |
| bucket | 330 | top. Swing handle with a turned grip |
| cushion | 460 | top. Button tuft and piped edge |
| scroll | 350 | top |
| skull | 155 | top |
| bone | 300 | top |
| moss | 460 | `h` across the mat, defaults to 0.65 widths |
| porthole | 420 | `lit=0` |
| dome | 950 | `h` projection, defaults to 0.51 widths |
| lens | 72 | `h` projection |
| mirror | 300 | `h` projection |
| clutter | 1200 | `theme=garage/kitchen/study/lab/shop/tavern/kids/camp/office/medieval`, `way=shelf/hang/strew`, `fill=0.82` (0–1), `h` for hang, `d` for strew |
| drawer | 660 | top. `theme=study`, `h`, `d` |
| box | 480 | top. `theme=study`, `h`, `d` |
| shelf | 1100 | top. `theme=study`, `h`, `d` |
| cabinet | 980 | top. `theme=study`, `h`, `d` |
| carving | 300 | `style=acanthus/scroll/rosette/sunburst/lyre/knot/glyph/dentil/egg`, `h`, `pediment=0` |
| tassel | 40 | Top knot, `style=tassel/fringe`, `h` drop, `cap=0`. Give two ends for fringe |
| cresting | 300 | Rail ends, `style=fleur/spear/scroll/ring`. Width sets the target bay spacing |
| fleur | 110 | Foot of one fleur-de-lis |
| bracket | 280 | Inside corner, `style=scroll/plain/gothic`. Arms extend right and down |
| laces | 50 | Two ends along the tongue, from first eyelet pair to bow. Width spans the eyelets |
| tool | 320 | Center, width sets length. `style=tongs/hammer/chisel/file/pliers/wrench/shears/saw/brush/scissors` |
| spool | 40 | Base center. Turned wood with wound thread |
| bolt-of-cloth | 140 | Base center. Upright fabric roll with an exposed selvage |
| padding | 500 | Center of the upholstery, facing the viewer. `style=tufted/channels/quilted/plain`, `h`, `d` how far it bulges, `tufts` buttons or channels across, `piping=0`. Seats, sofas, diner booths, padded doors |
| sewing | 440 | Base center. Treadle machine head with handwheel and spool |
| strap | 46 | `style=strap/belt/cable`, `buckle=1`, `stitch=1` for leather |

### Hearth, cliffs and rigging

Stand a fire, woodpile or loaf on the contact point. For a single fire, `n` counts outer tongues. Two points and `n` still make a row. The flame and coals share an emissive gradient in accent. A lit candle uses the same gradient. A custom accent replaces it. Vary `seed` to change the curls, split ends and growth rings. The bread crust uses main and the seeds use accent.

Crags, cliffs and peaks stand at their base center. Give width `w`, depth `d` and height `h` in meters. Use `free=1` and space cliffs one width apart along X to make a wall. Vary `seed` for neighboring sections. With `:rock,snow` the first material makes the stones in three shades and the second one the snow. Snow collects on upward faces in accent. Place icicles and waterfalls at the **top**, spanning X and falling toward −Z. The foot spreads toward −Y. Use `turn` to change heading. Leave room above the lip for the roll of water and beyond the foot for spray. A frozen fall hangs in steps, with icicles under the shelves. Choose `season=winter` on nearby pines for snow on the boughs.

Fit a shoe two post widths across. For a wire between panels, use `rope style=wire eyes=1` or `cable boots=eye` to add a pair of eyebolts and ferrules automatically. Allow clearance for the eyes, which project about four line widths.

```text
detail ridge peak at=-2,1,0 w=4 d=3 h=5 snow=.62 seed=7 free=1
detail wall cliff at=1,1,0 w=4 d=2 h=3 snow=.8 free=1
detail ice waterfall style=frozen at=1,.5,3 w=1.3 h=3 d=1.2 free=1
detail fringe icicles at=1,.45,2.8 w=2.8 count=23 h=.5 free=1
require
```

### Creatures and gear

For a surface attachment, give a point on the skin and use `on=S` to keep later pieces on the same body. For exact placement use `free=1`. Upright pieces default to `face=top`. All others face the viewer in free mode. Override the direction with `face=` and spin around it with `turn=`. Each piece has its own colors. The four override slots are main, metal, dark and accent.

| Kind | Default mm | Origin and options |
|---|---:|---|
| eye | 25 | Globe center. `style=round/cat/goat/toon/robot/animal`, `lids=0` (1 closes), `look=0,0`, `mirror`. Main colors the lids, metal the whites, dark the pupil and accent the iris. |
| horn | 76 | Root ring, growing outward. `style=curved/ram/antler/unicorn/bull`, `mirror`. |
| claw | 16 | Root of one curved talon. |
| claws | 82 | Center of the fan at the roots. `count=3` (3–5). |
| hoof | 116 | Upright, sole below the fetlock. |
| paw | 92 | Upright, sole under the central pad. |
| foot | 100 | Upright, sole below the ankle. Choose `style=bare/bird` explicitly. Omitting the style keeps the 50 mm machine foot. |
| tooth | 11 | Root, pointing outward. |
| fangs | 68 | Midpoint between the roots. `upper=1` points down. |
| teeth | 72 | Front of the gum arc. `upper=1`, `count=8` (6–12). |
| beak | 64 | Jaw hinge. `style=hook/duck/songbird`, `open=0` (0–75 degrees). |
| nose | 44 | Center against the muzzle. `style=dog/cat/human`. |
| ear | 48 | Base of the inner cup. `style=pointed/round/human/long`, `mirror`. |
| hand | 100 | Wrist, or shaft center for grip. `style=human/cartoon/robot/claw`, `pose=open/fist/grip/point`, `side=left/right`. |
| fin | 240 | Base, growing outward. `style=dorsal/fluke`. |
| wing | 780 | Shoulder, extending to local +X. `style=feather/bat`, `folded=0` (0–1), `mirror`. |
| helmet | 245 | Upright, center of the brow rim. `style=knight/viking/roman/space`. |
| crown | 220 | Upright, center of the lower rim. |
| hat | 430 | Upright, brim center. `style=wizard/straw/top/cowboy/cap`. |
| boot | 120 | Upright, sole below the ankle. `style=leather/armor/sneaker`. |
| gauntlet | 100 | Wrist or shaft center, same poses and sides as hand. |
| belt | 388 | Upright, waist center. Prong buckle faces −Y. `pouch=0`. |
| pouch | 146 | Center of the back panel. Belt loops, piped flap and buckle. |
| backpack | 380 | Center of the panel against the wearer. Use `face=back` on a forward-facing character. |
| sword | 200 | Upright, grip center. `style=long/short/katana/sabre`. |
| axe | 200 | Upright, grip center. Edge toward local +X. |
| hammer | 200 | Upright, grip center. Striking faces along local X. |
| spear | 200 | Upright, grip center between butt and point. |
| staff | 200 | Upright, grip center. `style=gem/gnarled`. |
| bow | 200 | Upright, grip center. String toward local +X. |
| shield | 590 | Rear grip center. `style=round/kite/heater`. |
| quiver | 150 | Upright, bottom center. |
| potion | 87 | Upright, bottle base. |
| scarf | 246 | Upright, center of the lower wrap. |
| pauldron | 235 | Upright, shoulder below the dome. |
| gem | 28 | Setting center. `style=round/emerald/heart/crystal`. |
| key | 33 | Bow center with teeth below. |
| coin | 32 | Center of the reverse face. |

**Animal eyes.** Place the center of the opening on the skin with `on=head`. Omit `face` to follow the local normal. The folds use the host material unless you override main. Choose `pupil=round/slit/bar`. Metal colors the wet inner corner.

**Pairs.** Start on the positive X side for outward ears, horns or wings. With two positions reflected across X = 0, those parts and eyes automatically mirror the second copy, including gaze and lid shape. Supply `mirror=0` for parallel gaze or `mirror=1` to flip a single piece or every second copy in any row. Each look component ranges from −1 to 1, positive right and up.

**Grips.** Give a hand in grip pose and a weapon the same point. The upright shaft passes through the fist along world Z. For sword, axe, hammer, spear, staff and bow, set the weapon width to twice the hand width. The grip clears a cylinder 0.3 hand widths in diameter. For shield use 5.9 times the hand width. The default sizes match.

```text
mat jade 459273
sphere face .27 @0,0,1.6 :jade
detail gaze eye at=.105,-.25,1.61/-.105,-.25,1.61 n=2 on=face face=front w=.09 lids=.32 look=-.25,.1 :jade
detail antlers horn style=antler at=.13,0,1.84/-.13,0,1.84 on=face w=.052
detail fist hand pose=grip side=right at=.42,-.19,1 free=1
detail blade sword at=.42,-.19,1 free=1
require
```

### Sewing and ironwork

A tassel hangs below its top knot. For a fringe or iron rail give the two ends along the edge. For a railing on a level surface use `face=top`. The single fleur and the bracket face out from a wall. Use `turn` to swing a bracket around its corner.

Give laces the bottom and top center of the opening. Metal colors the eyelets and accent colors the cord. On tassels main, dark and accent color the threads and metal colors the collar and cap. Rows of spools and fabric bolts alternate main, accent and dark with metal for the wood or cardboard. Use the same color in all three textile slots for a matching set.

```text
detail hem tassel style=fringe at=-.2,0,1/.2,0,1 w=.045 h=.08 free
detail trim cresting at=-.45,0,1.2/.45,0,1.2 w=.3 free
detail tie laces at=0,0,.2/0,0,.36 w=.055 free
detail cotton spool at=-.18,0,0/.18,0,0 n=6 free
require
```

### Stocking a scene

Give clutter two shelf ends, or one center and a width. Order the ends from left to right as seen by the customer. On a wall, `way=hang` fills a rectangle of width `w` and height `h`. On a table, `way=strew` uses `w` and depth `d`. A sparse set starts with one item at zero fill. At full density allow 12,000 triangles, or 4,000 with `lod=low`. Change `seed` to vary gaps, scale and lean. The open drawer, box, shelf and cabinet include stock in the same themes. Their mount is the bottom center.

```text
box counter 2 .65 .8 @0,0,.4
detail wares clutter theme=shop at=-.88,0,.8/.88,0,.8 on=counter fill=1 seed=4
detail trim carving style=egg at=-.96,-.325,.66/.96,-.325,.66 w=.19 h=.12 on=counter
detail belt strap at=-.42,-.325,.09/-.19,-.325,.31/.32,-.325,.58 on=counter w=.046
require
```

Center one carving on a panel, use two ends for a repeating band with `w` as the target repeat size, or use `pediment=1` for paired scrolls and a finial. For one material throughout give the same name in all four slots. For a strap give points **in travel order** on the host, including waypoints around bends. Place other garments first. The strap samples outward across its width to cross them. The cable style uses ferrules in place of a buckle.

Moss follows the selected surface. Include adjoining stones in `on=` to grow over a joint. A patch near an edge curls down over the lip. Domes, mirrors and lenses face outward from their mount. Windows, portholes, shop doors, glazed hatches and lamps start dark. Add `lit=1` for a light behind the pane.

### Buildings and props

```text
mat oak A86338
box wall 6 .15 4 @0,.075,2
detail sash window style=arched at=-1.5,0,2 shutters=1 lit=1 on=wall :oak
detail entry door style=plank window=1 at=1,0,1.14 on=wall :oak
detail brace beam at=-2.9,0,.2/-2.5,0,3.8 on=wall :oak
detail inn sign at=2,0,3.3 on=wall :oak
print inn.main from=left at=2,-.614,2.847 size=.55,.24 <svg viewBox='0 0 110 48'><path d='M15 35L40 9L54 24L70 6L98 35Z' fill='#ffdd99'/></svg>
box floor 6 4 .1 @0,-2,-.05
detail cask barrel at=-1,-1,0 on=floor seed=35
detail jars jar at=0,-2,0/1,-2,0 n=4 on=floor
require
```

**Walls.** Center windows and doors on the opening. They cover a wall without cutting it. The sill or step projects beyond the frame. Window height defaults to 1.32 widths, 0.78 for shop, 1.95 for gothic and 1 for round. Center a stone arch on the spring line at the base of the arch. Place a quoin on the vertical corner with its long face extending to local +X and the return behind the wall. Use `face=` to select that wall.

**Roof.** Snap the middle of a shingle patch to a planar slope or specify its outward normal with `face=x,y,z`. Height runs uphill and the ridge follows the upper edge. Staggered courses overlap on a dark deck with closed edges. At the eaves the tiles project slightly past the rectangle. Low detail defaults to five rows and nine columns. With `ridge=1`, hollow caps overlap along the crest. Very dense layouts combine tiles into continuous courses to keep the patch below 3000 triangles.

**Wall fittings.** Put the awning at the rear rail, the flowerbox at its back and the sign at the bracket. A sign hangs perpendicular to the wall. On a front wall, print on `ID.main` from left or right, 0.722 widths out and 0.533 down from the bracket (0.608 down for shield or round). Keep artwork inside a centered 0.64 × 0.28 width area.

**Upright parts.** Chimneys, columns, finials, standing lanterns and all the props from barrel through bone default to `face=top`. A hanging lantern defaults to `face=bottom`. The point marks the contact surface. Use `turn=` for heading. On a slope override the facing direction to align the part with the local normal.

**Spans.** Give exactly two points with `at=start/end`. A beam or border follows the first mounting face between the two snaps. Fence ends mark the centers of the end posts at ground level. Here `w` sizes the posts. Stairs take the bottom and top landing edges in either order with `w` across the treads. Fences and stairs snap to top faces and stay upright. Both landings must exist and have different heights.

**Color and variation.** Frames, stonework, beams and reliefs take their main finish from the mount. Props, roof tiles, cloth, foliage and lamps have their own shared colors. Override finishes in the usual slot order. The metal slot can be a second wood, stone or cloth color. Lit glass uses an emissive backing. Lowpoly and cartoon use flat colors. A seed controls widths, chips, tilt or other details within a prototype. Rows repeat that prototype. Use separate calls with different seeds for distinct neighbors.

### Grain, near misses and heights

Kit parts start in flat colors, so a scene stays light and opens quickly. `coat * keep` gives them the grain of what they are made of (wood, stone, brick, slate or cloth) together with the wear and dirt of the whole model. Every board, tile and stone is cut from another place of the grain and has its own shade. Lowpoly and cartoon keep the flat colors.

A position that misses the surface by up to 30% of the size of the model moves to the nearest point, and the reply names the distance. A height the kind cannot have becomes the nearest one it can. Farther misses are errors that name the nearest point. Barrels, columns, beams and other things that stand by themselves need no surface close by.

### Legends and finishes

A keypad reads 1–9, CLR, 0, ENT. A fourth column adds A–D. Use `rows=2 cols=2 labels=UP,DN,GO,OFF` for a small control pad. Supply one short label per key in reading order. For a gauge supply 11 labels. A dial takes one per step plus the final value on a 270° arc. The SVG artwork is printed once before placement, so all copies share its resolution.

The command creates only the needed objects from `ID.main`, `ID.metal`, `ID.dark`, `ID.accent` and `ID.glass`. Move the set with `move ID.* 0 0 .01`. Paint, copy, link or mirror individual objects normally. The first mount supplies the main material or its average color for a picture. Other slots share bright steel, rubber, amber and clear glass. Give existing material names in order and leave gaps to keep defaults, for example `:enamel,,,red`. Lit parts and printed surfaces get their own finishes. Repainting a printed object replaces its legends too.

## Editable topology and live modifiers

An editable cage holds ordered polygon loops, shared vertices, marked edges and independent attributes on each face corner. Triangles are derived for display and delivery. Ordinary objects keep their existing storage and the convex `bevel` command remains available. Use local meters and angles in degrees.

### A live headlamp reveal

Submit these lines in order on a new document. The cutter stays addressable while hidden from rendered views, native GLB and Studio. Moving it re-evaluates the opening and the selected fillet.

```text
mat copper CC6622 .6 .2
mat face 14354A
box panel 6 5 1 :face
cylinder lamp 1.2 1 20 @0,0,.65
cut_preview panel reveal difference lamp slot=copper
cutlive panel reveal difference lamp slot=copper
fillet panel .08 4 edges=rim:reveal
move lamp .25 .3 0
fillet_edit panel segments=6
fillet_info panel
intersections panel
require
```

Use `slot_bake panel 1024 4` for a single Studio surface. Native GLB export retains the material slots.

### Construct, promote and inspect

```text
cage id [planes|quads|triangles]
polycage id solid|sheet x,y,z ... / i,j,k[,l][|hole...] ... [@x,y,z] [^rx,ry,rz] [:material]
cage_info id [faces|edges|vertices [offset]]
cage_face id fN [offset]
boundaries id [offset]
intersections id
cage_apply id
cage_release id [flatten]
```

`cage` promotes an existing mesh, including a `mesh` import. By default, `planes` merges compatible coplanar tessellation. UV breaks, split normals and interior vertices can prevent merging. `quads` pairs compatible neighboring triangles, preferring long diagonals. `triangles` keeps the original faces. Many editing commands promote an uncaged solid automatically. Edit the source of a linked family. Copies and mirrors keep the evaluated cut geometry and a snapshot of the remaining modifiers.

`polycage` creates a new object. Indices begin at zero. Each space-separated polygon has a counterclockwise outer loop seen from outside, followed by oppositely wound hole loops separated by `|`. Write `i:u:v` in place of each vertex index for explicit UVs on a polygon. If omitted, its UVs are projected in the face plane. One shared vertex may have different UVs on different faces. Avoid repeated vertices, unused points, folded faces and collapsed UV triangles. Solids must close with consistent outward winding.

Persistent IDs are `vN` for a vertex, `eA-B` for the unordered edge between two vertices and `fN` for a face. They can have gaps after deletion. Read IDs from `cage_info`. The face view includes the source face, owner, material and corner values. Pages contain at most 32 entries. Offsets count entries from zero. `intersections` checks the active display surface and returns up to 32 face pairs, with a final boolean indicating coplanar contact.

`cage_apply` freezes the active level, live cuts and modifiers into a new cage. This releases the cutters. `cage_release` keeps the current triangles and ends cage editing. Supply `flatten` to acknowledge discarding additional slots, colors, masks and custom weight channels. Give sheets thickness first. A change that would destroy a live modifier, seam selection, named region or pinned coordinate can fail. Resolve the affected IDs or freeze the relevant modifiers before retrying.

### Name a selection

```text
pick id name face|edge|vertex predicate [or|and|minus predicate ...] [invert]
picked id name [offset]
unpick id name
```

Use an explicit comma list of like IDs, a range such as `f0-11`, `all`, a named set such as `@guard`, or one predicate from the table. Operations run left to right. `invert` complements the set in the current cage. Stored sets retain IDs. Each use checks that every ID remains present. Reselect if a cut or a local operation removes those IDs. For moving features, pass a predicate such as `rim:reveal` directly to the fillet to resolve it again on every evaluation.

| Domain | Predicates | Meaning |
| --- | --- | --- |
| Any | `x:min`, `y:max`, `z:.4` | All points of the element lie on the stated local axis plane |
| Face | `material:gold`, `owner:reveal`, `source:f3` | Effective slot, generating feature or source ID |
| Face | `normal:+z`, `island:f0`, `incident:guard` | Axis-facing polygons, edge-connected component or faces touching named edges |
| Edge | `boundary:lid`, `rim:reveal`, `open` | Boundary of named faces, perimeter of a generating feature or open border |
| Edge | `loop:e0-1`, `ring:e0-1` | Continue through nonadjacent faces at each vertex, or cross opposite edges of quads |
| Edge | `angle:30[:90]`, `curvature:-100:-80` | Absolute or signed dihedral angle bands, inclusive, with an omitted maximum of 180 |
| Edge | `sharp`, `weighted` | Marked split or positive bevel weight |
| Vertex | `of:guard` | Points used by any named set |

An ambiguous continuation reports the vertex or face where the walk failed. For a guard, use `pick guard lid face z:max` followed by `pick guard rim edge boundary:lid and angle:30`. Inspect `picked guard rim` before `fillet guard .025 4 edges=@rim`.

### Local face, edge and vertex tools

```text
edit_preview id face|edge|vertex operation arguments...
face_edit id inset faces width [region|individual] [slot=material]
face_edit id extrude faces signedDistance [region|individual] [slot=material]
face_edit id recess faces width depth [region|individual] [slot=material]
face_edit id poke faces [distance=0]
face_edit id subdivide faces
face_edit id bridge fA,fB [twist=0] [slot=material]
face_edit id rip faces dx dy dz
edge_edit id split edges fraction
edge_edit id loopcut eA-B fraction
edge_edit id knife fN vA|eA-B:t vC|eC-D:t
edge_edit id bisect faces x|y|z coordinate
edge_edit id rotate eA-B
edge_edit id dissolve edges
edge_edit id fill edges [material]
vertex_edit id move vertices dx dy dz
vertex_edit id merge vertices distance
vertex_edit id slide vertices +x|-x|+y|-y|+z|-z fraction
vertex_edit id constrain vertices +x|-x|+y|-y|+z|-z coordinate
```

The preview executes the same local operation on a temporary scene. It reports triangle counts and the affected face and vertex IDs. Follow `edit_preview hood face recess @lid .5 .3 slot=dark` with `face_edit hood recess @lid .5 .3 slot=dark` to commit that operation. Both preserve the rest of the document on failure.

Inset, extrusion and recess keep the selected working face IDs and assign new IDs to the side bands. A region shares its boundary and averages incident normals. Use `individual` to treat the selected polygons separately. Positive recess depth travels inward after the inset. Poke fans a single outer loop to its average point. Local subdivision adds edge and face points without smoothing the rest of the cage. Bridge removes two faces with equal loop sizes and connects their rims. Twist is an integer offset in corners. Rip separates the selected faces with a nonzero translation and marks the object as a sheet.

Fractions are strictly between zero and one. Split is measured from the lower vertex ID. Loop cuts follow a quad ring from the seed, carrying the fraction across faces. Knife joins two points on a simple face. Each endpoint can be an existing corner or a position such as `e4-5:.25`. Cut edges are split on both incident faces with per-side interpolation. Bisect connects the two crossings of a plane through a selected face. Rotation flips a shared triangle diagonal. Dissolve merges compatible faces. Protected seams and creases prevent unsafe merges. Fill needs complete open loops. Vertex merge acts only on the requested points, with a maximum of 4,096 per operation. Slide and constrain choose the incident edge most aligned with the stated direction, excluding the selected neighbors. Ties report the candidate IDs. A constraint must be strictly inside the support edge.

### Fillets and live cuts

```text
fillet id size [segments=3] [edges=angle:30] [measure=radius|width] [profile=.5] [end=flat|arc] [inner=flat|arc] [outer=arc|flat] [harden=on|off] [slot=material]
fillet_edit id [segments=N] [radius=R|width=W] [other options...]
fillet id off
fillet_info id
bevel_weight id edges weight
cut_preview id feature union|difference|intersect cutter [slot=material] [map=source|planar]
cutlive id feature union|difference|intersect cutter [slot=material] [map=source|planar]
cutstack id feature up|down|remove
cutstack id apply
cuts id
```

The fillet follows selected nonflat edges on a closed cage. A radius gives the circular setback at the default profile. Width sets the face setback directly. Use 1–32 segments. One segment makes a chamfer. Profile spans .05–.95, with .5 circular. A positive edge weight scales the chosen size. Select `edges=weighted` to exclude unmarked edges. Choose end treatment for single-edge terminations and inner or outer treatment at junctions. Arc junctions use a common sphere where the incident supports admit one and a stitched fan elsewhere. Hardened normals blend across the strip while preserving adjacent faces. A supplied slot covers the band, otherwise it inherits the adjacent finishes.

`fillet_edit` changes only the specified options. Set `slot=-` to restore inheritance. `fillet_info` reports selected edges, concave edges, junction counts and the local collapse bound. Nonlocal collisions can occur earlier. A rejected size reports an offending edge and `limit_m` when known, or a smaller tested value if one succeeds. Rollback keeps the previous surface and stack intact.

Live cuts run in list order in target coordinates. Every feature name on a target must be unique. Target fragments trace their source polygon and interpolate corner values. Tool walls inherit their own finish and UVs unless `slot=` or `map=planar` overrides them. A tool can serve multiple targets. Its transform, mesh or finish change invalidates dependents. Cycles, open operands, ambiguous results and near-tangent fragments are rejected. Separate touching surfaces or offset the cutter beyond the reported tolerance. Use `cutstack id apply` before directly changing cut faces. After the final feature using a tool is removed or applied, that tool becomes visible again.

### Materials, normals and delivery

```text
slot id faces material|-
slot_bake id [size=1024 [padding=4]] | off
corner_attr id fN vN uv u v
corner_attr id fN vN color r g b
corner_attr id fN vN mask value
corner_attr id fN vN weights w0 w1 w2 w3
corner_attr id fN vN normal x y z
sharp id edges on|off
face_strength id faces strength
normals_weighted id areaExponent angleExponent [limitDegrees=180] | off
normal_transfer id source [maxDistance [faces]]
```

`slot` assigns an existing material. A dash restores inheritance from the object's base material. Native GLB groups runs as named material primitives under the original part node. Primitive extras include `joltSlot` and `joltFaceIds`. Per-corner colors are linear `COLOR_0` values. Masks and normalized four-component weights use `_JOLT_MASK` and `_JOLT_WEIGHTS`. These custom channels are separate from the rig's joint bindings. Use values in 0–1, with a positive weight sum. Rig weights on cut surfaces use exact coordinate matches and barycentric transfer for new points. The standard normal bake on the host also applies to its slots. Ordinary `unwrap` transfers the host texture set. Run it before adding textures to explicit slots. Authored material names remain available for selection after an unwrap or a normal bake.

For Studio, request `slot_bake` on a solid with multiple finishes or corner colors. It validates and stores an export recipe for an opaque PBR atlas. Every Studio preparation uses the current export surface, including its UVs, albedo, corner colors, roughness, metalness and reoriented tangent normals. It keeps the editable UVs and native GLB intact. Use sizes 64–2,048 pixels and padding 0–32 below half the size. Advanced optical finishes and subsurface effects require native delivery. Studio's sealed-part checks and split limits still apply.

Sharp edges split the smoothing fan. Weighted normals use exponents from 0 to 2, strengths from 0 to 10,000, and a dihedral cutoff from 0 to 180 degrees. Explicit corner normals stay independent. Normal transfer samples the source in world space with inverse-transpose normal transforms. A sample beyond the supplied maximum distance rejects the operation.

### Sheets, thickness and independent levels

```text
polycage wing sheet 0,0,0 6,0,0 6,6,0 0,6,0 2,2,0 2,4,0 4,4,0 4,2,0 / 0,1,2,3|4,5,6,7
boundaries wing
mat brass DD9911
membrane wing .1 outside rim=brass
require
```

An explicit sheet permits unbranched open boundaries. Its native GLB material is double-sided and the node carries `joltSheet`. The membrane adds an offset back surface and closes every outer and inner rim. Choose `inside`, `center` (default) or `outside`. Turn it off to recover the original sheet. Overlap and inversion checks apply to the generated surface.

```text
membrane id depth [inside|center|outside] [rim=material]
membrane id off
crease id edges weight
corner_crease id vertices weight
subsurf id preview sculpt export
cage_level id preview|sculpt
subsurf_info id
```

Creases and corner weights range from 0 to 1. Each Catmull–Clark level starts from the cage and its modifiers. Levels 0–5 are allowed within resource limits. `cage_level` switches the active display. Both native GLB and Studio use the export level. Rig pins address exact coordinates. For hand-painted pins, align the active and export levels or apply the final geometry before painting weights. Polygons with holes are decomposed only in the subdivision working copy. The evaluation order is live cuts, membrane, fillet, subdivision, normals and relative UV transforms.

### Repair with stable IDs

```text
repair_stage newID from source
repair_stage newID solid|sheet vertices / polygons
diagnose id [offset]
repair_preview draft operation arguments...
repair draft drop faces
repair draft loose vertices
repair draft weld vA vB
repair draft junction eA-B vN
repair draft orient fN
repair draft flip fN
repair draft fill eA-B
repair draft move vertices dx dy dz
repair_back draft
repair_apply draft [@x,y,z] [^rx,ry,rz] [:material]
repair_discard draft
```

A repair draft is quarantined outside the display and delivery graph. Use the same coordinates and loops as `polycage`, or clone a source control cage into a new draft. `diagnose` identifies duplicate and loose elements, junctions, winding, nonmanifold edges and vertex fans, inverted shells, slivers, unexpected holes, intersections and coplanar overlap. `repair_preview` reports added and removed issues. Use explicit IDs to remove a face, remove unused points, weld a coincident pair, split a support through a T-junction, orient one connected shell, reverse a face, fill a boundary by seed edge or move selected points. Moving points reprojects affected faces. `repair_back` toggles the most recent repair. Journal undo covers earlier transactions. Only a clean draft can become a new object through `repair_apply`.

Each cage supports at most 524,288 corners or vertices and each polygon at most 2,048 total corners. Imported display meshes are limited to 524,288 indices before merging. Each live boolean operand is limited to 20,000 triangles with up to 32 features per target. Selection storage allows 512 names and 524,288 memberships per cage. Shared control cages and selections are counted once against six million retained entries per document. Intersection and junction searches have bounded candidate counts. Split a dense assembly or lower the subdivision level if a bound is reached. Finish edits before a final unwrap and check the result with `require`.

## Editable paths, surfaces and ornament

A curve or a section is construction data. It creates no triangles by itself. A generator reads those sources and creates an ordinary scene object, including its UVs and optional face materials. Editing a source rebuilds its consumers on the staged scene. A failed fit, invalid cap, exceeded budget or failed `require` rolls back the batch. Saving a project records the commands, so reopening it restores the editable construction.

Use meters, full widths and heights, XYZ vectors separated by commas, and degrees. Indices start at zero. Use a fresh ID for each source, part, pattern and level. Supply positional arguments before `key=value` options. For new parts put `@x,y,z`, `^rx,ry,rz` and `:material` last. Each example below starts in a separate empty scene. Run each block as a batch. Use `help design` to browse the signatures and `help railform` for one of them.

### Curves and arc length

`curve3d id kind control ...` accepts up to 512 controls. A control is `x,y,z`. For `nurbs` it can include a positive fourth weight. Coordinates are authored in the frame where they will be used, normally world space. A mounted guide, an engraving stroke and a bend guide use their receiver's local frame.

| Kind | Construction |
| --- | --- |
| `line` | Polyline. `closed=on` supplies the return edge. |
| `bezier` | Cubic chain with 3n + 1 controls in anchor, handle, handle, anchor order. |
| `bspline`, `nurbs` | Clamped splines. `degree=3` by default, range 1–7. Optional `knots=u,...` needs control count + degree + 1 nondecreasing values with clamped endpoints. Interior multiplicity is at most the degree. Weights range from 0.0001 to 10,000. |
| `arc` | `curve3d id arc centerXYZ startXYZ axisXYZ angle=90` rotates the start radius about a perpendicular axis. A signed full turn closes the circle. The default angle is 360°. |

For a closed Bézier or spline supply matching endpoint positions and `closed=on`. `curvept id i x,y,z[,w]` preserves an omitted NURBS weight. With `smooth`, moving a Bézier anchor translates its handles and moving a handle reflects its opposite through the anchor. Edit a knot with `curveknot id i value`. `curvejoin dst start|end src start|end c0|g1|c1` moves the destination endpoint once. C0 matches position, G1 matches tangent direction and C1 also matches derivative magnitude in normalized parameter space. Use a free, editable destination endpoint.

`curveinfo id` reports controls, spans, closure and integrated length. Add `point i` or `span i` to inspect a control or nonempty source interval. Use `fraction s` for normalized travel, `distance m` for absolute travel or `parameter t` for a normalized curve parameter. Sample counts and camera settings leave these definitions unchanged.

```jolt
curve3d badge nurbs 1,0,0 1,1,0,.70710678 0,1,0 degree=2 knots=0,0,0,1,1,1
curve3d spine bspline 0,0,0 0,.1,.2 .16,.12,.4 .24,0,.5 .3,-.12,.67
curveknot spine 4 .58
curvept spine 2 .14,.09,.4
curveinfo badge fraction .5
curveinfo spine span 1
railform border badge width=.02 height=.012 repeat=.1
railform back spine width=0:.06,.6:.035,1:.007 height=.025 end=tip
require
```

### Swept profiles and fitted trim

`railform id path[,branch...]` uses a rotation-minimizing frame with a distributed seam correction around closed loops. Set an initial width axis with `up=x,y,z`. Choose `shape=oval|ribbon|chisel` or supply `profiles=section` or `profiles=0:base,.45:middle,1:tip`. Custom profiles use their local XY coordinates and origin. They support one closed contour and keep authored dimensions unless `width` or `height` overrides them. Use `sides` to fix an oval's cross-section resolution. Otherwise it adapts to the active quality.

Use constants or up to 64 increasing keys such as `width=0:.03,.6:.018,1:.004` for width, height, roll, bank and taper. Interpolation is linear in fractions of arc length. Taper multiplies both dimensions. Roll turns the profile around the tangent, bank tilts the section about its width axis and `twist` adds a total turn along the guide. `rails=left` points the width axis toward a support curve. `rails=left,right` takes the axis from left to right and, by default, the width from their separation. All curves are sampled at matching travel fractions. The path sets the center.

`start` and `end` accept `flat`, `round` or `tip`. The last two taper to one sealed pole within `caplen` meters. A closed loop needs matching dimensions and integral total turns at the seam. Split a reversing cusp into branches. A comma list of up to 32 paths produces individually closed shells in one object. `branch=.65` scales the secondary shells. Their endpoints determine contact. Intersecting branches remain separate shells. A linked mirror follows one edit to the master.

```jolt
mat gold E4B75D .92 .18
curve3d scroll bezier 0,0,0 .07,0,.09 .17,0,.1 .19,0,.02
curve3d sprig bezier .11375,0,.07375 .11,0,.104 .157,0,.127 .178,0,.102
railform guard scroll,sprig shape=chisel width=0:.013,.65:.009,1:.004 height=.007 roll=0:0,1:15 branch=.62 start=round end=tip caplen=.006 repeat=.03 :gold
link guard opposite
scale opposite -1 1 1
pathset guard taper=0:1,.7:.85,1:.36
pathinfo guard
require
```

`inlaywire id path[,branch...] host` casts the guide along `axis=0,0,-1` in host space. The host must be closed. The first front-facing hit must lie on the requested patch. `faces=0,4-7` uses current triangle indices. Recheck them after remeshing. The wire follows the local normal and the host transform. Choose oval, ribbon or chisel, set `embed`, minimum remaining `wall`, edge `clearance`, optional ray `reach` and up to 64 `keepout=x,y,z,r|...` spheres. Embedded tips converge on the surface. The fit checks the supported footprint, exposed relief and back wall at sampled stations and spans. Narrow openings between probes may need extra `steps`. Detach before moving the wire independently.

```jolt
sphere guard 1 48 24
curve3d trace line -.35,0,2 .35,0,2
inlaywire band trace guard width=.025 height=.015 embed=.004 wall=.002 clearance=.01 keepout=.6,0,.8,.03 steps=12
reshape guard sphere 1.1 48 24
pathinfo band
require
```

### Sections and lofts

`section3d id x,y[:label] ... / x,y ...` defines an outer boundary and up to 15 interior holes. Use `origin=x,y,z normal=x,y,z axis=x,y,z` to set the local frame. The axis is projected into the plane. Alternatively supply coplanar XYZ points throughout. The first point becomes the origin and the first edge defines local X. `sectioninfo id` reports the frame and landmark names. `sectioninfo id point contour index` returns local and world coordinates. `sectionpt id contour index x,y` edits in the local frame, preserving the original indices even for clockwise input.

`skinloft id section section ...` accepts 2–64 stations in travel order. Give each hole the same contour index throughout. Use matching, unique corner labels in consistent cyclic order. A labeled corner stays aligned when a ring starts at a different vertex. Unequal intervals receive the union of their arc-length breaks. Unlabeled contours align by local radial direction. Use labels to disambiguate symmetric profiles. Planes must cross the loft and centers must be distinct.

`guide=curve` adds centerline curvature. `rails=label:path,...` adds curvature at up to 16 outer landmarks and interpolates it around the rim. Both use departure from the guide's chord over each interval, so every authored station remains exact. `start=x,y,z` and `end=x,y,z` set end tangents. `tension=0` gives ruled intervals and `tension=1` gives smooth interpolation. `steps` sets a minimum per interval. Closed caps retain interior holes.

```jolt
section3d first -1,-1:A 1,-1:B 1,1:C -1,1:D / -.2,-.2 -.2,.2 .2,.2 .2,-.2
section3d mid 1,1:C -1,1:D -1,-1:A 0,-1.15 1,-1:B / -.15,-.15 -.15,.15 .15,.15 .15,-.15 origin=.15,0,1 normal=.1,0,1
section3d last 1,-1:B 1,1:C -1,1:D -1,-1:A / -.15,-.15 -.15,.15 .15,.15 .15,-.15 origin=.4,0,2 normal=.2,0,1
curve3d shoulder bezier 0,0,0 0,.03,.5 0,.03,1.5 0,0,2
skinloft body first mid last rails=A:shoulder start=0,0,1 end=.2,0,1 repeat=.2
sectionpt mid 0 3 0,-1.2
sectioninfo mid point 0 3
require
```

### Recipe layers and local deformation

`pathinfo id` reports the current mesh, construction parameters and layer indices. `pathset id [layer] key=value ...` replaces options on the named layer, defaulting to the last one. `key=-` removes an explicit option. A stack holds at most eight layers. `pathpop id` removes the last modifier. `pathdetach id` keeps the evaluated mesh and stops regeneration. For unrelated topology or UV changes detach first. An external mesh edit can leave the recipe marked `current=false`. Regeneration refuses to overwrite such edits. Edit a link's source. Keep separate names for source recipes and derived levels.

`cagewarp id mode [target] ...` preserves the input UVs, triangle indices and hard boundaries and refits the normals. Stack modifiers on a generator or start from an ordinary static, unpinned solid with editable UVs. Release an existing editable topology cage first. The source snapshot is retained for regeneration. Add enough subdivisions before deforming a coarse input.

| Mode | Settings |
| --- | --- |
| `lattice` | `grid=3,3,3` gives a Bernstein control lattice with 2–8 controls per axis. `controls=i,j,k:dx,dy,dz\|...` uses local displacements in meters. |
| `bend curve` | Maps axial distance onto an open curve. `up=x,y,z` sets the initial transverse direction. |
| `shrink host` | Projects along local `direction=x,y,z`. Set `reach`, signed normal `offset` and `miss=error\|hold`. The default rejects missed rays. Moving the host or receiver refits the projection. |
| `twist`, `taper` | Set total `angle` or terminal `factor`. |
| `squash`, `stretch` | Use `factor` at or below one for squash and at or above one for stretch. Their transverse scaling compensates for axial volume change before falloff or locks. |

All modes accept `axis=x|y|z` (default Z), `strength=0..1`, axial `falloff=0:0,1:1`, local `bounds=minXYZ|maxXYZ`, `anchors=x,y,z,r|...` and `symmetry=x|y|z`. Symmetry mirrors the positive half across the bounds center. `freeze=base,tip,rim` locks selected axial ends or transverse extremes. Individual bounds such as `xmin,zmax` are also valid. Check aggressive bends for self-intersections.

```jolt
box hood 2 1 .2
subdivide hood 2 0
cagewarp hood lattice controls=1,1,2:0,0,.15|2,1,2:.02,0,.02 symmetry=x freeze=base,rim
pathset hood controls=1,1,2:0,0,.21
curve3d blank line 0,0,0 0,0,1
curve3d bend bezier 0,0,0 0,0,.35 .1,0,.65 .3,0,1
railform horn blank width=.15 height=.15 steps=16 @1.5,0,0
cagewarp horn bend bend freeze=base
cagewarp horn taper factor=.32 freeze=base
curvept bend 3 .45,.2,.92
require
```

### Grinds, engraving and small fitted parts

`bladegrind id` grows from the base toward +Z. `length`, `width` and `height` give length, full edge-to-edge width and full ridge thickness. `style=flat|hollow|convex` selects the primary grind. `edge` is the micro-bevel radius, `ridge` the distance from the center to the ridge, `fuller` the flat channel width and `depth` the recess on each face. `point=.79` begins the terminal taper. The edge, shoulder, land, groove wall and floor share a continuous closed surface. Use `polish`, `land` and `floor` for separate material names. `grindslice id fraction` reports the analytic section before engraving or cage deformation. At the pole the dimensions converge to zero.

`runecut id stroke[,stroke...]` cuts an existing part. Choose `face=front|back|both|top|bottom|left|right` and `kind=v|u`. Front is −Y, back is +Y and `both` uses that pair. Strokes are projected onto the axis-aligned, connected planar patch below the first stroke. They must fit on the same material land on each requested face. Crossings and joins are combined as distance contours. The narrow floor retains a separate core even on the V cut. Set full `width`, maximum `depth`, minimum remaining `wall`, edge `margin`, `copies` and local `offset=x,y,z`. Use `wallmat`, `enamel` and `core` for independent materials. Emission is optional. Back-wall checks use the original dense contour samples before straight spans are simplified. Use a different operation on curved faces.

```jolt
mat steel 91ABC0 .85 .24
mat polish FFF8DA 1 .08
mat dark 273240 .8 .6
mat enamel 114478 .1 .15
mat core 65B6EC
bladegrind sword length=.8 width=.08 height=.012 style=hollow edge=.0003 fuller=.022 depth=.002 polish=polish floor=dark :steel
curve3d zig line -.004,0,.025 .004,0,.035 .004,0,.025 -.004,0,.035
runecut sword zig face=both kind=v width=.002 depth=.0008 copies=17 offset=0,0,.025 wallmat=polish enamel=enamel core=core
grindslice sword .4
pathinfo sword
intersections sword
require 20000
```

`quillwing id` makes 1–16 asymmetric feathers in one mesh. `hand=left|right`, `spread` in degrees and `overlap` control the fan. `layer` is the depth spacing between feathers. Adjust it for large bends. `asym` shifts the tapered spine, `bend` curves it sideways and `arc` curves it in depth. `marks` and `markwidth` cut fine chases across the vane. Assign `crest`, `trough` and `chase` materials. Each feather is closed.

The full package includes a feather study in `benchmarks/design/README.md`. It compares two detail levels with matched front, clay, profile and close views.

`gemcut id` takes `diameter`, polygon `sides`, crown and pavilion angles in degrees, a fractional `table`, girdle thickness and bezel width. `gap` measures downward from the lower girdle to the contact lip. Set `prongs`, claw radius `claw` and `metal`. The prongs contact actual facet midpoints and follow the crown slope. `fallback=material opaque=on` assigns an opaque stone finish while keeping the facets. The bezel, stone and claws are separate closed shells. The claw roots engage the bezel.

`gripwrap id` makes a closed leather surface on an oval taper with a rolled helical overlap. `taper` is the end-to-start scale. `pitch` follows the mean slant, `overlap` adds strip width, `roll` sets relief height and `seam` rotates the hidden UV seam. `stitch` gives target surface spacing. Each usable turn fits a whole number of stitches by measured 3D travel. Use `stitch=0` for plain leather. `thread` and `hole` are radii. Thread ends enter real recessed holes. Use `threadmat`, `holemat` and `edgemat` for finish slots. The overlap is relief on the continuous leather shell. Thread and claw contacts can appear in `intersections` reports.

```jolt
mat gold F9D677 .9 .16
mat shadow 422A17 .4 .65
mat satin C79745 .8 .43
mat blue 0F4185 .1 .14
mat navy 203860 .2 .24
mat flax E9D7AE
mat oxblood 52291A
quillwing right count=6 crest=gold trough=shadow marks=6 steps=38 @.023,0,0 :satin
quillwing left count=6 hand=left crest=gold trough=shadow marks=6 steps=38 @-.023,0,0 :satin
gemcut cut diameter=.04 sides=12 prongs=6 crown=32 pavilion=41 metal=gold fallback=navy ^90,0,0 :blue
pathset cut diameter=.044 opaque=on
gripwrap handle length=.114 pitch=.018 overlap=.0025 stitch=.008 threadmat=flax repeat=.014 @0,0,-.2 :oxblood
pathset handle length=.18
pathinfo cut
pathinfo handle
require
```

### Hierarchical arrays

`patharray id source domain [target] ...` creates linked occurrences named `id.0`, `id.1` and so on. The original stays in the scene. A template `group.*` nests the parts of an earlier array or a prefix selection. Example `wheels.0.2` is spoke 2 of wheel 0. Nested groups follow their parent in creation order.

| Domain | Placement |
| --- | --- |
| `path curve` | Equal arc distance. Local X follows travel. `up` orients local Z. |
| `boundary section` | Perimeter distance. `loop=0` is the exterior. Higher indices select hole rims. |
| `radial` | Set `center`, `axis`, reference radius direction `up`, `radius`, `start` and signed `arc` in degrees. Local X is radial. A full circle excludes the duplicate endpoint. |
| `panel section` | Area-weighted samples of the filled polygon, excluding holes. |
| `surface host` | Area-weighted samples of transformed triangles. Optionally filter by `normal=x,y,z cone=degrees`. Margins include patch boundaries and sharp edges. |

Choose one of `count=n`, `rule=name factor=n` or `spacing=m`. Spacing fits a whole count to the available length or estimates an area count from spacing squared. `arrayrule name n` creates or changes a shared integer. Use `margin`, spherical `footprint` radius, extra center clearance `gap`, exclusions `avoid=x,y,z,r|...` and `onhit=error|skip` on linear layouts. This is a center-spacing test. Allow enough radius for the largest rotated or scaled variant. Area layouts retry deterministic samples to fill the requested count. Use `seed` for reproducible scatter and `variants=obj,...` for additional source choices. `align=off`, `origin`, `offset` and `rotate` control orientation and pivot.

`arraytune id key=value ...` changes the layout. Use `key=-` to clear an option. `skip=i,j` leaves holes in the ordinals. `arrayitem id i` accepts `skip=on|off`, a listed `variant`, `offset`, `rotate`, uniform `scale` and `mat`. Use `arrayitem id i reset` to clear that override. Overrides survive reducing and restoring a count. Use `arrayinfo id` to inspect placement counts. `arrayrelease id` leaves ordinary linked objects. Release nested dependents first.

```jolt
box spoke .1 .01 .01
box spare .06 .03 .01
box post .01 .01 .04
curve3d grille line 1,0,0 3,0,0
arrayrule teeth 6
patharray row post path grille rule=teeth factor=2 margin=.05 skip=1
patharray spokes spoke radial radius=.24 rule=teeth seed=17 variants=spare
arrayitem spokes 2 variant=spare offset=0,0,.01
patharray wheels spokes.* radial count=2 radius=1.2
arrayrule teeth 8
arrayinfo wheels
require
```

### Adaptive levels and distance review

Generators share `quality=edit|render|delivery`, `chord` in meters, `turn` in degrees, `importance=.1..10`, `repeat` in meters per UV tile and `crease` in degrees. Increasing importance tightens chord and angular tolerances. The default chord and turn pairs are 0.25 mm and 12° for edit, 0.045 mm and 6° for render, 1 mm and 24° for delivery. Sampling checks intermediate bends, cross-section direction and profile landmarks. Explicit `steps` and `sides` continue to constrain a derived level. A straight section may retain support stations for tiny bevels, contact checks or material transitions.

U accumulates transverse distance and V follows longitudinal travel on strips and sweeps. A grip rounds transverse repeats to whole tiles at the mean circumference to match both sides of the seam. Caps use planar coordinates. Engraving extends the starting face's affine UV mapping. Cage deformation keeps the original UVs. Use an atlas before painting a unique image across overlapping or repeating islands.

`pathlod src new edit|render|delivery` evaluates a static copy at a new quality. Set `pixels=n span=m pixel=.5` for a projected error allowance or supply `camera=name` to use a saved camera's near object depth, sensor, lens and pixel width. A lower pixel density can relax the tolerances. `edgelevel src new radius quality` uses the same controls for a convex, single-material bevel with 1–16 segments. These are ordinary additional scene objects. Keep review copies out of the final export by using a separate delivery project or deleting unwanted copies before export. A master edit leaves existing snapshots unchanged.

`pathdetail id span=m sizes=64,256,1024` estimates feature widths in pixels at the chosen span. `detailmask src new pixels [span=m]` creates a colored review copy. Red means under one pixel, amber one to under two, green at least two. These are nominal width estimates. View angle, contrast and occlusion still affect readability.

`pathlod ... bake=256 cage=.003` unwraps the new mesh and projects the detailed source within a local cage. The map size can be 64–1,024 pixels. This transfers opaque base color, tangent-space normals, roughness, metallic and optional emission. It removes chased cuts and stitches from the receiver geometry. Real engravings remain unless `grooves=map` is requested. A stone can use `opaque=on` with its configured fallback on a geometry level. Transparency, subsurface and advanced optical layers cannot be flattened by the detail bake. Check `pathinfo new` for coverage, projection retries, nearest compatible samples and per-feature texel counts. A missed receiver texel or a lost thread, chase or core rejects the bake. Enlarge the map, adjust the cage or retain geometry for close views.

```jolt
mat gold E4B85B .9 .16
mat ink 301C12 .4 .52
quillwing quill length=.12 width=.036 height=.005 marks=6 markwidth=.0012 crest=gold chase=ink
pathdetail quill span=.12
detailmask quill p64 64 span=.12 @.06,0,0
detailmask quill p256 256 span=.12 @.12,0,0
detailmask quill p1024 1024 span=.12 @.18,0,0
pathlod quill small delivery pixels=64 span=.12 bake=256 cage=.003 @.24,0,0
pathinfo small
require
```

```jolt
mat dark 201620
mat blue 1E95CC
emission blue 1AA5F2 2
box tablet .12 .012 .12
curve3d sign line -.035,0,-.02 0,0,.026 .035,0,-.02
runecut tablet sign width=.009 depth=.002 wallmat=dark core=blue
pathlod tablet small delivery bake=256 cage=.003 grooves=map @.15,0,0
pathinfo small
require
```

A single generator is limited to 160,000 triangles and a guide to 4,096 adaptive stations. A pattern permits 1–4,096 placements. The scene's ordinary object, triangle, material, texture and retained-control budgets also apply. Use lower sampling density, fewer copies or separate assemblies when approaching those limits.

## Organic surfaces and assemblies

Start with the proportions, add deformation controls, then grow detail on the resulting skin. Each example below starts in an empty scene. Coordinates and radii are world meters unless a command specifies a local frame. Angles use degrees. Vector components have commas and no spaces. Numbered points and roots start at zero. Use `help VERB` for the signature of any command here.

The animated examples keep a sparse source clip and use `actionlayer SOURCE SOURCE delivery mix 1 fps=60` to make a second, densely sampled clip for export. Select `delivery` when exporting those examples to Blender. Importers that linearly interpolate quaternion components can deviate from JoltCAD’s spherical interpolation between widely spaced rotation keys. Always check the resulting motion in the target application.

### What stays linked

A landmark, cross-section, surface guide, mask or sculpt edit rebuilds its dependent objects in order. Reissue a definition with the same ID to replace its settings. A generator creates a new ordinary scene object and refuses to overwrite an unrelated object. `organlink` and `patchlink` attach an existing child. Supply `:material` on a generator to set its material. The scene journal retains the controls. Exports contain the evaluated meshes and bindings.

- `orginfo ID` reports the current generator, construction measurements and mesh counts.
- After a regular scene edit such as `move`, `scale` or `bind` on a host, use `orgsync HOST` in the same batch to refresh its dependents. A generated output also refreshes its recipe. Keep generated geometry in its authored coordinate system. Edit its controls to reposition it.
- `orgrelease ID` keeps the object and removes its generator. Do this before replacing its mesh, independently editing inherited weights or deleting the output. A changed output mesh blocks an automatic overwrite. Release or redefine dependents before discarding their source.
- Inputs to blends, wrapping and detail transfer remain ordinary visible, exportable objects. Keep an editable master. In a delivery copy, release linked outputs before removing any construction objects you intend to exclude from export.

### Linked anatomy and surface coordinates

`landmark NAME PARENT|- X,Y,Z [RX,RY,RZ]` places a frame in the parent’s coordinates. A dash starts a world frame. The frames position the anatomy in the rest pose. Use separate `joint` commands for animation and update their rest pivots if you change the skeleton’s proportions.

`bodyring NAME LANDMARK RX RY [roll=DEG] [support=M]` describes an elliptical section. `muscle ID SIDES RING RING ... [volume=M3]` transports the section frame along 2–128 stations, starting from the first landmark’s X axis. Choose 4–128 sides. Roll turns the ellipse around the path. Support inserts extra rings at the given distance on either available side, useful at a bend. A volume target scales the radii together while keeping the centers fixed. `anatomycheck NAME` reports a landmark or section in world coordinates.

`flowguide NAME HOST path|loop POINT POINT ...` snaps 2–256 points to the closest triangles. Give a loop at least three points and omit the repeated closing point. `guideinfo NAME [INDEX]` returns a point, triangle indices and barycentric weights. The guide follows corresponding vertices through proportion changes. Subdivision projects anchors back to the active surface. Redraw guides after unrelated topology replacements.

`patchmask NAME HOST POINT RADIUS [strength=1] [invert=off]` anchors a radial protection zone. Strength runs from 0 to 1. Inversion protects the outside. Strokes and field operations apply smooth radial falloff. Growth treats positive-strength zones as footprint exclusions. A comma list can name up to 16 masks.

```text
landmark pelvis - 0,0,0
landmark neck pelvis 0,0,1
landmark skull neck 0,0,1
bodyring base pelvis .35 .27
bodyring hinge neck .25 .18 support=.08
bodyring top skull .2 .2
muscle body 16 base hinge top volume=.4
flowguide flank body path .4,0,.2 .35,0,1 .3,0,1.8
patchmask bend body .35,0,1 .14
plating scales body flank 13 .14 end=.056 rows=2 shape=scale avoid=bend
sphere foot .11
patchlink foot body .4,0,.18 lift=.05
landmark neck pelvis 0,0,1.4
bodyring base pelvis .46 .36
anatomycheck skull
guideinfo flank 1
rootinfo scales 3
orginfo body
organfit foot strict=on
require
```

### Implicit blends and cuts

`fleshblend ID CELL SMOOTH BASE OPERAND ...` samples the signed distances of closed, consistently outward solids in operand order. Use `+mass` for smooth union, `!horn` for sharp union, `-socket` for a hard cut and `~carve` for a smooth cut. One command takes up to 31 operands. Cell size sets the world lattice spacing. The smoothing width may be zero. Set a cell smaller than the thinnest feature you need to keep.

`zone=X,Y,Z,R` confines the smoothing width, tangential relaxation and optional local resampling. `protect=MASK,...` attenuates them at protected areas on any operand. The whole solid is contoured on a common grid. Changes outside a zone can still arise from discretizing the original inputs. `crease=60` preserves sharp shading transitions and freezes sharp vertices during cleanup. `relax=1` requests 0–5 tangential passes. With a zone, `reproject=1` through `3` evaluates the original signed fields again at movable points and corrects them toward the zero surface. `budget=N` caps output triangles.

`orginfo` compares the resulting signed volume with the hard Boolean contour on the same grid. `volume_delta_pct` measures the effect of blending and cleanup. It excludes the discretization error common to both contours. Compare different cell sizes and triangle counts to assess that error.

```text
sphere torso 1 16 8
sphere shoulder .64 12 6 @.8,0,.15
sphere socket .28 12 6 @0,-.9,.33
cone horn .22 .08 .65 12 @0,0,1.07
patchmask eye torso 0,-.9,.33 .35
fleshblend skin .145 .31 torso +shoulder -socket !horn zone=.85,0,.15,1.2 protect=eye crease=55 reproject=2 budget=30000
orginfo skin
require
```

### Sculpt layers

`sculptlayer NAME OBJECT [LEVEL]` saves a base on the first layer. Level 0 uses the base vertices. Levels 1–3 split every triangle into four per step. The highest enabled layer with actual detail determines the displayed resolution. All copies of a geometric point move together across split normals and UVs. If the object was cut or built again under the same name, the layer of that name starts over on the new shape and the reply says so.

`sculptstroke LAYER BRUSH CENTER RADIUS STRENGTH` records one stroke with strength from −1 to 1. Negative values reverse the movement. `x,y,z/x,y,z/..` as the center draws one stroke along a path, and `taper=0..1` thins it toward both ends. `mask=NAME,...` protects named areas on this object when the stroke is made. `mirror=x|y|z` reflects the center and direction through the chosen world coordinate plane. `pose=CLIP,SECONDS` uses the evaluated skin including dual quaternions and corrective regions, then applies the inverse point transform to store the movement in the rest surface. A singular frame or a collapsed or reversed face rejects the edit.

| Brush | Movement |
| --- | --- |
| `grab` | Translate by the required `dir=X,Y,Z` vector in meters, scaled by falloff and strength. |
| `clay` | Build up toward a raised plane. |
| `smooth` | Approach the mean of neighboring geometric points. |
| `flatten` | Move toward the plane through the brush center. |
| `inflate` | Move along each vertex normal. |
| `crease` | Pinch toward the axis while cutting a groove. |
| `scrape` | Remove material above a lowered plane. |
| `pinch` | Draw points toward the brush axis. |

The plane and axis brushes use the nearest surface normal or a supplied `dir`. `sculptset LAYER off|on|AMOUNT` reevaluates from the base. On sets 1 and amounts range from 0 to 2. Muting every layer restores the base, including its original skin assignment when the base is unchanged. `sculptinfo LAYER` reports displaced points and base and displayed triangle counts.

`sculptbase ID SX,SY,SZ` scales the base locally. `sculptbase ID from OTHER` replaces it with another local mesh of matching connectivity. Detail follows moving surface frames. Change a linked base through its own controls or release it first. `sculptfreeze ID` keeps the current result, drops the stack and releases its generator. Freeze before editing skin assignments or performing independent topology changes.

```text
sphere skull 1 16 8
joint root - 0 0 0
joint head root 0 0 0
bind skull head
clip turn 1
track turn head 0,0,0,0 1,0,0,90
sculptlayer face skull
sculptstroke face grab 0,1,0 .5 1 dir=0,.1,0 pose=turn,1
patchmask eye skull -1,0,0 .4
sculptlayer fine skull 1
sculptstroke fine inflate 1,0,0 .55 .3 mirror=x mask=eye
sculptbase skull 1.2,.8,1
sculptset fine off
sculptset fine on
sculptinfo fine
actionlayer turn turn delivery mix 1 fps=60
require
```

`sculptbake OBJECT [size=1024] [shade=.3]` ends the work: the fine levels become a normal map and a soft shade map on the low-poly base, and the stack is released. Unwrap first or let the command do it.

### Local topology and dense detail

`dynpatch ID CENTER RADIUS LEVELS` splits intersecting faces for 1–5 passes. It shares geometric edge decisions across UV seams and adds transition triangles to adjacent faces to keep the boundary closed. `edge=M` stops splitting edges at or below the target length. The original vertices remain in place. On bound meshes new points interpolate skin weights and retain corrective membership shared by both endpoints.

Pair `detail=SOURCE` with `cage=M` to project new points and normals to a denser mesh. If both meshes have skin, the new points also take source weights by default. `weights=keep` interpolates the target’s weights instead. `weights=detail` also transfers existing points inside the patch, or initializes every point on an unbound target. An unbound target requires full weight coverage.

`color=PIXELS` bakes a square 64–1024 pixel albedo texture on the existing target UVs. It samples the source inside the patch, feathers the outer fifth and samples the old target outside. Use clean, nonoverlapping UVs. `patchcheck ID` reports triangle growth, transition faces, projections, misses and color samples. `strict=on` rejects a miss in the same batch. By default missed projections retain the interpolated target detail.

```text
mat red FF0000
mat blue 0000FF
sphere low 1 16 8 :blue
sphere fine 1 32 16 :red
joint root - 0 0 0
joint head root 0 0 0
bind fine head
dynpatch low 0,-1,0 .4 1 detail=fine cage=.12 color=128 weights=detail strict=on
patchcheck low
require
```

### Guide-based retopology and wrapping

`retopostrip ID HOST SIDES GUIDE GUIDE ...` fits a capped strip through 2–64 ordered loops. It resamples each loop by arclength, aligns adjacent loops and projects intermediate rows. Choose 4–128 sides and `bands=1` through `12` per span. `poles=X,Y,Z/X,Y,Z` places the two end fans explicitly. Otherwise the strip extrapolates along the end tangents. For `mirror=x|y|z` give half-ring paths whose endpoints lie on the host’s local mirror plane and choose an even side count. The seam snaps to actual triangle intersections with the plane. Asymmetry, a failed projection or a folded result can require redrawing the guides. The authoring rows define quads, which become triangles in the scene and exports.

`wrapskin LOW HIGH CAGE` snaps an existing free mesh to the dense surface. The cage is the maximum permitted snap distance. The strip also accepts `cage=M`. Both tools project skin, source UVs, material and shading normals using triangle coordinates. `uv=keep` retains the low UVs. On an existing mesh, `normal=off` recomputes normals and `weights=off` keeps the low skin. The transfer can split corners at seams. It preserves a low UV triangle when the source projection degenerates. Inspect `uv_fallback` and `seam_splits` with `wrapinfo LOW` or `orginfo ID` for a strip. Review the result at UV islands that span multiple faces.

`flowcheck LOW HIGH [CLIP INTERVALS]` compares peak edge compression and fold positions, signed-volume error and each mesh’s loss from rest. `surface_m` is the largest bidirectional nearest distance sampled at vertices and face centers. `silhouette_m` compares 72 outline support directions across three orthographic views. These samples can miss narrow concavities. Use a finer sampling interval for fast motion.

```text
sphere high 1 24 12
joint root - 0 0 0
joint upper root 0 0 -1
joint lower upper 0 0 0
joint tip lower 0 0 1
skin high .34 upper lower
clip elbow 1
track elbow lower 0,0,0,0 .5,68,0,0 1,0,0,0
flowguide a high path 0,-.6,-.8 .6,0,-.8 0,.6,-.8
flowguide b high path 0,-1,0 1,0,0 0,1,0
flowguide c high path 0,-.6,.8 .6,0,.8 0,.6,.8
retopostrip low high 12 a b c bands=3 mirror=x poles=0,0,-1/0,0,1
orginfo low
flowcheck low high elbow 12
sphere cage .94 12 6
wrapskin cage high .15
wrapinfo cage
actionlayer elbow elbow delivery mix 1 fps=60
require
```

### Plates, scales, hair and fins

`plating ID HOST GUIDE COUNT WIDTH` builds staggered rows of closed plates. Set `shape=scale` for a curved profile. `end=M` tapers the width along the guide. `direction=DEG` turns the plate around its surface normal. `overlap=.15` controls its length and tip lift. `height=.12` is the crown height relative to width.

Both plating and grooming accept `rows=1` through `32`, `curve=.6` for curvature-driven narrowing, `spacing=1` and `avoid=MASK,...`. Count is 2–512 per row with at most 2,048 roots. On an open guide the count fixes the endpoint coverage. Spacing scales the row separation and a varying spacing redistributes roots along the guide. Supply a number or a start and end pair such as `spacing=.7,1.3` for spacing, direction, overlap, clump, curl or twist.

`rootinfo ID INDEX` reports each row-major root’s active flag, anchor, tangent, width, curvature, skin status and local controls. Exclusion and density leave stable indices for the remaining roots. Editing the host retains barycentric root positions. Redrawing the guide or replacing the growth definition lays out new roots. Generated elements inherit their root’s interpolated influences.

`groom ID HOST GUIDE COUNT LENGTH WIDTH` grows strands along the guide. `tip=M` supplies the final strand length and `end=M` the final width. `comb=X,Y,Z` adds a world vector to the root normal before normalization. `combend=X,Y,Z` varies this toward the end. Keep the result pointing out of the skin. `clump` ranges from 0 to .85, `curl` from −1 to 1 and `twist` from −360° to 360°. `density` and `fade` are the starting and ending retention probabilities in [0,1]. Fade defaults to density. `seed` makes thinning reproducible.

`groomcomb ID INDEX X,Y,Z LENGTH` overrides one root. Use `groomcomb ID INDEX reset` to remove the override. `cut=4,15` sets two increasing distance thresholds in meters. `distance=M` or `groomlod ID M` selects eight-segment tapered ribbons, two-segment cards or a closed shell between neighboring strands. An isolated far strand becomes a single segment. The selected tier is baked into the output mesh. Choose a tier explicitly for each delivery distance.

`groomcheck ID [AZ EL]` compares all tiers. It measures covered samples and average front-facing overdraw in a 128 × 128 orthographic view. `mesh_bytes` counts positions, normals, UVs, 32-bit indices and any four-influence skin buffers. `skin_influences` counts nonzero per-vertex weights. These are geometry estimates and exclude textures, engine overhead and GPU timing. `silhouette_m` compares outline support against the near tier.

```text
sphere back 1 24 12
joint root - 0 0 0
joint neck root 0 0 0
bind back neck
flowguide mane back path 0,-1,0 .7,-.7,0 1,0,0
plating crest back mane 9 .12 direction=0,35 overlap=.1,.25 spacing=.7,1.3
groom fur back mane 22 .4 .085 tip=.2 comb=0,0,.2 clump=.2 curl=.15 twist=35 cut=3,9
groomcomb fur 8 0,0,.3 .45
groomcheck fur 32 25
groomlod fur 12
rootinfo fur 8
require
```

### Finger spars and membranes

`webspar ID RADIUS LANDMARK LANDMARK ... [joint=NAME]` builds a round spar along 2–64 landmarks. `wingweb ID ALONG ACROSS THICKNESS SPAR SPAR ...` spans 2–16 adjacent spars in order from one edge of the wing to the other. Define each spar from root to tip. Bind all spars or leave all static. Use a uniform binding per spar. Every shared column follows its spar and only the free spans interpolate influences.

`ALONG` is 2–128 subdivisions along each spar and `ACROSS` is 3–96 subdivisions per bay. `camber=M` and `fold=M` control normal displacement. Increasing `pretension` from 0 toward 10 reduces both. `scallop` cuts back the free edge by a fraction from 0 to .75. `ribs=N rib=M` raises intermediate ribs and `veins=N vein=M` adds diagonal relief. Supply enough subdivisions to resolve the requested counts. Thickness, ribs and veins change the physical shell.

`webcheck ID [CLIP INTERVALS]` samples mid-surface attachment against the actual posed spar rings, tests face orientation against transported shading frames and scans edge extension and compression. `limit=20` means 20 percent strain and `gap=.0001` sets the maximum attachment gap in meters. The report gives high-strain sample and unique edge counts with up to eight individual edges, signed peaks and times. It locates the widest gap by spar, row and time, and names the first inverted face if one occurs. `strict=on` rejects excessive gaps, inversions or strain.

```text
landmark wrist - 0,0,0
landmark a wrist -.7,0,0
landmark atip a -.3,2,0
landmark b wrist 0,0,0
landmark btip b 0,2.1,0
landmark c wrist .7,0,0
landmark ctip c .3,2,0
joint root - 0 0 0
joint beat root 0 0 0
joint l beat -.7 0 0
joint m beat 0 0 0
joint r beat .7 0 0
webspar left .035 a atip joint=l
webspar middle .035 b btip joint=m
webspar right .035 c ctip joint=r
wingweb web 14 12 .014 left middle right camber=.11 pretension=.5 scallop=.09 fold=.018 ribs=2 rib=.009 veins=4 vein=.006
clip flap 1 loop
track flap beat 0,0,-95,0 .5,0,95,0 1,0,-95,0
track flap m 0,0,0,0 .25,6,0,2 .75,-4,0,-3 1,0,0,0
webcheck web flap 32
actionlayer flap flap delivery mix 1 fps=60
require
```

### Eyes, mouths and joint sleeves

`organlink CHILD PARENT OFFSET` attaches an existing object at a parent-local offset. Use `@LANDMARK` for a landmark frame. `rot=X,Y,Z` is a local rotation. `pivot=X,Y,Z` defaults to the offset and `axis=X,Y,Z` defaults to local X. `angle=DEG` rotates the part around that pivot. `organhinge CHILD DEGREES` updates this angle. A child inherits a uniformly weighted parent by default. Use `inherit=off` on a jaw or another part with its own joint. For a deforming host, `patchlink CHILD HOST POINT` projects a world point onto a triangle and uses its local tangent and surface normal. `lift=M` offsets the child along the normal. It also supports `rot` and `inherit`.

`eyelid ID EYE upper|lower OPENING THICKNESS` fits a thick front shell around a spherical or ellipsoidal eye facing local −Y. Set an opening of 0–75°, `gap=M`, `sides=24` and `bands=8`. `blink=0` is open. `eyeblink EYE FRACTION` updates both lids through full closure at 1. Blink and hinge values are rest-shape edits. Use joint tracks for animated rigid motion.

`organfit ID [CLIP INTERVALS]` checks pivot separation and forward-axis error on a mounted part, or attachment gaps along a sleeve. Defaults are `gap=.0001` m and `angle=.1` degrees. `organcontact FIRST SECOND [CLIP INTERVALS]` measures minimum and maximum separation, intersecting samples and maximum sampled interior vertex depth. Give closed outward solids. The test examines triangle crossings, vertex-to-face distances and edge pairs. The reported depth can be zero on an edge-only crossing. Use `min=M` for clearance and `max=M` for contact. Either check accepts `strict=on` to reject the batch.

```text
landmark skull - 0,0,1.5
joint root - 0 0 0
joint turn root 0 0 1.5
joint jaw turn 0 -.04 1.35
sphere head .4 16 8
bind head turn
organlink head @skull 0,0,0
sphere eye .08 16 8
organlink eye head .16,-.34,.1
sphere pupil .018 12 6
organlink pupil eye 0,-.078,0
eyelid upper eye upper 32 .002 gap=.0015
eyelid lower eye lower 22 .002 gap=.0015
eyeblink eye 1
box chin .45 .36 .06
bind chin jaw
organlink chin head 0,-.3,-.15 pivot=0,-.04,-.15 axis=1,0,0 inherit=off
box gum .24 .08 .04
organlink gum chin 0,-.1,.05
cone tooth .018 .008 .1 10
organlink tooth gum 0,0,.04
cone canine .008 .018 .1 10
organlink canine head 0,-.4,.065
clip close 1
track close turn 0,0,0,-40 .5,0,0,0 1,0,0,65
track close jaw 0,30,0,0 .5,0,0,0 1,30,0,0
organfit pupil close 12 strict=on
organcontact tooth canine close 16 min=.02 max=.4 strict=on
actionlayer close close delivery mix 1 fps=60
require
```

`skinbridge ID LOOP_A LOOP_B THICKNESS [steps=4] [bulge=M]` aligns two closed guides with equal point counts. Use 1–64 steps. The sleeve interpolates the two rings’ coordinates and skin influences. Bind both hosts or leave both static. The following example checks the two ends across a bend.

```text
cylinder a .25 .9 16 @0,0,-.6
cylinder b .25 .9 16 @0,0,.6
joint root - 0 0 0
joint arm root 0 0 -.6
joint elbow arm 0 0 0
bind a arm
bind b elbow
flowguide r1 a loop .25,0,-.15 0,.25,-.15 -.25,0,-.15 0,-.25,-.15
flowguide r2 b loop .25,0,.15 0,.25,.15 -.25,0,.15 0,-.25,.15
skinbridge sleeve r1 r2 .02 steps=6 bulge=.025
clip fold 1
track fold elbow 0,0,0,0 .5,30,0,0 1,0,0,0
organfit sleeve fold 8 strict=on
actionlayer fold fold delivery mix 1 fps=60
require
```

### Sampling and limits

Without a clip, checks use the rest geometry. Provide a clip and 1–240 intervals for equally spaced samples including both true endpoints, even for a looping clip. Use more intervals or inspect individual poses around a suspected peak. These checks measure the sampled meshes. Intersections or strain peaks between samples can escape detection.

Each organic input or output has a 250,000-triangle limit. The scene supports up to 4,096 organic records including layers, at most 64 layers per sculpted object, and a combined 65,536 guide points and growth roots. A field accepts 2–12 solids totaling up to 250,000 triangles. Its grid is bounded by 512 cells per axis, 500,000 samples and 1.6 million sample–operand pairs. Motion, projection and contact queries also have work limits. Reduce sample counts, simplify the source meshes or use a coarser grid if a limit is reached. Release named regions before changing connectivity. An invalid edit rejects the batch and keeps the previous scene.

## Physical assemblies and body surfaces

The commands in this chapter edit the native scene. A saved project replays the construction, mates and measurements. Ordinary mesh queries, rendering and GLB export see the current evaluated geometry and pose. The diagnostic images stay separate. Each example starts from an empty document unless marked as a continuation. Send a group of lines as one semicolon-separated batch when a later check should roll back an earlier edit.

### Dimensions and work planes

```text
units mm
allowance reveal 3 .2
sized box SUV 200cm 4914 1.8m
sized box brightwork .3 1in $reveal @0,0,1cm
units in
partsize SUV m
partsize brightwork mm
unitvalue 1in mm
units m
require
```

- `units` reads the current setting. `units mm|cm|m|in` changes the default for physical lengths in this chapter. It leaves geometry, stored dimensions, legacy commands and exports in meters. Use suffixes on individual lengths to override the default. Angles use degrees and accept `deg`. Direction vectors, indices, ratios, pixel counts and fractions are unitless.
- `allowance name nominal tolerance` records a positive length and an absolute tolerance from zero to the nominal value. Use `$name` wherever a physical length is expected. Use the plain name for a clearance argument in `panelfit`, `windowfit` or `panelgap`. `unitvalue length unit` converts a length and reports any associated tolerance.
- `sized` accepts the existing `box`, `sphere`, `cylinder`, `cone`, `torus`, `move`, `at`, `origin` and `rotate` grammars, with physical dimensions and positions. Keep segment counts as integers. `partsize S [unit [datum]]` projects the selected mesh vertices onto the requested axes. The defaults are the current unit and the fixed `world` frame.
- `datum name originXYZ xDirectionXYZ normalXYZ` creates an oriented plane. Give each triple as one comma-separated token. The normal defines local +Z. The projection of the X direction into the plane defines +X. `onframe id datum localXYZ [rx,ry,rz]` sets a part's origin and orientation in that frame. `turnabout S datum angle` rotates a selection about its normal through the frame origin.

Use `pointread FEATURE` to inspect a position in meters, `snappoint id FEATURE` to move a part's origin there, or `pivotref id FEATURE` to move the pivot while leaving the geometry in place. Changing a pivot has the same mesh restrictions as `origin`. Set pivots before adding local hardpoints and photo landmarks.

| Feature | Point returned |
| --- | --- |
| `point XYZ` or `local datum XYZ` | World or frame coordinates |
| `vertex id i` | Evaluated mesh vertex |
| `edge id triangle k t` | Fraction from triangle corner k to the next corner |
| `face id triangle u v` | Weights 1−u−v, u and v on the three corners |
| `nearest id XYZ` | Closest point on a triangle |
| `curve t XYZ XYZ ...` | Fraction of an explicit polyline's length |
| `path id t` | Arc-length fraction on a named curve, sampled at 4,095 positions |
| `boundary id:edge t` | Arc-length fraction along a panel edge |
| `planes A B C` | Unique intersection of three datums |
| `pierce datum XYZ directionXYZ` | Intersection of an infinite line with a datum |

Indices start at zero. Fractions are in [0,1]. A triangle edge index runs from 0 through 2. Mesh indices can change after retessellation.

### Hood and fender

```text
allowance reveal 3mm .2mm
bodypatch hood 20 24 2mm -1,-1,0 -.5,-1,.05 0,-1,0 -1,0,.08 -.5,0,.18 0,0,.1 -1,1,0 -.5,1,.07 0,1,0
bodypatch wing 20 24 2mm .005,-1,0 .505,-1,-.15 1,-1,-.21 .005,0,.1 .505,0,-.05 1,0,-.11 .005,1,0 .505,1,-.15 1,1,-.21
joinreport wing:u0 hood:u1 50 32 25
panelfit wing:u0 hood:u1 g2
bodypoint hood 5 0,0,.14
joinreport wing:u0 hood:u1 50 32 25
panelfit wing:u0 hood:u1 g2 reveal
gasket seal hood:u1 wing:u0 .8mm 10
bodypoint hood 5 0,0,.16
bodypoint hood 8 .018,1,.04
panelgap wing:u0 hood:u1 reveal 50 strict
require
```

`bodypatch id nu nv thickness XYZ ... [:mat]` samples a square Bézier control net of 4, 9 or 16 points. U varies fastest. The cross product of increasing U and V points toward the front skin. Thickness extends behind it. Choose 4–256 intervals per axis and at most 32,768 cells. All commands creating a panel or fitting accept a final `:mat`. `bodypoint id index XYZ` edits one local control and rebuilds dependent parts. `bodyinfo id` shows inputs and tessellation. `panelat id u v` samples the displayed front triangles at normalized grid coordinates and rejects the inside of a cutout.

Write edges as `part:u0`, `part:u1`, `part:v0` or `part:v1`. The digit fixes the named parameter at the beginning or end. The other parameter increases along the edge. Append `r` to reverse traversal, as in `hood:v1r`. Check corresponding endpoints before fitting.

- `bodyfill id nu nv thickness U0 U1 V0 V1` builds a Coons patch from four edges or `@curve` paths. Opposite boundaries run in the same direction. The corners must agree within 0.001 mm. Authored curve changes rebuild the fill. `scanbody id hostS datum width height reach nu nv thickness` captures a grid of first hits along local −Z. A miss rejects the scan. This grid is a snapshot.
- `panelfit follower:edge master:edge g0|g1|g2 [allowance]` matches position, adds a common tangent plane for G1, and matches cross-boundary normal curvature for G2. The follower needs at least six intervals across the join and the same number of stations along it as the master or an integer multiple. The solver distributes the change across the follower and preserves the opposite three rows. A new fit on the same edge replaces the old fit. Cycles and contradictory corner constraints fail.
- `bodyblend id A:edge B:edge steps thickness g1|g2` spans separate boundaries with a quintic blend, using 8–128 intervals. `panelround id A:edge B:edge radius0 radius1 steps thickness` cuts two unscaled hosts at a coincident corner and adds a circular fillet with linearly varying radii. Supply 6–128 steps. Both commands require equal station counts. Fillet cross-sections must be coplanar and have room for the tangent points. Use a blend when section planes disagree.
- `paneltrim id edge width [endWidth]` cuts back along the actual sampled cross-sections, with optional linear variation. The allowance form of `panelfit` first fits the join and then searches each section for the requested distance to the master edge. Cut physical gaps before scaling. `flange id host:edge width angle thickness` forms a separate return. Zero continues outward and positive angles bend toward the back. `gasket id A:edge B:edge radius sides` routes a tube midway to the nearest opposite boundary. Check its solid clearance with `partclear`.
- `joinreport A:edge B:edge [stations [az el]]` compares corresponding parameter samples including both endpoints. It gives the peak distance in mm, angle between evaluated front normals, cross-curve curvature difference in inverse meters, and reflected-direction error in degrees. Every peak includes its station and world location. Defaults are 50, 32° and 25°. Check smoothness before cutting a reveal.
- `panelgap A:edge B:edge allowance [stations [strict]]` samples 2–256 positions at uniform arc length along A and measures each to the closest point on the entire B polyline. It reports both corner gaps, all values and the worst error. The default is 50 stations. Append `strict` after the count to reject a failed batch.

These are discrete surface and derivative measurements. Retest with a finer grid near tight radii. A fit stores the assembly frames at creation so opening a door does not recut its gap. Live measurements follow the current world pose. Apply a rigid mate to any separate return or fitting that should move with its parent. Use `bodyrelease S` to keep the evaluated meshes and discard their construction history before direct mesh replacement or UV edits. Include dependent panels in the release or release them first.

### Door travel and contact

```text
box chassis .2 .2 .8
box door 1 .04 .8
box stop .09 .09 .4 @.5,.5,0
hardpoint post chassis 0,0,0 1,0,0 0,0,1
hardpoint pin door -.5,0,0 1,0,0 0,0,1
mechanism swing hinge pin post 0 95deg
sweepjoint swing 0 90 90 door stop
drivejoint swing 25
jointstate swing
partclear door stop 3mm
require
```

- `hardpoint name object|- localXYZ xDirectionXYZ axisXYZ` creates a local frame or a fixed world mount with `-`. `hardpointinfo name` reads its world pose. `unport name` removes an unused mount.
- `mechanism id fixed childPort parentPort` aligns both frames. For `hinge` and `slider`, add `minimum maximum [initial]` after the ports. The default initial value is zero and must be inside the limits. Rotation and translation use the parent's local +Z. Each driven part has one parent. Release legacy socket attachments before mating a driven part.
- `drivejoint id value` sets an absolute position. `gearlink follower driver ratio [offset]` evaluates driver × ratio + offset. Ratios use degrees and meters, including mixed drives. Offset uses the follower's units. Every dependent limit must hold. `ungear follower` keeps the current value. `explodejoint id XYZ` adds an offset in the parent mount frame. Use `0,0,0` to reassemble. `jointstate id` reports the pose and residuals. `unmount id` disconnects the child at its current pose.
- `partclear S T [minimum]` finds the nearest triangle witnesses between disjoint selections. Touching within 0.00001 mm, intersections and solid containment count as contact. Use closed, consistently wound solids for containment. `surface_mm` is the distance between skins and `gap_mm` becomes zero in contact. A requested clearance can fail before contact.
- `sweepjoint id from to intervals movingS obstacleS [minimum]` checks a cloned scene in travel order. The initial 1–512 intervals subdivide when the maximum relative travel could hide an interference. A hit reports the first pair, position, bracket and witness points. `sample_min_mm` on a clear sweep is the smallest sampled gap. The bracket is a numerical refinement interval. Mesh resolution and floating-point pose precision also affect accuracy. A near tangency that cannot be resolved, or exhaustion of the work budget, can fail the query. Shorten the range or select fewer parts. The limits include 4,096 pairs, 250,000 selected triangles, 4 million accumulated pose triangles and 4,096 poses.

### Locked photo measurements

```text
camera frontCam 0 -5 1 0 0 1 36 36 900 600
photoguide frontRef front frontCam
refpoint axleL - -.9,0,1
refpoint axleR - .9,0,1
refpoint roof - 0,0,1.8
rulerref track axleL axleR 1800mm 1mm fit
rulerref diagonal axleL roof 1205mm 2mm test
refscale fit
correspond frontRef axleL 269.5 299.5 .5 fit
correspond frontRef axleR 629.5 299.5 .5 fit
correspond frontRef roof 452.5 143.5 .5 test
calibview frontRef lens
sealguide frontRef
photoinfo frontRef
reproject frontRef test
metricerror diagonal
```

`photoguide id front|side|rear|threequarter camera [image.png|- [mask.png|-]]` snapshots a saved perspective camera. Referenced opaque PNGs must be beside the document and match its pixel dimensions. A mask accepts pixels with mean channel value at least 128. Keep the source files beside the project for replay. `photoinfo id` gives the pose, intrinsic parameters, scale, count, lock state and SHA-256 digest of the decoded reference inputs.

`refpoint name object|- XYZ` defines an object-local landmark or a world point. `correspond guide point x y sigma fit|test` records one image observation per point. The top-left pixel center is (0,0), X increases right and Y down. Supply positive pixel uncertainty. `rulerref name A B length sigma fit|test` stores a physical dimension and its length uncertainty. `refscale fit` solves one global scale from fit rulers by inverse-variance weighting. This scales landmark positions about the world origin for measurements and calibration only. The exported mesh stays at its modeled size.

`calibview guide lens|radial|pose|full` uses only fit correspondences and their uncertainties. Lens solves focal length. Radial also solves the first radial coefficient k1 on normalized camera coordinates, multiplying the projected offset by 1 + k1·r². Pose solves six extrinsic parameters. Full solves all eight. The minimum fit counts are 1, 2, 4 and 6 respectively. Use distributed landmarks with depth variation and start near the camera pose. Singular data, a folded radial model at a measured point or a failed solve rejects the edit. Calibration belongs to the guide and leaves the saved render camera intact.

Use `sealguide guide [digest]` after calibration. Supply the digest from `photoinfo` whenever the guide uses a file. The lock freezes the guide's calibration, observations and shared reference scale, and replay verifies the image content. An entire held-out view can use a known camera with only test observations. `markpixel guide point` projects one current landmark. `reproject guide [test|fit|all [offset]]` reports RMS and maximum errors in pixels, RMS divided by uncertainty, mask misses and up to 96 individual residuals per page. It defaults to test observations. `metricerror ruler` separately gives the raw and calibrated lengths and signed error in mm.

### Cabin and glazing

```text
allowance window 3mm .2mm
allowance skin 2mm .05mm
mat clear F5FAFF 0 .04
finish clear transmission=.95 ior=1.45 thickness=.004
bodypatch frame 16 12 $skin -1,-1.5,.2 1,-1.5,.2 -1,-1.5,1.8 1,-1.5,1.8
cutwindow frame 2 3 14 10 12mm 10mm
windowfit glass frame window 4mm 1mm :clear
offsetskin lining frame -30mm $skin
bodypatch seat 10 10 55mm -.6,0,.65 .6,0,.65 -.6,.7,.7 .6,.7,.7
stitchrail piping seat:v0 10mm 7mm .5mm
datum chair 0,.35,.54 1,0,0 0,0,1
seattracks rails chair .6 .75 32mm 24mm
bodypatch dash 16 10 3mm -.8,-.95,.64 .8,-.95,.64 -.8,-.4,.72 .8,-.4,.72
cutwindow dash 6 3 10 7
flange trim dash:v0 12mm 90 1mm
camera front 0 -4 1.8 0 .3 .8 40 36 240 160
throughglass front seat glass 48
cabinfit glass frame trim dash .2mm
datum footwell 0,-.675,1 1,0,0 0,0,1
lightleak dash footwell 1.4 .4 1 36 12
require
```

- `cutwindow body u0 v0 u1 v1 [lip depth]` cuts one rectangular grid opening with a closed return. Leave at least one outside cell and span at least two intervals per direction. A lip and depth form a stepped rebate. `windowfit id body allowance thickness [seatGap]` fits a glass patch along the same surface, allowing lateral clearance and a gap to the landing. The material controls optical transmission. `offsetskin id body signedOffset thickness` creates a lining along the surface normals and carries through an existing opening.
- `stitchrail id body:edge pitch stitchLength radius` centers up to 2,048 separated stitches along the actual edge. `seattracks id datum length gauge width height` places two rails along local +Y at the requested center spacing, with `id.left.slide` and `id.right.slide` hardpoints.
- `throughglass camera cabinS glassS [samples]` counts geometric sightlines through the selected panes to the nearest other part. It treats all other parts as occluders. Check `opaque_glazing` and render the view to verify the glazing finish. `cabinfit glassS surroundS trimS backingS maxFloat` checks solid contact and counts trim pieces whose closest distance to their backing exceeds the limit.
- `lightleak S datum width height reach nx ny [strict]` casts a rectangular grid of rays from a datum down local −Z. It reports misses, estimated open area, first uncovered ray, direction and view angles. Aim the datum at the region expected to block light. Smaller holes can lie between rays. `strict` rejects any miss.

### Review surfaces and highlights

Use `bodymap S zebra|lines|curvature|sections|deviation az el [referenceS|- [range]]` for a 64 × 64 text view and quantitative summary. Azimuth 0° faces the front from −Y, 90° looks from +X and elevation 90° looks down from +Z. Vary the angles with the same selection to move the reflected lines across a join.

Send `bodysheet NEW_FOLDER S az el [referenceS|- [range [size]]]` alone to write `zebra.png`, `lines.png`, `curvature.png`, `sections.png` and `review.json` to a new sibling folder. The default size is 512 pixels square, with a range of 64–1,024. The curvature image estimates signed normal change on the visible skin. The sections image shows world-height contours. Supplying a reference adds `deviation.png`, which compares frontmost orthographic depths at shared pixels. Red is toward the eye, blue away, violet only in the selection and gold only in the reference. The default color range is ±3 mm.

- `bodydeviation S reference [tolerance]` measures unique test vertices to the nearest triangles of one reference object, with a default tolerance of 0.2 mm. It gives a one-way distance and the worst witness in world space.
- `bodycomb id u|v row [gain [offset]]` reports signed normal curvature in inverse meters, the peak station and world-space base and tip of each whisker. The default gain is 10 mm per inverse meter. Pick a row that does not cross an aperture. Offset pages through 96 interior stations at a time.
- `bodysection S datum [offset]` intersects meshes with the datum plane and reports unique segments, length, open ends, branches and coplanar face count. Offset pages through 96 segments at a time.
- `clipreport camera [threshold]` counts pixels reaching the threshold in any channel or all channels in the saved-camera PNG, including the background. The default is 254 on an 8-bit scale. This checks display clipping after rendering.

## Modular game environments

This chapter is about halls built from linked bays. For landscapes, villages and streets, and for shipping them to Roblox with collision and a spawn, see [whole maps](#whole-maps).

**Build the route first.** Leave space to move, frame one destination and check its silhouette from player height. Repeat structural bays, then vary a few of them. Use a clue twice, once in a picture and once as a prop the player can find. Contrast warm, familiar shapes with a dark recess for an eerie scene.

### Enter Mossbell Station

On a blank project this MCP call builds a three-bay amusement railway station and returns the view from the entrance.

```json
{"code":"start kit lobby hall theme=play wear=2;lighting studio 19","preview":{"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}}
```

After framing the entrance use `viewpoint 0,-3.45,1.5 0,2,1.9 55` and `"preview":"view"` to keep this camera as the room changes. Open `examples/mossbell.forge` or `examples/mossbell-night.forge` for a complete scene. Press V to return to the entrance.

The runner leads through a lit arch toward a carriage across the platform. A toy version of the train on the poster sits below the ticket window. Look closely at the torn tickets, bell and clock with a second call.

```json
{"code":"bounds lobby.booth.*","preview":{"eye":[-0.84,-0.97,1.2],"target":[-1.87,2.34,1.47],"fov":62}}
```

`kit ID hall` accepts the standard `at`, `yaw`, `scale`, `palette` and `accent` kit options. Use a new prefix of up to 32 characters. A collision with `ID.*` objects, materials or effects rejects the batch. The saved history stores just the kit statement for the entire assembly.

| Option | Result |
|---|---|
| `bays=3` | Choose 1–8 linked bays, each 2.4 m long and 6 m wide. The hall runs along +Y from an open entrance at −1.2 × bays to the goal at +1.2 × bays. The slab top is at Z = 0. |
| `theme=plain` | An open-top corridor with wall panels, inset windows, exterior vents, a marked runway and a framed exit. Use `palette` to set the finishes. |
| `theme=play` | Mossbell Station adds a ribbed vault, fluted columns, pendants, an illustrated marquee, ticket booth, luggage, toy train and a 2.4 m platform beyond the arch. Built-in textures set the main finishes. The palette accent colors the entry light and platform lamps. Use `help mossbell` for materials. |
| `wear=0` | No extra damage. `wear=1` adds localized paint chips and dropped tickets. `wear=2` also boards selected windows and adds loose trim and hanging wire. The layout is deterministic. |
| `lights=on` | Both themes include `ID.goal` and `ID.entry`. Play also adds `ID.window`, `ID.art`, `ID.beyond` and one `ID.globeN` per bay. Total point lights are 2 for plain or 5 + bays for play. Ranges scale up to 16.8 m. `lights=off` omits point lights. The kit leaves the scene lighting mode unchanged. |

A 2 m wide central path has 2.5 m of clearance above the floor markings before scaling. In play it continues 1.9 m beyond the arch to the stationary carriage. The platform opens on both sides. Doors, lamps and props are static meshes. Verify player collision and movement in the game engine. To join equal three-bay **plain** halls end to end, offset the next center by 7.2 m along +Y before rotation and scale.

### Edit a single bay

- `links lobby.b0.left.panel` identifies panels sharing that source mesh. Reshape the source to change the entire run. Use `unlink` on a copy before changing its geometry independently.
- `trial delete lobby.b0.left.wear.*;require` clears the first left damage cluster. Each cluster has independent links.
- Replace the poster with a portrait PNG beside the document using `mat travel FFFFFF 0 .65 travel.png;paint lobby.exit.poster travel`. The artwork boxes already show a full image per face. Apply `uv ID 3 2` once on a new sharp box for the same layout.
- `fxcheck lobby.goal .5 0 15` estimates the exit light's visibility from a fitted shot. Change one light with `fxedit lobby.entry tint 719BFF`. When translating the assembled kit, move lights separately with `fxedit lobby.* move DX DY DZ`.
- Use `studio_check` before `studio Folder`. The Studio package includes local lights. A standalone GLB carries the geometry and materials.

### How the artwork travels

The two Mossbell examples use twelve original image textures. Gemini in Antigravity CLI generated the source artwork with its native Nano Banana tool. The surface atlases are split into individual images. The images are compiled into the program and decoded on first use. Reopening, rendering and exporting require no network calls or API key.

- `mossTeal`, `mossBrass`, `mossIvory`, `mossWood` and `mossCarpet` finish the building and its props.
- `mossSign`, `mossPoster`, `mossTicket` and `mossValley` provide the handoff ticket, lettering, illustration and window landscape. A fresh, sharp box has a 3 × 2 layout. Use `uv sign 3 2` to fill each face with the complete image.
- `mossPile`, `mossKnit` and `mossShoe` give Moss a soft coat, knitted scarf and worn leather. Tint the pile and knit with the `mat` color. For example, use `mat scarf B93316 0 .8 mossKnit`.

The example textures are part of JoltCAD's project materials. For your own published game, use your own artwork or obtain permission under the project license.

## Surface refinement and triangle budgets

Use `catmull` on box-like control cages, `subdivide` on triangle meshes and `shade` for a shading change alone. Build the detailed source before reducing it. Review the reduced silhouette and UVs, then unwrap, paint, bind and animate. Separate files for the master and the export variant make it easy to revisit the budget. JoltCAD operates in local mesh space, so design at the final proportions before a nonuniform scale.

### Quick character workflow

This batch takes a rounded textured form from 9,024 to 36,096 triangles, then reduces it to the 20,000-triangle character default. It runs as an automated integration test.

```text
mat cloth D58142 0 .62 linen
sphere suit .42 96 48 :cloth
subdivide suit
character suit
require 20000
```

Use `inspect suit` for the result and preview front and side views. `character` operates on one selected object. The default applies when you explicitly use this command. Creation, rigging and export do not silently decimate. For multiple body pieces, budget each by screen area and joint movement. Finish with `require` for a total-scene triangle limit or `studio_check` for the Studio per-part report. The native Studio exporter can partition dense geometry when keeping surface detail is more important than reducing draw calls.

### A whole model inside a limit

```text
budget * 5000
require 5000
```

`budget S N` brings the selection to at most N triangles, from 4 to 2,000,000. It never goes over. Model in full detail first, then call it once, last, on everything. Names, transforms, joints, skin weights and clips stay. Parts that move with a joint keep moving with it.

Every part offers coarser versions of itself, measured by how much of the visible surface would be wrong. Round parts get evenly divided shapes. Small parts can move into the picture of the surface under them. Spokes, chains, grilles and railings can become flat see-through pictures. Leaves, fur and scales are thinned evenly and the rest grow. Parts that sit on or in each other, such as tire, rim and hub or a cab and its windows, can share one closed skin, and then the windows are painted on. Linked copies stay linked. The triangles then go where they are seen. A part that has no place left is named in the reply:

```text
* 21954 to 2998 triangles of 3000, 36 small parts moved into the picture under them, 1 grown into the part they lie on, 10 left out (d.claw.fl4, ..)
```

| Option | Meaning |
|---|---|
| `texture=1024` | Largest side of a baked picture. `128` with `style psx` for a PS1 look. `off` keeps plain materials and uses no pictures, card pictures too |
| `sheet=needed` | Bakes a picture only where detail would be lost. `sheet=all` puts every part on one picture and the see-through cards on a second, which gives one image to repaint with an image generator and one material in the engine |
| `cards=on` | `off` keeps geometry everywhere |
| `focus=head*:4` | Counts errors on these parts four times |

Usual limits:

| Look | Triangles |
|---|---|
| PS1 | 300 to 800 for a prop, 500 to 1,500 for a vehicle |
| Low poly, mobile | 1,500 to 5,000 |
| Game ready | 8,000 to 20,000. Roblox takes 20,000 for each mesh |
| Hero close-up | 50,000 and more |

`card S` makes the flat picture by hand: `card wheel.spokes* sides=2`. Without `axis=` it looks along the thinnest direction.

Below a few hundred triangles a model of many separate parts loses some of them. Say what matters with `focus=`. `decimate` reduces one part and keeps its texture coordinates, but its seams set a lower bound. MCP batches switch to `budget` when a `decimate` cannot reach its number.

### Commands

| Command | Behavior |
|---|---|
| `subdivide id [levels=1 [crease=180]]` | Smooth the triangle mesh with 1–6 Loop subdivision steps. Each step multiplies triangle count by four. The input must fit the resulting scene limit of two million triangles. The crease threshold is a dihedral angle in degrees from 0 to 180. At 180 all edges smooth. Lower values protect edges sharper than the threshold. For instance, `subdivide housing 2 45` keeps square corners on a box. |
| `catmull id [levels=1 [crease=180]]` | Catmull-Clark subdivision, 1–6 levels with the same crease angle and scene limits. Recovers eligible coplanar triangle pairs as quads and treats the remaining triangles as three-sided faces. The first level produces four to six times the source triangle count. Each additional level inside this command multiplies by four. Prefer one multilevel invocation to repeated calls, because the mesh stored between commands is triangulated. |
| `decimate S target\|50% [polish=1]` | Reduce a part to an integer upper bound of 4–2,000,000 triangles, several parts to that many together, or with `50%` each to that share of what it has. Leaves and other open cards are thinned card by card and the rest grow a little. Of several parts, one whose seams allow no less goes as far as it can and is named. Each valid collapse removes two triangles, so odd budgets round down when reducing. If already under budget, retain the original mesh without changing its normals. |
| `character id [target=20000 [polish=1]]` | The same reduction with a per-object default budget. Use `character head 6000` for a smaller part. The operation does not invent a character, retopologize into quads or bind a skeleton. |

Each operation replaces the named mesh only. Existing copies keep their original geometry. Object transform, material and texture image stay in place. Set polish to 0 to keep the exact normals on surviving vertices. Set it to 1 for an angle-weighted normal pass after reduction. This step blends 35% of the rebuilt smooth normal into the surviving one when they agree within 60°. It respects split normals, smooths across matching UV-seam normals and never moves a vertex.

### Behavior and safeguards

- **Connectivity.** The engine welds positions by exact float value for adjacency, including signed zero. It keeps UVs and normals as separate corner attributes. Input and output require closed, consistently wound meshes with one cycle around each geometric vertex, finite attributes and noncollapsed geometry and UV triangles. Validate booleans and UV transformations before refinement.
- **Catmull-Clark.** A pair must share a long diagonal, agree on normals and UVs at both endpoints, and form a convex quad in geometry and UV space. Recovery is greedy in index order. Face points average corners, smooth edge points average endpoints and adjacent face points, and vertex points use (F + 2R + (n − 3)P) / n with mean face point F, mean edge midpoint R, original position P and valence n. Child faces are quads until the final triangulated result. A box benefits from this rule because it avoids the diagonal bias of smoothing its triangle cage. Recovered quads may differ from an original Blender cage.
- **Loop and creases.** Smooth interior edges use the Loop 3/8, 3/8, 1/8, 1/8 stencil. Creased edges use midpoints. A two-crease vertex uses 3/4 of its original point and 1/8 from each crease neighbor. Corners with three or more creases stay fixed. The engine recomputes creases at each level. UVs interpolate linearly on each triangle and keep seams. Normals are angle weighted over smooth fans. Long, thin triangles can force a local fallback toward a straight midpoint split to preserve winding. Smoothing can shrink the shape, particularly a very coarse cage. Check `bounds` after it.
- **Reduction.** The Rust reducer ranks directed edge collapses by accumulated double-precision plane quadrics, with penalties for length, normal change and UV displacement. Surviving positions and UV pairs come from the source. It checks the two common neighbors, minimum valences, compatible UV and normal splits, geometric and UV winding, sliver risk and local changes in UV area per surface area. A collapse may merge along a seam when its two sides have matching destinations. An unmappable UV or normal fan stays protected. Extremely high-valence endpoints above 1,024 corners are skipped. If no legal reduction reaches the requested budget in 64 passes, the error reports the remaining count and rolls back the batch.
- **Quality limits.** Decimation is lossy. Vertices, silhouette detail and interpolation can change. A seam can move along its contour. There is no global Hausdorff bound, self-intersection proof, baked detail recovery or animation-aware joint weighting in this reducer. For critical deformation areas, preserve extra loops, preview extreme poses and spend more triangles there. A lower budget with visible damage is a reason to raise it, retain the original and split at export, or revise the source.

Run `cargo test --release --test optimization -- --nocapture` to reproduce geometry, UV, winding, volume, crease and topology checks. Timings cover mesh operations only and vary with hardware and concurrent work.

### Static delivery levels

Send `lod SELECTOR NEW_FOLDER 1200 500` as a standalone session command for two GLBs, Level0.glb and Level1.glb. Each target is a per-mesh triangle ceiling. Supply one to six targets. Every level is computed from the original selection, with shared buffers reused within each level. Invalid topology or an unreachable target fails the entire folder. This command preserves the source and placements. It accepts static geometry without effects. Choose levels in the game using device and distance tests.

## UV atlases and AI texture painting

JoltCAD can unwrap a selection into one square UV atlas, transfer its existing base colors onto that atlas, and prepare aligned images for painting. The image generator runs separately. JoltCAD neither contacts a provider nor sends it your files.

### A complete texture round trip

Use an empty scene for this example. Each JSON line is a separate set of arguments for the `joltcad` tool. For ongoing work, include the latest `rev` on writes.

```json
{"code":"mat clay AC623E .12 .46;box body 2 1 1 .08 4 :clay;copy body lid @0,0,.59;scale lid 1.02 1.02 .15;unwrap * 1024 4;require","preview":[28,20]}
{"code":"uvkit * PaintKit 1024 4"}
```

Use an image editor or an AI image-editing tool with `PaintKit/base.png` as its source. Send `guide.png` and `mask.png` as aligned references and add your art direction to `prompt.txt`. For a small feature, use `parts.png` and its color key to identify the part. Save the returned square, opaque, 8-bit sRGB PNG as `paint-v1.png` beside the .forge document. A host with file and image tools can perform this step locally. Keep binary data out of the model's text context.

```json
{"code":"paintmap * paint-v1.png 4;require","preview":[28,20]}
{"code":"stats","preview":[-135,15]}
```

Compare the front, back and seam locations. Use a fresh filename when revising the image. The document replays references to external textures, so keep all referenced versions. For a dry run without an external editor, copy `PaintKit/base.png` to `paint-v1.png` unchanged. The selected objects should look identical after this step when the same packed layout, resolution and padding are used.

### Commands

| Syntax | Behavior |
|---|---|
| `unwrap S [size=1024 [padding=4]]` | Replace the selection's UVs with a shared atlas. Reproject current albedo through the triangle corners, apply the original linear tint, encode as sRGB and bleed the borders. Keep each object's metallic and roughness factors. Construct new white-tint materials sharing the atlas image. |
| `uvflip id u\|v\|both [index ...]` | Reflect the specified UV islands about the centers of their individual UV bounding boxes. U mirrors left to right, V mirrors top to bottom. Omit indices to reflect every island of this one object. |
| `uvkit S folder [size=1024 [padding=4]]` | Standalone. Write a new sibling directory with the seven files below, without changing the document. Uses current UVs. Does not perform an implicit unwrap. |
| `./joltcad uvkit IN.forge 'S' NEW_FOLDER [size [padding]]` | Same output from the CLI. Replace S with an ID or selector. Quote any wildcard for the shell. |
| `paintmap S texture.png [padding=4 [size]]` | Supply size to reject a resized image. Replace base color on selected objects with the painted image using their current UVs. Clip to the selected islands, then extend their edge colors. Preserve geometry, transforms, metallic and roughness. Texture must be a sibling of the document. |

S is an exact ID, a prefix ending in a star, or `*` for all objects. Every selected instance receives separate space in the atlas. For intentionally repeated textures, unwrap one object before copying it. Select that source alone when generating a kit. Copies remain separate objects, so a later paint operation on one object does not automatically propagate to the others.

Size is an integer square side of 64–4,096 pixels. Padding is an integer 0–32, strictly less than half of size. It controls the border around each island. The unwrap aims for at least twice that distance between charts. Use the same selection, size and padding throughout. `paintmap` takes size from the PNG, so verify its dimensions against the manifest. A different resolution changes edge sampling and the effective border width.

### Files in the kit

| File | Purpose |
|---|---|
| `base.png` | Unlit RGB albedo, including tint. This is the image to edit. |
| `guide.png` | Colored parts, UV triangle edges and darker silhouettes. Keep this reference layer out of the finished texture. |
| `mask.png` | White marks selected surface samples. Black marks the background. Convert this to the editor's selection convention when needed. |
| `parts.png` | Exact RGB labels for the selected object IDs. Sample without interpolation. |
| `normals.png` | World-space normal directions encoded as RGB for orientation. This is a reference image and cannot serve as a tangent-space material normal map. |
| `manifest.json` | Object and island coverage, inclusive pixel bounds, mean normal directions, part color keys and count of unsampled islands. Coordinates start at the top left. Fetch only relevant entries for large assemblies. |
| `prompt.txt` | Editing instructions with the requested resolution and alignment requirements. Add the specific desired material and design. |

### Fixing the orientation of painted details

To correct a reversed motif, look up the matching part in the manifest. Each entry under `objects[].islands[]` contains a zero-based `index`, local to the object. Indices follow the first triangle encountered and can change after mesh edits. `bounds_inclusive` gives the painted extent as left, top, right and bottom in pixels. Ignore bounds of islands with zero pixels.

For example, `uvflip parcel v 2 4` flips the vertical direction on islands 2 and 4 of parcel. Run this after unwrapping and before the next `paintmap`. The operation changes UV coordinates and leaves the image file alone. A reflected irregular island can overlap a neighbor in a tightly packed atlas. If a new overlap appears, undo the edit and adjust the artwork instead. Regenerate the kit under a fresh folder name after UV edits.

### Technical behavior and checks

JoltCAD uses the Rust uvunwrap chart solver with the parallel feature. It merges obsolete UV splits at matching positions and normals, respects the mesh's transformed scale for texel density, and charts each selected part independently. Charts rotate for packing. For large selections or resolutions the faster row-based packer is used. A multi-page result fails with a suggestion to increase resolution, reduce padding or select fewer objects. UV seams can change the vertex count. The original ordered triangles, positions and normal vectors are retained.

The baker reads original UVs at matching barycentric coordinates. It samples repeating RGB images bilinearly in linear light. Samples at texel centers use a half-open edge rule. A second pass reserves uncovered texels for subpixel triangles. The edge bleed grows in simultaneous eight-neighbor rings. Background outside these rings is black. On an unchanged packed atlas, the kit copies full-resolution albedo pixels directly to avoid another interpolation pass.

Finish subdivision, decimation, shape edits and boolean cuts before creating the kit. Changing the UVs or repeating the unwrap after painting may invalidate alignment. Save the original high-resolution scene separately. Repacking and resampling cannot preserve unlimited detail. Unwrap detailed parts separately if the shared atlas gives them too few pixels.

Overlapping texel centers, UVs outside 0–1, collapsed UV faces and objects with no covered pixels cause an error. Subpixel overlaps can still escape a raster check. Review `unsampled_islands` and tiny island bounds in the manifest. Increase resolution for fine lettering. AI image editors can move or redraw details inside the mask. JoltCAD clips the background but cannot infer the correct position of a misaligned design. Check seams on the rendered model and again in the target engine.

### Surface maps

Use `maps MATERIAL normal.png rough.png metal.png` after defining a material. A dash omits that input. The command replaces all map slots except base color. Normal input is linear tangent-space RGB with positive green pointing up. Roughness and metalness use the red channel or a grayscale image and replace the corresponding factor with 1. Both scalar images must have matching dimensions. Absent channels use the current scalar factor. Redefine the material to reset its factors. The same sibling file and texture budget rules apply as for base color.

`wear MATERIAL SEED SIZE AMOUNT` generates tileable-coordinate color, normal and metallic-roughness textures for a plain material. Use an unsigned 32-bit seed, power-of-two size 64–2048 and amount 0–1. UV scale controls the size of scratches and grime. The result is deterministic for fixed inputs. Repacking with unwrap transfers data channels in linear space, reorients tangent normals and pads islands.

`bake LOW HIGH SIZE CAGE [PADDING]` projects the high mesh onto the low mesh's nonoverlapping UV islands in the rest pose. Use overlapping objects in world coordinates. Each ray starts CAGE meters above the receiver and travels twice that distance inward. A miss or outward-facing mismatch aborts. The low object receives a new material. Remove the source from a delivery copy to avoid exporting both meshes.

```text
box receiver 1 1 1
box source 1 1 1 .01
unwrap receiver 128 4
bake receiver source 128 .05
delete source
require
```

## Paint a unique prop or reuse a wall texture

Use `help texture` for a fixed layout and `help trim` for a repeating strip. Choose the representation before making copies. A unique prop gets individual space for each face. Repeating trim deliberately reuses UV space, so keep a separate source if you also need a unique atlas.

### Check an AI-painted texture

For a single prop named `parcel`, send each line separately. Supply the current revision on writes.

```json
{"code":"unwrap parcel 1024 4;require"}
{"code":"uvkit parcel Kit 1024 4"}
```

Use an external image editor such as Nano Banana 3 with `Kit/base.png` as the image to edit. Provide the kit's prompt, guide and mask. Keep the islands in place and the guide lines out of the result. Request a flat color image with no highlights or shadows. Save the original-size opaque PNG as `paper-v1.png` alongside the scene. No image generation service is invoked by these commands.

```json
{"code":"trial paintmap parcel paper-v1.png 4 1024;seamcheck parcel;require","preview":"model"}
```

The last argument of `paintmap S image.png [padding=4 [size]]` optionally requires a square image of that exact side in pixels. This catches resizing. Inspect the printed motif for shifts and backwards lettering as well. Review the side and back before accepting the trial.

`seamcheck S [max_delta]` is read-only. For each matching pair of geometric edges with different UV endpoints, it compares corresponding colors on both sides of the cut. It samples just inside the triangles, up to one texel from the edge. The sampler uses the viewport's repeating bilinear filter, base color and tint. It excludes lights and surface response maps.

- `seams` counts UV cuts between triangles. `samples` counts paired points, 3–32 per edge based on the longer side in pixels.
- Each sample compares the largest absolute difference across red, green and blue in 8-bit sRGB. `peak` and `mean` summarize those differences. A nonzero peak includes the object, two zero-based island IDs and two top-left-origin pixel locations to inspect. The island IDs match the kit when the UV layout is unchanged.
- Optional `max_delta` is an integer from 0 to 255. A higher peak rejects the batch. Use a guard on a known continuous surface, for example `seamcheck parcel 20`. Intentional borders, shadows painted into the source and fine patterns can all produce high readings. Sampling can miss a narrow flaw.
- Select textured, closed meshes with valid UVs. The query rejects open, non-manifold or inconsistently wound edges, collapsed UV triangles and selections without comparable cuts. It measures within objects. Copies with identical mesh storage and material are scanned once. The limits are 262,144 triangles across distinct mesh and material combinations and two million paired samples.

### Reuse architectural trim

Make a sheet of horizontal strips that tile left to right. Use the same strip layout for clean and worn versions, with matching borders for all associated surface maps. This example needs two sibling PNGs with four equal rows. Map the second row to a wall, repeat three times per UV island, then change the finish on one linked copy.

```text
mat clean FFFFFF 0 .6 clean.png
mat worn FFFFFF 0 .7 worn.png
box wall 3 .25 1
trim wall clean 1 4 3
link wall bay @3,0,0
paint bay worn
require
```

`trim S material row rows [repeat=1 [padding=2]]` assigns the material and remaps each current UV island's bounds independently. U spans zero through `repeat` (0.01–4096). V spans the selected row, counted from zero at the top. The base texture height must divide evenly by the number of rows. Padding specifies the unused pixels on each vertical side of the row. Leave at least two usable pixels. The extremes land on texel centers so linear filtering stays inside the band. Use extra gutters for lower-resolution mip levels.

The same UVs drive all surface maps. Set the horizontal repeat for the asset proportions and check corners at game distance. Remapping replaces the previous UV scale and offset, keeping mesh positions, normals, indices, sockets and skin data intact. Change just the material with `paint` to switch finishes. Use `trim` before linking, or select each complete linked family with a prefix such as `wall*`. An incomplete family fails before any edits. Up to 262,144 unique source triangles are mapped per call.

#### Trim an entire linked hall in one edit

Use `@id` in place of the selection to target a source and every object linked to it. Name either the source or a linked copy. `links id` lists the affected members. Independent copies, unlinked parts and neighboring geometry keep their old materials and UVs. This selector needs an exact ID. The family receives one shared mapping and material, so apply individual finish variations afterward.

In a blank project, with matching two-row clean and worn sheets beside the scene, this maps the second band onto all six lower wall panels and weathers only the middle left panel.

```text
kit H hall
mat clean FFFFFF 0 .6 clean.png
mat worn FFFFFF 0 .7 worn.png
trim @H.b0.left.panel clean 1 2
paint H.b1.left.panel worn
links H.b0.left.panel
require
```

For a production example of interchangeable trim sheets, see [Roblox Creator Hub’s Beyond the Dark architecture study](https://create.roblox.com/docs/resources/beyond-the-dark/building-architecture). The JoltCAD hall is original geometry. Supply texture sheets you own or have permission to use.

## Physical texture authoring and review

Use `uvcheck` to separate distortion from inadequate sampling. Use `tilemap` or `stripmap` for repeated images. For unique artwork, keep the active UVs or run `unwrap` first. Bake masks and inspect the results before installing a permanent composite.

Every `texkit` command runs alone and writes a **new sibling folder**. It leaves the revision and current image untouched. Run one command through the client, or pass it as a quoted string to `./joltcad run asset.forge`. Source PNGs are versioned sibling files. Keep them beside the replayable document, including projection images, stencils and masks. There is no network step.

Here `S` selects an object, a prefix such as `Blade.*`, or `*`. An `id` is one object. Coordinates start at the top left of the image. Positions are in world meters unless noted. Angles are in degrees. Texture bake sizes are square integer sides of 64–4096 px. Padding is 0–32 px and below half the side length. Painting, projection receivers, cavity bakes and repairs require nonoverlapping UVs within 0–1. Operations on a single material require an object without per-face material overrides.

### Measure and control physical scale

```text
uvcheck S [size=W[xH]] [set=0] [scale=1] [limit=1.25] [min=1] [grain=equal|u,ratio|v,ratio] [band=z,min,max] [normal=y,.65] [island=id] [strict]
tilemap S repeat_mm[,v_mm] [frame=object|world|surface] [anchor=x,y,z] [angle=0] [offset=u,v] [set=0]
stripmap S repeat_mm[,v_mm] [axis=z] [seam=0] [anchor=seam|segment] [angle=0] [offset=u,v] [set=0]
tilemap S freeze
stripmap S freeze
uvset S save|use|drop channel
```

`uvcheck` can inspect a saved channel with `set=1` without activating it. It measures the singular values of the differential from physical surface distance to image pixels. The stretch ratio is the larger divided by the smaller. The median and p95 use clipped surface area as weight. The eight worst islands include a representative face and the maximum sampling direction in world XYZ. A collapsed face or p95 above `limit` flags stretch. Intentional directional grain such as `grain=u,5` permits five times as many pixels along U as V and keeps the uncorrected `raw_p95` visible.

The density in texels/mm is the square root of sampled UV pixel area divided by physical area. `minor_p05` measures the fifth percentile of the least-sampled direction. A value below `min` flags low density separately. Append `strict` to reject either warning and roll back a batch. The default dimensions come from the first available material map, falling back to a reported 1024 square. `size=2048x1024` overrides them. `scale` multiplies both dimensions for an external repeat factor. `band=z,.61,1.01` clips against two world planes. `normal=y,.65` accepts both faces with absolute normal Y at least .65.

`tilemap` accepts millimeters per repeat, optionally distinct U and V periods. `object` projects onto dominant object planes after scale. `world` locks the projection to world planes. `surface` uses each triangle's orthonormal frame and can introduce seams between noncoplanar faces. The anchor is in the chosen frame in meters. Offsets are in repeats. For a 512 px tile at 8 texels/mm use `tilemap steel* 64`.

`stripmap` expects complete ordered rings on parallel stations along the given local axis. Each pair of consecutive rings must have matching numbers of corresponding vertices. U follows cumulative distance around the section. V follows accumulated mean rail length between stations. The seam is a zero-based ring start. A numeric anchor places U zero at the midpoint of that segment counted from the seam. End caps use planar projection. Split off branching sections and poles. Set `angle=90` to turn the grain.

Live set 0 compiles into ordinary UVs for preview and export. It responds to scale, supported geometry edits and copies. World mapping also responds to movement and rotation. Freeze retains the coordinates. Explicit local UV edits and painting end live remapping. Use a separate selection for a fixed decal. A nonzero `set` stores a snapshot without replacing active artwork. Channels 1–7 can be saved, activated or dropped with `uvset`. Rebuild saved channels after changing local geometry. The project limit is six million saved UV corners.

#### Scale review

```text
texkit review S NEW_FOLDER [ppi=96] [center=x,y,z] [axis=z] [equal=texels_mm] [scale=1] [band=z,min,max] [normal=y,.65] [frame=strip|surface] [anchor=seam|segment] [seam=0] [angle=0] [offset=u,v] [grain=equal|u,ratio|v,ratio] [aniso=8] [shade=lit|flat]
texkit flat S NEW_FOLDER [size=768] [axis=z] [aniso=8]
```

Review uses a square repeating image on each selected part. The sheet shows the full assembly with its existing mapping, then three temporary mappings at measured density, 8 and 16 texels/mm. Override the first target with `equal`. Each column shows front, 72° grazing, reverse and positive-axis tip crops. `manifest.json` records periods, areas, densities and crop centers. For a real-size check, supply the actual display or print resolution in pixels per inch and view at 100%. Verify the 10 mm ruler. The fitted overview has its own scale. The flat kit writes four unlit geometry views with tint and albedo only, useful for checking baked color without ambient occlusion or specular lighting.

For the Moonsteel study, assign the original 1024 px tile to the blade material. Check the selected ground faces and inspect a temporary comparison before committing a remap.

```text
uvcheck Blade.Whet* size=1024 scale=1.2 band=z,.61,1.01 normal=y,.65
texkit review Blade.Whet* ScaleStudy scale=1.2 band=z,.61,1.01 normal=y,.65 anchor=1 offset=.5,0 ppi=110 center=0,0,.775
stripmap Blade.Whet* 153.6 anchor=1 offset=.5,0
uvcheck Blade.Whet* size=1024 scale=1.2 band=z,.61,1.01 normal=y,.65 strict
```

The example retains the audit's external 1.2 repeat multiplier. For an unscaled 1024 px tile at 8 texels/mm choose 128 mm and leave `scale` at 1.

### Seams, islands and UV budgets

```text
uvislands id [offset]
uvname id island name|-
uvpin id vertex ... | clear
uvseam id face,edge ... | clear
uvcut id [du dv]
uvstitch id stationaryFace,edge
uvedit id island align u|v face,edge
uvedit id island straighten v0 v1 v2 ...
uvedit id island relax iterations
uvedit id island move du dv | rotate degrees | mirror u|v
```

`uvislands` lists up to 24 charts, their first face, corner indices and UV bounds. Use zero-based triangle, vertex and edge indices. Edge 0 runs from triangle corner 0 to 1, edge 1 from 1 to 2 and edge 2 from 2 to 0. Give a chart a nonnumeric name with `uvname`. A local split keeps the name on the fragment with the first face. Replacing geometry clears stale names and pin indices on that part. Remove one name with `-` before joining two named charts.

Mark a complete dividing chain of edges with `uvseam` and run `uvcut`. New pieces move by successive multiples of the supplied offset, defaulting to +1 U. Repack before a unique-image bake. For a cylindrical seam use `stripmap seam=` with a segment number. `uvstitch` keeps the requested face fixed and matches the neighboring island's edge. `align` turns the given edge toward increasing U or V. `straighten` projects the listed vertices onto the line through their endpoints. `relax` performs 1–100 spring iterations using physical edge lengths. Pins hold coincident UV corners still. Folded or collapsed results are rejected.

```text
uvdensity S group multiplier
uvreserve id island on|off
uvbudget S size texels_mm [set=1] [padding=4] [mip=0] [pages=1] [keep=on] [overlap=reject|identical] [tiles=off]
uvpack S size texels_mm [same options as uvbudget]
texkit pages S NEW_FOLDER [set=1]
texkit channels S NEW_FOLDER [sets=1]
```

Assign named density groups per selection. Changing a multiplier updates every member of that group. Then check `uvbudget`. It reports pages, coverage, waste, under-resolved islands with a triangle below one pixel of area, retained placements and stacked charts. `uvpack` stores the result on a secondary channel, keeping the original visible. Pass the whole intended set on updates. Compatible previous rectangles are kept when they still fit. Reserve an island **after** the first pack to require its previous rectangle. Disable `keep` to free all unreserved placements. Each side has at least `max(padding, 2^mip)` pixels of gutter, with `mip` from 0–5. The page count is a maximum of 1–64. `overlap=identical` permits only copies sharing the mesh, material, absolute scale and density.

`texkit pages` transfers base color, roughness and metallic values onto the packed charts, including scalar factors on materials without images. It also transfers tangent normals when present. Inspect the per-page masks and visible pixel counts. The manifest includes a zero-based page index for each triangle and the source of each stacked copy. If a stacked object changes material or scale, repack before writing pages. Separate pages use page-local 0–1 coordinates. With `tiles=on`, the UVs include ten-column tile offsets and base PNGs start at 1001. Use the manifest and a compatible tile shader for multiple pages. A page pass accepts up to 262,144 triangles, 16,384 islands and 64 million page pixels.

`texkit channels` exports a static `channels.glb` from current geometry and materials. `sets=2,1` writes active UVs as TEXCOORD_0, set 2 as TEXCOORD_1 and set 1 as TEXCOORD_2. The writer splits shared vertices at secondary seams on a private copy. Materials still sample set 0. This UV transfer omits skin, animations and effects. Use ordinary `export` for the full animated asset with the active channel.

### Cavity masks and tangent normals

```text
texkit cavity S NEW_FOLDER size radius_mm [recess=.55] [ridge=.18] [falloff=2] [padding=4] [composite=off]
cavity S size radius_mm [recess=.55] [ridge=.18] [falloff=2] [padding=4]
cavity S off
tangentcheck S [strict]
tangentfix S
normaly S flip
```

The cavity pass measures signed changes in geometric face normals across shared edges. Each texel receives the contributions of nearby, similarly facing creases on its connected shell. The physical radius is in millimeters. Contributions decrease as `(1 − distance / radius)^falloff`, weighted by the covered edge length and turning angle. Open edges and flat triangles contribute zero. Mirroring, hard normals, UV splits and face shading do not change the physical sign. Inconsistent winding and nonmanifold edges are rejected.

The kit writes sRGB `base.png`, linear grayscale `recess.png` and `ridge.png`, original `coverage.png`, and a manifest. The masks extend by the requested padding. Use `composite=on` for an additional sRGB preview. Each strength is 0–1. Falloff is 0.1–16. A single linear-light adjustment combines the two signed contributions. Use **either** base plus masks for relighting **or** the composite alone to avoid double shading. Compare with `texkit flat`.

`cavity` installs the composite. Repeating the command on that result starts from the retained original. `cavity S off` restores it while the composite is still active. Copies and mirrored instances retain the original even when the composite is visible. Turn cavity off before painting or repairing the source. Original data counts toward the scene texture budget.

Rebaking the same selection keeps its generated material ID when every user of the composite is selected. A partial edit leaves other copies on the old image. Removing the bake or the last paint layer restores the original ID if it is still free or still names the original finish. If another object has claimed that ID for a different finish, the restored image gets its own binding. This protects the other object's material.

Normal-mapped GLB geometry includes a unit tangent and handedness. Positive tangent-space Y points toward decreasing image V. Mirrored instance transforms stay on nodes. `tangentcheck` counts mixed-handed vertices, negative world frames and collapsed triangles. `strict` rejects mixed handedness or collapsed UVs. `tangentfix` splits the mixed vertices. Repair collapsed charts separately. `normaly S flip` inverts the green channel once on selected normal maps and leaves the source material of unselected objects untouched.

### Project high detail onto a proxy

```text
bakepair name low high [cage=id] [group=name]
bakepair name off
projectioncheck pair|@group size distance_mm [back=mm] [range=mm] [padding=4] [samples=1|4|9] [rays=8] [skew=0] [backface=reject|flip] [channels=all]
texkit projection pair|@group NEW_FOLDER size distance_mm [projection options]
multibake pair|@group size distance_mm [channels=normal,color,roughness,metallic] [projection options]
```

The receiver is one low object. `high` resolves a selector into up to 256 source IDs at definition time. A custom cage must match receiver triangle order and corner correspondence. For adjacent parts define separate named pairs in the same group. Each receiver samples only its assigned high geometry. A second acceleration tree counts where a closer neighboring part would have interfered.

The front ray distance and optional back distance are in millimeters. Back defaults to front. A cage limits the start to its corresponding point or the front distance, whichever is nearer. `skew` from 0–1 steers rays toward the receiver face normal. A regular 1, 4 or 9 sample grid shares contacts across channels. Reversed hits are flagged and rejected unless `backface=flip` is explicit. `range` defaults to twice the front distance and controls curvature, occlusion, bent normals and thickness. Use 1–64 hemisphere rays for occlusion and bent normals.

The review kit includes a PNG and a white-on-black miss map per requested channel, plus coverage, wrong-surface, filtered-neighbor and padding masks. The manifest lists source ID colors and missed face numbers. Increase cage clearance around the reported triangles. For isolated thickness misses, check the opposing surface and increase `range` beyond the full thickness. Inspect before installing. `multibake` rejects missed samples and supports the four standard material channels. Use `texkit projection` to retain any of the ten outputs.

| Channels | Encoding |
|---|---|
| `normal`, `bent` | Normalized tangent directions, XYZ mapped to 0–1 |
| `color`, `id` | sRGB albedo including tint, or exact source RGB label |
| `roughness`, `metallic`, `occlusion` | Linear scalar, white occlusion means fully open |
| `curvature`, `height` | Signed midpoint, brighter for convex or raised surfaces |
| `thickness` | Distance through the same source object divided by range |

Projection is bounded by the selected channels, samples and rays. A pass allows up to 524,288 source triangles, 224 MiB of map buffers per pair and 16,777,216 grouped output pixels. Reduce size, channels or samples if the estimate exceeds the work budget.

### Editable paint and registered repairs

```text
stroke id layer fill RRGGBB [options]
stroke id layer path RRGGBB radius_px x,y ... [options]
stroke id layer clone dx,dy radius_px x,y ... [options]
stroke id layer vertex vertex,RRGGBB ... [options]
stroke id layer project image.png x,y,z nx,ny,nz upX,upY,upZ width_mm height_mm [depth=5] [options]
stroke id layer hide|show|remove
stroke id layer opacity value
stroke id flatten
strokes id
```

Paint options are `size=512`, `opacity=1`, `blend=normal|screen|multiply|add`, `faces=0,1,...`, `island=name` and `stencil=mask.png`. A source image fixes the square image size. A blank surface starts from its material color. Masks intersect. Stencils use grayscale at the same dimensions. Path and clone strokes accept 1–256 pixel positions. A clone reads the underlying image at the destination plus the given pixel offset. Vertex colors interpolate over triangles. A projected decal uses a world-space center, outward normal and up direction, with physical dimensions and a depth tolerance in millimeters. Replay uses the part transform at placement time, so subsequent transforms keep the artwork fixed. Use a face mask for closely spaced parallel surfaces.

Repeat a layer name to replace that operation in place. The opacity control multiplies the brush opacity. The stack keeps a base image and compact replay arguments. Its limits are 64 layers, 64 KiB of arguments per stroke and 128 million layer pixels per object. Inspect with `strokes`. Flatten before a topology, base-image or UV change if you wish to keep only the current composite. Undo restores the previous stack and pixels.

```text
texkit repair id NEW_FOLDER rect=x,y,width,height [landmarks=auto|x,y,r|...]
texkit repair id NEW_FOLDER allow=mask.png [landmarks=auto|x,y,r|...]
texrepair id edited.png allowed.png [landmarks=auto|x,y,r|...] [shift=0] [seam=max_delta]
```

The repair kit writes the original sRGB pixels, UV coordinates, wire guide, object IDs, world normals, normalized world Y depth, coverage, allowed and protected masks, three reference views and editing instructions. Choose a rectangle or an exact black-and-white mask. Return an opaque RGB PNG with identical dimensions. Place both the edited PNG and an approved copy of `allowed.png` beside the document.

Automatic registration selects high-contrast patches. Or specify up to 16 landmarks with a radius of 2–16 pixels each, for example `landmarks=24,26,10|80,40,6`. Keep a margin of the radius plus eight pixels. The search compares normalized luminance patterns over offsets up to eight pixels per axis. It rejects ambiguous flat regions, correlation below .65 or displacement above the allowed 0–7 px. Only covered pixels marked pure white are copied. Supply `seam` for a final transactional `seamcheck` threshold. Prefer distinctive, unchanged landmarks outside the edit.

### Filter fine detail at distance

```text
texkit mips id NEW_FOLDER [alpha=mask.png] [cut=.5] [aniso=8] [steps=4] [gpu=off]
```

Use a square base texture. Normal, roughness and optional grayscale alpha inputs must have matching dimensions. The kit writes every level down to 1×1. Fractional box weights include odd-sized edges. Filtering uses alpha-weighted linear-light color, renormalized vectors and RMS roughness with unresolved normal variance. Alpha coverage at `cut` is preserved to the nearest representable pixel count. The CPU pullback uses trilinear filtering and 1–16 taps along the footprint's major axis. The review and flat kits also use this filter for square base textures. Choose 1–8 steps per doubling of camera distance. The manifest orders the pullback frames. Alpha composites over 18% gray in the CPU proof.

The manifest records each level's texture payload and the measured time for a 128×128 grazing sample frame. `gpu=on` requires a hardware adapter. It also measures a 256×256 color-texture draw for each level, reporting median encode, submit and fence time across five trials after warmup. Byte counts assume RGBA8 color and alpha, optional RGBA8 normals and R8 roughness. They exclude allocator overhead. These are texture measurements. Full-scene frame times depend on geometry, lighting and display resolution. The mip kit is a separate output. The ordinary viewer and GLB exporter keep their existing image paths.

## Review a surface under changing light

Keep color, relief and reflections separate. Light that is painted onto a surface stays still when the camera moves. For glazed timber, start with painted color and a high roughness value. Use a darker roughness map where hands rub the finish smooth. Keep paint and timber nonmetallic. Reserve a white metal mask for exposed metal. Use the same UV layout on each map.

### Try a material

Save the four images next to a blank project. Send the following calls separately. Use the returned revision on writes.

```json
{"code":"start mat varnish FFFFFF 0 .68 color.png;box desk 1.6 .8 .06 :varnish"}
{"code":"trial pbr varnish rough.png metal.png normal.png;pbrcheck desk strict","preview":"material"}
```

Inspect the brightest and darkest areas and the orientation of bumps. Confirm a satisfactory draft with `accept TOKEN`. Try `pbr @desk rough.png - -` for roughness only on this object.

| Command | Result |
|---|---|
| `pbr material rough.png metal.png normal.png` | Replace the three maps on a named material. All objects using it change. Each `-` clears that channel, falling back to the stored scalar or geometric shading normal. Redefining the material with `mat` clears maps. |
| `pbr @S rough.png metal.png normal.png` | Give just the selection its own materials. S is an object, prefix followed by `*`, or `*`. Linked mesh data stays shared. One override per distinct source material. |
| `materials name` | Reports the fallback factors, color texture size and the active map sizes. |
| `pbrcheck S [strict]` | Counts materials, reports the byte ranges `rough8` and `metal8` including fallback values, and checks normal maps and their UVs. The strict option aborts a batch with bad normal texels or collapsed UV triangles. |

All images use the same opaque 8-bit PNG rules as `mat`. Finish geometry and unwrap first. Clear the data maps before a new unwrap and recreate them for the new layout. Repainting the color with `paintmap` preserves the data maps. Keep source images together and use new filenames for revisions. Accepting a draft checks the referenced images again.

- **Color** uses sRGB. Light, shadow and highlights belong in the lighting pass.
- **Roughness and metalness** use linear grayscale data with 0 for smooth or dielectric and 255 for rough or fully metallic. If both images are supplied, dimensions must match. They replace the scalar factors.
- **Normal** uses tangent-space RGB with positive Y. A flat sample is `128,128,255`. Flip green for a negative-Y source. A world-space UV kit reference cannot serve as a tangent-space normal map. The check flags blue below 127 or a decoded length outside 0.9–1.1. It cannot detect all reversed details.

`"preview":"material"` produces a 640 × 512 sheet from one angle. The top row shows the same model at 13:00 and 18:30 with scene effects hidden. Below are grayscale roughness and metalness views, left to right. Check reflected highlights on worn edges. The preview leaves the saved scene unchanged. Solid mode ignores material detail.

### Subsurface light

Use `subsurface material weight radius_m [RRGGBB=FFFFFF]` on wax, resin or other translucent dielectrics. Try `mat wax FFD6A1;subsurface wax .6 .04 FF9966;box tile .5 .03 .5 :wax;light rim 0 .2 0 FFFFFF 1 2;lighting studio 17`. Weight ranges from 0 to 1. Radius ranges from 0.0001 to 100 meters. A zero weight disables the effect. Redefining the material resets it.

Classic and Studio preview use approximate backlighting. Solid ignores it. For `trace`, a ray measures the distance through the same closed object toward a light and attenuates the tinted light exponentially with thickness. This approximates single scattering. It does not simulate multiple scattering or refraction. The GLB material stores settings in `extras.joltSubsurface` for custom readers. Standard viewers and Roblox use the ordinary PBR material.

### Export and verify

The [glTF metallic-roughness specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#metallic-roughness-material) uses green for roughness and blue for metalness. JoltCAD packs both in one embedded PNG. A missing channel is white with its scalar factor preserved. The normal map travels separately. Viewers generate their own tangents, so check seams on mirrored parts.

The Studio package includes individual PNGs for the [Roblox surface channels](https://create.roblox.com/docs/art/modeling/surface-appearance). The manifest identifies color and the optional `maps` for each part. In a static preview, check the [SurfaceAppearance service](https://create.roblox.com/docs/reference/engine/classes/AssetService#CreateSurfaceAppearanceAsync) result and the fallback count. Verify the look in the destination place with its actual lighting.

The engine keeps roughness and metalness at one byte per pixel. Use `Texture::is_grayscale()` before interpreting a channel buffer in Rust.

Rust callers constructing `Material` directly should include `maps: Default::default(), subsurface: Default::default()` for a material with no data maps.

## Finish a surface and preserve its identity

Give each distinct finish its own material name. Two alloys can share a base color and still export as different materials. Use `finish_info NAME` for factors, decoded map bytes and delivery warnings. Before delivery check the destination with `glb_check target=glb` or `glb_check target=studio`.

### Brushed metal, light and glass

Run this example as one batch on a blank document. It uses metres for dimensions and degrees for brush rotation.

```text
mat steel 778CA0 .96 .32
finish steel anisotropy=.8 angle=90 coat=.15 coat_rough=.12
mat etched 778CA0 .96 .32
emission etched 41BFFF 4
mat glass DDF3FF 0 .045
finish glass transmission=.95 ior=1.52 thickness=.006 attenuation=80CBEF distance=.08
box plate .48 .06 .24 .008 4 :steel
box line .26 .003 .012 @0,-.031,0 :etched
box cover .32 .006 .15 @0,-.045,0 :glass
finish_info etched
require
```

Use `emission NAME RRGGBB STRENGTH [file.png|-]` for a luminous surface. Strength ranges from 0 to 10,000. The optional sRGB map multiplies the color in linear light. `emission NAME off` disables only the emitter. To cast light from a mesh use the [offline renderer](#choose-a-preview-a-reference-render-or-a-lower-detail-model). An interactive bright surface alone does not illuminate nearby parts in every viewer.

`finish NAME key=value ...` updates just the specified settings. Each key can occur once per command. `finish NAME off` removes the optical settings and retains emission. A dash removes a map. Use sibling PNGs, keep color inputs in sRGB and supply scalar, vector and normal data without a display transform.

| Controls | Units and behavior |
| --- | --- |
| `anisotropy`, `angle`, `brush` | Strength 0–1 along the UV tangent, rotation in degrees. Brush RG encodes a signed direction and B scales strength. Finish the UVs first. |
| `polish` | A grayscale map. White reduces the underlying roughness by 90%. The GLB packs the result into the roughness channel. |
| `coat`, `coat_rough`, `coat_map`, `coat_normal` | Independent 0–1 coat strength and roughness, red-channel strength mask and tangent-space normal. Use the mask to cut through a glossy top layer at a chip. |
| `alpha`, `opacity`, `cutoff` | Choose `opaque`, `blend` or `mask`. A number such as `alpha=.3` sets the opacity. Opacity and mask threshold are scalars in 0–1. Setting opacity below one on an opaque surface selects blend unless the same command sets alpha explicitly. |
| `cutout` | A PNG beside the document whose transparent (or, without transparency, dark) areas become holes: leaves, fences, lace, hair cards. `cutoff=.5` sets the limit. `mat NAME RRGGBB 0 .8 leaf.png` with a transparent PNG does the same in one step. Exported as alpha mask, drawn from both sides. |
| `transmission`, `ior`, `thickness`, `thickness_map` | Transmission 0–1, index 1–4, thickness 0–1,000 m. The green channel scales thickness. Use closed geometry and nonzero thickness for volume refraction. |
| `attenuation`, `distance` | Remaining RGB light after travelling the given positive distance in metres. Use `FFFFFF` for a clear medium. |
| `scatter`, `membrane` | Three comma-separated RGB mean free paths, each 0.000001–100 m, and backlighting strength 0–1. Use `subsurface NAME weight radius_m [RRGGBB]` to set scattering weight and fallback radius. |
| `sheen`, `sheen_rough` | Fiber color and roughness 0–1. Inspect grazing angles. |
| `iridescence`, `film_nm` | Weight 0–1 and film thickness 0–2,000 nm. |
| `flakes`, `grain`, `triplanar` | Fraction of sparkling cells, positive UV cell frequency and world-space repeats per metre respectively. Zero triplanar repeats uses the mesh UVs. |

Use closed surfaces with consistent outward normals for solid glass. The material preview and reference renderer track nested volumes by object. A ray entering a liquid inside a vessel bends at the glass–liquid interface and resumes traveling through glass after it leaves the liquid. Attenuation uses the distance traveled in each medium. Fully masked surfaces contribute no absorption. Adjacent overlapping shells use the most recently entered medium. The fast inspection view approximates transmission with a thin sheet.

GLB carries material names, emission and the applicable Khronos extensions for emission strength, IOR, transmission, volume, anisotropy, clearcoat, sheen and iridescence. Support varies by importer. UV coordinates remain the portable mapping. Bake triplanar color before export. Scattering, thin membranes and sparkle use JoltCAD metadata. The viewer approximates transmitted light. Studio sidecars carry the base PBR maps. Inspect the exported result in the target application before relying on an extension.

### A reusable wear mask

One recipe blends two named source materials. An unwrap may replace the active material with a generated atlas. Use `paint ID NAME` after unwrapping if a named finish should control the whole part again. The following batch checks its cost, builds a padded UV result and checks whether any output still needs work.

```text
mat enamel 23566E .25 .45
mat alloy ABBDC5 .92 .22
box panel .4 .04 .2 .006 3 :enamel
unwrap panel 256 4
layer chipped enamel alloy edge=1.5 radius_mm=5 noise=.45 frequency=28 seed=7
layercheck chipped panel 256 4
layerbake chipped panel 256 4
layercheck chipped panel 256 4
require
```

Use `layer NAME BASE DETAIL [key=value ...]`. Redefining a recipe replaces its settings. Up to 128 recipes can coexist. `amount` controls overall strength, `edge` and `cavity` weight the convex and recessed masks from 0 to 10, and `radius_mm` sets the sampling scale. The other masks multiply the result.

- Choose a reproducible grain with `noise=0..1`, positive `frequency` and integer `seed`.
- Use a world direction `direction=x,y,z` or the ramp `height=z0,z1`. Reverse the endpoints to reverse the ramp.
- Limit coverage with `contact=object,mm`, `material=NAME` or the red channel of `paint=mask.png`.

`layercheck NAME SELECTOR SIZE [PADDING]` reports dirty IDs, reuse and decoded output and rebuild bytes. `layerbake` uses the same arguments. Size is 64–4,096 pixels. Padding defaults to 4, ranges from 0 to 32 and must stay below half the size. Keep UV islands separate. Check the budget before increasing resolution. Source edits, transforms, changed masks and manual edits to an output can invalidate existing bindings. Run the bake again to refresh them. The bake blends color, roughness, metalness, available normal maps and emission. Other optical controls follow the base finish. A baked result fixes its UVs.

### Relief and silhouette

Use `heightnormal NAME height.png strength [repeat|clamp]` for grayscale relief. Strength ranges from −64 to 64. Repeat wraps sampling and clamp holds border values. This changes highlights without adding triangles.

Use `microdisplace ID height.png distance_m [levels=0 [mid=.5]]` for a silhouette change. This is an explicit geometry edit. The signed distance scales height relative to the midpoint. Optional subdivision consumes the scene triangle budget. Geometrically coincident corners share an offset across split UVs. A face inversion rejects the batch. Keep the unmodified master and check seams, silhouette and triangle count before delivery.

Rust callers constructing `Material` literals can use `..Material::default()` for the optional `name` and `finish` fields. Angles in the Rust `Finish` struct are radians. `Texture::is_grayscale()` identifies compact one-byte scalar maps.

## Skeletons, skinning and animation packs

A scene supports one named joint hierarchy for a custom character or articulated prop. Build geometry in its rest pose, author a skeleton in the same world coordinates, assign objects, then animate the joints. The Rust engine performs forward kinematics, linear blend skinning and glTF animation export. Unbound parts remain stationary.

### First motion

This complete batch starts with an empty document. The arm points along +X. At one second the tip sits above the hinge. At two seconds the turn loops back to its initial orientation.

```text
box arm 1 .1 .1 .025 @.5,0,.6
sphere tip .12 @1,0,.6
joint Root - 0 0 0
joint Hinge Root 0 0 .6
bind * Hinge
clip lift 2 loop
track lift Hinge 0,0,0,0 1,0,-90,0
pack demo lift
pose lift 1
```

Use `play lift` to watch motion in the live viewer. Use `rest` to return to the bind pose. Sample poses in a preview before export. Keep dimensions, selection and mesh checks in the rest pose. These display commands do not bake deformed vertices into the authoring mesh.

### Edit commands

All names in the joint, clip and pack namespaces accept 1–60 ASCII letters, digits, dots, underscores and hyphens. A lone hyphen is reserved. Commands execute in order. Use existing object names and parent joints. A selector S matches a single object, a literal trailing-star prefix or `*`. An empty match fails. Selection covers objects present when the command runs. Later copies and mirrors need their own binding.

| Command | Contract |
|---|---|
| `joint id parent x y z` | Create a unique joint at an absolute world-space rest pivot in meters. First create `joint Root - 0 0 0`. The first joint can have a different name but must be at the origin. Every later joint names an existing parent. Rest axes default to world XYZ. Set a local frame with `jointframe`. Create at most 256 joints. Parent-first creation prevents cycles. |
| `bind S joint` | Give every vertex in each selected object a single 100% rigid influence. Replaces previous assignments. The root is excluded. Use for armor, hard-surface components and accessories. |
| `skin S radius [joint...]` | Compute smooth weights for the selected objects. Radius in meters is the Gaussian falloff width, from 0.000001 to 1,000,000. The optional space-separated list restricts candidates. Omitting it takes all current non-root deform joints. Each vertex gets at most four influences. Replaces previous bindings. |
| `unbind S` | Remove influence assignments from selected objects. Existing unbound objects are unchanged. Deleting an object forgets its binding. |
| `clip name seconds [once or loop]` | Create or update a clip, retaining keys. Default once. Duration 0.001–3,600 seconds inclusive. Cannot shorten past the last existing key. At most 128 clips. Requires a skeleton. |
| `key clip joint second rx ry rz [dx dy dz]` | Insert or replace one orientation relative to the local rest frame in XYZ degrees plus an optional translation offset in parent axes. Translation defaults to zero meters. Time must be inside the duration, including endpoints. A root key moves all bound descendants. |
| `track clip joint t,rx,ry,rz[,dx,dy,dz] ...` | Compact equivalent of multiple keys. Each tuple has four or seven numbers without internal spaces. Upserts only the specified times, sorts them and keeps the last value for equal times. Errors abort the batch. |
| `unkey clip joint second` | Delete one existing key at that exact f32 timestamp. Removes an empty track. A clip with no remaining keys cannot be exported. |
| `pack name clip...` | Create or replace a named ordered set of one or more unique existing clips. At most 128 packs. Refer to a pack as `@name` in an export selector. |

The first key on each track holds back to time zero. To start at rest, explicitly add a zero-angle key at zero seconds. Rotations take the shortest quaternion path between keys. For a full revolution, include intermediate keys separated by less than 180° or use `wheel` on a spindle. Translation interpolates linearly. Unkeyed joints retain their rest transform relative to their animated parent. Once-clips hold their last key and clamp playback at the duration. Loop-clips wrap time modulo duration. If the end key is missing, the last key interpolates back to the first pose at the end. An explicit, mismatched end key creates a jump at the loop seam.

### Queries and corrections

| Query | Response |
|---|---|
| `rig` | Joint, bound object, clip and pack counts followed by joint names in parent-first order. |
| `rig joint` | Parent, absolute rest pivot and bound object IDs. A tilde marks candidate objects for automatic skinning. |
| `clips` | Clip names, seconds, loop mode and authored key counts. |
| `packs` | Pack names and ordered clip members. |
| `keys clip [joint]` | Authored keys in joint order then time, with XYZ Euler decomposition and translation offset. Equivalent angles can differ from the input. |

Use `key` for a small correction and `track` for a motion phrase. Rebinding a selection changes its influence strategy without touching the animation. Use `jointframe` to change a pivot or orientation. To reparent joints, revise the corresponding joint lines in the source and replay a fresh document. The Motion authoring and checks chapter covers IK, weight painting, retargeting and animation layers. Rig creation still requires an authored skeleton.

### Inspect and correct a cuff

```text
cylinder sleeve .12 .5 16
region cuff sleeve z max
joint root - 0 0 0
joint arm root 0 0 -.25
joint hand arm 0 0 .25
skin sleeve .1
weights cuff
pin cuff hand=3 arm=1
offset cuff 0 0 .002
weights cuff
```

- `weights region` reports the rigid joint or, for smooth skin, unique point count, pinned point count, maximum weight sum error and mean influence per joint. A UV seam counts once.
- `pin region joint=weight ...` replaces the region’s smooth influences. Supply one to four distinct non-root joints with positive weights. The engine normalizes them. Use `pin cuff hand=1` for a rigid cuff on a smooth sleeve. If regions overlap, the most recent edit wins on shared points.
- `offset` preserves smooth weights by pinning the moved points to their previous values. Subsequent `skin` passes preserve pins, including influences outside the new automatic candidate set. `unpin region` returns those points to automatic weighting. `unbind` clears all corrections on an object. A rigid `bind` replaces the smooth assignment.
- Unpin before topology changes or relocating the pivot. Existing points retain their overrides through UV seams and Studio partitioning. Newly cut vertices use the automatic weights.

### Reduce a clip and measure the result

Start from a bound scene with an existing clip. This request tries the default 0.08° and 0.20 mm local tolerances and protects contact at 0.5 seconds.

```text
trial reduce Idle Lean .08 .2 .5;drift Idle Lean 48
```

Inspect the reported time using `trial reduce Idle Lean .08 .2 .5;pose Lean 0.5` with an MCP preview, substituting the reported time. To accept only when sampled drift stays **below** 1 mm, send `reduce Idle Lean .08 .2 .5;drift Idle Lean 48 1` with the trial revision. The source remains available. Select `Lean` explicitly for export.

`reduce clip new [degrees=.08 [mm=.2 [protect_second...]]]` creates an independent editable clip with the same duration and loop mode. The destination name must be unused. Local angular tolerance is positive through 180°. Translation tolerance is positive in millimeters. Keep first and last keys on each track plus any specified timestamps, preserving both surrounding keys for off-key times. Up to 256 protected times are allowed, including times supplied by named markers. Wheel clips preserve each baked spindle and its parent chain. Split spans at the largest normalized local rotation or translation error until every source key is within tolerance. The work limit is 16 million comparisons per reduction.

`drift clip candidate [fps=48 [max_mm]]` compares clips of equal duration and loop mode at 1–240 fps, including both endpoints. The last sample uses the terminal pose before looping. It measures world displacement for every bound vertex after the joint hierarchy and skinning. The result gives authored key counts, peak millimeters, object, zero-based mesh vertex, time in seconds and sample counts. The optional positive threshold rejects the entire batch at or above the limit. The work limit is 250 million combined vertex and joint samples. Run again at higher fps for fast motion. Values between samples may be larger. Local tolerances alone cannot guarantee contact in world space.

### Weighting and export fidelity

A joint influences points near its outgoing rest segments to children. A leaf contributes just its pivot. For each vertex, rank candidate joints by squared distance to those segments in world space. Keep the four nearest, breaking ties by joint creation order. For each retained joint compute `exp(-(d² - nearest²) / (2 × radius²))` and normalize the retained values to sum to one. Increasing radius spreads the blend. Radius is a falloff scale, so distant geometry still gets a binding. Restrict the candidates by body region to avoid opposite limbs affecting each other. Give a long terminal bone an extra tip joint to define its segment.

CPU previews reuse rigid meshes, cache smooth weights by source geometry and transform, and deform smooth positions and normals. Derived split pieces look up assignments by original object ID. The same world-space weighting function applies at newly cut vertices, so coincident cut vertices agree. They can still deviate from interpolated weights on the original, unsplit surface. Check extreme bends after subdivision, decimation or splitting. Linear skinning can lose volume under large twists. Use `skinmode object dual` during authoring and `skinbake` to validate a portable approximation.

The GLB writer bakes bound mesh transforms into rest vertices, corrects mirrored winding, and keeps UVs, outward normals and materials. One skin carries inverse rest matrices, joint hierarchy and four-slot normalized weights. Each joint matrix applies the animated parent transform, the local rest offset plus keyed translation, the local rest orientation and the keyed rotation. Multiplication by the inverse global rest matrix produces its deformation matrix. The writer converts positions, pivots and quaternions to glTF Y up. See [Khronos skinning mathematics](https://github.khronos.org/glTF-Tutorials/gltfTutorial/gltfTutorial_020_Skins.html).

Regular GLB export includes all clips in name order unless a clip or `@pack` is selected. Pack order is preserved. Clips have independent samplers and reuse matching timestamp arrays. An otherwise absent animated channel receives a reset track when switching actions could leak the previous pose. Loop intent appears as animation metadata. Configure looping in the target engine as needed. Exporting a skeleton requires at least one bound mesh. Bound meshes use world rest vertices, so their original object-space editing pivots are preserved only in the JoltCAD document.

Keep detailed rigs close to the scene origin. GLB stores vertex positions with single precision. At large world coordinates that rounding can collapse a small triangle, including a face created during a Studio split. Export and `studio_check` reject collapsed rest triangles and name the affected mesh. Move the mesh and its rig closer to the origin or enlarge fine details before retrying.

For Studio, follow the [Roblox general rigging requirements](https://create.roblox.com/docs/art/modeling/specifications), including a zero-position root, no root vertex influences and a maximum of four bones per vertex. Use a separate animation file per Studio clip. The included courier is a custom articulated game asset. Publishing an avatar body requires additional [character specifications](https://create.roblox.com/docs/avatar/character-bodies/specifications).

### Reproducible character example

`examples/character.forge` defines Pip, an original courier with 17 joints and 90 art objects. Rigid pieces follow their pivots. The flexible antenna blends across the mast. `@courier` groups a 2.8-second idle loop, a 2.4-second wave and a one-second walk in place. Inspect the wave at 1.06 s with a 19° azimuth and 10° elevation. The walk is a stylized motion sketch, with no IK or guaranteed foot locking.

Run the following from the project directory with Blender available. The Rust fixture exports animation GLBs, reference PNGs and posed bounds. Blender switches actions and compares world-aligned bounds of 90 objects at seven sampled times with a tolerance of 0.0001 m. This checks pose transfer for the sample, including smooth weights and mirrored pieces.

```sh
work=$(mktemp -d)
JOLTCAD_RIG_FIXTURE="$work" cargo test --release --locked --test rig
blender -b --factory-startup --python-exit-code 1 -P tests/rig_blender.py -- "$work"
```

### Review and join authored clips

Try this in a copy of `examples/character.forge`. The trial searches the courier's other actions, blends out of idle and checks a bend just after the cut. It leaves the original clips intact. Check the transition at game distance and use the returned accept token only when satisfied.

```json
{"code":"trial match idle 1.2 @courier;joinclip intro idle 1.2 @courier;strain intro 1.3;play intro;require","preview":[32,15,1.1,1.5]}
```

- `strain CLIP SECOND [MAX_PERCENT]` samples a time inside the clip. It compares world-space triangle edge lengths of smooth skins against rest, ignoring rest edges below 0.0000001 m. The largest absolute change is reported as a percentage, plus object, zero-based vertex pair and posed/rest ratio. An optional nonnegative tolerance rejects the batch if exceeded. At least one usable skinned edge is required. Inspect deformation and weight painting at the named location. A clean sample cannot rule out intersections or problems at other times.
- `match SOURCE CUT TARGET|@PACK [FADE=.2 [FPS=30]]` is read-only. CUT is in seconds inside a keyed source. A pack excludes the source. An explicit clip may match itself. Unkeyed targets and clips shorter than FADE are skipped. Search starts at zero on the FPS grid. One-shots include the last valid start at duration minus FADE. Loops exclude the duplicate end. FADE is 0.01–10 seconds and FPS an integer 1–60. Narrow the pack or lower FPS if the search exceeds 4096 poses or 524288 joint samples.
- The lowest score wins. It averages per joint the squared distance of root-relative positions, squared difference of world travel, and rotation and turn differences (each 1 minus the absolute quaternion dot). Motion uses a 100 ms window, shifted back at the end or shortened for a shorter clip. Exact ties prefer pack order then earlier time. The score ranks this rig's candidates, with no universal passing threshold.
- `joinclip NEW SOURCE CUT TARGET|@PACK [FADE=.2 [FPS=30]]` repeats the search and writes a fresh one-shot. It preserves the source up to CUT, then crossfades its continuing pose into the matched motion with smoothstep easing, spherical rotation interpolation and linear offset interpolation. During the fade a finished source holds its end. The fade has at least four intervals. Target root translation is rebased at the cut and accumulates stride across the wrap. A one-shot runs to its end, a loop runs one full cycle from the matched phase. The result must fit 3600 seconds and 65536 keys, with at most 65536 inputs per target track. Earlier keys remain editable in the original clips. Export NEW directly or add it to a pack.

This is an offline adaptation of [Epic's pose search approach](https://dev.epicgames.com/documentation/en-us/unreal-engine/motion-matching-in-unreal-engine). Search the actions that make sense for the shot. Preview contacts, foot drift, root direction and loop seams. Use `iksolve` to bake foot contacts offline. The tool has no runtime trajectory predictor.

### Dense delivery without modifying the action

Use `export animation.glb Hover fps=60` for an importer that interpolates sparse quaternion keys differently. Original keys, off-grid events and loop endpoints stay intact. The exporter samples changing rotations on a regular grid after wheel baking and control removal. Constant rotation and linear-only translation channels stay compact. The same option works with a pack, or with all clips when no selector is given. It accepts 1–240 Hz, up to 65,536 samples per track and 1,048,576 across the delivery. It requires animation. Omitting `fps` keeps the original sparse export. Validate in the destination at intermediate times before choosing a rate.

## Motion authoring and checks

Use these commands after defining a skeleton. They replay in ordinary projects and trials. Geometry, distance and point offsets use meters. Rotations use degrees and time uses seconds. Error limits labeled `mm` use millimeters. A solver writes editable keys when the command runs. When a driving track changes, run its dependent bake again. A failed tolerance check aborts the batch.

### Rolling wheels

Put steering and suspension on a parent, the rotating rim and rotor on a child, and the caliper on the parent. This example starts on an empty scene. At 1 s the wheel has turned twice. It stops for 0.25 s, reverses once, and steers while stationary.

```text
joint Root - 0 0 0
joint Mount Root .83 -1.534 .3875
joint Spin Mount .83 -1.534 .3875
cylinder Rim .3875 .14 48 @.83,-1.534,.3875 ^0,90,0
cylinder Rotor .18 .02 32 @.92,-1.534,.3875 ^0,90,0
box Caliper .08 .1 .08 @.92,-1.534,.56
bind Rim Spin
bind Rotor Spin
bind Caliper Mount
clip Drive 3 once
track Drive Root 0,0,0,0 1,0,0,0,0,-4.869468613,0 1.25,0,0,0,0,-4.869468613,0 2.25,0,0,0,0,-2.434734306,0
track Drive Mount 0,0,0,0 2.5,0,0,0 3,0,0,15
wheel Drive Spin .3875 axis=x error=.1
wheelcheck Drive
skincheck *
```

`wheel CLIP SPINDLE RADIUS` integrates the velocity of **each hub** projected onto its rolling direction. The direction is the normalized cross product of its oriented axle with world +Z. Signed angular advance equals projected travel divided by effective radius. A 0.3875 m wheel rolls 2.4347343065 m per revolution. A turn changes the velocities of offset hubs, so each spindle needs its own command. Mirrored axles reverse both the projection sign and the axis. A vertical axle has no rolling direction.

- `axis=x` selects the local axle. Axis arguments accept `x`, `-x`, `y`, `-y`, `z`, `-z` or a nonzero comma-separated vector.
- `phase=0` sets the starting angle. `slip=0` gives rolling without slip. The multiplier is one plus slip, in the range 0–101. `slip=-1` locks the spindle.
- `lift=t0,t1` suspends travel-driven spin over an interval. `drive=t0,t1,degrees` adds uniform angular travel, including on a lifted spindle. Repeat either option as needed. For a 90° diagnostic spin at rest use `drive=2.25,2.5,90`.
- `error=.1` is the target position tolerance in mm at the rolling radius. Set `extent=m` to the farthest relevant distance from the axle when larger. Adaptive time subdivision resolves velocity changes, holds, reversals and complete turns. The GLB writer also subdivides coarse parent rotations for importers that normalize linearly interpolated quaternion components. Very tight limits, vertical axles or exhausted key precision fail.
- `wheelcheck CLIP [SPINDLE]` reintegrates the motion and compares the baked keys. It reports projected travel, signed turns, key count, maximum angular step and an estimate of spindle interpolation error. GLB export repeats this check. Changing the vehicle motion can make a wheel bake stale. Reissue `wheel` with the desired settings. A spindle must start unkeyed or have an earlier wheel bake. Apply action layering and retiming before baking wheels.

This is a kinematic rolling model. Slip, lift and powered motion are inputs. The position estimate covers the specified lever arm during angular interpolation. Floating-point losses in very large scenes and resampling by external importers need separate target checks.

### Loop and deformation checks

`loopcheck CLIP [fps=60] [linear=mm/s] [angular=deg/s] [pose=mm] [angle=deg] [accel=m/s²] [alpha=deg/s²] [tip=joint,x,y,z]` compares true terminal and initial poses. It computes one-sided world velocities analytically from the first and last key intervals, accumulating the parent’s angular velocity at each pivot. Root translation over the cycle is recorded and subtracted from the pose error. Changes in root speed still count. The optional tip is a meter offset in joint-local axes. Read its velocities before and after the wrap to catch a discontinuity at a feather or fingertip.

The acceleration report samples the frame grid and authored key times. It measures change in velocity over elapsed time and treats an instantaneous slope discontinuity as a jump over one frame. Each peak names the joint and frame. Supply only the thresholds to enforce. For example `loopcheck Hover fps=60 angular=5 linear=20 tip=Wing,1,0,0` can reject matching endpoint poses with opposite velocities.

`strainsweep CLIP [fps=24] [target=S] [fold=S] [stretch=%] [compression=%] [flips=count] [volume=%] [contact=A,B] [gap=mm] [penetration=mm]` reviews bound geometry at every sampled frame and authored key, including the true last pose. The following measurements appear in the report.

- The report gives the peak and approximate 95th percentile of extension and shortening of unique geometric edges relative to rest. Every edge contributes to both distributions, with zero for the inactive direction. Percentiles use 0.01 percentage point buckets through 100% and logarithmic buckets above that. Tolerances compare full values.
- Peak locations identify the worst object, edge indices and time. A declared `fold=S` exempts only the matching objects from the compression limit. Their measured peak stays visible. Stretch, flip and volume checks still apply.
- The flip total counts collapsed or reversed triangles relative to transported rest normals. `flips` limits each frame. `volume` limits absolute percentage change of signed enclosed volume on each closed object. A volume threshold requires a measurable rest volume.
- With `contact=A,B`, the engine probes both surfaces, including crossing edge intervals. The gap uses vertex-to-triangle and edge-to-edge distances. Penetration is estimated from interior samples on the two surfaces and an overlap probe. Supply closed, non-self-intersecting solids. Use `gap` to keep an attachment together and `penetration` to limit intersections. A contact sample is a crossing or a separation under 0.001 mm. Very narrow contacts or peaks between samples can be missed.
- With any limit, the engine rejects the batch at the first failing sample and reports its frame. At most 250 million combined face and vertex samples and 32 million contact-tree visits are allowed per query. Narrow `target` or the contact pair for expensive scenes.

For a local correction try `trial weightedit Wing smooth 2 .25 mask=Elbow;strainsweep Fly target=Wing fps=48 compression=15`. Keep the change only after checking the other motions.

### Local axes, control trees and export skeletons

`jointframe JOINT Y_AXIS UP_AXIS ROLL [X,Y,Z]` aligns local +Y to a world direction and uses the projected up direction for +Z. Roll is about the new local +Y. The optional vector edits the world rest pivot, keeping the root at zero. Mesh rest positions remain fixed. The child’s own rest frame stays in world coordinates. Existing local keys follow the edited frame. `jointaxes JOINT` reports world axes, role, limits and pivot.

`rigmirror FIRST FIND REPLACE x|y|z [PARENT]` duplicates a complete subtree across the named world plane through the origin. It replaces the first matching fragment of every name and reflects rest orientations and limits. The default parent is the original parent. For example `rigmirror Wing.L .L .R x` needs the fragment `.L` on every copied bone. Bind opposite-side meshes explicitly. `rigtemplate ID FIRST` captures a reusable subtree. `rigstamp ID PARENT PREFIX X,Y,Z [SCALE=1]` instantiates it at the supplied pivot. Templates capture the skeleton and limits. Bindings and animation tracks stay separate.

`controller ID PARENT X Y Z` adds a control at a world rest point. Key controls like ordinary joints. A control may parent other controls, never a deform joint. Skin weighting excludes controls. Bake their effect onto the deform hierarchy before export. `rigexport deform` exports all deform bones by default. `rigexport minimal` additionally omits unused branches, retaining weighted bones and their ancestors. Neither export changes the editable skeleton.

`jointlimit ID minX,Y,Z maxX,Y,Z` sets bounds in local XYZ Euler degrees within ±180°. Setting limits checks existing keys. Authored out-of-range keys fail. IK and retargeting clamp rotations before reporting residuals. Use `jointlimit ID off` to clear limits. These are key-space limits. Euler angles can be ambiguous near gimbal lock.

For explicitly oriented rigs the GLB encodes the up-axis change on the root so local axes round-trip. In Blender choose the **Blender** bone heuristic for this test. Other heuristics can reorient bones. Ordinary rigs without `jointframe` retain the previous GLB convention.

### Constraints, contacts and retargeting

This empty-scene example drives a two-bone chain with a moving wrist control and an elbow pole.

```text
joint Root - 0 0 0
joint Arm Root 0 0 0
joint Elbow Arm 1 0 0
joint Wrist Elbow 2 0 0
controller Goal Root 1.5 0 0
controller Pole Root 0 0 1
box Cuff .1 .1 .1 @2,0,0
bind Cuff Wrist
clip Reach 1
track Reach Goal 0,0,0,0 .5,0,0,0,0,.6,0 1,0,0,0
iksolve Reach Arm Wrist Goal Pole fps=60 error=.1 flips=0
ikcheck Reach Arm Wrist Goal fps=120
```

Goals and poles accept joint names for moving controls or literal `x,y,z` points. Named joints supply their sampled world pivots. For literal points `space=world` is the default, `space=parent` uses the first bone’s parent and `space=NAME` uses a named reference frame. Avoid targets inside the driven subtree. `blend=0..1` mixes the original FK rotation with the solved rotation. The default of 1 applies the full solution. Use `fps=60` or another integer 1–240. `solveinfo CLIP` shows the most recent solve report recorded for that clip. After later edits use the independent check again.

| Command | Effect |
|---|---|
| `iksolve CLIP FIRST END GOAL POLE` | Solve exactly two bones using the pole plane and segment lengths. Unreachable targets clamp to reach. A singular pole fails. Use a world point to plant a foot. |
| `splineik CLIP FIRST END GUIDE GUIDE ...` | Follow a Catmull–Rom path from the first joint through 2–64 guides, finding successive sphere intersections at the actual segment lengths. A short guide extends along its last direction. |
| `ikcheck CLIP FIRST END GOAL` | Re-evaluate endpoint distance and changes of bend-plane direction over the chain. A reversal greater than 90° between usable samples counts as a flip. The report counts samples outside the specified tolerance, or beyond 0.01 mm if no limit is enforced. `error=mm` and `flips=count` also work on the two IK bakes. |
| `aimjoint CLIP JOINT LOCAL_AXIS GOAL` | Swing the authored local axis onto a target direction. |
| `copyrot CLIP JOINT SOURCE` | Match the source world orientation. `space=local` copies keyed rotations. `space=parent` or a named frame copies the source orientation measured in that frame into the driven local channel. |
| `twistjoint CLIP JOINT SOURCE AXIS FRACTION` | Extract and unwrap the source’s local twist component, then drive an existing helper joint by a fraction from −1 to 1. Use intermediate source keys for multiple turns. Bind the helper to the affected ring. |

`retarget SOURCE NEW src=dest ... [space=local|world] [twist=src,axis,fraction] [lock=src,pole] [follow=src] [fps=60] [error=mm] [drift=mm]` copies between distinct named skeleton branches in one document. It carries root motion and markers, scales translation by destination/source rest length and applies target limits. Local mode matches the authored axes. World mode converts rest-frame orientation and parent offsets. Repeat `twist` or `lock` on different mapped sources. A lock solves the last two destination bones against the original world point. Use independent chains with two movable bones below the root. The pole may be a joint or a three-component point.

A contact constraint can rotate a shared parent and carry nearby limbs away from the source. Use one `follow=SourceTip` per independent neighboring branch to aim its mapped parent at the original tip after solving the locks. The target moves on the bone’s fixed-length sphere, subject to local limits. It may still miss. A follow parent must have a mapping and cannot be an ancestor of another endpoint. `drift=mm` rejects any mapped joint beyond that displacement, including an intentional change of proportions. The check samples keys and up to 240 Hz. Leave it out for diagnosis first.

`retargetcheck SOURCE CANDIDATE src=dest ...` takes the same mapping and options. It reports the peak contact error, segment stretch against destination rest, angular deviation and world displacement, each with its joint and time. The check includes the keys and twice the requested sample rate up to 240 fps. A lock outside `error` rejects the bake. For example `retarget Reach Wide Arm=Upper2 Elbow=Lower2 Wrist=Tip2 lock=Wrist,Pole error=.2` assumes the destination joints already exist. Review the displacement on unlocked siblings before accepting a lock that turns a shared parent.

### Keep weights on the intended limb

Start with `skin` on the destination. Use an existing named `region` to identify a seed loop, mask or barrier. Corrections persist as local-position pins across split normals and UVs. A mask limits the points that change. A barrier keeps its previous weights and prevents propagation through it. With body parts touching, put a seed on each component and avoid shared points between unrelated surfaces.

```text
joint Root - 0 0 0
joint Chest Root 0 0 1
joint Claw.L Root 1 0 1
joint Claw.R Root -1 0 1
taper Wing.L 0,1,1 1,1,1 2,1,1 @1,0,0
mirror Wing.L Wing.R x
skin Wing.* .3
region Shoulder Wing.L z min
region Elbow Wing.L z 1
region Nail Wing.L z max
pin Elbow Claw.L=1
geoskin Wing.L .3 Chest=Shoulder Claw.L=Nail barrier=Elbow
weightedit Wing.L smooth 3 .7 barrier=Elbow
weighttransfer Wing.L Wing.R mirror=x map=Claw.L,Claw.R limit=.01
weights Nail
skincheck Wing.*
```

- `geoskin OBJECT RADIUS JOINT=REGION ... [barrier=REGION] [mask=REGION]` computes shortest distances along mesh edges in world meters. Coincident render corners share a geometric vertex. Joint candidates fall off with a Gaussian of the geodesic distance. Seed points stay assigned to their own zero-distance sources. Supply a seed for every affected component after removing the barrier loops. Unreachable points fail by vertex index. Use up to 8 million point-source pairs.
- `weightedit OBJECT normalize`, `weightedit OBJECT prune MIN_WEIGHT` and `weightedit OBJECT smooth PASSES AMOUNT` support `mask=REGION`. Smooth also accepts `barrier=REGION`. Smoothing mixes each point with its one-ring mean over 1–128 simultaneous passes using an amount from 0 to 1. Prune rejects zero totals. The four strongest influences are retained and normalized.
- `weightbrush OBJECT JOINT X,Y,Z RADIUS STRENGTH [mask=REGION]` uses a world-space spherical brush with smooth radial falloff. Strength from 0 to 1 blends toward the named joint. Negative values down to −1 reduce its influence.
- `weighttransfer SOURCE TARGET [mirror=x|y|z] [map=A,B] [limit=mm] [mask=REGION]` uses nearest world-space source points, optionally reflected through a world plane at zero. Repeat `map` to replace more joint names. The limit is a positive maximum correspondence distance. Verify the destination with `weights REGION` and `skincheck S`.
- `skincheck S` requires every selected mesh to be bound. It validates rest triangles, influence indices, normalization, finiteness and the four-slot representation. GLB export also validates smooth skin assignments. Reject implausible influence names before approving a pose.

### Twist volume and portable skins

`skinmode OBJECT dual` evaluates normalized dual-quaternion blends on a smooth skin. `skinmode OBJECT linear` restores linear evaluation and keeps corrective layers. `skinmode OBJECT clear` removes both. Use a twist helper when a large relative angle would cross the shortest-arc boundary.

`corrective REGION JOINT AXIS START END DX,DY,DZ` adds a regional displacement in the driver's rest-world basis. The local twist angle activates the displacement between signed thresholds, using a smooth ramp. Both thresholds must be on the same side of zero, with END farther from zero within ±180°. Corrections sum, up to 32 per skin. Author corrections after geometry edits.

```text
box Sleeve .2 .2 1
joint Root - 0 0 0
joint Neck Root 0 0 0
joint Wrist Root 0 0 0
skin Sleeve .5 Neck Wrist
region upper Sleeve z max
clip Twist 1
track Twist Wrist 0,0,0,0 1,0,0,160
skinmode Sleeve dual
corrective upper Wrist z 30 120 0,0,.04
deformcheck Sleeve Twist
skinbake Sleeve Aux fps=120 error=.1
deformcheck Sleeve Twist fps=240 error=.1
```

`deformcheck OBJECT CLIP [fps=120] [error=mm]` compares every posed point against the ordinary linear skin before baking and against the portable helper skin afterwards. It reports peak and RMS error and the largest volume difference relative to enclosed rest volume.

`skinbake OBJECT PREFIX [fps=60] [error=.1] [quant=STEPS]` checks all existing clips and records a recipe for GLB and Studio. Each export rebuilds the selected animations and validates the result against the reference poses at twice the bake rate and all keys. The editable rig keeps its original bones. A temporary export skeleton assigns a rigid helper per distinct dual-quaternion weight group and corrective mask. For ordinary linear skin with corrections only, helper channels carry each affected bone plus the displacement. A rig may use at most 256 joints including helpers. Set `quant=16` to group similar dual weights into rounded steps if necessary. Quantization still has to pass the measured tolerance. Tight tolerances, missing corrective regions, excessive key counts and exhausted helper budgets fail. A dual or corrective skin needs an explicit bake before export. Run `skinbake` again after changing skin mode or adding corrections.

### Timing, actions and events

| Command | Effect |
|---|---|
| `marker CLIP ID SECOND`, `unmarker CLIP ID`, `markers CLIP` | Set, remove or list named events. Up to 256 per clip. Reduced clips retain event times and protect the neighboring keys. GLB animation `extras.markers` maps names to seconds. Event playback depends on the importer. |
| `posekeep ID CLIP SECOND [JOINT...]`, `poseapply ID CLIP SECOND [BLEND=1]`, `poselist` | Capture selected local poses or all joints, then insert a weighted pose at a new time. Keep up to 128 reusable poses. |
| `curvekey CLIP JOINT START END ease|in|out [FPS=60]` | Replace an interval on an existing track with sampled cubic easing. The endpoint poses are retained. |
| `curvekey CLIP JOINT START END hermite OUT IN [FPS=60]` | Supply tangents as `angularX,Y,Z/linearX,Y,Z` in degrees per second and meters per second. Angular tangents operate on the relative rotation vector. |
| `retime CLIP NEW START END FACTOR [arc=JOINT] [fps=60]` | Scale the interval duration, preserve earlier motion and shift the following keys. Markers use the same time mapping. With `arc`, redistribute timing by distance traveled by the named joint. A 0.1% uniform-time contribution keeps the map monotone over holds. |
| `actionlayer BASE LAYER NEW add|mix BLEND [joints=A,B] [fps=60]` | Combine matching-duration clips with the same loop mode. Add applies weighted local deltas. Mix interpolates toward the layer. A conflicting marker time fails. |
| `swing CLIP JOINT[,JOINT..] RX,RY,RZ [DX,DY,DZ] [cycles=1] [phase=0] [lag=.1] [grow=1] [mirror=x] [stroke=.5]` | Add one smooth swing to a whole chain, each joint a little later than the one before, and to the joints on its other side. `mirror=x,.5` moves the other side half a cycle later, as in a walk. `stroke=.35` makes the way down quicker than the way back, as in a swim or a wing beat. |
| `pulse CLIP JOINT[,JOINT..] RX,RY,RZ [DX,DY,DZ] at=S,S.. [dur=.2] [hold=0] [lag=0] [mirror=x]` | Add a move out and back at given seconds: a blink, a glance with `hold=.8`, an ear flick. |
| `breathe CLIP JOINT CYCLES RX,RY,RZ DX,DY,DZ [FPS=60]` | Add a periodic sinusoidal local rotation and translation to the sampled pose. Use integer cycles with at least eight samples per cycle. |

For a one-second stroke, `marker Fly plant .5;retime Fly Slow .5 1 2;reduce Slow Light;markers Light` keeps the plant at 0.5 s and doubles recovery time. Use `drift Slow Light 120` to inspect the reduction. Action operations and constraints write ordinary tracks, each with increasing time and finite poses. Generated clips are limited to 65,536 keys per clip and 1,048,576 keys across the rig. High sample counts can also exceed the joint-evaluation budget. Split long sequences or lower the sampling rate.

### Secondary motion

`secondary CLIP JOINT HZ DAMPING [tip=CHILD] [fps=120] [preroll=8] [seed=0] [noise=m] [floor=Z] [radius=m] [sphere=JOINT,R] [max=m] [tolerance=.01]` adds a damped spring to a child joint’s world position. With `tip`, it rotates the driven bone to follow a damped child endpoint at the original length. This works for controls on a tail, digit, cloth edge or mane. Bake parents before children.

The solver uses fixed steps and implicit integration. Keep at least four samples per spring cycle, with 8–240 steps per second requested and damping ratio above zero through 20. Seeded periodic forcing is optional. A floor and up to 16 independent spherical controls constrain a sampled point of the stated radius. `max` limits displacement from the original point. These are point constraints. Run a surface `strainsweep` on the attached meshes to review clearance.

Looping clips pre-roll up to the chosen number of periods, compensate root travel, check the periodic residual, and match the first and last one-sided local tangents. Collision checks include half-step samples on the baked keys. Unsettled, incompatible or penetrating results beyond `tolerance` in mm fail. Use `solveinfo` for the recorded residual and `loopcheck` for resulting world-space velocities. For example `secondary Hover Mane 2 .8 seed=17 noise=.01 floor=0 radius=.05 sphere=Body,.7` requires existing Mane and Body joints.

### Repeat the checks

`cargo test --locked --test kinematics` exercises ordinary command replay, failure rollback, marker preservation, skinning, IK, retargeting, secondary motion, wheel winding and GLB channel sampling. With Blender available and the local Showdown and ModelingAudit fixtures present, run `cargo test --locked --test kinematics -- --ignored --nocapture --test-threads=1`. The optional tests review a local dragon wing correction and retarget the hover to a longer neck and wider wings. They replace the Jeep’s externally generated spindle tracks in memory and evaluate every vertex at quarter-frame intervals on the original maneuver, a translating turn and a circular turn with steering and suspension. They also import mirrored rest frames and the portable corrective skin. Temporary GLBs are written under the build directory. Original projects remain unchanged.

## Original mascot characters

**Design for recognition in motion.** Pick a single feature that still reads across a room. Compare both silhouettes in the model preview, check hand reach from the player's angle and preserve the pivot locations when testing another look. Give a variant a different contour or gaze before adding fine detail.

### Try two looks on one rig

Use `help mascot` for the short recipe. The first call makes Moss, a wind-up plush who hands out tickets at Mossbell Station. The tilted cap, leaf tufts and brass bell make the silhouette recognizable even after the trial changes the face, fingers and outline. Both looks use the same joints and animations.

```json
{"code":"start mascot Moss head=1.1 color=278E87;play Moss.idle","preview":"model"}
{"code":"trial mascot Moss restyle look=eerie tuft=1.4;play Moss.reach;require","preview":[5,10,0,1]}
```

At one second the left hand offers the ticket toward the camera. Check the print with `"preview":[5,10,1]` and `play Moss.reach`. Use `accept TOKEN` to save a trial you like. To keep both versions, export `export bright.glb @Moss` before the trial and `export eerie.glb @Moss` after accepting. Each export contains the scene with both selected clips. The costume change itself is a modeling edit.

### Options

`mascot ID [look=bright|eerie] [color=RRGGBB] [head=1] [tuft=1] [reach=1] [scale=1] [at=x,y,z]` takes a fresh prefix up to 32 characters. Use each option at most once.

| Option | Behavior |
|---|---|
| `look=bright` | Cream face, layered teal eyes and rounded tufts. `look=eerie` gives Moss a dark mask, a sewn-shut eye, a toothy grin, narrower tufts and longer fingers. |
| `head=1`, `tuft=1` | Head scale 0.8–1.35 around the neck. Tuft length 0.35–1.65 relative to head size. |
| `color=278E87` | Six hex digits for the bright coat of fur and the gloves on the eerie costume. |
| `reach=1` | Vertical arm length 0.75–1.3. This moves the elbow and wrist pivots. |
| `scale=1`, `at=0,0,0` | Uniform scale 0.1–10, then place the point between the soles at the given coordinates in meters. Default height is about 2.1 m. The front faces −Y. |

`mascot ID restyle` takes one or more of `look`, `head` and `tuft`. Omitted values persist. Restyle before individual mesh, paint, socket, transform or UV edits. Changed, missing or unbound generated pieces reject the swap. Additional custom objects, material definitions, joint keys and playback survive it.

### Customize the uniform

The base model has 19,212 triangles and six embedded image maps. The hood and face share `mossPile` with different tints. The scarf uses `mossKnit`, the patterned cap and waistcoat use `mossCarpet`, the hardware uses `mossBrass` and the shoes use `mossShoe`. Both sides of `Moss.HandL.pass` carry the full `mossTicket` print. These textures travel inside the GLB without sibling files.

Try `mat Moss.scarf 79BBEF 0 .79 mossKnit` to keep the weave in a new color. Swap in your own opaque 16∶9 PNG with `mat Moss.paper FFFFFF 0 .68 pass.png`. Keep it beside the project for replay. Leave a clear left margin for the thumb.

### Animate and customize

- The first mascot requires an empty rig and creates `Root`. Additional IDs can share that root, for example `mascot Reed at=2,0,0 look=eerie`. Each actor has its own twelve-joint branch, two clips and a pack. Global root keys affect the whole cast.
- `Moss.idle` loops every 2.8 seconds. `Moss.reach` holds the feet still for a two-second anticipation, reach and recovery. `@Moss` selects both. Use `rig Moss.Head`, `keys Moss.reach Moss.ArmL` or `list Moss.Head.` to find edit targets.
- Parts have rigid joint bindings. Add a scarf pin or feather with a fresh name and `bind` it to the body or head. For a distinctly different species, replace the head and ear geometry, keeping a common shoulder and neck layout for shared motion. Check gaps and collisions from several viewpoints before export.

## Roblox Studio delivery

JoltCAD targets general game meshes. Roblox's [general mesh rules](https://create.roblox.com/docs/art/modeling/specifications) allow **20,000 triangles per individual mesh**. A 20,000-triangle mesh passes unchanged. Two such meshes in a model also pass unchanged. Avatar bodies, accessories and cages have their own requirements. JoltCAD does not certify Marketplace eligibility.

### Export in one request

| Input | Result |
|---|---|
| `studio_check [limit=20000]` | Batchable geometry preflight. Plans every cut, reports piece count, total triangles before and after sealing, largest piece and limit. Writes nothing. It does not encode GLBs, validate a particular clip or simulate the Studio importer. |
| `studio folder [limit=20000 [clip\|@pack]]` | Standalone MCP or session operation. Writes a new sibling folder. No need to call preflight separately. Pass the explicit numeric limit before a clip or pack. |
| `./joltcad studio IN.forge NEW_FOLDER [limit [clip\|@pack]]` | CLI equivalent. Use a new path with an existing parent. Quote paths containing spaces. |

For a static prop send `{"code":"studio Delivery"}`. For Pip send `{"code":"studio Courier 20000 @courier"}`. To build both examples from the project directory use fresh output names.

```sh
./joltcad studio examples/highpoly.forge LoopDelivery
./joltcad studio examples/character.forge PipDelivery 20000 @courier
```

With no clips there is one `Model.glb`. With clips JoltCAD writes one complete GLB per animation. Default order is alphabetical, or use the order of an explicit pack. A clip selector writes just that clip. Every variant contains the same rest mesh and rig. Keep one model in your place. Use the other files as animation sources for the same rig, checking which animation formats your Studio build accepts. The [animation rules](https://create.roblox.com/docs/art/modeling/specifications) call for a separate export per animation. An ordinary `export` can preserve the whole pack in one archival GLB.

### Import once and move as a unit

1. Open the destination place. Choose **File → Import** and select the GLB. Use the general model workflow and keep the hierarchy. The [Studio importer](https://create.roblox.com/docs/studio/importer) supports GLB.
2. Set **Scale Unit** to **Meters**, leave **Merge Meshes** off, keep children and imported pivots enabled. Disable **Upload to Roblox** for local inspection. Use a custom rig for Pip. Review any warnings before importing.
3. The parent Model holds aligned MeshParts. Select the Model to move the assembly by its pivot. Retain the separate pieces so each stays within budget. Verify orientation, bounds, lighting, seams, collision and motion. Check scale against [Roblox's unit reference](https://create.roblox.com/docs/physics/units). One stud corresponds to 0.28 m under the standard conversion.
4. For fixed scenery keep the parts anchored. If a multi-piece static prop should move as one physical assembly, select only the freshly imported Model in edit mode, inspect the included `WeldStatic.luau` and run it in the Studio Command Bar. It chooses the PrimaryPart or largest part by size magnitude, anchors that root, welds all others to it and unanchors them in one undo recording. It rejects rigs, constraints and non-mesh parts. Only unanchor the root if physics is intended. Skip this step for skinned assets.

The exporter is local. It never inserts into an active place, creates asset IDs or publishes. `Import.txt` travels with every export. `manifest.json` records the source-to-part mapping, triangle/vertex counts and base-color factors in **linear** RGB, metallic, roughness and image name. `Texture001.png` and subsequent files are the individual color images before tint and any separate roughness, metalness and normal maps. The manifest lists filenames under `texture` and `maps`. Check each assignment in Studio and use these for repair. For a pre-tinted base map use `unwrap` before delivery. See [Roblox texture specifications](https://create.roblox.com/docs/art/modeling/texture-specifications). JoltCAD supports one material per mesh, opaque albedo, scalar or mapped metalness and roughness and tangent-space normals. It does not transfer arbitrary Blender shader nodes or guarantee the same appearance under different lighting.

### What happens above budget

The limit is an integer in 128–20,000. Each input must pass the local edge, triangle and UV checks. The exporter works on a separate copy of the geometry plan. Under-budget meshes keep their buffers. For an oversized mesh it recursively cuts across local coordinate planes between existing vertex coordinates. It interpolates exterior positions, normals and UVs and triangulates opposing internal caps, including contours with holes. Children retain the object's transform and material. Names acquire `_Part001`, `_Part002` and so on. Caps and new exterior triangles count toward the limit. Smooth skin weights are evaluated for the new vertices from the source binding. Inspect bends at cut boundaries.

The example torus goes from 36,864 triangles to 43,008 in three sealed pieces, largest 19,584. Splitting avoids intentional simplification but increases triangle count and can increase draw calls, collision cost or visible seams. Internal caps should stay hidden. For runtime savings, simplify explicitly with `decimate` or `character` before splitting. Keep the detailed source.

Each piece must fit within 2,048 studs on every world axis. For unbound meshes JoltCAD also checks the scaled local axes, so rotating a long beam cannot hide an oversized dimension. Bound meshes use world-space rest positions. Preflight checks these positions after splitting and rejects triangles that collapse from rounding far from the origin.

Failed topology checks, an unsuccessful sealed partition, zero thickness, more than 65,535 vertices per piece, split name collisions and object suffixes `_Att`, `_InnerCage` or `_OuterCage` also reject delivery. See the [artist onboarding limits](https://create.roblox.com/docs/onboarding/artists). A failure leaves the source intact. Repair the named mesh, separate its components, reduce its detail or change scale as appropriate. Geometric audits cannot exclude every intersection, interior face, bad collision shape or Studio-specific rejection.

All folder writers (`studio`, `uvkit`, `frames`) stage files together, allow up to 1 GiB of file contents per export, and require an unused destination. Session names use at most 128 ASCII letters, digits, dots, underscores and hyphens, with no leading dot or directory separator. Use the direct CLI for other destination paths.

## Viewport and image inspection

A normal launch creates a separate blank file in `~/JoltCAD/Projects`. **File → New project** (Ctrl+N or Cmd+N) switches to another new file. **Open projects folder** opens that directory in the system file manager. Use **Open file** (Ctrl+O or Cmd+O) or `joltcad view chair.forge` for a saved project. **Open demo** creates a separate copy in `~/JoltCAD/Demos`. **Connect your AI** copies setup to follow the last focused window. Explicit MCP paths stay pinned. The viewport polls the scene file about every 150 ms when idle. An invalid edit leaves the last valid model visible and prints the error in the terminal. Change the scene text to trigger a reload after editing a referenced texture. The camera stays local to the window.

When a local MCP client connects to this file, **Connect your AI** changes to **Connected**. When the client starts a task, a lightning bolt and **Jolting...** replace the link icon and label. The pill turns green and a faint green glow rises and falls along the four edges every three seconds. The glow stays green through pauses. The rainbow **Connected** state returns once every active client on the file has sent `done`, sent `cancel` or disconnected, provided a client is still connected. Click the pill in any state to open setup. The last client disconnecting restores the original label. Switching files checks the new file immediately. **Tab** hides the indicator with the other controls. Previews and exports stay free of desktop overlays.

After 30 seconds, about one in five desktop windows shows a small **Star on GitHub** invitation in the upper right. The button opens the [JoltCAD repository](https://github.com/iveezor/JoltCAD) in your browser. Choose **Star** there if you like. Press **Esc** or **×** to dismiss the invitation for this window, or select **Don’t ask again** to turn it off for future windows on this computer. It closes after 20 seconds, waiting if you’re hovering over it or dragging.

| Control | Effect |
|---|---|
| Middle or left drag | Orbit around the model |
| Shift + middle drag or right drag | Pan |
| Wheel or Ctrl + middle drag | Zoom, 0.05× to 40× |
| Numpad 1, 3, 7 | Front, right and top in orthographic view. Hold Ctrl for the opposite side. |
| Numpad 5 or P | Switch between perspective and orthographic projection |
| V | Recall the saved viewpoint |
| F12 | Render this view as a finished picture beside the document, `NAME-1.png` and so on. Hold Shift for a clear background. |
| Tab | Hide or restore the controls |
| Space | Pause or resume the rig, flipbooks and particles together in this window |
| 1 | Solid · neutral clay to inspect shapes without paint or effects |
| 2 | Studio · world-space sun, sky, ambient fill, soft shadows and local lights |
| 3 | Classic · the original photographic backdrop, key and rim lights |
| 0 | Resume the mode saved in the scene |
| F or numpad decimal | Center the scene and fit it at the current angles |
| Home | Reset to the default three-quarter view and fit |
| Esc | Dismiss an open menu first, then close the window |

Orbit, zoom and playback keep the same pixel dimensions as the still viewport, up to 8,388,608 pixels (including 3840 × 2160). Larger views scale proportionally. Motion uses fewer shading samples and smooths high-contrast corners. Pause and release the camera for the highest still quality. Space leaves the source and exported playback unchanged. Reloading starts the clock again.

The desktop starts in perspective at 66.17° azimuth and 26.47° elevation. Its default lens matches Blender’s 50 mm viewport. Studio lighting keeps its 50° vertical field of view. The viewer orbits the center of the scene bounds with a stable distance. The filename is the window title. The overlay appears only in the desktop viewer.

On Linux the window requires X11 or XWayland. If the desktop input service is unavailable, try `XMODIFIERS=@im=none joltcad view chair.forge`. Rendering PNGs and running the MCP server work without a display.

### Live lighting and effects

Keys change only this window. An explicit mode change in the document clears the local override. Use `lighting solid`, `lighting studio` or `lighting classic` to persist a mode for all clients. Classic is the default for existing files. For an evening preview, try `lighting studio 19 2 343755`. The numbers set clock time in hours, brightness and ambient RGB. Try `lighting studio 14` to compare midday.

Studio and Classic show wall images, flipbooks, floating holograms, point lights and particle systems. The viewer advances effects even when there is no playing skeleton. Reloading the scene restarts the clock. With a still camera and static geometry the viewer reuses the lit image and depth buffer, so it only needs to composite the moving layers again. Use `help effects` for commands and `effects` to inspect the scene.

Studio mode approximates [Roblox global lighting](https://create.roblox.com/docs/environment/lighting) using the test stage's sun and moon directions at 41.733333° latitude, a procedural sky, a highlight curve and unshadowed point lights. It applies tone mapping to panels while Classic shows their original colors. Place overrides, skyboxes, reflections, post-processing and device graphics settings can change the result. For an actual engine frame use the native Studio stage and `joltcad proof` described under **Compare with the Roblox engine**. Holograms and particles are clipped by opaque geometry. Previews use a repeatable particle seed, warm-started emitters and approximate built-in sprites. Exact particle positions and animation phases can differ in Studio. Close-ups with many overlapping sprites may sample fewer particles to limit overdraw.

### Playback

| Scene edit | Effect |
|---|---|
| `play clip` | Start the named clip at time zero in the live window. Follow its loop or once mode. A scene reload restarts playback. |
| `pose clip second` | Hold one pose at a nonnegative time. Loop clips wrap, once clips clamp. |
| `rest` | Stop playback and show the bind pose. |

These edits persist in the document. Static previews and `joltcad render` default to time zero. Set the preview time to sample a playing clip and its effects together. A held `pose` fixes the skeleton while the effects continue. Queries such as `bounds` and geometry exports refer to rest geometry. The window uses draft resolution during motion.

Use standalone `frames clip folder [fps [width height [az el]]]` or `./joltcad frames IN.forge CLIP NEW_FOLDER [fps [width height [az el]]]` to write a new sequence from the named clip regardless of display state. Use complete argument pairs for dimensions and angles. Defaults are 24 fps, 640 × 640, 32°, 18°. Limits are 1–60 fps, up to 600 frames, 1–4,096 pixels per axis and 2,097,152 pixels total per frame. Files begin at `0000.png`. Frame i samples i/fps seconds. The count is ceil(duration × fps), excluding the endpoint. Camera fitting uses a common envelope sampled at 17 times. Very fast excursions can still leave that frame. For example, run `./joltcad frames examples/character.forge wave WaveFrames 24 720 800 19 10`.

### Camera sequences

Use the standalone tool command `shots NEW_FOLDER fps width height KEY KEY ...`. Each key is `seconds,azimuth,elevation,zoom` or `seconds,azimuth,elevation,zoom,panX,panY` with no spaces inside. This example orbits for two seconds, then cuts to a close-up for another two seconds.

```text
shots Tour 24 960 720 0,35,16,1 2,65,12,1.3 2,90,12,2,0,.12 4,110,10,2
```

The CLI equivalent starts with `joltcad shots model.forge Tour` followed by the same numbers. One load and one set of reference bounds serve the sequence. The camera uses desktop perspective and the document's saved lighting, playback and timed layers. Use `play` first to animate a rig. Camera keys never change the document. Values interpolate linearly. Use unwrapped degrees for a full orbit. Later keys at the same time make a cut. The scene clock keeps advancing through cuts.

- Supply 2–128 keys starting at zero, in time order, up to 600 seconds. Use finite numbers. Azimuth is limited to ±1,000,000°, elevation ±90°, zoom 0.05–40. Pan moves the image by fractions of the whole frame, right and down positive, ±40 per axis, default zero.
- Use 1–60 integer fps and 1–4096 pixels per side with at most 2,097,152 pixels per frame. The final key time is exclusive. The frame count is the duration times fps rounded up, 1–600 frames.
- Output is a new folder containing `0000.png` onwards, at most 1 GiB in total. The session uses a safe sibling name. A failed sequence leaves no partial destination. Encoding video and audio is a separate step.

### Headless previews

#### Place a camera inside a room

```json
{"code":"viewpoint 0,-3.45,1.5 0,2,1.9 55","preview":"view"}
```

`viewpoint eyeX,Y,Z targetX,Y,Z fovDegrees` saves the eye and a point to look at in world meters. The vertical field of view is 5–150°. Use a different target off the vertical axis. The window starts at this viewpoint. Orbit, pan, zoom or press Home to leave it. Press V to recall it. `viewpoint off` removes it. The camera does not enter GLB or Studio exports.

MCP `"preview":"view"` uses the saved camera or reports an error if absent. For a single preview without changing the document use `"preview":{"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}`. Both use Studio lighting at time zero. Use `pose` to choose a moment. The placed camera clips at 3 cm and uses CPU rendering, including an approximate soft shadow over the dominant floor. Named views and angle arrays keep their own framing.

`joltcad render IN.forge NEW.png [width height [azimuth elevation [seconds]]]` writes a new opaque RGB PNG. With no explicit angles it uses the saved viewpoint in Studio lighting when present. Otherwise the defaults are 1280 × 960 and angles 32°, 25°. Dimensions are integers from 1 through 4096 with a combined limit of 8,388,608 pixels. The output path must be unused. Camera parameters apply to this image only. Seconds must be finite and nonnegative. For example, `./joltcad render room.forge still.png 960 720 12 20 1.5` captures the viewport at 1.5 seconds.

MCP calls can include `"preview":[32,25]` to return one 640 × 512 PNG with the text response. Supply `"preview":[32,25,1.5]` to inspect motion at 1.5 seconds. Omit it for text alone. Use `"code":"stats"` with a preview to inspect the current model without edits.

| View | Azimuth, elevation |
|---|---|
| Front | 0, 0 |
| Right | 90, 0 |
| Back | 180, 0 |
| Left | -90, 0 |
| Top | 0, 90 |
| Bottom | 0, -90 |
| Default | 32, 25 |

For PNG and animation output, Solid and Classic preserve parallel lines. Studio uses a [vertical field of view](https://create.roblox.com/docs/reference/engine/classes/Camera#FieldOfView) of 50°. The camera orbits the center of the world bounding box. Each corner must clear the camera by at least 0.1 meters, so very small objects can occupy less of the frame. Zoom with the wheel for inspection. Azimuth in degrees starts on −Y and turns toward +X. Elevation ranges from −90° to +90° above the XY plane. Fit targets 81% of the limiting dimension, using projected vertices in the orthographic views and the projected box in Studio. Holograms and particle emitters expand the fit by a stable envelope. Fast sparks may leave that area. Compare dimensions with `inspect` because this automatic fitting changes pixel scale across views. An empty scene displays the background alone.

### Hardware acceleration

On supported hardware, motion and frame sequences with at least 20,000 triangles use the GPU for camera visibility and the key light’s shadow map. This switch is independent of Studio’s per-mesh triangle limit. The renderer keeps unchanged vertex data resident and uploads changed geometry and transforms. The CPU handles materials, lighting, effects, overlay and PNG output. A missing adapter, unavailable device or oversized GPU buffer falls back to software.

Use `joltcad gpu` for a real draw and readback test. The renderer supports Vulkan, Metal and Direct3D 12 through wgpu. Set the environment variable `JOLTCAD_GPU=off` for the CPU path, or `JOLTCAD_GPU=on` to request hardware even for small scenes and single PNGs. Leave it unset for automatic selection. Fine silhouettes and texture sampling can differ slightly at subpixel boundaries. Use the same backend for comparison shots.

### Appearance and limits

The viewport uses interpolated normals, two-sided shading, soft shadows and screen-space ambient occlusion. Classic lighting adds an upper-left key light and cool rim. It samples repeating base-color textures bilinearly in linear RGB with UV (0, 0) at the upper left. A highlight rolloff and sRGB encoding finish the image. Metallic and roughness control approximate reflections. The backdrop and ground shadow are preview-only. A standalone GLB includes image panels as stills and omits the other effect layers. Use a Studio delivery to transfer the effect definitions. Lighting, shadows and tone mapping can differ in Blender. For final material judgments inspect the exported GLB under the intended lighting.

Navigation keeps the viewport dimensions within the pixel budget. A short pause restores the full shading sample count. Settled views of opaque geometry use 2 × 2 supersampling through 2,097,152 output pixels and one sample per pixel above that threshold. Very fine textures can alias and screen-space occlusion can miss hidden geometry. Preview cost grows with overlapping geometry, texture sampling and image area. No preview step changes mesh resolution or exported textures.

### Saved views

`camera ID auto` or `camera ID PART[*]` places a camera for you, close enough to fill the picture with the scene or with those parts. Add `view=front`, `lens=85`, `size=1024x1024`, `pad=.1` or `ev=.5` as needed. Views are `hero`, `front`, `back`, `left`, `right`, `top`, `bottom`, `iso`, `low` or `AZIMUTH,ELEVATION`. The numbers are fixed when you send the command, so send it again after the subject grows.

`camera ID ex ey ez tx ty tz lens sensor width height [EV]` stores a named Z-up perspective view. Eye and target are in world meters. Lens and horizontal sensor width are in millimeters. The horizontal field of view is twice atan(sensor / (2 × lens)). Set EV between −12 and 12. Use `cameras` to list IDs or `cameras ID` for JSON. The live viewport remains independently controllable.

```sh
./joltcad render examples/workshop.forge Close.png close
./joltcad proof examples/workshop.forge Close.png --camera close --check
./joltcad run examples/workshop.forge 'trace close Offline.png 16 17 .12'
```

Use `proof` with `--camera ID` to compare a full-resolution 8-bit RGB PNG against that camera. The dimensions must match. Omit `--check` to open the interactive comparison. Without a camera name, proof still reads the original Studio capture pose.

The standalone session command `trace CAMERA NEW.png SAMPLES SEED [RADIUS]` writes a new sibling file. It uses a CPU triangle hierarchy, up to three surface interactions, a sky and sun from the scene clock and disk sampling of local lights. Radius is in meters, default .1. Use 1–256 samples per pixel and at most 64 million samples total. It renders meshes at time zero. Panels, animated effects and emitters are rejected. Expect noise at low sample counts. Shading and exposure response differ from Studio.

In MCP request `"preview":"review:close"` with an edit, trial or query. The strip shows the accepted scene, proposed scene and four-times-amplified RGB differences. Each tile preserves framing up to 512 pixels on its longer side. Use `review:close:reference.png` for an opaque sibling reference with matching aspect ratio. Align the camera first. The report counts pixels differing by more than eight code values on any channel. It also lists up to 16 changed object IDs, mesh reuse, geometry checks and review time. Part changes cover object placement, geometry and materials. Lighting or animation can change pixels independently. The accepted image is cached per session and camera. Candidate images are rendered in full to cover changed shadows and reflections. The difference score measures change, not artistic quality.

## Locked inspection views and visual feedback

Use a lock to answer a specific review question over successive edits. A saved camera controls the framing. A lock adds a fixed film gate, lighting, display settings, pose time and optional material overrides. The mesh and ordinary finishes still follow the current revision. Locks, lighting profiles and surface marks are local to the document and replay with its journal.

### Review a guard

These commands assume a new, empty document. Use the normal project and revision checks when sending edits from a client.

```text
mat nickel D2D7DC .88 .17
box guard 2 .32 .52 .055 :nickel
camera front 0 -3 0 0 0 0 44 36 320 192
lookdev booth strip rotate=12 chart=on
lockview hero front full look=@booth samples=8 seed=11
markview stripe hero point 145,96 note=check_reflection
lockview detail front detail look=@booth focus=stripe zoom=2 size=256x192
```

Inspect a single pass with a preview. The optional final number selects a zero-based frame.

```json
{"code":"probeview hero curvature @stripe","preview":"inspect:hero:markup.stripe:0"}
```

Run each output command alone. This one writes a labeled contact sheet, the individual PNGs, a color chart and a machine-readable manifest in a new sibling directory.

```text
examine GuardReview detail passes=quick,trace,highlights,mask.stripe,markup.stripe,curvature,thickness,ids verify=on
```

In the desktop viewer press **I** to inspect. Click a surface and press **Ctrl+M** to save the point. The viewer chooses the first free name such as `pin.001` and records the active metric as its note. A click alone keeps the choice in the window. Saving uses the revision read at the click and refuses a changed file. Use the middle button to orbit, the right button to pan and Shift-click for the second surface along a ray. **H** cycles heat maps and **Shift+H** steps back. Pause playback with **Space** and release the camera to inspect a settled heat map. **I**, **Tab** or **Esc** dismisses inspection. Saved pins reappear with **I** after reopening the file.

Use `viewmarks` to find saved names. For example, `viewmarks pin.001 hero` gives the projected point and its visibility, `probeview hero thickness @pin.001` measures that same surface through an occluder, and `remarkview pin.001 gap_in_strip` attaches a short note. Desktop rings are orientation aids. Visibility in a specific camera is given by `viewmarks` and the corresponding mask. Ordinary saved views, geometry exports and materials stay free of pins and heat maps.

### Save and compare setups

`lockview ID CAMERA full|profile|detail|turntable` starts from an existing `camera`. Full, profile and detail keep the supplied direction. For a side profile use a side camera. A turntable orbits the target about world Z. It defaults to 24 angles, while the other kinds default to one frame. Options follow the view kind in any order.

| Option | Meaning |
|---|---|
| `size=1280x720` | Full film width and height, defaulting to the saved camera. Each axis accepts 1–4096 with up to 8,388,608 pixels. |
| `crop=80,60,240,180` | Top-left origin and width and height in full-film pixels. The crop retains the same rays, perspective, lighting and random sample locations. |
| `focus=stripe zoom=2` | Recenter on a saved point at the first frame. Store its world location when locking. Zoom changes the projected scale by 0.01–100. |
| `isolate=guard* cut=y,0,+` | Keep an object, prefix or `*`, and optionally the positive half-space on x, y or z. Use `-` for the negative side. Sections clip primary, shadow and reflection rays. There is no cap mesh. |
| `mat=guard*:nickel` | Copy a material onto matching inspection draws. Up to eight overrides apply in order. The last match wins, including on split material slots. Keep referenced images beside the project for replay. |
| `look=@booth` | Use a local profile or `scene`, `studio`, `daylight` or `strip`. The default is `scene`. |
| `rotate=35 ev=.5 transform=neutral` | Override rotation in degrees, total exposure in stops and display transform. Otherwise camera EV and profile EV add. Exposure is limited to ±12 stops and rotation to ±360°. |
| `clip=Hover t=.25` | Select a clip and initial time in seconds. `clip=rest` fixes the bind pose. Omitting `clip` follows the playback choice at lock creation, including a held time. Initial time is 0–10,000 seconds. |
| `frames=48 duration=2` | Choose 1–600 frames over 0.0001–600 seconds. Duration defaults to clip length or two seconds. |
| `samples=8 seed=11` | Use 1–128 spatial samples per traced pixel and a repeatable unsigned 32-bit seed. The defaults are four and one. |
| `temporal=4 shutter=.5` | Sample a fraction of the frame interval. Use 2–16 samples with a shutter greater than zero and at most one. The default is one sharp sample and zero shutter. |
| `fx=off` | Suppress effect layers and animated light controls while retaining the baseline scene lamps. The default is on. |
| `texels=1024 budget=20000` | Set the target density and nominal map side, 1–16,384, and the triangle budget per source mesh, 1–2,000,000. |

`viewlocks` lists locks and `viewlocks ID` returns the saved setup as JSON. Use `viewdiff ID` to compare the source camera, scene lights, light controls, profile, playback, geometry, materials and overrides with the current revision. `viewdiff A B` compares two captured baselines, including framing, timing, sampling and section choices. A model fingerprint includes rest positions, indices, transforms, normals and UVs. Separate fields report live effect recipe changes and the evaluated pose at the first locked instant. Use `timecheck` and posed images to review changes elsewhere in a clip.

A lock copies the scene lamp definitions, their bindings and pulse settings, the FX lens and the resolved profile. Bound lights still follow the evaluated host. Non-light effects, their spill and the animation keys follow the current revision. A removed required host or clip can prevent evaluation. Choose a new name to retain both baselines. `unlockview ID` releases one. A document holds up to 32 locks and 32 named lighting profiles.

### Inspect a finish under repeatable light

```text
lookdev bench studio ev=.25 rotate=20 transform=neutral chart=on area=-35,50,3,2,1,3,FFF4EA strip=45,20,2,.08,1.4,7,FFFFFF card=0,10,1,.12,1,0,000000
lockview soft front full look=@bench samples=12
lockview sky front full look=daylight samples=12
lockview lines front full look=strip samples=12
```

`lookdev ID BASE` creates or replaces a reusable profile. `viewlooks` lists names and `viewlooks ID` shows its values. Replacing a profile leaves existing locks intact. `scene` uses the procedural scene sky and lights. `studio` adds broad soft boxes and a black card. `daylight` uses a neutral sky and directional source. `strip` uses narrow bright rectangles against a dark environment. Scene point lights contribute in each setup.

Each extra `area`, `strip` or `card` takes azimuth, elevation, distance, width, height, relative linear radiance and an sRGB `RRGGBB` color. Angles are degrees about the locked target with azimuth zero at −Y and +90 at +X. Lengths are meters. Radiance accepts 0–10,000. A strip needs at least a 3 to 1 aspect ratio. A card affects reflections only and can have zero radiance to block a highlight. Up to eight rectangles can be added. Preset dimensions scale with the full film span. Custom rectangles keep their actual dimensions.

The `neutral` transform preserves gray and hue through a soft shoulder. `srgb` clips linear values at display white. `filmic` applies a stronger channel-wise curve. `chart=on` adds a separate 24-patch `chart.png` with declared linear values, encoded colors and center coordinates in the manifest. It includes an 18% gray and a step wedge through 16 times white.

Both `quick` and `trace` sample the material finish, including polish maps, brush direction, coat normals, thin-film color and emission. Rotating the brush changes the width of a reflected strip. A smooth top coat can carry a narrower reflection over that brushed base. The inspection renderer estimates transmission as a stack of thin sheets. Use the offline renderer to check a refracted silhouette or transport through a solid.

`highlights` reports exposed linear peak, above-white pixels, display clipping and potential discontinuities. Red marks clipping on a finish with metalness at least 0.75 and roughness at most 0.35. Amber marks other clipping. Purple marks a narrow dark notch between similar bright flanks with consistent normals on the same surface. The manifest includes example pixels for probing. An intentional groove or inlay can also trigger this heuristic. Measurements use the first shutter sample before screen effects.

### Pick, record and measure

Pixel coordinates use the original pass PNG, with `0,0` at the center of its upper-left pixel. For a crop they are relative to the crop. Fractional coordinates are accepted. Frame and triangle indices start at zero.

```text
pickview hero edge 144,82
markview corner hero face 144,82
markview patch hero region 125,80 159,104
markview loop hero lasso 125,82 158,82 160,103 136,109 through
markview other hero point 145,96 layer=1
measureview stripe other lock=hero frame=0
markfaces loop 0
viewmarks stripe detail
```

`pickview LOCK KIND ...` queries a selection. `markview ID LOCK KIND ...` records it. Use one point for `point`, `edge` or `face`, two opposite corners for `region`, or 3–64 polygon vertices for `lasso`. Edges snap to the nearest side of the hit triangle. A region or lasso records the whole source triangles hit by the covered pixel centers. Its representative point is the first hit in row order.

`layer=0` selects the nearest surface, including a transparent one. Layers 1–31 walk successive front and back intersections. `through` samples every layer in a region or lasso, with a 32-surface limit. Use `frame=N` to select an instant. `note=one_word` attaches a note of up to 160 bytes. `remarkview ID note` updates a note and `unmarkview ID` removes a mark. A selection can span 256 objects and 65,536 triangles. Totals are 128 marks, 4,096 object references and 262,144 triangle references.

`viewmarks ID [LOCK [FRAME]]` reports source identity, triangle, barycentric weights, UV, world coordinates and note. A locked query adds the projected pixel and visibility. `markfaces ID [OFFSET]` pages through 128 object and triangle pairs at a time. `measureview ID [OTHER] [lock=ID] [frame=N]` returns the selected triangle area, any selected edge length and, for a pair, the vector and distance between representative points in meters.

A mark follows its source through transforms, skinning and camera motion. A geometry fingerprint guards against picking the wrong face after a topology change. A stale result requires a fresh pick. Recreating an identical source ID, rest mesh and triangle order resolves to the same reference. The desktop writes `pinview ID OBJECT TRIANGLE B C FINGERPRINT [note]` using the returned source triangle and its second and third barycentric weights. This is also available to clients that already hold the exact reference.

### Read a local diagnostic

`probeview LOCK METRIC x,y [layer=N] [frame=N]` measures the same hit as the diagnostic pass. Replace the pixel with `@MARK` to evaluate a saved anchor. An anchor already selects the surface, so omit `layer`. The reply includes the measurement, unit, threshold, flag, identified object and linked source, source and display materials, normal, UV, stable anchor and suggested repairs. Heat maps run from blue through yellow to red. Purple indicates an unresolved measurement. For a flagged pass, copy the **Probe** coordinates from its contact sheet caption or read `probe_pixel` in the manifest alongside counts and the mean.

| Metric | Measurement and review threshold |
|---|---|
| `stretch` | Major to minor UV scale ratio on a triangle. Flag over 1.5. |
| `density` | Square root of UV texel area divided by geometric area. Flag below half or above twice the target texels per meter. |
| `flipped` | Flag winding opposed to interpolated normals or a back face exposed to the camera. Check open shells and inside views. |
| `thickness` | Follow the inward geometric normal to an exit on the same source object. Flag under 2 mm. Missing exits or inconsistent winding within 32 intersections are unresolved. |
| `curvature` | Greatest adjacent dihedral angle, with exactly coincident source vertices welded for this measurement. Flag over 45°. |
| `strain` | The signed edge length change of greatest magnitude against the rest triangle. Flag absolute changes over 10%. |
| `overdraw` | Distinct surface intersections along the pixel ray. Flag over four. More than 64 is unresolved. Coincident fragments can share a single intersection. |
| `seams` | Mark pixels within 1.5 pixels of a UV split along a welded two-face edge. |
| `aliasing` | Maximum projected footprint in texels per pixel on the local triangle plane. Flag over two. |
| `budget` | Source triangle count as a percentage of `budget`. Flag over 100%. |

Texture-based metrics use the largest map by pixel count, or the nominal square size in `texels` when no image is assigned. The thresholds are review aids. An open sheet can have no valid exit for the thickness test.

### Render and compare

`examine NEW_FOLDER LOCK [passes=...] [frame=N] [cache=on|off] [verify=on|off] [reference=NAME.png]` publishes into an unused directory beside the project. The default pass is `quick`. Omit `frame` for the full sequence. A single frame uses `PASS.png` and multiple frames use `PASS_0000.png` onward. In filenames `*` becomes `_all`. `sheet.png` presents up to 24 labeled panels and `manifest.json` records the setup, changes, exact sample times, files, pass statistics, cache hits and comparisons.

| Pass | Content |
|---|---|
| `quick` | Fast locked ray shading with direct shadows, reflected scene geometry, lights and reflection cards. |
| `trace` | Deterministic spatial sampling, soft area shadows, ambient occlusion and one shaded reflection bounce. Transparent surfaces use a bounded thin-sheet approximation. |
| `native` | The regular saved-view renderer at the same pose and effect time. Requires `look=scene` without extra panels, rotation, isolation or section cuts. Uses its own display response. |
| `fx` | The depth-tested effects layer on black at the same sample times. |
| `highlights` | Clipping and discontinuity candidates in the traced image. |
| `ids` | Exact source IDs in RGB, `R×65536 + G×256 + B`, zero for background. The manifest lists the current name mapping. The sheet uses preview colors for legibility. |
| `normal` | Interpolated world-space normal mapped from −1…1 to 0…255. |
| `depth` | Ray distance scaled over the visible range. Zero is background. Read `range_m` and the encoding in the manifest. |
| `object.S` | A binary visible mask for an object, prefix or `*`. |
| `mask.MARK` | A visible point, edge or selected-triangle mask in black and white. |
| `markup.MARK` | The quick image with an accent overlay and a ring for a visible point. |

All ten metric names also work as passes. Use `reference=before.png` for a single-frame pixel comparison against a sibling PNG of exactly the output dimensions. The order of preference is `trace`, `native`, `quick`. `difference.png` amplifies absolute RGB differences by four. Include object or selection masks for changed-pixel counts inside and outside each mask.

Each document has an independent inspection cache. Revisions of the same document can reuse static acceleration structures across camera and material changes. Static visibility and radiance caches cover up to 2,097,152 pixels. Moving geometry is intersected separately and invalidates radiance. A scene-light, material, cut or geometry change invalidates all affected shading, including reflected or shadowed surfaces outside a crop. Purely composited motion can reuse both shading paths. Native screen filters use a complete frame. The effects compositor uses full-film depth so offscreen bloom reaches the crop.

`cache=off` forces a fresh render. `verify=on` keeps caching enabled and compares every requested PNG pixel against a second uncached render before publication. Color, effects, IDs, normals and object masks are checked against the full film even for a crop. Crop-dependent passes such as normalized depth are checked in their own window. The manifest lists the full-film comparisons.

Choose up to 24 unique passes and 1,800 images. Per request, including verification, the limits are 128 × 1,048,576 pass pixels, 64 × 1,048,576 color samples and 256 × 1,048,576 posed triangles, plus an image working-set check. For an expensive job, use `frame=N`, a smaller film or fewer passes. A failure or cancellation leaves no published partial folder.

### Check a two-second loop

```text
lockview paired front full frames=48 duration=2 samples=4 seed=11
timecheck paired
```

```text
examine Motion paired passes=quick,trace,fx,ids
```

For the optional offline transport renderer use `reference @paired Ref17 16 11 frame=17`. This shares the saved film, crop, focus, time samples, pose, overrides, lamp controls, exposure and FX flag. It accepts scene lighting without added panels, rotation, isolation or a section cut. Its own sample count, seed, transport and display response apply. The unexposed linear file excludes screen effects.

The timeline is half-open. Frame `i` samples `t + i × duration / frames`, so the last sample at 24 fps is 47/24 seconds. Playback, lighting and effects share the clock. A shutter begins at the frame instant. Its evenly spaced midpoint samples cover the specified fraction of the interval. Diagnostic hits and selections use the sharp frame instant. On a turntable the same phase controls camera rotation. Scrub directly with `inspect:paired:trace:17` or `examine Single paired passes=trace,fx frame=17`.

`timecheck` reports the timestamps separately from what the scene does at those times. For a clip it measures maximum vertex displacement at the authored endpoints, immediately before wrap, exactly at the end and at the last rendered frame. It checks positional closure to 1 mm. The unwrapped authored endpoint exposes an incorrect final key even if playback wraps to zero. Point-light position and brightness deltas are reported separately. A black, depth-tested effects proxy with a maximum side of 128 pixels reports changed pixels and peak channel deltas. This proxy is a screening check. Use full-size `fx` and color frames to inspect small differences. The FX report distinguishes an exact repeat from closure within one RGB channel level. In a multi-frame export `first_last_equal` records pixel equality separately for each pass. Repeated images can be intentional holds, even with distinct timestamps.

## Choose a preview, a reference render or a lower detail model

For a finished picture or a camera move use [photo and film](#finished-pictures-and-films). This chapter covers quick drafts, a reproducible reference and detail levels.

### A fast change check

For a framing check use `"preview":"quick"`. To inspect a moving part in a saved camera, request `"preview":"draft:CAMERA"` or `"preview":"draft:CAMERA:SECONDS"`. The draft follows the scene's displayed pose at the requested time. Its simplified shading omits effects, full material optics and shadows. Use regular saved views and [inspection](#locked-inspection-views-and-visual-feedback) for surface approval.

The draft works at the saved camera resolution up to 1,048,576 pixels. It keeps frames below 65,536 pixels on the CPU. For larger frames it measures the first warmed GPU result for that size range against the CPU, including upload and readback. The GPU result must be finite, faster and within 0.001 per channel. The choice is cached for that worker and size range. Driver failure falls back to the CPU. Set `JOLTCAD_GPU=off` before starting JoltCAD to force CPU execution.

```text
gpucheck Hero backend=auto runs=11
gpucheck Hero Hover .25 backend=cpu runs=5
```

`gpucheck CAMERA [CLIP TIME] [backend=auto|cpu|gpu] [runs=5]` measures one pose with 1–31 runs. Use `backend=gpu` when a missing or failed adapter should fail the test. The JSON separates setup and visibility from compute. Look at linear skinning, frustum culling, material, lighting, ambient occlusion, transparency, postprocessing and fused frame cost. Each kernel uses common inputs. The frame pass begins after visibility and texture sampling. A kernel choice here describes this measurement. It does not switch the solver or the main viewport to another device.

### A repeatable linear-light crop

With a camera named Hero, run a standalone render into an unused sibling folder.

```text
reference Hero SteelProof 128 1701 every=32 bounces=6 denoise=on
```

Use `reference @LOCK NEW_FOLDER SAMPLES SEED frame=0` for an inspection lock with its saved crop and shutter samples. A plain camera takes `time=SECONDS` from 0 to 86,400. The seed is an unsigned 32-bit integer. Compare matching projections, shutter, exposure, materials and lights.

| Setting | Meaning |
| --- | --- |
| `SAMPLES` | 1–4,096 samples per pixel per shutter position |
| `bounces=6` | 1–16 path bounces |
| `every=N` | Accumulation interval, default final pass only. At most 64 passes per shutter position and 128 overall |
| `radius=.1` | Source radius in metres, from 0 to 10 |
| `scatter=single` | Approximate single scattering. Use `walk` for bounded random walks through translucent material |
| `denoise=off` | Set to `on` for edge-aware filtering guided by part, depth, normal and albedo |

The renderer samples finite sources and emissive surfaces, combines light and material sampling and handles glossy reflection, refraction, absorption and tinted shadows. Work is capped at 8 megapixels and 268,435,456 total pixel samples. Crop a small area before increasing samples. Output appears atomically when the job succeeds. Saved intermediate passes are progressive images, not resumable checkpoints.

- `linear.pfm` is unfiltered RGB float32, little endian and bottom up, before exposure or effect overlays. Compare errors in linear light.
- `raw.png` shows the unfiltered result mapped for display.
- `beauty.png` includes exposure, optional denoising, tone mapping and depth-tested effects.
- `manifest.json` records settings, per-pass progress and elapsed time. An interval smaller than the final count also writes pass PNGs.

A high-sample render from the same integrator can estimate convergence. It cannot establish accuracy against a measured material. Retain a separate reference when judging likeness. Builds without the `reference` feature still offer `trace` for a single PNG.

### Preserve movement during simplification

Run `lodcheck SELECTOR TARGET CLIP|rest [options]` first. The target applies to each selected mesh. Use `motionlod SELECTOR NEW_FOLDER TARGETS CLIP|rest [options]` for one to six strictly decreasing comma-separated targets between 4 and 2,000,000 triangles. Each level starts from the master. A rejected level leaves the document unchanged and publishes no partial bundle.

```text
lodcheck wing 8000 Hover samples=17 cameras=Front,Side error_mm=2 pixels=1 pop_mm=2
motionlod wing WingLevels 12000,8000 Hover samples=17 cameras=Front,Side error_mm=2 pixels=1 pop_mm=2
```

- `samples=9` accepts 2–64 motion samples. Use up to eight saved cameras. Omit the camera list when testing only world-space errors.
- `sharp=35` sets the crease threshold in degrees. UV boundaries, contact regions and corrective masks constrain collapses. Changing bone weights and deformation increase the cost of collapsing a vertex. Check named regions around feet and hinges explicitly.
- `error_mm=2`, `pixels=1` and `pop_mm=2` bound sampled surface distance, projected error and motion discontinuity. Passing a finite sample set cannot rule out artifacts between samples.
- `keep=letters*,gem` exempts those parts from reduction. Editable cages, emitting finishes and triangle-bound effect anchors require retention if their reduction would change protected data. The per-level work budget is 48 million samples.

Inspect `levels.json` for retained parts, locked vertices, measured maxima, times, full-scene triangle counts and bytes. Check the resulting `Level0.glb`, `Level1.glb` and later files in the destination viewer. For dense deformation, review [animated GLB sampling](#glb-and-blender-handoff) separately.

## Lighting, signs and effects

Open `./joltcad view examples/prism/Station.forge`. The painted cable cars move across a wall, a crystal floats above the pedestal and flames rise from the hearth alongside smoke and sparks. Press **1** for plain geometry, **2** for Studio lighting, **3** for Classic or **0** to resume the saved mode.

To inspect the same project through MCP, open a copy of `Station.forge` with `Alpenglow.png` and `Crystal.png` beside it. Send `{"code":"effects;assets","preview":[25,20,0.1]}` and then `{"code":"effects departures","preview":[25,20,1.4]}`. The second reply includes the exact command to edit the display.

### Build and retime an effect

Open `examples/starwell.forge`. The two fountains have the same construction. The right one runs at 86% speed. The gate, sparks, ground ripples, orbit and warm rim lights are separate layers. No PNG or asset upload is required for this example.

For a fresh project, send the following once. The result is saved only if the project is blank and geometry checks pass. On `project=ask`, stop and ask whether to continue or start fresh.

```json
{"code":"start kit arch portal palette=dusk;fx glow gate 0 0 0 1 FF7929;lighting studio 18","preview":[18,12,0,1.5]}
```

Read the four frames across the top and then the bottom, at 0, 0.5, 1 and 1.5 seconds. Use `trial fxedit glow.* speed .7;fxedit glow.* tint 35AEFF;require` with the same preview. If the timing reads well, send the returned `accept TOKEN` command. To refine just one layer, query `effects glow.ripple`, adjust the returned command and send it back.

#### Layered recipes

`fx ID TYPE x y z [scale [RRGGBB]]` takes a ground center and scale from 0.1 to 4. The default is 1. Pick a new group ID of at most 48 characters. Occupied prefixes fail. It creates native layers under `ID.`. These reuse the normal effect budgets and each can be edited independently. The saved source keeps the compact command and any later edits.

| Type | Design at scale 1 | Default tint | Layers |
|---|---|---|---|
| `gate` | Arch facing −Y with two nested filaments, a soft veil and contact sparks. Fits the default portal kit. | `47E7FF` | 8 beams, 2 waves, 3 emitters, 1 light |
| `fountain` | Two staggered sets of jets. The four outer arcs land 1.55 m from the center. | `57BCFF` | 8 beams, 2 waves, 5 emitters, 1 light |
| `beacon` | A 6 m vertical column with six smaller rays. | `FF9159` | 8 beams, 2 waves, 1 emitter, 1 light |
| `halo` | Four broken arcs at 1.65 m with rising tips. | `DC8BFF` | 16 beams, 2 waves, 5 emitters, 1 light |

`fxedit S move dx dy dz` translates world effects, including both ends of a beam. Mounted panels stay with their mesh. `fxedit S tint RRGGBB` recolors lights, holograms, waves, beams and emitters. Beams keep a lighter start. `fxedit S speed factor` multiplies beam pulse speeds and sheet frame rates, divides wave duration, delay and period by the factor, and multiplies emitter rate and speed while dividing lifetime. Particle gravity and built-in hologram bobbing stay fixed. Values from 0.1 to 10 are accepted if every changed layer stays within its own limits. These edits compound. Use an individual ID, `prefix*` or `*`. Inapplicable layers are skipped. No applicable layers or a budget violation fails the batch. `unfx glow.*` removes that entire prefix.

#### Custom beams and waves

`beam ID x1 y1 z1 x2 y2 z2 width RRGGBB [end_width [end_RRGGBB [bend [speed [opacity]]]]]` draws a tapered, camera-facing ribbon between points at least 0.001 m apart. Width is 0.001–28 m and end width may taper to zero. Omitted end width and color match the start. At fraction `t` between endpoints, add `4 × bend × t × (1 − t)` meters in Z. Signed midpoint bend ranges from −280 to 280 m. Pulse speed spans −10 to 10 cycles per second, with negative values reversing direction. Zero speed produces a steady beam. Default bend and speed are zero. Both commands accept opacity 0–1, default 1.

`wave ID x y z radius RRGGBB [width [duration [delay [period [opacity]]]]]` expands a horizontal ring from its center to a centerline radius of 0.01–140 m. Full width is 0.001–28 m up to the radius, default 8% of radius with a 0.001 m floor. Duration is 0.05–60 seconds, default 1. Delay is 0–600 seconds, default 0. Period 0 plays once. For a loop choose a period from duration to 600 seconds, including any pause. At normalized age `u`, the radius fraction is `1 − (1 − u)²`, width fraction `1 − 0.65u` and opacity fraction `min(u / 0.045, 1) × (1 − u)^1.5`. A ring is invisible at its exact start. Sample around a quarter of its duration to inspect it.

```text
beam current -2 0 .1 2 0 .1 .12 A9FCFF .02 4075FF 1.4 .8 .95
wave pulse 0 0 .03 2.2 64D8FF .15 1.3 0 2
wave echo 0 0 .04 2 BCF8FF .045 1.1 .18 2 .7
```

### Add an image from an AI tool

1. Ask the image tool for a PNG with the same aspect ratio as the wall face. Use transparency around a cutout. For motion, request a grid of equally sized frames with the same subject, camera and scale. Keep text inside each cell with no outer border or gutters.
2. Save the result beside the `.forge` document. A new filename such as `route_v2.png` keeps older revisions replayable. Send only the basename through MCP.
3. Place the artwork with one batch. For example, a 4 × 4 sheet named `route.png` with a 2:1 aspect ratio can fill a 4 × 2 meter sign.

```json
{"code":"box wall 4 .15 2 @0,0,1;lighting studio 16;panel route wall front route.png 1 4 4 8;require","preview":[0,0,0.5]}
```

This loops 16 frames over two seconds. For a still use `panel route wall front route.png`. Repeat an effect's ID to replace all its settings. Changes participate in the same atomic batch, revision and undo history as geometry.

### Commands

Positions use world meters with Z up. All colors are sRGB `RRGGBB`, optionally prefixed with `#`. Supply trailing options in order. Effect IDs use the regular object spelling rules in their own namespace. An effect may share its name with a mesh.

| Syntax | Meaning |
|---|---|
| `lighting studio [clock [brightness [ambient]]]` | Save the Studio approximation. Supply the hour from 0 to 24, brightness from 0 to 10 and ambient color. Each call resets omitted values to 14, 2 and `646978`. |
| `lighting solid` or `lighting classic` | Save a mode without changing the previous Studio settings. Solid hides effects for geometry inspection. Classic keeps the original backdrop. |
| `panel id target face file.png [opacity [cols rows fps]]` | Cover one local bounding face of an existing unbound object. The image stretches to fit. Opacity defaults to 1 and ranges from 0 to 1. |
| `hologram id file.png x y z width height [color [cols rows fps]]` | Float a camera-facing image around the given center with a moving scan line. Both dimensions must be 0.001–573.44 m. White `FFFFFF` keeps the source tint. |
| `particles id kind x y z [rate [life [speed [size [color [sprite.png]]]]]]` | Emit upward from one point. Choose `fire`, `smoke` or `sparks`. Override defaults in order. A custom sprite uses the entire PNG. |
| `light id x y z color range [brightness]` | Add a point light. Range is 0.01–16.8 m. Brightness is 0–10, default 1. A particle emitter alone does not illuminate nearby meshes. |
| `asset file.png image_id` | Associate the basename with a decimal Roblox image ID from 1 to 9,007,199,254,740,991. This records a mapping locally. Use `asset file.png -` to remove an existing mapping. |
| `unfx id`, `unfx prefix*` or `unfx *` | Remove one effect, matching layers or all effects. Retain meshes, image mappings and lighting settings. |
| `effects` | Report saved mode, clock, brightness, ambient color, counts and sorted effect IDs. |
| `effects id` | Return a replayable command with explicit values for that effect. |
| `assets [offset]` | List up to 32 effect image filenames and IDs in sorted order, including mappings reserved for future use. A dash means no ID is assigned. If the list ends with `...`, continue with `assets 32`, then `assets 64` and so on. |
| `help effects` | Return compact command signatures. |

**Panel orientation.** A face name refers to local axes before object rotation. Front is −Y, back +Y, left −X, right +X, top +Z and bottom −Z. Panels follow changes to the target's transform and bounds. Use a thin, flat box for a precise sign. A panel is a rectangular projection and does not follow curved UVs.

Copies, mirrors, patterns and arrays create meshes only. To transfer a panel, replace its target before deleting the old mesh, for example `copy wall newWall;panel route newWall front route.png;delete wall`. Removing a target, including a consumed boolean tool, removes its panels. Remove panels before using `bind` or `skin` on a target. Free-standing effects use world coordinates and stay in place when a mesh moves.

**Frame order.** A grid must contain 2–256 cells and divide both pixel dimensions exactly. Set the playback rate from 0.01 to 60 frames per second. At time `t` the frame index is `floor(t × fps) mod (cols × rows)`. Start at the upper left and advance across rows. Omit all three grid fields for a static image.

### Particle presets

| Kind | Rate per second | Lifetime in seconds | Speed in m/s | Size in m | Tint |
|---|---:|---:|---:|---:|---|
| `fire` | 28 | 0.85 | 1.35 | 0.45 | `FF7818` |
| `smoke` | 8 | 2.4 | 0.75 | 0.55 | `55566B` |
| `sparks` | 14 | 0.8 | 2.7 | 0.045 | `FFD55C` |

The allowed ranges are 1–400 particles per second, 0.01–20 seconds of life, 0–100 m/s and 0.001–2.8 m. Keep rates low, especially for mobile. Roblox documents [particle rate and lifetime limits](https://create.roblox.com/docs/effects/particle-emitters). A sample fireplace edit is `particles flame fire 0 0 .4;particles trail smoke 0 0 .9 4;particles embers sparks 0 0 .5;light warm 0 -.4 .8 FF7722 3 1.5`.

### Files, budgets and delivery

- Each scene supports 128 named effects, including up to 16 lights, 32 beams and 16 waves. The sum of `ceil(rate × life)` across emitters may not exceed 2,048. Store up to 128 asset mappings independently.
- Use regular nonsymlink files with lowercase `.png` extensions. Basenames allow letters, digits, dot, underscore and hyphen, up to 128 ASCII bytes, with no leading dot. Use static 8-bit PNGs up to 4,096 × 4,096 pixels and 32 MiB each. RGB, RGBA, grayscale, grayscale with alpha and indexed color are supported. Animated PNGs, GIFs and videos need conversion to a sprite sheet first.
- The effect image budget is 256 MiB for original PNG bytes plus decoded RGBA, separate from mesh texture storage. Uses of the same basename share one image. The Studio package copies the original PNG bytes, including any embedded metadata. Keep images beside the scene for replay and undo.
- Geometry queries cover the underlying meshes. Plain `export` includes mesh materials, skeletal animation and static panel snapshots. Use `glb_check` for an effects inventory. Send `studio Delivery` alone to include the effect data and original images. For a persistent Studio import, set image IDs accessible to the destination experience. The local preview can run without them. Check the Studio result before publishing.

### Check a visual cue

Give the player a clear focal point. Stage a small lead-in, legible impact and quieter tail. Following [Riot's visual hierarchy principle](https://www.leagueoflegends.com/en-us/news/dev/clarity-in-league/), compare the important effect against nearby distractions. In `examples/starwell.forge`, try the following draft.

```json
{"code":"trial fxcheck veil.* .6 18 12;fxfocus veil.* west.* .4;fxcheck veil.* .6 18 12","preview":[18,12,.2,1]}
```

`fxcheck PRIMARY [SECOND=0 [AZ=32 EL=25]]` compares three 224 × 144 renders with the same camera, bounds, emitter seeds and playback time. It needs Classic or Studio mode, a matching ID or prefix with `*`, a nonnegative time and elevation from −90 to 90 degrees. For each group the tool removes just those layers and measures how much the full shot changes. Support includes all remaining effects, including panels. Changed pixels count when the sum of absolute sRGB byte differences is at least 24. `primary_px` and `support_px` count those pixels. `primary_delta` and `support_delta` sum their differences. `unseen` means no primary pixels passed the threshold, `support-dominates` means the other layers have the higher total, otherwise `primary-leads`. Large background panels can dominate this measure. Check the actual preview from the player angle before deciding.

`fxfocus PRIMARY SUPPORT [FACTOR=.35]` protects the primary group and multiplies selected supporting beam and wave opacity, light brightness and particle emission rate by the factor (0.01–1, minimum 1 particle per second). Select by exact ID, `prefix*` or `*`. Panels and holograms keep their artwork. Missing primary or no eligible support fails the batch. Repeated edits compound. Preview a trial before accepting it.

## Attached effects, glow and delivery

Use `fxbind` to make an existing beam, wave, light, hologram or particle emitter follow a moving part. Use `fxpulse` to synchronize a group and `fxglow` to separate a visible core from reflected light and lens bloom. Each command accepts an effect ID, `prefix*` or `*` for `S`. An invalid member rolls back the batch. The normal source history stores attachments, controls and destination choices.

### A moving discharge

This example uses meters and seconds. The socket marks the top of the blade. The arc and lamp start at that socket, while the sparks use the same point expressed in the Grip bone's coordinates.

```text
box blade .3 .2 2 @0,0,1
socket blade tip point .5 .5 1
joint Root - 0 0 0
joint Grip Root 0 0 0
bind blade Grip
clip slash 1 once
track slash Grip 0,0,0,0 1,0,90,0,1,0,0
play slash
beam arc 0 0 0 0 0 .7 .06 45AEFF .01 AAFFFF .07 2
light lamp 0 0 0 45AEFF 2 3
particles sparks sparks 0 0 2
fxbind arc socket blade tip
fxbind lamp socket blade tip
fxbind sparks bone Grip
fxpulse * 175 3 .06 .3 .25 .5 1.4
fxglow arc 2 .4 1
fxsample * .25
fxpath arc .25
fxexposure arc .25
```

`frames slash SlashFrames 48 640 480` writes 48 PNGs to a new directory. A moving rig and its attached effects share the same time and the same clip-wide camera fit. A static `pose` freezes the rig while effect time can still advance. For exact comparisons, use the same clip, seconds and camera on each revision.

### Mount and inspect

```text
fxbind S object id [keep]
fxbind S socket id name [keep]
fxbind S surface id triangle u v [keep]
fxbind S bone joint [keep]
fxunbind S
fxsample S [second=0 [clip]]
fxpath beam [second=0 [clip]]
```

- By default the existing coordinates become local to the named rest frame. `keep` preserves the current authored world coordinates at rest and applies subsequent changes relative to that frame. An object uses its transform. A socket adds its fractional local bounding-box offset. A bone uses its rest axes and animated pose.
- `surface` uses a zero-based triangle in the source mesh. For vertices A, B, C the point is `(1−u−v)A + uB + vC`. Require `u ≥ 0`, `v ≥ 0` and `u+v ≤ 1`. Local X follows AB and Z follows the face normal. This frame follows actual deformed vertices, including smooth skinning. Choose a surface or bone when a whole mesh has no single rigid transform.
- Both beam endpoints use one frame. The host transforms the offsets, bend direction, ring plane and particle trajectories. Widths and sprite dimensions stay in meters. Panels already have a target face. Changing a bound effect with `fxedit` edits its stored coordinates. `fxunbind` returns to those untransformed coordinates.
- Missing bones, missing sockets, collapsed frames, invalid barycentric weights, out-of-range coordinates and changed triangle indices fail the operation. Unbind before deleting a host or changing a referenced face. `unfx` clears the associated choices. Use it before reusing an ID for a different effect kind.
- `fxsample` returns JSON with the origin, synchronized gain, active binding and relevant fields such as beam end, point brightness, range or spill position. `fxpath` returns one beam's ordered branches with world points and widths. Branch zero is the main stroke. An explicit clip samples that clip at the supplied time. Otherwise sampling uses the saved play or pose state.

### Drive motion and brightness

```text
fxpulse S seed [branches=2 [drift=.025 [flicker=.25 [impact [period=0 [taper=1]]]]]]
fxpulse S off
fxglow S core spill bloom [radius=8 [knee=.68 [focus=1 [range=1.5]]]]
fxglow S off
fxlens EV [on|off]
fxexposure S [second=0 [EV [az=32 el=25]]]
```

A shared unsigned 32-bit seed drives deterministic paths and brightness. Recoloring never changes knot positions. Use 0–6 forks, 0–10 m of drift, 0–1 flicker and 0.1–8 taper. The beam uses 16 main spans and five spans per fork. Taper controls interpolation toward the authored end width. Flicker also varies the widths, while the original beam speed controls its travelling band. The same seed selects the local particle pattern.

Omit `impact` for continuous flicker. Set a peak at 0–600 seconds, optionally repeating every 0.05–600 seconds. Period zero gives a single peak. Repeating pulses use harmonics that meet continuously at the loop boundary. A wave still follows its own visibility schedule.

| Control | Meaning |
|---|---|
| `core`, 0–64 | Linear intensity of the visible layer. A light gains a visible point core. Zero allows spill alone. |
| `spill`, 0–10 | Point-light brightness before pulse modulation. Uses the beam's moving midpoint, a panel's outward face or the emitter origin. For a light this overrides its original brightness. |
| `range`, 0.01–16.8 m | Point-light falloff range. One derived spill per non-light with positive spill counts toward the existing limit of 16 lights. |
| `bloom`, 0–4 | Amount of the core sent to the soft lens pass. |
| `radius`, 1–64 | Blur radius in pixels at 512 pixels of image height. |
| `knee`, 0.05–0.99 | Start of the soft shoulder that rolls bright channels toward white. |
| `focus`, 0–1 | Per-effect bloom mask. Zero keeps the core and reflected spill while excluding this source from the lens. |

`fxlens` sets the exposure of enhanced effects from −12 to +12 stops and switches bloom on or off. The default is `0 on`. The preview accumulates floating-point linear light over the shaded plate before the shoulder and final sRGB encoding. Lens controls leave mesh material settings alone. The local spill is a bounded point-light approximation.

`fxexposure` requires at least one selected glow layer. It renders a 256×192 Studio daylight plate and a midnight plate at the requested time, independent of the saved lighting preset. Each has `bloom_off` and `bloom_on` measurements. The selector defines the visible core mask. Other layers remain in the picture. A supplied EV changes only this check.

- `core_px` counts pixels with more than 8% source coverage and positive energy. `peak_linear` measures the brightest channel before the shoulder.
- `raw_clipped_px` counts core pixels at or above 1 before the shoulder. `clipped_px` counts core pixels reaching 255 on any displayed channel. The corresponding `raw_clipped_area` and `clipped_area` divide those counts by the core area.
- `contrast` compares mean linear display luminance in the core and the surrounding two-pixel ring as `(lighter + .05)/(darker + .05)`. `neighbor_px` and both mean luminances are included. An empty mask or missing ring yields null for undefined measures. Check the silhouette as well as the numbers.

### Choose a destination

```text
fxmap S glb auto|omit|native|still [second]|ribbon [fps seconds]|sequence [fps seconds]|flipbook
fxmap S studio auto|omit|native
fxmap S frames auto|omit|sequence
fxreport glb|studio|frames|trace|static [S [offset]]
glb_check [panels=SECONDS|off] [target=glb|studio|frames|trace|static] [fx=S] [offset=N]
```

`auto` clears the override for that destination. `omit` leaves the authored effect in the project and other destinations. The default GLB embeds unlit panel snapshots at the selected time and omits the other effect classes. `panels=off` suppresses every panel, including explicitly mapped panels. For a portable version of the discharge use the following choices before the separate export command.

```text
fxmap arc glb ribbon 16 1
fxmap sparks glb sequence 16 1
fxmap lamp glb native
glb_check
```

| Destination and mapping | What plays |
|---|---|
| GLB `native` | A point light uses `KHR_lights_punctual`. Its node can follow a rigid host or bone. Brightness is sampled at zero. The receiving viewer must support the extension. Smooth-surface motion and the visible lens core need a separate fallback. |
| GLB `ribbon` | Beams use crossed unlit strips with sampled color, width, forks and opacity. Waves use expanding ring meshes. Samples switch using standard STEP scale tracks. |
| GLB `sequence` | Non-light effects use separate emissive textures. Panels preserve original cell resolution. Other effects use 128×128 RGBA cards projected in the effect's frame. Cards have a fixed viewing plane. |
| GLB `flipbook` | An animated panel or hologram uses a single atlas, fixed UV cells and STEP visibility. A hologram loses its camera-facing behavior and scan shader. Panel exports preserve artwork and opacity, with no live glow shader. |
| GLB `still` | Freeze a panel cell or a projected effect card at a chosen second, default zero. The card emits color without illuminating the scene. A wave must be visible at that instant. |
| Studio `native` | The sidecar creates editable GUI, Beam, ParticleEmitter and PointLight components. Rigid attachments follow their imported mesh or bone. The client evaluates seeded beam forks, taper, pulse and spill. Studio supplies its own particle randomness. Smooth-surface anchors fall back to the host's rest location. Permanent image components require mapped image IDs. Missing or ambiguous hosts abort replacement. |
| `frames sequence` | PNG frames and shots bake the local camera, exposure, lens and shading. Solid mode hides the FX. |
| `trace` and `static` | Read-only reports. Trace can sample lights in a still and rejects scenes containing non-light effects. A mesh-only static target has no live FX or skeletal playback. |

GLB and Studio delivery require at least one mesh. Animated GLB ribbon and sequence mappings default to 24 fps for one second. Choose 1–60 integer fps and a duration yielding 2–256 samples. Without a rig clip the exporter adds a `JoltFX` action. With clips it adds STEP channels to each selected action, preserving its duration. A shorter clip trims samples. A longer clip holds the last sampled ribbon or card. A flipbook cycles at its sheet rate. Smooth-surface animation requires a single selected clip. A still freezes its world pose. For matching an exact instant, export a named clip.

Allow at most 1,024 explicit samples, 8,192 sample/clip pairs, 131,072 visibility keys, eight million sampled smooth-surface vertices and 64 MiB of additional binary data. A destination must evaluate node scale animation and show emissive or unlit materials. Use frames to preserve the full camera-dependent look, lens response and reflected spill.

`glb_check` retains the grouped GLB inventory. Each effect line identifies its action, playback, binding when present, lost features and a fallback recipe where available. Each animation has a separate duration and playback status. Inspect `blocked=` before export. Use `target=studio` to check image IDs and `target=frames` to check the baked route. A long inventory gives a `next=` query with a zero-based offset. The report leaves the source and destination choices untouched. Actual export also validates geometry, image data and the chosen clip set.

## Editable effects in Roblox Studio

A single `studio Delivery` request packages the meshes and their visual effects. JoltCAD keeps the GLB portable. Roblox-specific lights, signs, particles and playback travel alongside the GLB. Standalone `export` writes geometry and animation only.

### Choose an import path

- **Local look check.** Install the bundled `JoltCAD.lua` plugin. Click **Preview** and select `Model.glb`, `Effects.json` and the exported PNGs together. The static preview gives picked PNGs precedence over saved IDs and leaves place lighting unchanged. Use Studio's normal importer for rigs and for a model you intend to save.
- **Persistent model.** Use [Studio's importer](https://create.roblox.com/docs/studio/importer) with **Meters**, **Merge Meshes** off, hierarchy and original names preserved. In Edit mode, select that one Model and click **Apply FX** in the plugin. Open its matching `Effects.json`. To apply global lighting too, click **Include lighting** before **Apply FX**. Set permanent image IDs before exporting.
- **AI or Command Bar.** Select the same imported Model in Edit mode. Review the exported `ApplyEffects.luau` from your own trusted export, then run its contents once via the Command Bar or a Studio agent. The file includes the data and importer. No plugin is needed. Leave `lighting = false` to preserve the place's settings. The plugin reads data files directly, so it is preferable for untrusted files and large scenes.

For a static prop that needs `WeldStatic.luau`, weld the fresh meshes **before** applying effects. The utility rejects existing constraints.

### Image handoff

Keep one local PNG for each distinct image or sprite sheet beside the scene file. Any image generator can create it. Transparent pixels survive in the exported image. Only images currently used by effects are included.

1. Create the effects. For example, place `sign.png` beside a fresh scene, then send the following edit.

   `{"code":"box wall 4 .2 2 @0,0,1;lighting studio 15 2 646978;panel sign wall front sign.png;light rim 0 -1 2 FFAC66 4;require"}`

2. For persistent use, import the image through Roblox's asset tools with permission from the owner. Use the **image** asset ID that the experience can access. Send `asset sign.png IMAGE_ID` after replacing `IMAGE_ID` with the decimal digits. Use `assets` to inspect saved mappings or `asset sign.png -` to remove one.
3. Send `studio Delivery` alone, using a new folder. The exporter never uploads images or publishes a place. Missing image IDs are acceptable for local previews. The persistent importer reports them before changing the Model.

When an ID is already available, the Command Bar alternative accepts an override in the generated script's `options` table. For example, replace the sample digits below. Keep large IDs in strings. The key may be the original name or the exported name.

```luau
local options = {
    assets = { ["Effect001.png"] = "1234567890" },
    lighting = false,
}
```

### Files and placement

Every Studio bundle carries `JoltCAD.lua`. An effects scene or `lighting studio` also adds `Effects.json` and `ApplyEffects.luau`. The `joltcad.effects.v1` JSON records mapped IDs as strings, source and exported names, image sizes, placement, timing and lighting. The optional `camera` block gives the center and half-extents of the shared world envelope in studs, the vertical field of view in degrees and the framing fraction. `Effect001.png` and subsequent files are exact copies of the source PNGs in filename order. Repeated references share one file. `Texture001.png` and similar files remain the base-color maps for the meshes.

| JoltCAD | Studio result |
|---|---|
| `panel` | A [SurfaceGui](https://create.roblox.com/docs/reference/engine/classes/SurfaceGui) on a thin, invisible, non-colliding carrier welded to the host mesh. One rectangular image covers the original local bounding face, even for a split mesh. The image sits 0.004 studs above that face. It does not wrap onto curved geometry. |
| `hologram` | A depth-tested [BillboardGui](https://create.roblox.com/docs/reference/engine/classes/BillboardGui) with a tinted image at 70% opacity, a scan line and a vertical float of 5.5% of its height. |
| Sprite sheet | An [ImageLabel](https://create.roblox.com/docs/reference/engine/classes/ImageLabel) clipped to one grid cell. Playback advances left to right and then down, wrapping at the requested frame rate. Normalized cropping keeps cells aligned even if Roblox resizes an image. Resizing can reduce fine detail. |
| `particles` | An attachment and [ParticleEmitter](https://create.roblox.com/docs/reference/engine/classes/ParticleEmitter). Fire, smoke and sparks use Studio's built-in textures unless an image is specified. The importer carries rate, lifetime, size, tint and speed with ±20% speed variation. |
| `beam` | [Roblox Beam](https://create.roblox.com/docs/effects/beams) layers with endpoint attachments, taper, color and glow. The pulse uses 17 transparency keys and 64 cached phases. |
| `wave` | Four curved Beam segments approximate a ring. No uploaded images are needed for either effect. |
| `light` | An attachment and [PointLight](https://create.roblox.com/docs/reference/engine/classes/PointLight) with the specified color, brightness and range. |
| `lighting studio` | With permission to apply lighting, set [Lighting](https://create.roblox.com/docs/reference/engine/classes/Lighting) clock, brightness, global shadows, ambient colors, Realistic style, latitude 41.733333°, environment diffuse and specular scales 1, exposure 0 and shadow softness 0.2. Existing atmosphere, sky and post-processing stay in place. Solid and classic modes leave global settings alone. |

Placement uses `(x, z, -y) / 0.28` in studs. The reference is a named MeshPart's geometric center and orientation. Moving or rotating the entire Model before attaching effects preserves the relative layout. Place world effects relative to that reference and each panel relative to its own target. A split panel uses its first piece as the anchor. Keep the pieces aligned. An absent or duplicate reference name, or a size difference beyond 1.5% or 0.025 studs, whichever is larger, stops the import. Apply effects before rescaling individual meshes.

### Verify and revise

The importer stages native instances before attaching a `JoltCADEffects` folder to the Model. Reapplying replaces only that generated folder. Move manually added children outside it first. A conflicting folder, missing image mapping or unavailable script-writing permission leaves the previous effects intact. The Command Bar and **Apply FX** paths use a single [undo recording](https://create.roblox.com/docs/reference/engine/classes/ChangeHistoryService) for each application, including any requested lighting changes.

Use a **Play** session to inspect hologram movement, sprite animation, emission and lighting from the player camera. The generated `JoltCADMotion` [client script](https://create.roblox.com/docs/scripting/locations) manages the animated images, beam pulses and wave timing and tracks streamed descendants. A static panel, light or particle emitter alone needs no motion script. If permitting script writes is unsuitable, set `animate = false` in the Command Bar options for first-frame images, static beams and native particle motion. Rings start invisible. In Play the beam and wave clocks run from client startup so new players see single pulses. Edit-mode preview supports timed sampling. Use the new bundled plugin for these layers. Plain GLB omits live beams and rings.

Compare the images, placement, seams and effect scale in the intended place. An ID's presence cannot guarantee asset approval or experience access. Particle simulation, shadows, tone mapping, existing lights and device quality can produce different pixels and timing. Check performance on target devices before shipping.

#### Offline importer regression

With Lune installed, exercise the generated code on Roblox instance types with simulated Studio services and a controlled clock. Run from the repository root.

```sh
fixture=$(mktemp -d)
JOLTCAD_BRIDGE_FIXTURE="$fixture" cargo test --release --locked --test bridge
lune run tests/bridge.luau "$fixture"
lune run tests/preview_motion.luau
lune run tests/materials.luau
```

## JoltCAD for Roblox Studio

For a quick look, open `./joltcad view examples/prism/Station.forge` and press **2**. The moving cable cars, projected crystal, fire, sparks and smoke all use the same document. To try them in Studio, export to a new folder.

```sh
./joltcad studio examples/prism/Station.forge Prism
```

An AI working on that scene can instead send the single MCP request `{"code":"studio Prism"}`. The reply lists mesh budgets, effect count and how many PNGs still need permanent Roblox IDs. The large data stays on disk.

### Install the local plugin

1. Open the **Plugins** folder from Studio's Plugins tools. Copy `JoltCAD.lua` from a trusted JoltCAD export or any desktop download to that local folder. Use one copy and restart Studio. The plugin runs on the machine running Studio, even when JoltCAD runs on another computer.
2. Start in a spare place in Edit mode. Review the three plugin buttons below. For animated effects Studio may request permission to create a script. The plugin uses the included motion player. Files selected in the dialog are read as data only.
3. For this example choose **Preview** and select `Model.glb`, `Effects.json` and both `Effect*.png` files **together**. Focus the selected model with F. Select all `Texture*.png` files as well if your project uses them.

| Button | Result |
|---|---|
| **Preview** | Read the static JoltCAD GLB, build editable meshes in memory, add effects and select one temporary model at the authored coordinates. No upload, automatic placement offset or global lighting change. Omit the JSON to see geometry alone. |
| **Apply FX** | Choose one permanent Model already imported with Studio, then pick its `Effects.json`. Resolves permanent image IDs and replaces the generated effects folder. The mesh geometry stays in place. |
| **Include lighting** | Opt in to applying the saved Studio lighting settings to the whole place with the next **Apply FX**. The toggle resets after the request. |

Use the plugin included with 0.10.0 or newer for beam and wave effects. Preview plays them in Edit mode. After **Apply FX**, use Play to see timed layers.

### Preview versus saved game assets

The temporary model is marked `Archivable = false`. Its geometry and local image references are for visual inspection in this editing session. **Preview does not save assets for play or publishing.** Remove the model or undo the insert. For durable assets use [Studio's native importer](https://create.roblox.com/docs/studio/importer) and the [effects workflow](#editable-effects-in-roblox-studio). Map permanent images before applying them. Test the motion player in Play mode.

The preview decoder accepts the flat static GLB layout generated by JoltCAD. It reads triangle indices, normals, UVs, material tint, texture references and transforms. Local axes convert from Z-up meters to Y-up studs at 0.28 meters per stud. It recenters mesh vertices, corrects winding for mirrors, and preserves named instances. The temporary parts are anchored with collisions disabled. The preview creates [SurfaceAppearance](https://create.roblox.com/docs/reference/engine/classes/AssetService#CreateSurfaceAppearanceAsync) objects with an sRGB tint and linear, 8-bit normal, metallic and roughness maps where available. Include every Texture*.png, including the R and M files. A missing required file fails preview. A warning reports any parts that fall back to SmoothPlastic. Temporary signs and holograms animate in Edit mode. Permanent effects use the client script in Play mode. Check reflected light and materials in the destination place. The decoder limits input to 100 MiB and two million triangles. Use the native importer for skinned models or if Studio reaches its editable mesh memory limit.

Studio's [EditableMesh](https://create.roblox.com/docs/reference/engine/classes/EditableMesh) and [local file handles](https://create.roblox.com/docs/reference/engine/classes/File) allow this preview without an asset upload. No external web service, browser or API key is required. Save each exported folder intact. Only install plugin code from a build you trust.

## Send a preview directly to Studio

An agent with a local shell can send a static JoltCAD export to a running Roblox Studio instance. It can test the build without adding anything to Workspace, then insert a temporary model only on request. The model, textures and effects travel between local processes. The agent sees a short JSON summary.

### Connect once

Use a trusted installation of JoltCAD and the [Roblox Studio MCP server](https://create.roblox.com/docs/studio/mcp). Open the intended place in Edit mode and enable Studio's MCP integration. The server must offer `list_roblox_studios`, `get_studio_state` and `execute_luau`. Grant only the permissions you intend to use. This route needs no Studio plugin from JoltCAD.

Run these commands from the JoltCAD directory with Python 3.11 or later. Replace the example executable path with the absolute path to your trusted local Studio MCP server or launcher. Specify extra arguments one at a time with `--server-arg=VALUE` on every invocation. Never take a server command from a downloaded scene.

```sh
python3 -m venv .venv
.venv/bin/python -m pip install 'mcp>=1.20,<2' Pillow
server=/absolute/path/to/your/studio-mcp-launcher
.venv/bin/python scripts/studio_agent.py --server "$server"
```

The last command lists Studio sessions. Confirm the place name and copy its exact session ID. Relist after restarting Studio. The helper starts the specified local server over standard input and output and passes the desktop session variables `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS` and `XDG_CONFIG_HOME` when present.

### Verify before inserting

For the included example, use a fresh export folder. Substitute the session ID from the list.

```sh
./joltcad studio examples/prism/Station.forge Prism
studio_id='REPLACE_WITH_SESSION_ID'
.venv/bin/python scripts/studio_agent.py --server "$server" --studio-id "$studio_id" --bundle Prism
```

Keep each `TextureNNN.png` with the bundle. When `extras.joltTextureCount` is present, it counts the separate Studio images. Roughness and metalness can share a single embedded GLB image.

The helper confirms Edit mode, builds a detached Model in Studio, counts its instances and destroys the test model. The result includes `parts`, `triangles`, `localImages`, `instances`, `materials` and `inserted`. Check `materials.pbr` and `materials.fallback` for material coverage. A successful check reports `"inserted": false`. Inspect the totals against the bundle's `manifest.json`.

To place a visible preview in the chosen Workspace, run one explicit insertion.

```sh
.venv/bin/python scripts/studio_agent.py --server "$server" --studio-id "$studio_id" --bundle Prism --insert
```

The new model appears at its authored coordinates. Press **F** in Studio to focus the selection. Undo once to remove it. Each insertion adds a new copy. If the connection times out, inspect Workspace before retrying. Neither mode uploads, saves, publishes, starts a playtest or changes place lighting.

### Compare with the Roblox engine

For a direct check, use the dedicated local test place. The Rust viewport runs without Studio. The optional helper needs the [Studio MCP server](https://create.roblox.com/docs/studio/mcp) and Python environment above. The frame path additionally needs `screen_capture`. The command only reads scripts installed with JoltCAD.

1. Open a local copy of `scripts/JoltCADStage.rbxlx` in its own Studio window. Keep the filename and the stage marker. Leave the place unpublished and empty. List sessions again and use the ID for **JoltCADStage.rbxlx**. A normal project or cloud place is rejected.
2. Save `lighting studio` in the source. Export a new static bundle with JoltCAD 0.6 or later. For the example, use `./joltcad studio examples/prism/Station.forge Prism` once. Substitute the stage ID below. Use the server path from **Connect once**.
3. Choose a live session or a native frame.

```sh
stage_id='REPLACE_WITH_STAGE_SESSION_ID'
.venv/bin/python scripts/studio_agent.py --server "$server" --studio-id "$stage_id" --bundle Prism --live 60
```

**Live** runs the actual engine in the Studio window for 5–600 seconds. Orbit there with Studio controls. Beams, waves, signs, holograms and particles advance in Edit mode. Press Ctrl+C in the terminal to end early. The initial orbit is 32° by 25°. The bundle stays fixed until the next preview.

```sh
.venv/bin/python scripts/studio_agent.py --server "$server" --studio-id "$stage_id" --bundle Prism --native Prism.png --view 20 16 0.5
./joltcad proof examples/prism/Station.forge Prism.png
```

**Native** takes a single frame and writes a new PNG. Leave the camera still during capture. Optional `--view` sets azimuth, elevation and seconds for flipbooks and holograms. Defaults are 32, 25, 0. Particle simulation advances independently. A local sheet used by a single playback configuration can send one full-resolution cell, preserving detail up to 1024 pixels per side.

Both operations temporarily set the stage camera and lighting, including the default tone curve. The helper removes the model and restores the settings after the operation. Check for `"restored": true`. A second timer attempts cleanup if the client disconnects. If interrupted, allow for cleanup or reopen the empty stage without saving. No uploads or publication occur.

**Comparison window** starts on the Studio capture. Press **1** for Studio, **2** for JoltCAD and **3** for a vertical split that follows the mouse. Press Esc to exit. Use an unedited PNG from the helper and the matching source version. The PNG stores angles and time. Changing the scene or its image files can invalidate the comparison. The helper preserves the decoded RGB values that Studio supplies. The bridge itself can resize or compress its screenshot.

```sh
./joltcad proof examples/prism/Station.forge Prism.png --check
```

**Headless check** prints dimensions, pose and `meanAbsoluteRgbError`. This is the arithmetic mean of absolute 8-bit channel differences over the whole frame including sky, from zero for identical images to 255 for maximum error. It is sensitive to the background and framing. Inspect geometry, highlights and text with the split view too.

### Scope and limits

- Use the complete static export directory. The helper reads `Model.glb`, optional `Effects.json`, `TextureNNN.png` and unmapped `EffectNNN.png` files. It runs the importer shipped with this checkout. It ignores scripts in the chosen bundle.
- Mapped effects use their approved image IDs. Local PNGs become in-memory [EditableImage](https://create.roblox.com/docs/reference/engine/classes/EditableImage) objects. Pillow downsizes sheets larger than 1024 pixels per side for preview while keeping whole grid cells. Very fine details can soften. Original PNGs are unchanged.
- The transmitted Luau and data together must fit 30 MiB. Studio may impose a tighter memory budget. Use smaller sets, map images to approved asset IDs, or use the local plugin for larger previews.
- The preview has `Archivable` disabled. Use Studio's [native importer](https://create.roblox.com/docs/studio/importer) and then **Apply FX** for persistent assets, rigs or animation. Verify client motion from a player camera in Play mode.

To check the helper without opening Studio, run `.venv/bin/python tests/studio_agent.py`. The tests use an isolated local MCP fixture and synthetic data.

## GLB and Blender handoff

Keep the JoltCAD source and texture inputs for editable parameters. A GLB stores a snapshot of the evaluated scene. The [glTF 2.0 specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html) defines the exchange conventions.

| JoltCAD input | GLB output | Blender result |
|---|---|---|
| Unbound object, origin, local transform | One named root node, matrix in meters | Mesh object with transform. Blender may shorten long names. |
| Right-handed Z-up | Position and normal become `(x,z,-y)`. Node matrix becomes `C M C⁻¹` for the same rotation C. | Right-handed Z-up. Avoid applying another axis conversion. |
| Shared mesh and material | Same glTF mesh index | Linked mesh data. Copy `obj.data` before editing one instance independently. |
| Shared mesh, different materials | Separate mesh definitions referencing shared geometry buffers | Can import as independent meshes. |
| Mirrored scale | Negative determinant on the node. No second winding reversal. | Reflected transform. Individual scale signs can differ after decomposition. Check world-space points. |
| Indexed triangles, split normals and UV seams | Float32 position, unit normal and TEXCOORD_0. Unsigned 16-bit indices up to 65,535 vertices, 32-bit beyond. | Keep Merge Vertices disabled to preserve splits. |
| UV origin top left, repeat | Same UVs and repeat wrapping | Blender converts V to `1-v` on import. |
| Linear RGB tint, metallic and roughness in [0,1] | Opaque metallic-roughness material with scalar factors | Principled BSDF. The active lighting and view transform affect appearance. |
| Linear data maps | Optional packed roughness (G) and metalness (B), plus a separate +Y normal texture | Check as non-color data with the same UVs as base color. |
| Optional RGB texture | Embedded lossless 8-bit sRGB PNG, multiplied by linear tint after decoding | Packed image texture. Verify with Material Preview or Rendered shading. |
| Face panel | Outward UV quad named `panel:ID` with an embedded RGBA PNG, alpha and `KHR_materials_unlit` | A separate static surface that leaves the original mesh and material unchanged. Check orientation and opacity in Material Preview. |

#### Transfer signs and flipbooks

Run `glb_check` to list embedded panels, frozen flipbooks and omitted effects. This read-only inventory does not validate geometry or animation selection. A standard `export model.glb` samples frame zero. Send `export model.glb @pack panels=1.5` to capture the sheet cell visible at 1.5 seconds. The time is finite and nonnegative. Sampling loops in row-major order, matching the viewport. Repeated uses of a frame share one embedded image. UVs clamp at the edges. Reflected signs stay readable. Panel placement is fixed at export time.

Use `export model.glb panels=off` to omit the extra quads. The Rust method `Scene::export_glb(&[])` uses the same defaults. `Scene::glb` stays geometry and rig only. Regular GLB lacks JoltCAD lighting, particles, holograms and live flipbook playback. Use `studio Delivery` for those effects. Studio bundles carry the original images and native effect definitions separately, without duplicate panel geometry.

Bound objects have world-space rest vertices, a shared glTF skin and joint weights. The file carries animations selected at export time. Displaying a pose does not bake it into the rest mesh. See Skeletons, skinning and animation packs for clip semantics. The sharing and transform rules in the table refer to unbound objects.

The exporter shares identical material factors with the same texture reference. It caches geometry and images by shared allocation during each export. It rejects empty scenes, invalid attribute dimensions, nonfinite data, zero normals, out-of-range indices, malformed textures, singular transforms and shear. A GLB must fit its 32-bit file length. The exporter does not repair topology or guarantee watertightness.

### Open in Blender

Import the GLB through Blender’s glTF importer, or run this command from the JoltCAD directory to create a new Blender file. Use the installed Blender executable in place of `blender` if needed.

```sh
blender --background --factory-startup --python-exit-code 1 \
  --python scripts/bridge.py -- asset.glb asset.blend
```

The optional script runs in a separate Blender process with an empty scene. It packs images and writes only to a new `.blend` in an existing directory. Publication uses a hard link within the destination directory and requires a filesystem with hard-link support. If the destination already exists, choose a new filename. The command returns nonzero on failure.

For instance-specific edits in Blender, select the object and run this in the Python console before modifying its vertices.

```python
obj = bpy.context.active_object
if obj.data.users > 1:
    obj.data = obj.data.copy()
```

Edit the resulting project in Blender for additional rig controls, sculpting, custom node graphs or texture painting. JoltCAD exports evaluated triangles and one material per draw. The bridge does not reconstruct modifier stacks, quad topology or procedural graphs, and edits in Blender do not flow back into JoltCAD. Re-exporting from JoltCAD creates a new snapshot.

### Independent verification

Run from the JoltCAD directory with Rust and Blender available. Use an empty temporary directory to avoid overwriting another test fixture.

```sh
set -e
work=$(mktemp -d)
JOLTCAD_TEST_GLB="$work/fixture.glb" cargo test exchange::tests::round_trip_fixture
blender -b --factory-startup --python-exit-code 1 -P tests/blender_check.py -- "$work/fixture.glb"
blender -b --factory-startup --python-exit-code 1 -P scripts/bridge.py -- "$work/fixture.glb" "$work/fixture.blend"
blender -b --factory-startup --python-exit-code 1 -P tests/blender_check.py -- "$work/fixture.blend"
```

The Rust fixture checks binary layout, deterministic output, material factors and data reuse. The Blender test imports a textured triangle, a rotated and mirrored instance, and a material variant. It checks names, geometry, world coordinates, normals, UVs, image pixels and PBR factors before and after saving. These checks cover this exchange path only. They do not measure visual parity with arbitrary Blender projects.

### Material channels

Normal textures use glTF normalTexture. The metallicRoughnessTexture stores linear roughness in green and metallic in blue. Normal-mapped primitives include an angle-weighted TANGENT attribute from TEXCOORD_0. Mirrored instance transforms remain on nodes. The Studio manifest records the separate normalMap, roughnessMap and metalnessMap files. The latter two include their scalar factors. Check map slots after native import and verify them in Play. Studio preview uses temporary images and can report a fallback when the engine cannot allocate a surface.

## Compact GLB delivery and cost estimates

Use `export_cost` to evaluate a copy in memory. Use `deliver` alone to write that copy in a new folder beside the document. Both commands use the current scene and the same clip and panel selection as `export`. The editable journal, ordinary GLB export and Studio package stay unchanged.

```text
export_cost [edit|playback|joint|gpu] [clip|@pack] [options] [by=prefix|object] [filter=S] [offset=0]
deliver NEW_FOLDER edit|playback|joint|gpu [clip|@pack] [options]
```

For a vehicle with a `Probe` clip and a steering rig, inspect the plan before writing the bundle. Each line is a separate request.

```text
glb_check
export_cost joint Probe
export_cost joint Probe by=object filter=Brake*
deliver RoadTest joint Probe
```

From the shell, use `./joltcad run Rover.forge 'deliver RoadTest joint Probe'`. Choose a fresh, simple folder name of at most 128 ASCII letters, digits, dots, underscores or hyphens. A leading dot, a path and a `.forge` suffix are invalid. Publication uses a staging directory. Invalid options, a stale revision, cancellation before publication and failed writes discard the staged bundle. The total size limit is 1 GiB.

### Choose a profile

| Profile | Use it for | Grouping |
|---|---|---|
| `edit` | Picking individual parts in another editor | Keeps the exported node hierarchy, names, transforms, skins, materials and mesh sharing. Compacts complete vertex records within each source primitive. |
| `playback` | A character whose surfaces share a skin | Batches compatible triangle primitives by material, attribute layout, skin, bind transform and optional spatial cell. One surface can span several joints because every vertex retains its full joint and weight data. |
| `joint` | Wheels, doors, rigid armour or mechanical rigs | Batches only single-joint rigid pieces with matching material, layout, skin, transform and cell. Reads the actual nonzero joint influence at every vertex. Unbound parts, mixed weights and changes of joint within a piece keep separate nodes. |
| `gpu` | Repeated static geometry in a compatible player | Instances shared geometry with matching material and layout inside each cell. Keeps skinned parts, reflections and transforms that cannot be reconstructed exactly as positive scale, rotation and translation on ordinary nodes. Includes the original native `Fallback.glb`. |

For a wheel, bind the hub and rotor to its spindle and both caliper parts to the steering mount. The mount and spindle may share a pivot position. The `joint` profile keeps their different joints distinct. Use `playback` when a single skinned surface per compatible material is preferable to one node per rigid motion.

Batching preserves source-local coordinates. Two static nodes at different transforms keep their own matrices. Shared mesh buffers remain shared, including when just one finish needs tangent data. Independent animation targets, hierarchy parents and children, sockets, snapped parts, panel layers, blended or transmissive surfaces, multi-primitive meshes, morphs and parts carrying authoring metadata retain separate nodes. A material ID remains significant even if two finishes look identical.

### Options

Place the optional clip or `@pack` before the options. Omit the selector to include all clips. Supply each option at most once.

| Option | Meaning |
|---|---|
| `panels=0` | Snapshot panel artwork at a nonnegative time in seconds. Use `panels=off` to omit it. Check `glb_check` for effects that a GLB cannot play. |
| `images=png` | Keep every picture lossless. Without it, a file with more than 12 million pixels of new maps stores its large opaque pictures as JPEG, which takes about a third of the room. `images=jpeg` does so for any file. |
| `keep=Door,Glass*,Badge` | Exclude named nodes or trailing-star prefixes from grouping. Each selector must match an exported node. Up to 128 selectors. Vertex compaction remains independent. |
| `cell=0.5` | Group by the center of each part's rest-pose world bounds, using half-meter cells here. Accepts 0.000001–1000000 m. Omit for one region. Cells are zero-origin integer XYZ coordinates in JoltCAD's Z-up space. Moving skins still need animated bounds in the player. |
| `limit=20000` | Cap triangles per output mesh, from 1 to 2,000,000. The default is 2,000,000. Starts a new batch when necessary. An already oversized source fails with its name and count. Use `studio` for Studio partitioning. Repeated instances share the same per-mesh limit. |
| `weld=on` | Reuse records only when every attribute byte matches, including normals, tangents, all UVs, colors, masks, joint indices, weights and morph deltas. Different source parts retain distinct vertex ranges. Use `edit weld=off` when duplicate vertex IDs encode authoring intent. |
| `cache=off` | Set `cache=on` with `weld=on` to try reordering triangles within each source range. Accept changes only if a simulated 16-entry FIFO vertex cache has fewer misses. Layered surfaces and primitive face metadata retain their original triangle order. |

Compaction orders vertices by first use and leaves unused unique records at the end. It preserves each indexed corner and winding. Two identical records within one source primitive can share an index even if its author considered them separate. The output uses 16-bit indices for up to 65,535 vertices in a primitive and 32-bit indices above that boundary. The all-ones index remains reserved.

#### GPU delivery

```text
export_cost gpu cell=2 cache=on quant=snorm16 compression=meshopt textures=dds
deliver Forest gpu cell=2 cache=on quant=snorm16 compression=meshopt textures=dds
```

Only select `gpu` for a consumer that understands the extensions listed in the manifest. Use `Fallback.glb` by itself for a consumer missing any required extension. The fallback contains the ordinary hierarchy, transforms, indices and full-precision streams. GPU copies use [EXT_mesh_gpu_instancing](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Vendor/EXT_mesh_gpu_instancing) for eligible sets of two or more instances. Per-instance `TRANSLATION`, `ROTATION` and `SCALE` use glTF coordinates. The scalar `_SOURCE_ID` is the exact original node index.

| GPU option | Delivery behavior |
|---|---|
| `quant=none` | Set `quant=snorm16` for signed normalized 16-bit normals and tangent frames using [KHR_mesh_quantization](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_mesh_quantization). The absolute error per decoded component is bounded by `0.5/32767`. A larger error rejects the copy. Positions, UVs, morphs, weights and animation data keep their precision. |
| `compression=none` | Set `compression=meshopt` for lossless [EXT_meshopt_compression](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Vendor/EXT_meshopt_compression) attribute and index streams. Small or poorly compressible views can remain plain. Compressed views use a virtual second buffer and require a decoder. |
| `textures=png` | Set `textures=dds` to add [DDS DX10](https://learn.microsoft.com/en-us/windows/win32/direct3ddds/dds-header-dxt10) RGBA8 mip chains beside the GLB. Its embedded PNGs stay intact. The manifest maps image and texture indices to sidecars. Color mips filter in linear light with alpha weighting, data mips average values and normal mips renormalize vectors. |

The three defaults keep all streams lossless. Selecting a codec outside its supported profile or supplying an unknown codec fails before publication. DDS sidecars are for direct upload by the target application. Loading the GLB alone uses its embedded images.

### Read the bundle

- `Model.glb` contains the chosen copy. Materials, referenced images, inverse binds, joint hierarchy and clip samplers come from the native export.
- `ranges.json` maps each source node name to its zero-based output `node`, mesh label `mesh`, `mesh_index`, `primitive`, `material`, `first_tri`, `triangles`, `first_vertex` and `vertices`. A multi-material node has one span per entry in `primitives`. An instance also has an `instance` index and shares its mesh range. `source_node` identifies the original exported node. Optional `joint`, `skin`, `cell` and `kept` fields explain grouping.
- For a hit on triangle `t`, find the matching node, primitive and instance. Select the span where `first_tri <= t < first_tri + triangles`. Its local triangle index is `i = t - first_tri`. When cache ordering changed that span, use `source_triangles[i]` for the original local triangle. Otherwise use `i`.
- `manifest.json` records the profile, selection, limits, counts, required extensions, byte totals, cache estimates and measured quantization error. The GPU profile also writes `Fallback.glb` and any requested DDS files.

### Interpret the cost report

`export_cost` defaults to `playback`. It performs the selected export in memory, including optional sidecars. `model_bytes` is the resulting GLB size and `bundle_bytes` includes the map, manifest, fallback and sidecars. `decoded_binary_bytes` counts decoded buffer data, including embedded image files before PNG decompression. These figures exclude importer and driver overhead.

The first rows compare the full scene and the estimated submissions for each profile. The estimate counts one submission per remaining mesh primitive or instanced primitive. A real player may merge, split, cull or repeat draws. Actual draw counts and import time are marked unmeasured until tested separately in that player.

By default the report groups names before their first dot and sorts by object count, triangle count and name. `by=object` shows individual nodes. `filter=Blade*` limits the rows while leaving scene totals intact. Use the returned `offset` for the next 24 rows. Shared geometry and image bytes count once within each row and once in the scene total, so row totals may overlap.

`records` compares source and output vertices. `duplicate_records` counts byte-identical records. `splits` counts additional distinct records at identical positions. `geometry_bytes` includes vertex and index buffers before optional wire compression.

The summary counts all declared materials. The scene and part rows count only materials in use, with the first eight indices listed in `material_ids`. `textures` counts distinct sampled images and `slots` counts material texture bindings across source primitives.

`transformed` counts nonidentity node transforms and `instances` counts additional nodes using the same mesh definition. Of the `skinned` nodes, `rigid` counts only those whose vertices all follow one joint across every material slot. Cache misses simulate indexed vertex reuse independently of measured hardware timing.

## Designflow · parametric recipes and protected revisions

Use `scripts/designflow.py` when you want a reusable design, an approved baseline and small edits by stable ID. The optional tool runs offline with Python 3.11+ and its standard library. The native CLI builds, checks, exports and renders each candidate in a private temporary directory. It never connects to the focused window or MCP.

A portable JSON recipe describes a design. A `.jdesign` file holds its graph, references, decisions and local history. JoltCAD opens the exported `.forge`. You can also export `.jolt` commands, including verified local edit batches, or a binary GLB. A native file edited separately does not feed changes back to the recipe.

### First session

From a source checkout with a built release, run the following commands. Every path following `example`, `init`, `preview` or `export` that names a new output must be unused. Paths may contain spaces. On Windows use `py -3` or your Python executable. Use `--engine PATH` before the command to select a trusted compiled JoltCAD executable (`joltcad`, `joltcad.exe` or `joltcad-cli.exe`). Otherwise the helper tries `JOLTCAD_BIN`, `JOLTCAD` and the local installation in that order.

```sh
python3 -I scripts/designflow.py --help
python3 -I scripts/designflow.py --self-test
python3 -I scripts/designflow.py example guard Guard.json
python3 -I scripts/designflow.py init Guard.jdesign Guard.json
python3 -I scripts/designflow.py run Guard.jdesign
python3 -I scripts/designflow.py preview Guard.jdesign Front.png --view front
python3 -I scripts/designflow.py export Guard.jdesign Before.forge
```

Both `init` and `run` return a 24-digit hexadecimal `rev`. Bind every write to the current branch head. Each request is UTF-8 JSON. On shells that make quoting difficult, use `run Guard.jdesign -` with standard input. This single request reads the current head, checkpoints it and widens the guard by 10% in one edit.

```sh
python3 -I scripts/designflow.py run Guard.jdesign '{"op":"batch","requests":[{"op":"status"},{"op":"checkpoint","name":"approved","approved":true,"rev":"$prev"},{"op":"edit","rev":"$prev","changes":{"set":{"width":"294.8mm"}}}]}'
python3 -I scripts/designflow.py run Guard.jdesign '{"op":"diff","other":"approved","limit":6}'
python3 -I scripts/designflow.py preview Guard.jdesign Change.png --view quarter --compare approved
python3 -I scripts/designflow.py export Guard.jdesign Wider.jolt
python3 -I scripts/designflow.py export Guard.jdesign Wider.forge
python3 -I scripts/designflow.py export Guard.jdesign Wider.glb
python3 -I scripts/designflow.py export Guard.jdesign Wider.json
```

The guard sample has a faceted stone, mirrored ribbed feathers, attached gold scrolls, a woven top rail, a small blade and grip, and a rigged inscription. The independent `library` example uses a shared pinned curve recipe for wire, grille trim and a vein. Both recipes are ordinary editable JSON copied from the helper directory. Run `schema` for the machine-readable command vocabulary.

### Hot requests

`serve DESIGN --out-dir NEW_DIRECTORY` reads up to 1,024 newline-delimited requests in one Python process. Supply the output directory only if previews or exports are needed. Each line yields one JSON response. Artifacts are numbered by request, such as `0003.png`. Paths and the engine executable come only from the CLI. The single-request form uses `run DESIGN JSON --out NEW_FILE` for an artifact. A failed single request exits with code 2. The hot session reports an error on that line and continues except on an oversized line.

The graph and render caches remain warm. The helper starts short-lived native CLI processes for isolated checks and renders. `metrics` separates these starts from client round trips. Reusing an identical graph, projection or visibility pass can avoid starting another native process.

| Request | Result |
|---|---|
| `{"op":"status"}` | Head, initial revision, native source size and approved geometry, material and source digests |
| `{"op":"context"}` | Units, parameter definitions, camera frames, constraints, notes, reference IDs and library pins |
| `{"op":"features","start":0,"limit":16}` | Stable IDs, kinds, labels, roles, suppression and result counts |
| `{"op":"inspect","id":"width"}` | Evaluated parameter, formula inputs and dependent features |
| `{"op":"inspect","id":"lip"}` | Feature recipe, dependencies, command digest, native parts, bounds, assignments and triangle counts |
| `{"op":"verify"}` | Reevaluate native identity, embedded images and approval gates |
| `{"op":"refs"}`, `{"op":"history","limit":8}` | Branches, named checkpoints or parent history with stored payload sizes and restoration origins |
| `{"op":"diff","other":"approved","view":"front"}` | Changed parameter, feature and result IDs, direct channels, and an optional fixed-camera comparison |
| `{"op":"metrics"}` | Local session traffic, timings, cache reuse, attempts, acceptances and reported token counts |

Read requests accept `at` with a branch, checkpoint or full revision. `branch` defaults to `main`. Supplying `rev` on a read also checks the selected branch head. Lists with `next` resume at that zero-based `start`. Use `limit` from 1 to 64.

A write with a stale `rev` reports the current head and leaves the branch untouched. A `batch` runs 1–16 non-artifact requests in order. `"$prev"` in a child's `rev` uses the preceding response. On error `completed`, `stopped` and `error` identify the exact boundary. Completed writes stay committed. For one atomic change, use a single `edit` with `changes` or with `steps` containing 1–32 edit objects. Only the final combined graph is validated and committed.

#### Local edits and intent selection

Use an ID from `status` in place of `REV`. Numeric settings can use dimensional formulas. Each modified argument replaces that argument. A new modifier list replaces the old list, in the order supplied. A suppressed feature retains its definition and ID. An active dependent cannot use a suppressed material, joint or support.

```json
{"op":"edit","rev":"REV","only":["gem"],"changes":{"set":{"stone":"39mm","blue":"1768CC","power":2.6}},"review":[{"view":"front","role":"guard"}]}
```

`only` limits direct effects to the listed feature IDs or individual native results prefixed by `@`. For example `lip` names the complete feature and `@lip` just the base result. A shared material change that reaches an unlisted object fails. Geometry, UVs, weights, material assignments and shader definitions are compared independently of any lighting differences. `changed` lists features whose native commands changed. `rebuilt` lists rerun generators. `definitions` includes labels and tags even if all commands stayed identical.

```json
{"op":"resolve","query":"the polished outer lip on the left guard"}
```

The deterministic word matcher scores the label, ID, kind, role, tags and material names. Side filters use actual exported world bounds. Left is −X and front is −Y. A query omitting a mirrored side can return equally ranked alternatives with `ambiguous:true`. Inspect the returned names and the selection mask before choosing. No text query applies an edit on its own.

```sh
python3 -I scripts/designflow.py preview Guard.jdesign Lip.png --view front --mask @lip.X @lip.X.Y
```

Copy the chosen token, query, exact ordered names and revision. This applies a material only to the two left results.

```json
{"op":"apply","rev":"REV","query":"the polished outer lip on the left guard","names":["lip.X","lip.X.Y"],"token":"TOKEN","patch":{"mat":"Gilt"}}
```

The token binds the revision, names, owner and generated commands. A confirmed override records the side and group membership. A later change that swaps sides or changes the number of named siblings is rejected. To release an override deliberately, use `{"op":"edit","rev":"REV","changes":{"features":{"lip":{"overrides":{"lip.X":null,"lip.X.Y":null}}}}}` and resolve again. This is named-result selection, with no automatic face or edge substitution.

#### Alternatives and repairs

Try a bounded linear range, or supply explicit named alternatives. A sweep generates 2–8 typed samples, including the endpoints. Numeric steps for a count must yield distinct integers.

```json
{"op":"propose","rev":"REV","only":["gem"],"sweep":{"param":"stone","from":"37mm","to":"41mm","steps":3},"goal":"difference"}
```

```json
{"op":"propose","rev":"REV","goal":"triangles","retries":1,"options":[{"name":"moderate","changes":{"set":{"featherSteps":15}}},{"name":"light","changes":{"set":{"featherSteps":9}},"repairs":[{"set":{"featherSteps":12}}]}]}
```

Every candidate uses the frozen camera frames, original approvals and native `require`. A proposal cannot remove an existing name. A reduced feature must remain visible in every approved view where it was visible before. Up to 16 reduced features are checked per proposal. Declare `min_pixels`, `min_tris` and reference tolerances for stricter detail targets. The helper reports triangle deltas and mean RGB differences in all views. `triangles` selects the fewest triangles with RGB difference as the tie breaker. `difference` minimizes summed view error first. `first` selects the earliest passing option. Input order breaks remaining ties. The winner is the best passing alternative under the selected objective. Compare its metrics with the parent before acceptance.

At most eight options and two retries per option are allowed. Repairs can edit only the failed feature or its qualifying input. A successful sibling's generated commands are reused. Set `auto_repair:true` to clamp a directly edited parameter to its declared bound or a directly edited box bevel to 95% of the exclusive geometric maximum. Supplied repairs have priority. Unknown feasibility, ambiguous failures and unsuccessful retries stay in the report. If nothing passes, `winner` is null and `unresolved` lists causes. No winner means no draft or branch change.

```sh
python3 -I scripts/designflow.py preview Guard.jdesign Draft.png --view front --compare main --token TOKEN
python3 -I scripts/designflow.py run Guard.jdesign '{"op":"accept","rev":"REV","token":"TOKEN","as":"lighter"}'
```

The newest 32 winning drafts persist across CLI invocations. Acceptance requires the original branch head and rechecks the result. Omit `as` to advance the source branch. A proposal with `keep:"lighter"` commits the winner immediately on that new isolated branch in one request.

#### Revisions, variants and recovery

| Write example | Effect |
|---|---|
| `{"op":"branch","name":"blue","rev":"REV"}` | Start an independent branch from this head |
| `{"op":"edit","branch":"blue","rev":"REV","changes":{"set":{"power":3}}}` | Commit only on blue |
| `{"op":"checkpoint","name":"hero","approved":true,"rev":"REV"}` | Revalidate and name that historical state for future review |
| `{"op":"merge","other":"blue","rev":"REV"}` | Compare both variants with their common ancestor, then validate a clean merge |
| `{"op":"undo","rev":"REV"}` or `{"op":"redo","rev":"REV"}` | Append a new revision and advance this branch's undo or redo stack |
| `{"op":"restore","other":"hero","rev":"REV"}` | Append the earlier graph as a new revision, retaining later work |

Feature-level conflicts and overlapping generated results stop a merge before writing. Resolve by inspecting `diff` and issuing an explicit combined edit. `history` preserves the parent, merge or restore origin, geometry and material digests and compressed payload size. Marking a checkpoint as approved records the decision. It does not replace the project's initial lock baseline.

Each local SQLite transaction checks the head again under a write lock. A successful write stores changed parameter and feature records and appends one immutable revision. Every 32nd depth is a compressed full graph. Standard SQLite rollback journals recover an interrupted transaction on reopen. Keep any `-journal` beside its file and let SQLite recover it. Close writers before copying the database. A fresh export does not include this history. Source and asset digests catch drift, without authenticating a malicious database owner.

`init` also imports the flat `jolt.design/1` JSON interchange. It maps `parameters` and `parts` arrays containing `id` fields to ID maps, a part's `name` to its label, `cameras` to views, and `budget` and `notes` to limits. Only the new database receives the migrated graph. Other versions fail closed. The tool does not infer parameter relationships from arbitrary native journals.

### Author a recipe

The following design is complete. Save as `Card.json` and pass it to `init Card.jdesign Card.json`.

```json
{
  "format": "jolt.design/2",
  "units": "mm",
  "seed": 73,
  "params": {
    "span": {"type":"length","value":"150mm","min":"80mm","max":"220mm"},
    "reach": {"type":"scalar","value":"=span/150mm"}
  },
  "features": {
    "brass": {"kind":"material","args":{"color":"DFAB62","metal":0.9,"rough":0.26}},
    "arch": {"kind":"profile","role":"body","args":{
      "axis":"x","stretch":"=reach","bilateral":true,"round":1,
      "stations":[[0,14,60],[40,12,52],[75,9,34]]
    }},
    "trim": {"kind":"curve","mat":"brass","attach":"arch","args":{
      "edge":"top","inset":4,"offset":0.35,"radius":1.1,"sides":8
    }}
  },
  "views": {"front":{"eye":[0,-400,0],"target":[0,0,0],"lens":64,"size":[320,180]}},
  "limits": {"triangles":1800,"required":["arch","trim"],"notes":["Keep the top rail continuous."]}
}
```

Feature and parameter IDs are separate from labels and share one namespace. Use a letter followed by up to 31 ASCII letters, digits or underscores. The feature ID is also the native result prefix. Add labels, roles and tags for search. `after` lists ordering dependencies. The compiler resolves materials, profile attachments, joint parents, bindings, tracks and parameter formulas automatically. It rejects cycles. Reordering JSON keys never changes evaluation order. Native modifiers run in their listed order, before mirror copies and named overrides.

The approval boundary fixes membership, kinds, roles, attachments, mirror axes, reference and camera definitions, library versions, units, seed, global lighting and limits at import. `edit` can change parameter values, feature labels and tags, arguments, modifiers, suppression, materials, per-result overrides and existing local lights. For structural redesign, export a new JSON recipe, revise it and initialize a new project explicitly.

#### Dimensions and formulas

Bare numeric lengths use `units` (default meters), angles use degrees and times use seconds. Explicit suffixes are `mm`, `cm`, `m`, `inch`, `ft`, `deg`, `rad`, `ms` and `s`. Camera lens and sensor values are always millimeters. The scalar type is dimensionless. Counts are integral. Colors are six hexadecimal digits. Booleans are JSON booleans.

Use `length`, `angle`, `time`, `scalar`, `count`, `color` or `bool` with a required `value` and optional numeric `min` and `max`. Start a formula with `=`. Numeric literals inside formulas are scalars unless given a unit. Addition and subtraction need matching units. Multiply by a scalar, divide by a scalar, or divide like quantities for a ratio. The language supports parentheses, names, `pi`, unary signs, `min`, `max`, `abs`, `mix(a,b,t)`, `sin`, `cos`, `round`, `ceil` and `floor`. Trigonometric inputs must be angles. There are no attribute lookups, imports, user functions, loops, file references or raw command escapes.

#### Feature arguments

| Kind | Arguments and behavior |
|---|---|
| `material` | `color`, optional `metal` and `rough`. Use the feature ID as a shape's `mat`. |
| `box`, `sphere`, `cylinder`, `cone`, `torus` | Box uses full `size` and optional `bevel`, `segments`. Sphere takes `radius`. Cylinder and cone take `radius`, `depth` and cone `top`. Torus uses `radius` and `tube`. Curved primitives accept `sides`, sphere and torus also accept `rings`. |
| `lathe`, `extrude`, `leaf` | Lathe uses `stations` of radius and height, plus optional `sides`. Extrusion uses `depth` and an XY `outline`. Leaf uses `length`, `width`, `fold`, `arc` and optional `steps`. These and the primitive shapes accept `at` and XYZ `rot`. |
| `profile` | Ascending `stations` of `[distance,width,height]` or `[distance,width,height,centerU,centerV]`. Choose `axis` of `z` (XY), `x` (YZ) or `front` (XZ along −Y). Use normalized `section` pairs or a physical `round` radius. `bilateral` reflects a half table starting at zero. `stretch` scales station distances. Optional world `at`. |
| `curve` | `radius`, optional `sides`, 3D `path`. Positive `steps` samples each cubic segment of a 3n+1 control chain. Otherwise use a polyline. `count` above one creates arc-length stitches with `duty` in (0,1]. |
| `ornament` | Repeat beads with `count`, `radius`, optional `rings` and `sides` on a curve. `form:"lozenge"` accepts a length `ratio` and `angle`. Stitches and ornaments support a `field` of strictly ordered [fraction, positive scale] pairs from 0 to 1 and seeded `jitter` in [0,1). |
| Attached curves and ornaments | Set feature `attach` to an undeformed X profile with a rectangular or rounded section. Paths become 2D (station, Z) on the front or (station, Y) on `face:"top"`. Set signed outward `offset`. On the front, `edge:"top"` or `"bottom"` replaces the path and takes `inset` and an optional `trim` range. A curve can weave with `[cycles,amplitude,lift,phase]` under `weave`. |
| `ribbon` | One four-control XZ cubic `path`, `width`, `depth`, optional `steps`, `y`, X `stretch`, `field`, `depth_field` and positive half-`section` from −1 to 1. Optional `vein` and `hatch` each take a `mat`, `radius`, optional `sides` and `both`. Hatch accepts `count`. The path must advance along its chord. |
| `cut` | `at`, `size` [width,height], `rings` of [rise,scale,twist], `palette` of material IDs, optional `sides` and `shape` of `kite` or `oval`. Produces individually closed, grouped facets. |
| `joint`, `clip`, `light` | A joint takes `origin` and optional `parent`. A shape's `joint` gives it a rigid binding. A clip uses `duration`, optional `loop`, and `tracks` mapping joints to [time,rx,ry,rz] keys with optional dx,dy,dz. A light uses `at`, `color`, `range` and optional `power`. A shape can own one such `light` directly. |

Set shape `mirror` to `x`, `y` or `xy` for named `.X`, `.Y` and `.X.Y` snapshots. Each entry in `mods` is a list starting with an operation. Available operations are `at`, `move`, `rotate`, `scale`, `shade`, `bevel`, `subdivide`, `catmull`, `decimate`, `deform` and `uv`, with native argument order after the object ID. Modifiers apply to all results of the feature. Reference a single native result under `overrides` to change its `mat` or `mods`.

#### Sealed libraries

Use `example library Library.json` for a working local chain. A `recipes` map contains `Name@positiveVersion` entries. Each has a `base` shape or pinned recipe, an `inputs` map of local names to types and an `args` template. Inputs also support `path` and `field` arrays. Bind them in the template with `=localName`. Types and dimensions are verified on use. Nested templates have their own closed scope.

Review a new version before running `seal Library.json Approved.json`. Sealing writes SHA-256 digests over the entry, ID and parent pin. These detect changed definitions and version mismatches. Verifying a person's identity requires a separate approval process. Import with `init New.jdesign Design.json --library Approved.json`. The library file may contain only the `recipes` map or a complete example. Conflicting pins fail. All definitions are embedded so reopening requires no library search or remote service.

### Approval gates

`views` stores 1–4 named cameras with `eye`, `target`, `lens`, `size` [width,height], optional `sensor` (36 mm) and `ev`. Global `lighting` is `studio`, `classic` or `solid`. The same full-resolution views are used for all comparisons. All limits belong to the initial recipe.

| Field in `limits` | Gate |
|---|---|
| `triangles` | Required scene budget, up to 400,000. Native geometry, UV and budget checks must pass. |
| `required` | Feature IDs or named results that must have active geometry |
| `locks` | Lists under `params`, `features`, `objects`, `seams`, `materials` and `joints`. Object locks cover exported geometry, attributes, material identity, finish and binding. Material and joint locks also protect their users. A seam lock compares world locations of split-UV vertices and requires at least one detected seam. |
| `dimensions` | Entries with `target`, `axis`, `value` and `tolerance` measured on the union of real exported world bounds |
| `keep_out` | World boxes with `id`, `min`, `max` and optional `exclude` list. The conservative check rejects overlapping object bounds. |
| `notes` | Approved style notes. The helper preserves the text without interpreting it as code or objective scores. |
| `quality` | Each rule names a `view`. Set `target` with `min_tris` or `min_pixels` for detail and visibility. Set `max_changed` or `max_rgb` for absolute changed-pixel count or mean RGB error against the initial approved frame or an explicit `reference` ID. |
| `references` | Map an image ID to a `view`, optional `note` and optional `sha256`. Supply each original explicitly with `--asset ID=path.png`. The helper computes and stores digests and embeds the images. |
| `masks` | Rules with `image` and optional `mode`, `threshold` and `pixels`. White regions (red channel >127) are protected. `appearance` limits changed pixels against the initial render. `direct` rejects overlap with visible changed geometry or materials in either frame, regardless of color. |

Input images must be non-interlaced 8-bit RGB or grayscale PNGs matching the camera size. A JSON export keeps reference IDs and hashes. Use `export DESIGN Image.png --asset ID` to retrieve the originals for reimport. Native checks establish structural validity. Review physical clearances, self-intersections, aesthetic quality and unsupported animation poses separately.

#### Review images and native patches

A preview is at most 320 pixels on its longest side per tile. Add `--crop X Y W H` for a specific full-resolution rectangle, up to 524,288 pixels per tile. The comparison strip reads left to right as baseline, candidate, 4× RGB delta, and 4× delta outside the old and new visible footprints of directly changed objects and changed light owners. `--role guard` limits the fourth tile to the surrounding guard. The tool compares two native color passes to identify visible results, including occlusion. The extra pixels can include shadow, light, reflection and antialiasing differences. They are reported separately from direct GLB edits. The diagnostic is a projection, with no physical decomposition of indirect lighting.

`export DESIGN Update.jolt --base BASE_REV` emits a local batch against the exact `.forge` exported from that base. It returns the required 16-digit `native_rev`. The helper first runs the patch on a private copy, checks byte equality of the GLB and exact pixel equality for every saved view against the full target export. Keep the old native source safe. Apply only to the intended matching native document using its returned native revision, for example `./joltcad run Before.forge --rev NATIVE_REV - < Update.jolt`. Larger edits above 64 KiB, joint or clip rewrites and failed equivalence checks require a new full export. A patched native journal has its own revision even when its evaluated result matches a fresh build.

### Limits, costs and tests

Graph regeneration reuses unaffected command products. Native validation still checks the full candidate. Inputs are bounded to 1 MiB of recipe JSON, 256 KiB per request, 4 MiB of native commands, 256 parameters, 512 features, 4,096 emitted objects, 64 library entries and eight levels of recipe nesting. Images are limited to 2,097,152 pixels, 8 MiB per file and 16 MiB combined references. A request is limited to 256 native process starts and 134,217,728 pixels of uncached review rendering. Split larger reviews into separate requests. Other bounds include 45 seconds per native process, 128 branches, 4,096 revisions and a 256 MiB local database. The helper checks the closed expression syntax and numeric limits before rendering. Use trusted local installations and personal local storage.

Include `usage` on an outer request to record actual provider counts for that exchange. Supply nonnegative integers for `input_tokens`, `output_tokens`, `image_tokens` and `setup_tokens`. The provider total is null until supplied. Local bytes, image pixels, client round trips, native process starts, cache hits, retries, accepted revisions, elapsed time, helper source bytes and schema bytes are tracked separately. Counters are process-local and store no prompt text.

```sh
python3 -I tests/designflow.py --engine target/release/joltcad -v
python3 -I tests/designflow.py --engine target/release/joltcad --compare dist/Showdown/sword/joltcad/source.jolt --out NewGuardComparison
```

The second command is optional and requires the original local audit fixture. It checks the source hash, isolates both guards, compares three fixed views, writes review strips and records traffic for a proposal, repair, acceptance and preview. The measured guard commands were 107,276 bytes against 453,044 in the original, a 76.3% reduction. The measured silhouettes overlapped by more than 99.4% in all three projections. This is a reproducible geometric comparison with visible differences in facets and ornament. It does not establish a human preference.

For an optional independent import test, export the untouched guard example to `Original.glb` and use a fresh Blender background process. The check excludes Blender's own bone-display helper and verifies all named meshes, UV layers, materials, world dimensions, bones and the animated rune at three times.

```sh
python3 -I scripts/designflow.py export Guard.jdesign Original.glb --at approved
blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python tests/designflow.py -- --blender-check Original.glb
```

For optional offline text-token measurement only, install the pinned tokenizer in an isolated environment and pass an existing local `o200k_base.tiktoken` rank table to the comparison command with `--ranks PATH`. The benchmark verifies the rank-table hash. No ranks are fetched. Local tokenizer counts cover recipe, native text, helper source, schema and client exchanges separately. They cannot establish provider image-token usage.

```sh
uv venv --python 3.12 target/design129/designflow-py
uv pip install --python target/design129/designflow-py/bin/python tiktoken==0.14.0
```

On Windows use the environment's `Scripts/python.exe`. Neither the native design workflow nor the standard integration tests require the tokenizer.

## Optional precision CAD

Use this offline command-line tool to build a dimensioned solid, exchange STEP files, or prepare a mesh for print review. Keep the JSON design as the editable feature history. Open CASCADE stores double-precision boundary representations (B-reps) with analytic and rational surfaces. The desktop engine, GLB, JoltCAD mesh commands and 3MF use triangles. Only the JSON and STEP workflows produce solid geometry.

### Install once

Run from a source checkout. The desktop and ordinary JoltCAD commands have no dependency on this environment. Help and example generation work with standard Python 3.11+. The pinned CAD stack uses Python 3.12.

```sh
uv venv --python 3.12 target/design129/precision-py
uv pip install --python target/design129/precision-py/bin/python -r scripts/precision/requirements.txt
source target/design129/precision-py/bin/activate
python scripts/precision.py selftest
```

In Windows PowerShell use the same first command, then run the following commands.

```powershell
uv pip install --python target/design129/precision-py/Scripts/python.exe -r scripts/precision/requirements.txt
& ./target/design129/precision-py/Scripts/python.exe scripts/precision.py selftest
```

Use that interpreter in place of `python` below. The install needs compatible wheels for the host, including CadQuery, OCP, SciPy, Trimesh, Manifold and lib3mf. Commands never fetch packages, run a model as code or contact an editor.

When Python is outside the application path, set `JOLTCAD_PYTHON` to its absolute executable path, then run `joltcad precision selftest`. Intel macOS selects NumPy 2.3.5 and Numba 0.62.1 to use prebuilt LLVM wheels. The package list is separate from the Rust engine. Removing the optional environment leaves ordinary modeling and viewing available.

### Try the two-eye link

```sh
python scripts/precision.py example link.json
python scripts/precision.py solve link.json --set pitch=40
python scripts/precision.py inspect link.json --suppress Link.deburr
python scripts/precision.py build link.json delivery
python scripts/precision.py build link.json longer --set pitch=40 --only step drawing
python scripts/precision.py inspect delivery/model.step
python scripts/precision.py build delivery/model.step remesh --chord-mm 0.01 --angle-deg 10 --only glb 3mf
```

The default link measures 48 × 16 × 6 mm. Its two 6 mm bores are 32 mm apart. The sketch has 14 independent equations and zero remaining degrees of freedom. Suppressing `Link.deburr` leaves a volume of `(32 × 16 + π × (8² − 2 × 3²)) × 6` mm³. Increasing the pitch to 40 mm moves the right eye and recomputes both tangent lines.

Every output path must be new and its parent must exist. `solve` and `inspect` return a JSON report on stdout. `build` and `print` return a JSON summary and publish the completed files together in a fresh directory. Rejected jobs exit 2 and write an error on stderr. The source and earlier deliveries stay unchanged. Use `python scripts/precision.py COMMAND --help` for flags.

| Build output | Contents |
| --- | --- |
| `report.json` | Input SHA-256, units, applied parameters, residuals, face IDs, measurements, tolerances, exchange checks and mesh review |
| `bom.csv` | Counts by definition, occurrence paths, volume and optional mass per part |
| `model.step` | Millimetre STEP with exact surfaces, named faces, shared part definitions, nested assemblies and rigid placements |
| `drawing.svg` | A3 third-angle views, hidden edges, overall dimensions in mm, BOM and vertical bore centers and diameters when space permits |
| `model.glb` | Named triangles in metres with glTF Y up for Blender |
| `model.jolt` | Named Z-up mesh commands in metres with per-triangle UV islands and a final `require` |
| `print.3mf` | Millimetre triangle objects repositioned for print review, checked by lib3mf |

Use `--only step drawing 3mf glb jolt` with the desired subset. The report and BOM are always included. A design too large for JoltCAD's mesh command can still export STEP and GLB. The report explains an omitted JoltCAD file. Requesting only `jolt` makes that condition an error.

To open the editable triangle derivative in the main engine, use a new scene.

```sh
./joltcad build link.forge delivery/model.jolt
./joltcad run link.forge 'list;bounds;check'
```

### Design format

Provide UTF-8 JSON. IDs start with a letter and contain up to 48 ASCII letters, digits, underscores or hyphens. IDs are case-sensitive. Unknown fields, duplicate keys, unsupported operations and invalid numbers fail validation. Declare `name`, `unit` (`mm`, `cm`, `m` or `in`) and `tolerance` in the same length unit. All positions, dimensions and plane offsets in a design use its unit. Directions are normalized. Angles use degrees. Reports use mm, mm², mm³, kg and kg·m² as indicated by the field names.

Declare numeric `parameters` and refer to them with a whole string such as `"$width"`. Repeat `--set width=40` for distinct parameters. Substitution occurs before solving. No expressions or scripts are evaluated. The smallest standalone design is a single part.

```json
{
  "name": "Coupon",
  "unit": "mm",
  "tolerance": 0.0001,
  "parameters": {"width": 20},
  "parts": {
    "Block": {
      "density_kg_m3": 2700,
      "features": [
        {"id": "stock", "type": "box", "size": ["$width", 16, 10]},
        {"id": "bore", "type": "hole", "at": [5, 6, 0], "radius": 2, "depth": 10},
        {"id": "round", "type": "fillet", "edges": [["stock.xmax", "stock.zmax"]], "radius": [1, 3]}
      ]
    }
  }
}
```

#### Sketches

The `sketches` object maps IDs to sketches. Use `example` for a complete sketch with an outer loop and two holes. These fields describe a sketch.

- `plane` optionally supplies `origin`, `normal` and `xdir`. Defaults are the origin, +Z and +X. The Y direction follows the right-hand rule. A zero normal or parallel X direction fails.
- `points` maps point IDs to initial `[x,y]` values in the local plane. Shared point IDs share variables.
- `curves` maps edge IDs to `["line",a,b]`, `["arc",start,center,end,"ccw"]` or `["circle",center,initialRadius]`. Use `"cw"` for clockwise arcs. Arcs maintain equal end radii. Circle radius is a variable until constrained.
- `constraints` maps individual rule IDs to the arrays below. Use quoted string IDs in JSON.
- `loops` lists arrays of curve IDs. List a single closed outer contour first, then disjoint holes. Construction geometry can stay outside the loops. Only feature creation needs a closed profile.

| Array | Effect |
| --- | --- |
| `["fix",p]` or `["fix",p,x,y]` | Lock to the initial point or a target |
| `["x",p,x]`, `["y",p,y]` | Set one coordinate |
| `["coincident",a,b]`, `["distance",a,b,length]` | Join points or prescribe their distance |
| `["radius",curve,r]` | Prescribe a positive arc or circle radius |
| `["horizontal",line]`, `["vertical",line]` | Orient a line in the sketch plane |
| `["parallel",a,b]`, `["perpendicular",a,b]` | Constrain two lines |
| `["symmetry",a,b,axisLine]` | Make two points mirror images about the line |
| `["tangent",a,b]` | Line and round curve, or external tangency of two round curves |
| `["tangent",a,b,"internal"]` | Internal tangency of two round curves |

Tangency applies to supporting curves. Share the endpoint or add coincidence when the contact must join two trimmed edges. Set plausible initial positions for the desired solution branch. The local SciPy least-squares solve reports the numerical Jacobian rank, equation count, degrees of freedom, solved points and residuals. Redundant equations do not consume extra freedom. An underconstrained sketch can build using its solved positions.

To test a conflict, add `"clash": ["distance","l","r",16]` to the example's constraints. `solve` reports `spacing` and `clash`, the residuals, and the rank and DOF at the inconsistent fit. Deletion trials isolate one locally conflicting set. Numerical nonconvergence is possible, especially from a collapsed initial sketch. The report does not prove global infeasibility.

#### Parts and features

A part has an ordered `features` array and optional uniform `density_kg_m3`. Every feature needs a fresh `id` and `type`. Set `"suppressed": true` or pass `--suppress Part.feature` to skip it. Repeat that flag to skip dependents. Replaying a feature produces one connected, closed, valid solid. Empty, disconnected, open and non-manifold results fail. A failed feature returns `failed_feature` and the last valid volume, bounds and face IDs. No partial model is published.

| Type | Arguments and behavior |
| --- | --- |
| `box` | Positive `size` triple. Optional `at` is the minimum corner |
| `cylinder` | `radius`, `depth`, optional base `at` and `axis` |
| `sphere` | `radius`, optional center `at` |
| `pad`, `cut` | `sketch` and signed `depth` along its normal. A cut subtracts material |
| `revolve` | `sketch`, optional `at` and `axis` in part space, optional positive `angle` up to 360 |
| `hole` | `at`, `radius`, positive `depth` and optional `axis`. Set sufficient depth for a through hole |
| `boolean` | `tool` names a previously defined part. `op` is `add`, `cut` or `common`. The tool stays available |
| `fillet` | `edges` and positive `radius`. Supply `[startRadius,endRadius]` for a linear variable fillet along the OCCT spine |
| `chamfer` | `edges` and equal setback `distance` |
| `shell` | `faces` to open and positive inward `thickness` |
| `draft` | `faces`, pull `axis`, point `at` on the neutral plane and signed `angle`. The plane is perpendicular to the axis |
| `thread` | `at`, `radius`, `pitch`, `height`, radial `depth`, optional `axis`, `left` and `internal` booleans |
| `nurbs` | Convert the preceding solid to B-spline surfaces and preserve rational weights |

Default `at` is the origin and default `axis` is +Z where optional. Stock primitives, pads and revolves default to `op: add` and also support `cut` or `common` on existing stock. A thread sweeps a truncated V profile on a helical path, adding to a shaft or subtracting from an existing bore at the nominal radius. Its crest half-width is 0.065 pitch and its root half-width is 0.35 pitch. Leave that axial clearance at both ends. Depth must be below both pitch and radius. The profile has no fit class or thread-standard certification.

Read `features` and `instances.*.faces` in the report to select later operations. Use adjacent face pairs for `edges`, as in the coupon. Each pair must uniquely identify one edge. Box faces use `stock.xmin` through `stock.zmax`. Cylinders have `start`, `end` and `wall`. A pad has `start`, `end` and `side.curveID`. A shell exposes names such as `cup.inner.stock.xmin`. Shape history tracks unchanged, modified, generated and removed faces. Split descendants gain `#1`, `#2` and so on. Inspect again when topology changes. An old single-face selector fails on a split. Generated fallback names depend on geometry and cannot guarantee identity across arbitrary topology changes.

#### Assemblies and measurements

With no `assembly`, each part appears once at its local origin. Supply an explicit list to exclude tool stock, reuse parts or nest groups. Each occurrence has an `id`, either `part` or `children`, and optional `at` and `rotate` triples relative to its parent. Use XYZ degrees and the document's length unit. The root name comes from the design. Paths for measurement exclude that root.

```json
{
  "assembly": [
    {"id": "Pair", "at": [0, 0, 2], "rotate": [0, 0, 90], "children": [
      {"id": "A", "part": "Block"},
      {"id": "B", "part": "Block", "at": [25, 0, 0]}
    ]}
  ],
  "measurements": {
    "gap": {"type": "interference", "instance": "Pair/A", "other": "Pair/B"},
    "slice": {"type": "section", "instance": "Pair/A", "at": [0, 0, 5], "normal": [0, 0, 1]},
    "probe": {"type": "distance", "instance": "Pair/A", "point": [0, 0, 5]},
    "pull": {"type": "draft", "instance": "Pair/A", "axis": [0, 0, 1], "faces": ["stock.zmin"]},
    "thickness": {"type": "wall", "instance": "Pair/A", "grid": 7}
  }
}
```

Merge these fields into the coupon. Alternatively, `--queries FILE.json` accepts just the measurement dictionary, with unique keys. Queries use world coordinates in document units for JSON or mm for STEP. `inspect` lists the available paths.

- B-rep integrals provide area, volume, centroid and an integration error estimate. Uniform density also yields mass, center of gravity and the inertia matrix about that center. Assembly mass counts each occurrence, including overlaps. Missing densities leave the total mass unknown.
- Sections intersect an infinite plane with a solid. The report includes regions, loops, analytic curve types, area and perimeter. Interference returns common volume, clearance and contact state.
- Signed distance is negative in material and positive outside, including inside a bore. The tolerance band returns zero.
- Draft uses the signed angle between the surface and pull direction. A wall parallel to pull gives zero and an upward cap gives +90°. Plane values are analytic. Curved faces use sampled normals.
- Wall analysis recognizes rectangular blocks, right circular cylinders, straight coaxial tubes and spheres and reports a closed-form `analytic_minimum_mm`. Otherwise this field is null. The independent `minimum_observed_mm` uses inward normal rays terminating on an opposed face. It is an upper bound from samples. The witness identifies both surfaces. Narrow regions and oblique walls can escape the grid. Wall and draft accept `grid` from 3 to 21, default 5.

### Exchange and print review

`inspect` and `build` accept self-contained STEP Part 21 files with declared units and one closed solid per leaf definition. STEP retains geometry, occurrences and face names. Keep the JSON for editable sketch constraints, feature ordering and material density. Imported names are normalized to safe IDs as needed. Every STEP export is reloaded before delivery. Checks cover units, hierarchy, face names, transforms, bounds, volume and sampled two-way distances from edges and face interiors. The timestamp in the STEP header is fixed for repeatable output.

Absolute tessellation defaults are `--chord-mm 0.03 --angle-deg 12`. The tool checks OCCT face deflection and samples triangle centers and edge midpoints against their supporting surfaces. It refines and retries up to four times. The report records observed deviations and signed mesh volume change. Sampling cannot prove a global maximum error. The GLB and JoltCAD derivatives lose analytic surfaces, feature history and double-precision coordinates.

GLB stores local vertices near the origin and puts the world offset on the node to preserve small details. Reports include per-object vertex rounding in mm for GLB, JoltCAD commands and the lib3mf readback. A conversion that collapses or reverses a face fails for that format. For distant objects with very small features, export only STEP and GLB or move the design closer to zero.

```sh
python scripts/precision.py print delivery/model.glb print-review --up auto
python scripts/precision.py print open.stl repaired --unit mm --repair --up=-z --overhang 50
```

Print input is a self-contained static triangle GLB in metres or an STL with explicit `--unit`. Both produce a fresh `print.3mf`, `report.json` and a byte-for-byte source copy. Revert using that copy. Positions on shared seams are welded at nine decimal places in mm. Repairs require `--repair` and can remove duplicate or degenerate triangles, fix winding, reorient shells and close three- or four-edge gaps. Check the before/after boundary counts, through handles, signed volume and sampled wall thickness, especially when a small opening was intentional. An open mesh's signed volume is diagnostic only.

Checks include edge incidence, consistent winding, one face fan per vertex, Manifold validation and strict lib3mf reimport. Disconnected solids become separate objects. Enclosed negative shells stay attached to their parent. `--up auto` compares six axis directions for lower overhang area and then greater plate contact. Default +Z preserves orientation. The report includes the placement matrix and its inverse. Overhangs use the angle from vertical and exclude plate-contact faces. The default limit is 45°. Drainage flags sealed cavities and estimates pockets by propagating reachable air upward on a 32³ grid. It assumes free space below the object. Grid resolution limits detection of small drains and pockets. Manifold checks are per object and do not certify material behavior, global self-intersection freedom, inter-object clearance or printability. Reports always set `manufacturing_certified` to false.

### Tolerances, limits and verification

The modeling tolerance spans 10⁻⁷ to 0.1 mm after conversion. For STEP input set `--tolerance-mm` directly, default 0.0001 mm. A kernel operation can give individual edges or vertices a looser tolerance. Check `kernel_tolerance_mm`, `within_model_tolerance` and `tolerance_exceeded` before relying on any dimensions.

Each job runs in a separate process with a 180-second timeout. Linux workers also cap virtual memory at 6 GiB and each file at 128 MiB. Inputs are limited to 4 MiB for JSON and 32 MiB for binary meshes or STEP. Designs allow 32 sketches and 32 parts, 48 points, 64 curves and 80 rules per sketch, 64 features per part, 32 thread turns, 1,200 faces per solid, 64 instances, eight assembly levels and 250,000 triangles total. The modeling envelope is ±1 km. Tessellation accepts 0.0001–100 mm and 1–60°. Use a simpler selection or coarser tessellation when a limit is reached.

```sh
python tests/precision.py
```

The tests use temporary directories, independent mathematical fixtures, OCCT STEPControl and CadQuery's separate assembly importer. With a release engine present, they build a real JoltCAD scene, check it, export GLB and prepare a 3MF from it. Set `JOLTCAD_PRUSA_SLICER` to an absolute path to a local PrusaSlicer CLI to also read the 3MF, compare dimensions and volume, and generate temporary toolpaths. That external check was exercised with PrusaSlicer 2.8.1 on Linux. The CLI itself never runs a slicer or sends a print job.

## Portable interchange

Use `joltcad interchange` for file-based conversion, external checks, editable Blender exchange, offline project archives, game delivery and section loading. Each command runs on demand. It leaves the focused JoltCAD and Blender windows alone. The engine, native project format and Studio importer work without this module.

### Run a first example

From the repository root, use Python 3.11 or higher. The core commands need the standard library and a local JoltCAD build. The standalone form works from a source checkout.

```sh
export JOLTCAD_BIN="$PWD/target/release/joltcad"
python3 -I scripts/interchange.py --help
python3 -I scripts/interchange.py selftest
python3 -I scripts/interchange.py example Workshop
python3 -I scripts/interchange.py inspect Workshop/Rig.glb
```

`example` creates source journals, compiled projects and GLBs for a linked mirrored prop and a three-joint hinge with two clips. It also creates `Delivery.json`, `Assembly.json` and a short `Raise.jolt` patch. The self-test builds the examples, reimports the rig, verifies a moved archive by rebuilding the GLB, checks detached game delivery and performs a section edit in a temporary directory.

The examples below use the launcher form. Substitute `python3 -I scripts/interchange.py` for `joltcad interchange` when using the standalone entry. Native commands accept `--engine PATH` and honor `JOLTCAD_BIN`. Supply trusted executables on the command line or PATH. On Windows use the corresponding `python.exe`, `joltcad-cli.exe` or `joltcad.exe` paths. Output arguments identify new paths with an existing parent. The CLI refuses existing destinations, including symlinks. A failed build discards its staging directory. Machine-readable results go to stdout. Exit 0 denotes success, 1 a rejected input or failed operation, and 2 a written negative report, merge conflict, missing-asset audit or argument error. Operation errors go to stderr.

#### Optional tools

Pillow handles texture decoding, conversion and visual probes. Only `validate` and `selftest --external` need the pinned JavaScript packages and Node. Blender operations start a new background process with factory settings, offline mode and script auto-execution disabled. No command downloads tools, runs a package installer, publishes assets or sends a live editor command.

These exact opt-in installations were tested with CPython 3.12, Node 22.22.1 and Blender 5.3.1. Install dependencies once on a connected build machine. The CLI can then run offline. Use the virtual environment's Python for commands that need Pillow.

```sh
uv venv --python 3.12 target/design129/interchange-py
uv pip install --python target/design129/interchange-py/bin/python pillow==11.3.0
npm install --prefix target/design129/interchange-node --ignore-scripts --no-audit --no-fund --save-exact gltf-validator@2.0.0-dev.3.10 @gltf-transform/core@4.2.1 property-graph@3.0.0
target/design129/interchange-py/bin/python -I scripts/interchange.py selftest --external
```

Use `--node PATH`, `--node-modules PATH` or `--blender PATH` to override tool locations. The default modules path is `target/design129/interchange-node/node_modules` under the installation root. The runner checks SHA-256 hashes of all four executed distribution files and uses an isolated copy with fixed entry points. It ignores package entry points and installation scripts supplied by a model. Keep the tools and the installation directory trusted. The importer restricts untrusted resource paths and rejects URI schemes, traversal, symbolic links and special files. The Blender switches disable embedded scripts. Process isolation at the OS level remains advisable for untrusted binary files.

### Review losses and import

```sh
joltcad interchange inspect Workshop/Rig.glb --exact-weights
joltcad interchange import Workshop/Rig.glb EditableRig --exact-weights --accept REVIEWED_SHA256
joltcad interchange inspect Workshop/Prop.glb
joltcad interchange import Workshop/Prop.glb CopyOnly --snapshot-only
```

Review `losses` and `blockers` first. Copy the returned `accept` value into the matching import command, using the same options. The receipt binds the input bytes, all referenced resources, converted snapshot, generated PNGs, planned journal and report. A changed input requires a new review. A blocked conversion has no acceptance hash. `--snapshot-only` preserves the exchange geometry and report without building a native project. Keep the source files for content outside the exchange format.

- `Snapshot.glb` preserves a self-contained GLB byte for byte. A glTF with separate resources is repacked with embedded buffers and images. For OBJ, STL and PLY this file records the supported normalized data.
- `Import.json` records source hashes, units, Z-up bounds, hierarchy and original node indices, row-major Z-up local transforms, material slots, linked instances, clips, losses and any blockers. Successful builds include the engine check and rebuilt measurements.
- `Editable.jolt` is the named authoring recipe. `Editable.forge` is the engine-checked project. Generated PNGs remain alongside both. `Rebuilt.glb` comes from a fresh native export.

#### Geometry and skinning

glTF 2.0 uses meters and Y up. The native conversion uses meters and Z up, with front toward −Y. It reads local percent-encoded resources, base64 data URIs, PNG and JPEG images, multiple buffers, sparse and interleaved accessors, normalized integers, indexed or unindexed triangles, strips and fans. Mesh instances share data through `link` where the native representation permits it. Signed TRS preserves reflections. The importer expands `EXT_mesh_gpu_instancing` transforms into linked placements with an instance-to-node map. Custom instance attributes stay in the original snapshot. Static hierarchy is evaluated to world placement and retained in the node map and snapshot. Shear is baked. Decode Draco or meshopt first. Only the default scene is converted. Custom metadata, extra UV sets, tangents, morph targets, unsupported material extensions and animation channels appear in the loss report when present.

The default native representation uses closed `mesh` parts and one named part per primitive. Normals are regenerated, including optional smooth shading. Missing or collapsed UVs receive a reported fallback. For an open surface, choose `--cages` for a native sheet or `--shell-mm 2` to generate an inward shell 2 mm thick. Check the resulting thickness and overlaps. These options are mutually exclusive.

On builds with polygon editing, `--cages` emits `polycage`, per-face `slot` assignments and corner UVs. It preserves supported static normals, vertex color, mask and auxiliary weight overrides for small parts of up to 256 triangles, within 1,200 corner commands per conversion. Coincident positions are welded. Invalid manifold edges and inconsistent winding block editable conversion. Use `--finishes` with a current optical-material build for supported alpha, emission, transmission, IOR, coat, sheen, anisotropy, volume and iridescence fields. Unsupported fields are itemized. Color tints use native 8-bit sRGB. Texture conversion decodes to RGB and splits packed roughness and metalness into scalar maps. Texture alpha, alternative UV sets and sampler changes are reported.

Rest positions use skin joints and inverse binds. A rigid bind transfers directly. Smooth weights default to a reported Gaussian radius fit. `--exact-weights` uses the current `weightbrush` command to paint each welded point, then checks every exported influence within 0.00001. It rejects more than four influences, conflicting weights on coincident seam copies, shell generation on a smooth mesh and over three million point-brush operations. The full original assignments stay in the snapshot. Linear translation and quaternion tracks on supported joints become named native clips. The importer rebases rest axes and inserts a nondeforming root when necessary. Scale, stepped, cubic, non-joint and morph animation remain in the snapshot. Rigs with unsupported rest scaling or over 255 active joints fall back to rest geometry with an explicit loss, or block in exact mode.

#### Other input formats

```sh
joltcad interchange inspect Badge.obj --units mm --up Y
joltcad interchange inspect Scan.ply --units cm --cages
joltcad interchange inspect Casting.stl --units in
```

For these formats `--units` accepts `m`, `cm`, `mm`, `in` and `ft`. The default is `m`. `--up` accepts `Y` and `Z` with `Z` as the default. OBJ supports objects and groups, relative indices, simple planar polygons, UVs, normals, vertex colors and selected MTL fields including local `map_Kd`, `Kd`, `Pm`, `Pr` and opacity. STL supports ASCII and binary facets. PLY 1.0 supports ASCII and both binary byte orders, indexed faces, vertex normals, 8-bit colors, common UV names, face texcoords, object IDs and material indices. These are surface importers. Point clouds and curves need a separate meshing step.

### Validate delivery in independent tools

```sh
joltcad interchange validate Workshop/Rig.glb RigChecks
joltcad interchange validate Original.glb DeliveryChecks --against Reduced.glb --optimized --max-position .01
joltcad interchange validate Original.glb PlaybackChecks --against Playback/Model.glb --ranges Playback/ranges.json
```

For a native `deliver` bundle, `--ranges` verifies the source names, node and primitive references, material assignments, triangle permutations, vertex ownership and complete, non-overlapping coverage. It measures batched triangles under their original part names in `Delivery/SourceParts.json`. The two external readers still check the actual delivered nodes. For GPU instancing, the validator checks the original bytes and the external readers measure a portable expansion of the instance transforms. The report names the number expanded. Use the uncompressed fallback for meshopt streams.

The pinned Khronos validator checks the original glTF or GLB and its local resources. glTF Transform independently imports the embedded scene. Blender imports and measures it, re-exports `Blender.glb`, then both JavaScript tools check the returned file. `Validation.json` records versions, diagnostics, comparisons, editable losses, blockers and the overall result. Each asset directory also holds the detailed measurements, import plan and three-view comparison images. Validation errors, truncated issue lists and unexplained warnings fail the report. The sole explained warning covers target-generated tangent space on normal-mapped meshes.

Comparisons check object and clip identities, time ranges, used material slots, PBR factors and map presence, world bounds, UV and local normal moments, triangle counts, joints, weight sums, influence counts and per-joint spatial moments. Per-corner statistics tolerate seam splits and vertex reordering. For skinned meshes, world positions account for joint placement and inverse binds, including offsets in a combined assembly. The direct Blender measurement reads unlinked Principled factors. The GLB reimport checks the returned material channels. These statistical probes can miss localized changes. They check the rest mesh and clip timing, without a pose-by-pose animation comparison.

`--optimized` requires `--against`. It separates expected tessellation, sample distribution and influence-magnitude differences from errors. It keeps gates for identity, bounds, material slots, channel presence, active joints, normalized weights and timing. The default bounds tolerance is 0.0001 m with a small relative floating-point allowance. The visual check uses deterministic 160-pixel front, right and three-quarter views of opaque diffuse rest geometry with the base texture. Each view must meet `--min-iou .97` for silhouette overlap and `--max-rmse .1` for normalized RGB error on common pixels. Transparency, specular response and motion need separate review. Size counts the input and local resources independently of the visual result. A smaller file cannot compensate for a failed visual gate.

### Make a Blender edit and merge it

```sh
joltcad interchange bridge Workshop/Rig.jolt Checkout --alembic lift
joltcad interchange merge Checkout Artist.blend Review --current Workshop/Rig.jolt
```

Open `Checkout/Project.blend`, make supported changes and save a separate `Artist.blend`. Adjust an object's numeric custom properties such as `jolt_width` to change native dimensions. Keep `jolt_id`, `jolt_revision` and `jolt_material` intact. The checkout includes `Native/Original.jolt`, its dependencies, the compiled project, a GLB snapshot and a baseline capture. Revision hashes cover the source and all sibling PNGs. The optional `--current` supplies a newer native recipe for a three-way merge.

The merge updates numeric parameter tokens on supported shapes, direct coordinates on unchanged static `mesh` and `polycage` topology, unlinked Principled base color, metallic and roughness values, and named joint heads. It appends native placement commands for decomposable unskinned object transforms. Comments, original procedural commands, unrelated edits and clip definitions survive. Parameter properties do not rebuild Blender geometry during editing. Inspect the compiled result after merging.

`Diff.json` lists changes and conflicts. Success creates `Merged/Edited.jolt`, `Edited.forge` and `Edited.glb` with necessary dependencies. Changed topology, divergent seam copies, incompatible native changes, missing identifiers, unsupported transforms, shader graphs, UVs, skin groups and action curves cause review instead of recipe replacement. The review directory preserves `Edited.blend`, `Original.glb`, `Current.jolt` and source images even on a conflict. The bridge maps a defined subset of model edits. Keep the edited Blender file for Blender-only settings, lighting, drivers and other scene data.

`--alembic CLIP` also writes an evaluated `Motion.abc` for consumers that need a baked point cache. Blender reimports the cache and checks world bounds at the first, middle and last frames to 0.0001 m. `Cache.json` gives the error and losses. This path supports one armature, up to 600 frame intervals and five million sampled vertices. Keep the native source for editable rigs, materials and constraints.

### Move a project offline

```sh
joltcad interchange assets Workshop/Rig.jolt
joltcad interchange pack Workshop/Rig.jolt Rig.zip --thumbnail --bake-maps --license LicenseRef-Internal
joltcad interchange unpack Rig.zip Elsewhere --rebuild
joltcad interchange pack Workshop/Rig.jolt Changes.zip --base Rig.zip --license LicenseRef-Internal
joltcad interchange unpack Changes.zip Copy --base Rig.zip --rebuild
```

`assets` reports the transitive dependency graph, missing paths, SHA-256 versions, byte counts, units, up axis, roles and license notices. Native journals, local glTF resources, supported OBJ material references and assembly indexes are discovered automatically. Paths are relative to the entry file's directory. The manifest uses NFC names and forward slashes. Absolute paths, traversal, links, platform-reserved names, case collisions and machine-specific home paths in a journal are rejected.

Add a local reference with `--include reference=References/Front.png`, a license with `--include license=LICENSE`, or a handmade map with `--include generated-map=Maps/Mask.png`. Assign notices with `--license TEXT` and `--license-for References/Front.png=ID`. The default is `NOASSERTION`. Notices are supplied by the author. To repair a missing file for packaging, pass `--relink color.png=/local/copy.png`. Only the logical relative name is archived. No source is rewritten.

`--thumbnail` renders a 320 × 256 PNG from the native recipe. `--bake-maps` stores evaluated Studio sidecars and `Generated/Materials.json` with their source hash and assignments. The archive contains `Manifest.json` and one immutable blob per unique file version. A delta records its full base revision and omits the versions already there. Use a complete ZIP as the base. Incremental chains are rejected. Unpacking verifies paths, sizes, digests and dependency lists before publishing `Project/`. `--rebuild` compiles an extracted native recipe in `Rebuilt/` and reports its exported GLB hash and geometry. Only the local engine and the packaged assets are needed. Version digests identify file contents and cannot establish the identity of a publisher.

### Deliver a game bundle

```sh
joltcad interchange game Workshop/Rig.jolt RigGame --target studio --spec Workshop/Delivery.json --rehearsal
joltcad interchange game Workshop/Prop.forge PropGame --target mobile
joltcad interchange game-check RigGame
```

`Runtime/` contains one GLB per clip, or one static GLB. Studio delivery invokes the engine's native partitioner and retains its manifest, images and local effect files. Keep Meters selected and Merge Meshes off for Studio. Studio rejects open sheets until they have thickness. Other targets can render sheets, using a 1 mm collision depth on a collapsed axis. Non-Studio bundles list omitted native effects. This workflow never publishes or contacts Studio.

| Profile | Triangles per mesh | Total triangles | Vertices per mesh | Joints | Texture side |
|---|---:|---:|---:|---:|---:|
| `studio` | 20,000 | No additional cap | 65,535 | 256 | 4,096 |
| `mobile` | 32,000 | 120,000 | 65,535 | 128 | 2,048 |
| `desktop` | 500,000 | 1,000,000 | 1,500,000 | 256 | 4,096 |

Every profile defaults to four influences per point. The local mobile profile also budgets 48 materials and 256 components. The desktop and mobile values are adjustable project defaults. Studio caps can only be tightened. Studio `perMesh` accepts 128 through 20,000. `--spec` reads data-only JSON. Additional optional budget keys include `maxVertices`, `components`, `materials`, `joints`, `influences`, `textureSide`, `bytes` and `colliders`.

```json
{
  "budgets": {"perMesh": 15000, "totalTriangles": 60000},
  "proxies": [{"name": "Guard", "source": "Base", "padding": 0.005}],
  "jointColliders": true,
  "jointRadius": 0.025,
  "fps": 30,
  "limits": {"Hinge": [[-1, -61, -1], [1, 1, 1]]}
}
```

Omit `proxies` for a named world-aligned box around each native part. A proxy may override `center` and full `size` in native meters. Padding applies on both sides. Joint capsules span nonzero parent-child bone segments at rest. `Colliders.glb` stores the separate collision geometry plus pivot and socket nodes. `Game.json` retains owners, native rest positions, effect records, clip files and digests. The JSON uses Z up in meters. GLBs use the glTF basis.

`game-check` reopens the detached files, checks the full runtime inventory, geometry counts, pivots, material factors and map assignments, bind weights, markers, clips, pose ranges and native effect references. `limits` are local XYZ Euler degrees. Configured ranges intersect native `jointlimit` ranges. The check samples authored key instants and times at `fps` from 1 to 120, default 30. It reports sampled ranges without claiming continuous motion coverage. `--rehearsal` also loads the first render variant and collision GLB in a fresh Blender scene, validates component and marker positions, and saves `Rehearsal.blend`. Native effects appear as lights or position markers. Native emitter behavior and Studio rendering require separate Studio-side verification.

### Stream versioned assemblies

```sh
joltcad interchange index Workshop/Assembly.json Store
joltcad interchange load Store/Index.json Selected --project workshop --select Bench --editable
joltcad interchange load Store/Index.json Visible --bounds -4 -3 -2 0 3 2 --combine
joltcad interchange edit Store/Index.json Store/V2.json --section Bench --patch Workshop/Raise.jolt --rev SECTION_SHA256
joltcad interchange pack Store/V2.json Assembly.zip
```

Use the section revision from `index` or `Loaded.json` for `--rev`. The source assembly is a small JSON document.

```json
{
  "schema": "joltcad.assembly.v1",
  "sections": [
    {"id": "Bench", "project": "workshop", "source": "Prop.jolt", "offset": [-2, 0, 0]},
    {"id": "Lift", "project": "workshop", "source": "Rig.jolt", "offset": [2, 0, 0], "requires": ["Bench"]}
  ]
}
```

Each section references a native `.jolt` or `.forge` recipe, or a read-only `.glb` or `.gltf` snapshot. A relative path starts at the assembly JSON. Placement offsets and visible bounds are in native world meters. IDs accept 1–64 letters, digits, periods, underscores or hyphens. Names must be unique across projects. The default project is `main`. Cycles and missing dependencies fail.

`index` writes immutable content-addressed assets in `objects/`. Compact text recipes keep editable commands, placement and comments, moving vertex and face payloads to shared blobs. `load` intersects project, repeated section selections and visible bounds, then includes their transitive dependencies. It reads only the requested versions. Each selected folder contains a placed `Scene.glb`. `--editable` also reconstructs the byte-identical local journal and sibling images. Section offsets stay in the index. `--combine` rebases glTF indices and prefixes object, joint and clip names in `Combined.glb`. It requires a single scene in each input and refuses extensions whose indices it cannot safely rebase.

`Loaded.json` gives cold and warm blob-fetch timings, traced Python allocation peaks, incremental peak bytes, cache bytes, reads, hits and read volume. These are two passes through the same process-local LRU. They exclude decoding, rendering, external processes and OS page-cache behavior. `--cache-mib` accepts 0–512, default 64. A warm pass can still read files if the selection exceeds capacity. Missing or corrupted assets name the affected section and version.

`edit` checks one section revision, expands its local source and assets, appends the patch, replays the engine and publishes a new sibling JSON index. Existing indexes and unchanged section versions remain available. A failed edit cannot replace the source index. Pack the desired index to carry its referenced versions to a new directory.

### Limits and verification

The interchange reader caps a model or single asset at 128 MiB, JSON at 16 MiB, a native journal at 4 MiB, the selected glTF scene at one million triangles and three million expanded vertices, and image conversion at 64 megapixels per job. Archive limits are 8,192 files and 1 GiB expanded. Assemblies allow up to 1,024 sections and 8 GiB of references, with a 1 GiB load limit. Each native section still obeys engine checks and the journal limit. A combined GLB must also fit the model limits.

```sh
python3 -I tests/interchange.py --engine target/release/joltcad -v
target/design129/interchange-py/bin/python -I tests/interchange.py --engine target/release/joltcad --modern --external -v
```

Use `--modern` for builds with polygon cages, finishes and weight painting. `--external` enables the pinned validator, separate glTF reader and background Blender tests. The tests use temporary files and include positive round trips, rejected stale edits, changed topology, tampered archives, missing blobs, over-budget deliveries and a visible material regression.

## Offline comparison and blind review

Use this optional suite to check a change against fresh local workloads. It keeps **engineering validity**, **elapsed time** and **visual preference** separate. The [protocol](benchmarks/comparison/protocol.json) fixes budgets and decision rules before a run. The [saved pilot](benchmarks/comparison/pilot.json) contains 20 pairs of measurements on a small switch and no human responses.

The driver uses Python 3.11+ with the standard library. No Python packages, model account, GPU, live editor or running server are required. The single-tool check needs a trusted JoltCAD release executable. Paired work additionally needs a local Blender 5.x executable with its bundled glTF add-on and Cycles CPU renderer. A warm run also uses a matching release Rust library and `rustc`. These tools stay outside the installed application.

### What the saved pilot measures

The [raw observations](benchmarks/comparison/pilot.json) cover one seven-part switch on a shared Linux development host, with JoltCAD 1.1.0 and Blender 5.3.1. Both tools completed all 20 cold builds, guarded or native revisions and independent imports. Each also ran one separate resident block of 20 measured edits. The 95% Wilson interval for 20 out of 20 successful trials is 83.9–100% for each tool on this brief. Values below are milliseconds rounded after aggregation.

| Task and clock | JoltCAD median | JoltCAD p95 | Blender median | Blender p95 |
|---|---:|---:|---:|---:|
| Fresh generator through saved model | 9.16 | 19.45 | 1,292.01 | 1,366.83 |
| Change through re-export and local acceptance | 12.64 | 16.47 | 1,292.67 | 1,320.41 |
| Resident change and native save | 1.64 | 1.68 | 1.58 | 2.23 |

Startup dominates the Blender cold path. The resident result shows why those cold numbers cannot estimate interactive productivity. The two native saves also do different work. The saved JoltCAD binary omitted GLB material labels and passed the scalar-assignment contract only. Prompt response, finished images and human preferences were unmeasured in this particular run. The development host was not reserved exclusively for timing. Use the data to inspect the method, and rerun on the target host for a decision.

### First run

Work from the repository root. Every output path must be new. Use the native executable, including `joltcad-cli.exe` on packaged Windows installations. Quote paths with spaces. The examples use a locally built executable and an already installed Blender. Adjust the paths for your installation.

```sh
python3 -I benchmarks/comparison/evaluation.py --help
python3 -I benchmarks/comparison/evaluation.py self-test
python3 -I benchmarks/comparison/evaluation.py plan --out target/eval-plan
python3 -I benchmarks/comparison/evaluation.py run --joltcad target/release/joltcad \
  --fixtures all --out target/eval-smoke
python3 -I benchmarks/comparison/evaluation.py summarize \
  --input benchmarks/comparison/pilot.json --out target/eval-pilot-summary.json
```

`plan` writes a fixed reference sheet, named `design.jolt` and `edit.jolt` for each task. `run` creates its own copy of the plan before launching any measured case. A task selection accepts a comma-separated list, `all`, `development` or `heldout`. The default run is one `switch` trial. To replay the design separately, choose another new project.

```sh
target/release/joltcad build target/switch.forge target/eval-plan/cases/switch/design.jolt
target/release/joltcad export target/switch.forge target/switch.glb
```

A paired run writes `plan.json`, `protocol.json`, raw `results.json`, per-task `summary.json` and `runs/<brief>/<route>/<trial>/<tool>/` with logs, original and revised editable files and GLBs. The first trial includes a per-object UV layout. `--review` adds clay, profile, grazing and motion plates to the first trial of each image route. A result cannot silently select a better-looking later trial.

```sh
python3 -I benchmarks/comparison/evaluation.py run --joltcad target/release/joltcad \
  --blender /path/to/blender --fixtures switch,moth --routes shared --review \
  --width 400 --out target/eval-views
python3 -I benchmarks/comparison/evaluation.py run --joltcad target/release/joltcad \
  --blender /path/to/blender --fixtures flask --routes all --review \
  --out target/eval-finishes
```

Each case starts in a new directory. The driver accepts only built-in recipes for execution. It uses explicit process arguments, a fixed [Blender adapter](benchmarks/comparison/blender_worker.py), factory startup, disabled automatic scripts, offline mode and disabled JoltCAD updates. It never opens a supplied scene, calls a model, contacts a reviewer or sends results. Only pass executables, Rust libraries and dependencies you trust. JSON and CSV inputs are data. File and directory outputs use exclusive creation. Keep each run folder, including failures.

### Cases and protected changes

The three historical comparison projects remain development references. The matching names below are new, compact regression exercises. They do not reproduce the large historical scenes or their timing claims. The nine other authored recipes are independent of the former comparison files. Once seen, they are public regression cases. Commission fresh, preregistered designs before making a held-out quality claim.

| Split | Category | Workload and requested revision |
|---|---|---|
| Development | Hand tools | `sword` widens the guard from 0.32 to 0.40 m |
| Development | Vehicles | `car` doubles both window trim heights |
| Development | Rigged characters | `dragon` extends both wings and moves attached markings |
| Held out | Hand tools | `adze` widens the cutting head, preserving the socket |
| Held out | Vehicles | `tram` changes the beltline strips under five window bays |
| Held out | Rigged characters | `moth` increases wing span while keeping a one-second beat |
| Held out | Commercial props | `radio` moves one pointer through the tuning scale |
| Held out | Product surfaces | `flask` lengthens the profiled stopper above a fixed seal |
| Held out | Organics | `rosette` enlarges the center inside three tiers of leaves and petals |
| Held out | Assemblies | `vise` moves the carriage jaw and its attached insert together |
| Held out | Scenes | `shelter` raises the marker without shifting platform, sign or seat |
| Held out | Small edits | `switch` moves a slider 48 mm between its stops |

Both generators use the [same geometric specification](benchmarks/comparison/fixtures.py), text reference, material factors, transforms, units, target poses, saved cameras and change request. The JoltCAD side receives an already prepared command file. The Blender side builds native meshes from the corresponding numeric sheet. Neither builder imports its opponent's model. Native bevels, UV charts, triangulation, animation sampling, file formats and validation work can differ. The reference for likeness is a design description with swatches. It is not a photograph.

The original GLB must pass the automatic contract before revision. JoltCAD edits a copy under the original revision. Blender reopens the approved source and saves to a new file. The suite checks the named object set, principal-axis bounds within 0.1 mm, actual requested transformations, triangle and byte limits, nondegenerate faces and UVs, finite attributes, unit normals, assigned PBR factors and rigid joint weights. Revisions compare each protected part's geometry and all topology, UV, material, weight and animation fingerprints. The intended moving parts must actually change. Each tool must reproduce its original and revised GLB hashes across all cold repetitions and finishing routes. No manual fixes or retries are allowed.

Paired runs independently reimport **both** original and revised GLBs in Blender. A rig must keep all bones and mesh bindings. At five key poses the evaluator compares transformed vertices with the requested wing rotation, checks real excursion and enforces loop closure within 0.1 mm. The one-tool smoke route records import as unverified. This contract allows overlapping starter UVs and uses unique scalar material factors plus stable assignments and any exported labels. Add `--require-labels` to make native material names mandatory. A missing name is never repaired. These checks do not certify arbitrary glTF, seamless textures, watertight manufacture, collision clearance, smooth skin deformation or a Studio import.

### Cross-tool smoke results

One independent build per tool and brief passed the shared route with material labels required. The run used the development JoltCAD snapshot with executable SHA-256 prefix `77b40e825538` and Blender 5.3.1 with prefix `f2def588f8a4`. Run `--fixtures all --routes shared --review --width 320 --require-labels` to reproduce the checks. The saved switch timing pilot above used an earlier JoltCAD build.

| Brief | Parts in each model | Protected parts per revision | JoltCAD triangles | Blender triangles |
|---|---:|---:|---:|---:|
| `sword` | 15 | 14 | 4,624 | 4,688 |
| `car` | 27 | 25 | 4,212 | 4,756 |
| `dragon` | 18 | 12 | 13,528 | 13,528 |
| `adze` | 13 | 12 | 2,856 | 2,856 |
| `tram` | 34 | 32 | 5,304 | 6,072 |
| `moth` | 18 | 12 | 13,832 | 13,832 |
| `radio` | 40 | 39 | 4,656 | 5,520 |
| `flask` | 9 | 8 | 5,808 | 5,808 |
| `rosette` | 28 | 27 | 25,304 | 25,304 |
| `vise` | 11 | 9 | 3,324 | 3,516 |
| `shelter` | 31 | 30 | 2,388 | 2,772 |
| `switch` | 7 | 6 | 1,092 | 1,188 |

All 24 originals and all 24 revisions passed independent Blender import. Across the two rigged briefs, both tools and both states, the largest sampled pose error was below 0.000001 m and the measured loop seam was zero. One pass on a task has a 95% Wilson interval of 20.7–100%. These single runs verify the exercise and expose topology differences. They cannot rank reliability, visual quality or speed.

The text briefs include visual details outside the numeric checks. For example, both switch implementations use a raised track and fasteners despite the brief requesting recesses. The vise uses a simple guide in place of a machined dovetail. The shelter timetable has a yellow material without its own light. Keep these discrepancies visible when judging reference likeness. The automatic pass covers geometry, data preservation and interoperability.

#### A measured tradeoff during development

The later measurements in the full package’s `benchmarks/design/README.md` use the optimized distribution build, check the original large assets and interleave old and new JoltCAD processes. The results below describe the earlier development snapshot.

In a separate model-only run, each of the nine new briefs had five fresh paired trials and 20 resident edits per tool on both snapshots. Both builds completed all 45 pairs. The development snapshot restored GLB material names on all nine cases. Its executable grew from 14,300,544 to 20,446,400 bytes, and its per-task median peak RAM grew by 39.7–50.2%. The unchanged Blender control stayed within 0.6% for median peak RAM. Four JoltCAD cases exceeded the 10% resident allocation-count margin. They were the adze, flask, vise and switch. The footprint gate failed.

The shared host also produced timing outliers. A follow-up on the radio, flask and shelter reversed the build order and used 20 fresh runs and 40 resident edits per build without Blender. The earlier resident commit timing flags did not recur. The memory increases persisted. These results apply to the named development snapshots and do not establish the performance of a later release.

### Finishing controls

| Route | Finished image and external work |
|---|---|
| `model` | Native editable source and original GLB only. The image clock is empty. |
| `native` | Each tool renders its own source with the same camera. Lighting models differ. Neither exported GLB receives fixes. |
| `shared` | Both untouched GLBs use identical Cycles CPU settings, cameras and lighting. |
| `helper` | The same shared stage also gives the signal material orange emission at strength 1.4 and adds a local accent light at the designated detail. |

`--routes all` selects the three image routes. The adapter's `stage` function contains every lighting and emission intervention. There are no texture maps, texture-packaging scripts, post-export geometry fixes or external composites. The helper changes only an in-memory render scene. The GLBs stay original. A helper on a native claim fails the policy check. The optional profile, clay, grazing and animation plates are common external **diagnostics** for every route. Only the lit hero image measures that route's finish. The driver records the worker hash and helper list.

The controls use three threads, CPU rendering, a 54 mm lens, a 36 mm horizontal sensor, a 5:4 frame at the default 400 × 320 resolution, 16 Cycles samples, fixed seed 509 and CPU OpenImageDenoise. The width range is 128–1024 pixels. Height rounds down. Each subprocess, the complete original build and the accepted edit have a 60 s budget each, reducible with `--timeout`. A finished image has two such intervals. Peak RAM above 2 GiB per measured process fails when available. This is an observed high-water gate, not a hard operating-system memory reservation. The GLB limit is 16 MiB and 100,000 displayed triangles. Runs allow 1–50 cold trials, up to 100 resident trials per case and 512 observations overall. The driver stops scheduling new work after the retained output exceeds 4 GiB.

### Clock definitions

| Field in `clocks_ms` | Start and stop |
|---|---|
| `prompt_to_preview` | User prompt to first explicitly useful preview. External observations only. |
| `edit_to_accepted` | Change request to committed native revision, revised GLB export and local protected-change validation. Acceptance in scripted runs is automatic. |
| `generator_to_model` | Launch with the prepared input to successful native save and GLB process exit. Subsequent contract failure invalidates the run. |
| `generator_to_image` | Same launch through first finished hero render and renderer exit, including any allowed finish helper. |

Local clocks use monotonic wall time. They include process launches, necessary reopens, file writes and shutdown. They exclude planning, AI inference, human approval, additional review plates and independent import verification. An import failure still fails the whole observation. The harness records the time for each process separately. A fresh process can reuse OS file caches. No measured generator time is substituted for a prompt time.

Use `clocks` to summarize an independent, privacy-minimized client trace. It reports the number of failed attempts. Add `--fail-on-error` to exit 1 after saving the report if any attempt failed, timed out, was abandoned or used a helper for a native or model-only claim. The input is a JSON object with `schema` set to `joltcad.clocks.v1` and up to 10,000 entries under `observations`. Each entry describes one attempt. Supply its unique `id`, `brief`, `category`, `tool`, `route`, `status` (`ok`, `failed`, `abandoned` or `timeout`), `helpers` list, `queue_ns`, `remote_ns` list of individual durations, `cache_hits` and `timestamps_ns`. Use short alphanumeric identifiers with hyphens or underscores. Use nonnegative integer counts, byte totals and nanoseconds. Endpoint values must be monotonic integer nanoseconds from one clock within the attempt. Omit unobserved endpoint pairs.

| Start endpoint | Corresponding end endpoint |
|---|---|
| `prompt` | `first_useful_preview` |
| `edit_requested` | `accepted_revision` |
| `generator` | `portable_model` and/or `finished_image` |

Optional fields include `failure_code`, `edits`, `manual_fixes`, `retries`, `tokens`, `peak_ram_bytes`, `peak_vram_bytes`, `binary_bytes`, `download_bytes`, `disk_write_bytes`, `allocations` and `allocated_bytes`. Token cost includes failed attempts divided by accepted assets in the same group. One missing counter makes this value unknown. Never enter a guessed zero. The separate `phases` command reads JoltCAD v1 request and viewer timing events. It keeps cold, warm, cached preview, cancelled and failed events apart. It does not infer a useful preview, a remote call or user approval from a server phase.

```sh
python3 -I benchmarks/comparison/evaluation.py clocks --input observations.json --out clock-report.json
python3 -I benchmarks/comparison/evaluation.py phases --input timings.jsonl --out phase-report.json
```

### Matched trials and regression checks

Use a quiet fixed host for a release gate. Register budgets and freeze each workload first. Run the same driver against each build in separate output directories. The optional resident harness needs an already built library with its matching dependencies and compiler. If needed, build that library alongside the binary using the repository's locked release toolchain.

```sh
cargo build --locked --release --lib --bin joltcad
python3 -I benchmarks/comparison/evaluation.py run --joltcad target/release/joltcad \
  --joltcad-lib target/release/libjoltcad.rlib --warm 20 --trials 20 \
  --blender /path/to/blender --fixtures switch --out target/eval-before
```

After changing builds, repeat with `--out target/eval-after` and the corresponding library. A saved library can use `--rust-deps target/release` to locate its matching dependency output. Optional `--joltcad-archive` and `--blender-archive` measure existing local downloads. No archive is fetched.

```sh
python3 -I benchmarks/comparison/evaluation.py gate --baseline target/eval-before/results.json \
  --input target/eval-after/results.json --out target/eval-gate.json
```

Run order alternates by pair and task. The [resident probe](benchmarks/comparison/resident.rs) and matching Blender worker discard two warmups, reopen the approved source, time a guarded session edit or native edit and save, then time GLB export. Reopen, commit and export are distinct. Each retained GLB must equal the cold-run result byte for byte after the edit and again after reopening. The resident block runs once per case and route in a separate process. Rust counts allocation and reallocation requests, including zero-filled memory, during commit. Its counting allocator adds overhead. Blender's allocation count remains unknown.

The Linux driver uses GNU time when available. Its small process parent avoids charging the Python driver's resident high-water mark to short-lived commands. RSS is measured per subprocess. Disk writes count kernel output blocks in units of 512 bytes and may include logs or metadata. Artifact bytes measure native files, GLBs and the lit still separately. Resource summaries exclude verification, diagnostic plates and resident blocks. Other platforms without this probe leave unsupported counters null. GPU memory and AI token cost are unknown for these offline CPU scripts. An executable size excludes external libraries. A Snap launcher size is not counted as Blender's size.

The report gives medians, nearest-rank p95 after **20 successful samples**, missing and failed counts, Wilson 95% intervals for pass rates and signed elapsed differences for complete pairs. Trial intervals describe repeated execution of that brief. A category counts each brief once and requires every requested trial to succeed. Failure details are retained even when another tool succeeds. Each task counts checked and unchecked revisions separately and lists the affected parts for failed protected-change comparisons. No overall speed ratio or visual lead is produced.

The gate requires matching host, harness, registered cases, budgets, repetitions and routes. It rejects failures and fewer than five cold trials. A requested resident block must support p95. Growth over 5% in executable size or 10% in the other measured counters trips the corresponding per-task gate. Losing a previously available measurement also fails. Missing metrics on both builds are listed separately. `--require-all` blocks them too. An unobserved resource remains unverified even if the measured subset passes. Record quality improvements and resource costs separately before deciding whether a tradeoff is acceptable.

#### Check measured client and GPU costs

The same `gate` command accepts two `joltcad.clocks.v1` client files. Use this path for measured prompt time, VRAM, downloads, tokens or other counters from an instrumented client. Put cold and warm trials in separate files. Pair the same attempt IDs across builds and keep each attempt's brief, category, route, tool and helper list the same. Include measured integer `manual_fixes` and `retries` on every attempt. A manual repair on a native or model-only claim fails the task.

Register the same top-level `controls` object in both files. The following is an example of settings only. It contains no observations.

```json
{
  "host": "lab-01",
  "model": "frozen-client-03",
  "workload": "product-briefs-04",
  "phase": "warm",
  "size": [400, 320],
  "time_limit_ms": 60000,
  "peak_ram_limit_bytes": 2147483648,
  "retry_limit": 0
}
```

Use short identifiers for the fixed host, exact model configuration and frozen workload. Set `phase` to `cold` or `warm`. Each successful measured clock must stay within `time_limit_ms`. Every observed RAM peak must fit the RAM limit. A cold group requires five matched successes and a warm group requires 20. The gate checks per-task medians and supported p95 times, median and maximum resource counters and tokens per accepted asset. It rejects partial coverage within a measured counter. `--require-all` also insists on complete clocks, tails and resource counters for both versions. A model-only route omits the finished-image clock. Client observations cannot establish GLB integrity, import success or visual quality.

```sh
python3 -I benchmarks/comparison/evaluation.py gate --baseline before-client.json \
  --input after-client.json --require-all --out client-gate.json
```

### Blind review

```sh
python3 -I benchmarks/comparison/evaluation.py blind --run target/eval-views --route shared \
  --reviewers 3 --out target/eval-ballots
python3 -I benchmarks/comparison/evaluation.py score --key target/eval-ballots/private/key.json \
  --out target/eval-pending.json
```

Keep the private key, seed, original files, paths and execution reports away from reviewers. Give each independent reviewer one distinct packet. Each HTML file works offline. It strips ancillary PNG metadata, shuffles brief order, randomizes the sides and assigns A and B independently for each pair. Two-reviewer blocks counterbalance both position and alias. A single frame counter drives the two animated views at 12 frames per second. Each ballot collects silhouette, finish, close detail, reference likeness, motion when applicable, explicit ties and optional comments. Reviewers can download a CSV or fill their corresponding blank form. The suite never recruits or contacts anyone. Renders can still have recognizable style differences.

Without CSVs, `score` reports zero responses and null scores. To score returned forms, pass one complete file per reviewer. Use `--independent` only after confirming independent reviewers, independent briefs and matched controls. Duplicate votes, mixed assignments, unknown IDs and partially filled forms are rejected.

```sh
python3 -I benchmarks/comparison/evaluation.py score --key target/eval-ballots/private/key.json \
  --ratings first.csv second.csv third.csv --independent --out target/eval-reviewed.json
```

An external study can use `blind --study study.json` in place of `--run`. Provide `schema` equal to `joltcad.visual.v1`, one `route`, `size` as [width, height] with each side at most 1024 pixels and 1–100 `briefs`. Each brief has an anonymous `id`, `category`, `split` (`heldout` or `development`), a neutral text `reference` and a boolean `motion`. Place matched 8-bit RGB or RGBA PNGs under `art/<id>/<tool>/` beside the JSON. Set a brief's `reference_png` to `true` to include a common, same-size `art/<id>/reference.png`. Remove identifying watermarks before registration. The tool folders are `joltcad` and `blender`. Include `clay.png`, `profile.png`, `lit.png`, `grazing.png` and, when moving, `motion-00.png` through `motion-11.png` for one second. The packet cap is 64 MiB of input pictures and 512 MiB across copies. Register one primary category in the study with `primary_category` before collection. A single-category study selects it automatically. In a multi-category study without that field, every result stays exploratory. Each key freezes the selected category, route and protocol hash. The scorer rejects protocol drift. Keep unrelated categories exploratory or adjust for multiple comparisons externally.

To compare two detail levels from the same tool, set `schema` to `joltcad.detail.v1`. Keep the other fields and use `art/<id>/master/` and `art/<id>/reduced/`. Omit variant labels from the reference. See the feather study in `benchmarks/design/README.md` in the full package for a working example. The resulting `reduced_score` gives a point when a reviewer prefers the reduced variant and half a point for a tie. This study is always descriptive. It cannot establish a preference between tools.

The primary visual endpoint is **reference likeness**. A JoltCAD preference scores 1, a tie 0.5 and a Blender preference 0. Average the ratings within each brief, then give briefs equal weight. The percentile 95% interval uses 10,000 seeded bootstrap resamples of whole briefs within a category and split. With one brief there is no interval. The primary rule requires all assignments, at least three independent reviewers and 30 independent external held-out briefs in that category. A lower bound above 0.5 favors JoltCAD. An upper bound below 0.5 favors Blender. Other cases are inconclusive. Other dimensions are descriptive. Public pilot fixtures cannot qualify. A visual preference alone supplies no engineering, resource or latency claim.

### CI

```sh
python3 -I tests/evaluation.py
python3 -I tests/evaluation.py --joltcad target/release/joltcad
python3 -I tests/evaluation.py --joltcad target/release/joltcad --blender /path/to/blender \
  --joltcad-lib target/release/libjoltcad.rlib
```

The tests use temporary directories. If the system temporary volume has a tight quota, point `TMPDIR` on Unix or `TEMP` on Windows at an existing writable folder with free space. The first command runs the offline tests. The second adds all 12 real native cases and deliberate GLB corruption checks. The last adds paired creation, editing, import, animation, review packet integrity and resident interoperability. The driver exits 0 for success, 1 for a failed measured check or gate, and 2 for invalid inputs or setup problems. Keep the raw reports as CI artifacts. Never use a public pilot from another host as a local performance baseline.
