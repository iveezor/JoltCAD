# JoltCAD 1.4.0 · AI modeling API

This document is self-contained. Give a new agent the first section for a quick start. Read the reference sections when an operation needs precision. Everything in this file targets the implemented Rust release. Production proposals live separately in PLAN.md.

## Start here

Use `joltcad capabilities` to inspect the installed build without opening a document. In a confirmed MCP session send `capabilities`, then `capabilities fillet` or `capabilities topology 0`. The versioned JSON reports limits, fallback behavior and group examples. `help design` lists the extended modeling signatures and `help COMMAND` retrieves one. Optional Python workers run from the CLI only.

**Pick the tool by the job.** `body` builds a finished animal or person, `tree rock terrain grass plant scatter` nature, `building` a house to walk into, `detail` and `gear` hardware and machine parts. `coat`, `shader` and `print` finish surfaces, `autorig` then `moves` animate, `budget S N` meets a triangle limit as the last step, and `ship` writes the files for an engine. [From idea to game asset](assets.md) shows how they fit together.

**Choose the art style first.** Begin a new build with `style realistic`, `semi`, `cartoon`, `lowpoly`, `voxel`, `pixel` or `psx`, taken from the user's words. The reply is the recipe and triangle budget for that look. Block the shapes, give every part a surface with `dress S oak|brick|steel|...`, run `stylecheck` and apply its fixes, then judge a finished picture with `"preview":"photo"`. See [Route a build by art style](styles.md) and [Finished pictures and films](photo.md).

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
| **Triangle limits** | `budget S N` brings a whole model to at most N triangles in one command, down to a few hundred. Parts that touch share one skin, small parts move into the picture below them, and spokes, chains and fur become see-through cards. Each attempt is scored against the original and the closest one is kept ([a whole model inside a limit](optimize.md#a-whole-model-inside-a-limit)). | The Decimate modifier works per object by ratio. Vanishing parts, baking lost detail and building cards are separate manual steps or scripts. |
| **Spatial ground truth** | Plain-text, git-diffable `.forge` command journal with exact meter coordinates (or physical `mm`/`cm`/`in` via `units`/`sized`) and stable names. Instant copy-on-write `undo`/`redo` (~3 ms p95 on 268k+ tri assets). Exact queries (`inspect`, `bounds`, `list`, `pointread`, `pickview`, `probeview`) eliminate spatial guessing: **6/6** correct edits (558 ms median) with coordinates vs **3/6** (1,721 ms) with preview images alone in the local vision-model trial. | Binary `.blend` state hides exact coordinates unless queried via custom Python; spatial hallucination from viewport images alone causes repeated positioning retries. |
| **Game & Roblox delivery** | Turnkey per-mesh 20,000-triangle sealed partitioning (`studio_check`/`studio`), single-joint rigid & playback GLB batching (`deliver` with `edit`, `playback`, `joint`, `gpu` instancing + `snorm16` quantization + `meshopt` compression + DDS mips), MikkTSpace tangents, multi-channel & cavity bakes (`multibake`, `cavity`, `layerbake`), native Roblox FX & offline `JoltCAD.lua` plugin, and target-profile bundles for Roblox, Unity, Unreal, Godot and WebGL (`interchange game`). | Requires manual mesh splitting, custom Python export scripts, third-party add-ons, and manual Roblox/engine prep; no built-in per-mesh 20k sealed splitter or Roblox EditableMesh/FX bridge. |
| **Full 3D + CAD pipeline** | Primitives, polycage topology & selective `fillet`, live CSG, 3D NURBS/Bezier curves/ornaments/arrays, SDF `fleshblend`/sculpt/retopo/groom organics, Class-A `bodypatch` panels & mechanisms, multi-UDIM UVs/paint/projection, layered optical PBR, IK/FK/secondary/wheel/corrective rigs, motion LODs, GPU compute, art style recipes with one-command surfaces, a GPU path tracer with studio and daylight setups (`photo`, `film`), a seeded CPU HDR reference path tracer, plus optional CLI workers for OpenCASCADE B-rep CAD (`precision`), parametric dependency graphs (`designflow`), lossless round-trips (`interchange`), and blind review (`evaluation`). | Broad general-purpose DCC (Geometry Nodes, arbitrary Cycles/EEVEE shader node graphs, compositor, Grease Pencil, VSE), but lacks native B-rep STEP CAD, fail-closed batch contracts, or built-in Roblox delivery. |

**Honest scope & Blender interoperability.** JoltCAD does not embed arbitrary Blender Cycles/EEVEE shader node graphs, Geometry Nodes, Grease Pencil, or video compositing. `photo` and `film` render finished pictures without Blender. When external lookdev, compositing, shaped smoke, hair or artist hand-finishing is needed, `export` outputs standards-compliant glTF 2.0 GLBs (with `KHR_materials_*` extensions, skins, clips, tangents and panels) and `joltcad interchange bridge` / `merge` / `validate` provides bidirectional `.blend` round-trips with explicit loss and conflict reports. See [GLB and Blender handoff](exchange.md) and [Portable interchange](interchange.md).

### Complete 33-group tool map

Read [Complete JoltCAD 1.4.0 tool reference](tools-reference.md) for **every single one of the 476 commands** (exact signatures, arguments, AI call patterns, and concrete advantages vs Blender), plus every CLI subcommand, MCP preview mode, optional Python worker, and Studio bridge.

| # | Capability group | Commands | Scope & representative tools | Deep-dive guide |
|---:|---|---:|---|---|
| 1 | `geometry` | 16 | Primitives, profiles, sweeps, lofts, smooth limbs and curved sheets, extruded Inter text & indexed meshes (`box`, `extrude`, `lathe`, `sweep`, `taper`, `loft`, `limb`, `sheet`, `leaf`, `text`, `mesh`) | [Geometry](geometry.md) |
| 2 | `optimization` | 4 | Subdivision, Catmull–Clark smoothing & budget decimation (`subdivide`, `catmull`, `decimate`, `character`) | [Optimization](optimize.md) |
| 3 | `animation` | 21 | Skeletons, rigid/smooth skinning, weight pins, clips, key reduction, drift/strain checks & clip matching (`joint`, `bind`, `skin`, `clip`, `track`, `reduce`, `drift`, `strain`, `match`, `joinclip`, `pack`) | [Rig & motion](rig.md) |
| 4 | `scene-fx` | 15 | Solid/Classic/Studio lighting, wall panels, flipbooks, holograms, particles, point lights, beams, waves, presets & FX focus (`lighting`, `panel`, `hologram`, `particles`, `light`, `beam`, `wave`, `fx`, `fxcheck`, `fxfocus`, `fxedit`) | [Effects](effects.md) |
| 5 | `document` | 81 | Transforms (`at`/`move`/`rotate`/`scale`/`origin`), materials & PBR maps, kits/mascots, links/sockets/patterns, regions, booleans, UVs/trim/paintmaps, queries, sessions & exporters (`mat`, `pbr`, `kit`, `mascot`, `link`, `socket`, `pattern`, `boolean`, `unwrap`, `require`, `trial`, `export`, `studio`, `trace`, `lod`) | [Contract](contract.md) · [Sessions](sessions.md) |
| 6 | `topology` | 43 | Persistent polygon cages, semantic `pick` predicates, face/edge/vertex tools, selective `fillet`, live `cutlive` booleans, weighted normals, `subsurf`, open `membrane` sheets & staged repair (`polycage`, `cage`, `pick`, `face_edit`, `edge_edit`, `vertex_edit`, `fillet`, `cutlive`, `slot`, `diagnose`, `repair`) | [Topology](topology.md) |
| 7 | `texturing` | 26 | Physical `tilemap`/`stripmap`, UV stretch/density gates, seam/island editors, UDIM packing, multi-channel projection `multibake`, signed `cavity`, 3D `stroke` painting, registered AI `texrepair` & `texkit` suites | [Texturing](texturing.md) |
| 8 | `kinematics` | 43 | Control/deform rigs, local `jointframe`, limits, mirroring/templates, 2-bone & spline IK, aim/copy/twist constraints, damped `secondary` physics, `retarget`, `geoskin`/weight brushes, dual-quat/corrective `skinbake`, procedural `wheel` roll, `strainsweep` & `loopcheck` | [Kinematics](kinematics.md) |
| 9 | `profiles` | 2 | Pre-export cost breakdowns (`export_cost`) and multi-profile GLB delivery (`deliver`: `edit`, `playback`, `joint`, `gpu` instancing/quantization/meshopt/DDS) | [Delivery profiles](profiles.md) |
| 10 | `paths` | 32 | 3D NURBS/Bezier/arc curves, sections, `skinloft`, `railform` sweeps, `inlaywire`, hierarchical `patharray`, `cagewarp` lattices/bends/shrinks, `bladegrind`, `runecut`, `quillwing`, `gemcut`, `gripwrap` & adaptive `pathlod`/`pathdetail` | [Paths & ornament](paths.md) |
| 11 | `organics` | 34 | Linked `landmark`/`bodyring`/`muscle` anatomy, SDF `fleshblend`, local `dynpatch`, `retopostrip`/`wrapskin`, `plating` scales, `groom` hair/fur/fins, `webspar`/`wingweb` membranes & `eyelid`/`organlink`/`skinbridge`/`organcontact` | [Organics](organics.md) |
| 12 | `sculpt` | 7 | Non-destructive tangent-space sculpt layers & brushes (`sculptlayer`, `sculptstroke`, `sculptset`, `sculptbase`, `sculptfreeze`, `sculptbake`, `sculptinfo`; requires `sculpt` feature) | [Organics](organics.md) |
| 13 | `assemblies` | 63 | Physical `units`/`allowance`/`sized`, `datum`/`hardpoint` frames, constrained `mechanism`/`gearlink`/`sweepjoint`/`partclear`, locked `photoguide` calibration, Class-A `bodypatch`/`panelfit`/`panelgap`/`flange`/`cutwindow`/`windowfit` & `bodymap`/`bodysheet`/`lightleak`/`cabinfit` | [Assemblies](assemblies.md) |
| 14 | `light-fx` | 10 | Host/socket/surface/bone `fxbind`, seeded branching `fxpulse`, separated core/spill/bloom `fxglow`, `fxlens`, `fxexposure` clipping audit & per-target `fxmap`/`fxreport` | [Attached FX](lighting.md) |
| 15 | `inspection` | 17 | Repeatable `lookdev` lighting booths, `lockview` cameras/crops/cuts/overrides, `viewdiff`, pixel/surface `pickview`/`markview`/`pinview`/`measureview`, diagnostic heat-map `probeview`, `timecheck` & multi-pass `examine` | [Inspection](inspection.md) |
| 16 | `finishes` | 3 | Independent `emission` (up to 10,000 strength + map) and full optical `finish` (anisotropy, brush, polish, clearcoat, transmission, IOR, volume attenuation, SSS, sheen, iridescence, flakes, triplanar) + `finish_info` | [Finishes](finishes.md) |
| 17 | `layers` | 5 | Reusable mask-blended material stacks (`layer`, `layercheck`, `layerbake` with edge/cavity/noise/direction/height/contact/paint masks), `heightnormal` relief & `microdisplace` | [Finishes](finishes.md) |
| 18 | `motion-lod` | 2 | Pose-, silhouette-, seam-, and deformation-preserving animated LOD evaluation & export (`lodcheck`, `motionlod`) | [Rendering & LOD](rendering.md) |
| 19 | `compute` | 1 | Multi-pass CPU vs hardware GPU compute benchmarking and channel-parity audit (`gpucheck`) | [Rendering & LOD](rendering.md) |
| 20 | `offline` | 1 | Progressive seeded CPU HDR path tracer with edge-aware denoising, `.pfm` linear output & bounded scattering (`reference`; requires `reference` feature) | [Rendering & LOD](rendering.md) |
| 21 | `style` | 2 | Art style routing with a recipe and budgets, plus a check that names the misses (`style`, `stylecheck`) | [Styles](styles.md) |
| 22 | `dress` | 1 | 28 complete surfaces with metric texture coordinates in one command (`dress`) | [Styles](styles.md) |
| 23 | `photo` | 3 | Path traced pictures, transparent icons and camera moves on the GPU with automatic framing and light (`photo`, `icon`, `film`) | [Pictures and films](photo.md) |
| 24 | `intake` | 4 | GLB, FBX and OBJ files from elsewhere, rebuilt as clean light meshes with baked detail, and cuts through existing shapes (`import`, `remesh`, `carve`, `shells`) | [Game assets](assets.md) |
| 25 | `autorig` | 4 | Automatic skeletons, skinning and foot-locked clips for people, four-legged animals and birds, hands that hold and reach (`autorig`, `moves`, `hold`, `reach`) | [Game assets](assets.md) |
| 26 | `coat` | 7 | Surfaces by formula, printed SVG artwork, painted looks with edge wear and dirt, carved patterns, shaded facets, textures from an image generator (`shader`, `print`, `coat`, `etch`, `facets`, `viewkit`, `viewpaint`) | [Game assets](assets.md) |
| 27 | `nature` | 14 | Trees, rocks, ground, planting and fallen leaves with triangle budgets, fur, feathers, hair and embroidered hems (`tree`, `rock`, `terrain`, `ground`, `plant`, `grass`, `litter`, `scatter`, `settle`, `drop`, `mist`, `fur`, `hair`, `hem`) | [Game assets](assets.md) |
| 28 | `critic` | 3 | Floating, flickering, buried or lopsided parts found and located (`mistakes`), clothes that the body pokes through (`tuck`), round things whose corners show (`refine`) | [Game assets](assets.md) |
| 29 | `ship` | 1 | Atlas, detail levels, convex collision and FBX or GLB for Unity, Unreal, Godot, Roblox and web (`ship`) | [Game assets](assets.md) |
| 30 | `details` | 1 | Finished hardware, building parts, props, gear and creature parts (`detail`) | [Details](details.md) |
| 31 | `script` | 7 | Loops, names, formulas, conditions, commands of your own and random numbers in a batch (`let`, `for`, `if`, `def`, `seed`), finished animals and people (`body`) and houses to walk into (`building`) | [Scripts](script.md) |
| 32 | `budget` | 2 | A whole model inside a triangle limit that is always met, from PS1 to high poly, with baked pictures and see-through cards (`budget`, `card`) | [Triangle limits](optimize.md#a-whole-model-inside-a-limit) |
| 33 | `gears` | 1 | Wheels with spokes and tread, roller chains, sprockets, cassettes and brake discs for any machine (`gear`) | [Game assets](assets.md#wheels-chains-and-sprockets) |

**Total: 33 groups · 477 signatures · 476 unique commands** (plus 4 offline CLI Python workers: [designflow](designflow.md), [precision](precision.md), [interchange](interchange.md), [evaluation](evaluation.md); the [Studio MCP agent](agent-import.md); and the offline [Studio plugin](plugin.md)).

### First result in one call

For an early proportion check, send `{"code":"start box seat 1 .6 .1;bevel seat .02","preview":"quick"}`. The 320 × 256 draft uses interactive shading at [32,22] with fewer shadow samples. Use the full preview for final appearance. The session remembers one committed preview up to 1 MiB. Changing the scene or preview parameters forces a new render. Trials and reference comparisons always render separately. Repeated checks reuse topology validation while still applying the requested triangle budget.

A fresh build can use `{"code":"start kit arch portal palette=dusk;fx glow gate 0 0 0;lighting studio 18","preview":[18,12,0,1.5]}`. The server checks under the write lock that the document is blank, or that you confirmed it earlier, and appends `require`. This works with any ordinary edit batch. It cannot replace a document or run standalone operations. If the user confirms an existing project, drop `start` and include `require` in your normal revision-checked edit.

The hall recipe is described under Modular game environments. For the other three kits use `kit ID tower|portal|bridge [at=x,y,z] [yaw=degrees] [scale=1] [palette=dawn|jade|dusk] [accent=RRGGBB]`. Options use literal `key=value` tokens in any order. Tower takes `tiers=2` (1–4). Its foot has radius 2.5 m with a floor at 0.6 m and tiers 2.4 m tall. Portal takes `radius=1.5` (1–5 m) and faces −Y. Its opening spans twice the radius with an apex 2 m plus radius above the base. Bridge takes `spans=2` (1–6). Its deck runs along X at height zero with length 5 m per span and width 2.6 m. Piers descend 2.4 m. Scale 0.05–100, rotate around Z and translate, in that order. Default origin and yaw are zero. The default palette is dawn. Use a new ID of up to 32 characters. The kit adds named `ID.*` parts, links and five materials. An occupied part or material prefix aborts the batch. Edit generated parts with ordinary commands and inspect actual IDs with `list ID.`.

### Review a design

Initialization and the tool description contain a short art checklist. Ask for `help craft` or one area with `help model`, `help acting`, `help clarity`, `help map`, `help mascot`, `help texture`, `help trim` or `help pbr`. MCP edits and trials can append tips for a mesh above 20,000 triangles, a looping track whose explicit end pose differs from its start, or effects hidden in Solid. The loop test compares absolute quaternion dot below 0.99999 or translation over 1 mm, allowing root travel. Tips leave the scene untouched. Revision and accept tokens stay on the first line.

Use `{"code":"stats","preview":"model"}` for one 640 × 512 PNG. The upper row shows orthographic front and right silhouettes without shadows or effects. The lower row pairs a solid three-quarter view with the saved lighting mode from the same direction. Studio perspective and effects may change the framing. The pose follows `pose`, or samples `play` at zero. A model sheet requires geometry. A failed preview rolls back the edit.

Block in large shapes first. Check whether gaps, limbs and the outline still read at thumbnail size. Inspect extreme poses before committing texture detail. Keep enough geometry around joints. Separate a silhouette problem from a surface problem by comparing the two rows. This follows the stages in [Blender Studio's Rain project](https://studio.blender.org/training/stylized-character-workflow/5d528ea95621b81baba49741/).

### Core verbs at a glance

Ask `capabilities` for the current build's groups, target fallbacks and workload limits. Use `capabilities GROUP` for the extended signatures or `help COMMAND` for one operation. See [sessions and retries](sessions.md) for request IDs, deadlines, cancellation, timing and paged changes.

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

Launch `joltcad mcp PATH.forge` once as a local subprocess. Direct stdout is reserved for one UTF-8 JSON-RPC 2.0 object per line. Negotiate MCP 2025-11-25 via `initialize`, send `notifications/initialized`, then `tools/list` and `tools/call`. Compatible basic requests also accept versions 2024-11-05, 2025-03-26 and 2025-06-18. Supports `ping`. There is one tool and no HTTP port, remote service, prompts, resources or access to other programs. [Scripts](script.md) in a batch only unfold into commands. Requests execute serially. No cancellation of an active mesh computation. EOF stops the process.

```json
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"joltcad","arguments":{"code":"stats;list"}}}
```

**Task lifetime.** The first ordinary tool call opens a task for this connection and file. Pauses, failed edits and retries keep it open. End it with `done` or `cancel`, alone or as the last command of a batch. These MCP controls are idempotent and cannot be combined with `replace`. They return `rev=HEX task=done` or `rev=HEX task=cancel` using the last session revision, without reading the file, editing it or changing undo history. Neither interrupts a running computation. Disconnecting ends only that client's task. Discovery, ping, workspace and project selection do not begin a task. Before the first document load the revision field on a finish reply is `none`.

| Argument | Type and effect |
|---|---|
| `code` | Required string, ≤65,536 UTF-8 bytes. Empty input returns stats. One batch, or [several steps](sessions.md) of edits and file outputs that may end in `done`. |
| `rev` | Optional string of 16 lowercase hex digits from the last response. Equality precondition checked against current document text before execution, including reads. Required for clear, undo and replace. |
| `replace` | Boolean, default false. With true, compile the batch from an empty scene, discard old history on success and commit only new edits. Requires at least one edit. Back up the old source first. |
| `op_id` | Optional retry ID for this operation. Use `receipt ID` to recover a result. |
| `deadline_ms` | Optional integer wall time from receipt, from 1 to 3,600,000 milliseconds. |
| `metrics` | Optional boolean. Returns stage durations in `structuredContent.timings`. |
| `client_ms` | Optional object containing measured generation, transport, queue, return or user-to-send durations. See [timing fields](sessions.md). |
| `preview` | Optional `"draft:CAMERA:SECONDS"` for [low-cost shading](rendering.md), `"inspect:LOCK:PASS"` for a [locked inspection](inspection.md), `"quick"` for a 320 × 256 orbit at [32,22], `"review:CAMERA"` or `"review:CAMERA:reference.png"` for a comparison strip (see Saved views), `"model"` for a model review, `"material"` for day, dusk and data maps, `"view"` for the saved viewpoint, `{"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}` for a fixed camera, or [azimuth, elevation] in degrees or [azimuth, elevation, seconds] with a finite, nonnegative time. Use [azimuth, elevation, start, end] for four equally spaced samples on a 2 × 2 sheet, left to right, top to bottom, including endpoints. Require 0 ≤ start < end. Otherwise time defaults to zero. Adds one opaque PNG, 640 × 512 except for quick, draft, inspection and comparison strips, after staging and before publication. Default is text only. Invalid angles or time cancel the batch. |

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

On MCP, an editable draft returns `accept TOKEN`. Send that exact command to revalidate the saved instructions and commit them in one undo step. No need to regenerate the batch. Only one draft is retained per connection. Another trial, a successful edit, an observed source change, switching projects, `done`, `cancel` or disconnect clears it. Queries alone have no draft. Tokens cannot authorize work on an unconfirmed project. `resume TOKEN` is different: it corrects a batch that [failed](sessions.md). Accept checks staged artwork against the draft. Keep existing image files immutable as described above. On the CLI, repeat the batch without `trial` using the returned `rev`. If the document changed, read the new revision and inspect the affected objects before trying again. A failed guard discards the batch. Queries and guards run at submission time and are omitted from the saved program.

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
