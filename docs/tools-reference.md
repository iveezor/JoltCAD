# Complete JoltCAD 1.4.0 tool reference

This chapter documents **every single tool** in JoltCAD: all **476 scene and session commands** (477 signatures across **33 capability groups**), all **CLI subcommands**, all **MCP arguments and preview modes**, all **4 optional offline Python CLI workers**, and the **Roblox Studio bridges**. Every group includes its exact signatures, typical AI batch pattern, and the concrete advantages over driving Blender with `bpy` Python scripts.

## Conventions, limits and build features

- **Coordinate system & units.** Right-handed **Z up**, front toward **−Y**, **meters** for lengths (or physical `mm`/`cm`/`in` in unit-aware `assemblies` commands), **XYZ degrees** for rotations (`T · Rz · Ry · Rx · S · p`), full dimensions except where a parameter says `radius`.
- **Syntax.** Lowercase verbs, whitespace-separated tokens, `;` or newline between statements, `//` line comments. `[arg=default]` marks an optional argument. `a|b` selects one literal option. `S` selects an exact object ID, trailing-star prefix (`leg*`), or `*`. Creation commands and `copy`/`link` accept optional trailing suffixes `@x,y,z ^rx,ry,rz :material`.
- **Atomicity.** Every batch runs on staged copy-on-write tables. Any syntax error, geometric failure, budget overflow, or failed `require`/strict check rolls back the entire batch and leaves the `.forge` file untouched.
- **Engine limits** (queryable live via `capabilities`): `4 MiB` `.forge` source (`65,536` commands), `64 KiB` single MCP `code` payload, `32,768` objects, `2,000,000` displayed triangles, `512` materials, `256 MiB` decoded textures (`JOLTCAD_TEXTURE_MIB`), `48 MiB` undo checkpoint budget (`JOLTCAD_HISTORY_MIB`), `32 KiB` query reply text, `20,000` default Studio triangles per mesh, `1,048,576` draft preview pixels.
- **Compile-time features** (`compiled` in `capabilities` JSON): `gpu` (Vulkan/DX12/Metal hardware visibility, shadow, draft & compute passes; falls back to CPU), `reference` (progressive HDR CPU path tracer `reference`; falls back to `trace`), `sculpt` (non-destructive tangent-space `sculpt*` layers; falls back to cage edits/`dynpatch`), `embedded-art` (embedded Mossbell textures; distribution builds load them from the adjacent `assets/mossbell` folder).

### Master capability group index

| # | Group ID | Signatures | Verbs | Feature gate | Deep-dive guide | Smoke test |
|---:|---|---:|---:|---|---|---|
| 1 | `geometry` | 16 | 16 | Core | [Geometry](geometry.md) | `box sample 2 1 .2 .025;require` |
| 2 | `optimization` | 4 | 4 | Core | [Optimization](optimize.md) | `box sample 1 1 1;catmull sample 1;require` |
| 3 | `animation` | 21 | 21 | Core | [Rig & motion](rig.md) | `joint base - 0 0 0;clip nod 1;track nod base 0,0,0,0 1,5,0,0;keys nod base` |
| 4 | `scene-fx` | 16 | 15 | Core | [Effects](effects.md) | `lighting studio 14;fx aura gate 0 0 0;effects` |
| 5 | `document` | 78 | 81 | Core | [Contract](contract.md) · [Sessions](sessions.md) | `box sample 1 1 1;move sample .1 0 0;check` / `undo` / `redo` / `changes` |
| 6 | `topology` | 43 | 43 | Core | [Topology](topology.md) | `box plate 2 1 .2;cage plate;pick plate rim edge z:max;picked plate rim` |
| 7 | `texturing` | 26 | 26 | Core | [Texturing](texturing.md) | `box plate 2 1 .2;unwrap plate 128;uvcheck plate size=128` |
| 8 | `kinematics` | 43 | 43 | Core | [Kinematics](kinematics.md) | `joint base - 0 0 0;jointaxes base` |
| 9 | `profiles` | 2 | 2 | Core | [Delivery profiles](profiles.md) | `box panel 2 1 .1;export_cost playback` |
| 10 | `paths` | 32 | 32 | Core | [Paths & ornament](paths.md) | `curve3d guide line 0,0,0 1,0,0;curveinfo guide` |
| 11 | `organics` | 34 | 34 | Core | [Organics](organics.md) | `landmark hip - 0,0,1;anatomycheck hip` |
| 12 | `sculpt` | 7 | 7 | `sculpt` | [Organics](organics.md) | `sphere head 1 16 8;sculptlayer brow head;sculptinfo brow` |
| 13 | `assemblies` | 63 | 63 | Core | [Assemblies](assemblies.md) | `units mm;allowance gap 2mm .1mm;unitvalue $gap m` |
| 14 | `light-fx` | 10 | 10 | Core | [Attached FX](lighting.md) | `fxlens 1 on;fxreport glb` |
| 15 | `inspection` | 17 | 17 | Core | [Inspection](inspection.md) | `lookdev paint strip;viewlooks paint` |
| 16 | `finishes` | 3 | 3 | Core | [Finishes](finishes.md) | `mat steel 808890 .9 .22;finish steel coat=.4;finish_info steel` |
| 17 | `layers` | 5 | 5 | Core | [Finishes](finishes.md) | `mat a 556677;mat b DDBBAA;box p 2 1 .1 :a;unwrap p 128;layer worn a b edge=1;layercheck worn p 128` |
| 18 | `motion-lod` | 2 | 2 | Core | [Rendering & LOD](rendering.md) | `sphere body .2 16 8;lodcheck body 150 rest error_mm=80` |
| 19 | `compute` | 1 | 1 | `gpu` (CPU fallback) | [Rendering & LOD](rendering.md) | `box p 1 1 1;camera c 0 -3 1 0 0 0 45 36 64 48;gpucheck c backend=cpu runs=1` |
| 20 | `offline` | 1 | 1 | `reference` | [Rendering & LOD](rendering.md) | `sphere ball .5 12 8;camera c 0 -3 1 0 0 0 45 36 48 36` / `reference c proof 1 17` |
| 21 | `style` | 2 | 2 | Core | [Styles](styles.md) | `style realistic;box crate .6 .4 .4 .01 3;dress crate planks size=64;stylecheck` |
| 22 | `dress` | 2 | 1 | Core | [Styles](styles.md) | `box crate .6 .4 .4 .01 3;dress crate planks size=64;dress recipes` |
| 23 | `photo` | 3 | 3 | `gpu` or `reference` | [Pictures and films](photo.md) | `box p 1 1 1;camera c 0 -3 1 0 0 0 45 36 64 48` / `photo c proof.png samples=2 size=64x48` |
| 24 | `intake` | 4 | 4 | Core | [Game assets](assets.md) | `box body .4 .3 .3;box head .25 .25 .25 @0,-.2,.2;remesh * 800 name=pet texture=128;shells pet` |
| 25 | `autorig` | 4 | 4 | Core | [Game assets](assets.md) | `box body .3 .7 .3 @0,0,.6; … ;autorig * quadruped` |
| 26 | `coat` | 9 | 7 | Core | [Game assets](assets.md) | `box a .4 .4 .4;coat a worn-paint res=128;etch a rivets ring=z:.1 width=.03 res=128;coat looks` |
| 27 | `nature` | 14 | 14 | Core | [Game assets](assets.md) | `terrain land hills size=8 detail=24 res=128;tree oak oak height=2 tris=300;drop oak on=land` |
| 28 | `critic` | 3 | 3 | Core | [Game assets](assets.md) | `box a 1 1 1 @0,0,.5;box b .4 .4 .4 @0,0,1.25;mistakes` |
| 29 | `ship` | 1 | 1 | Core | [Game assets](assets.md) | `box crate 1 1 1;box lid 1 1 .1 @0,0,.6` / `ship Crate engine=unity` |
| 30 | `details` | 1 | 1 | Core | [Surface hardware and controls](details.md) | `box wall .4 .1 .4;detail k knob at=0,-.05,0;require` |
| 31 | `script` | 7 | 7 | Core | [Scripts](script.md) | `let n=3;for i in 0..n { box p.{i} .3 .1 {1+rnd(.05)} @{i*.32},0,.5 }` |
| 32 | `budget` | 2 | 2 | Core | [Triangle limits](optimize.md#a-whole-model-inside-a-limit) | `sphere a .3 32 16;box b .1 .1 .1 @.3,0,0;budget * 200;sphere c .1 8 6 @1,0,0;card c` |
| 33 | `gears` | 1 | 1 | Core | [Game assets](assets.md#wheels-chains-and-sprockets) | `gear w wheel r=.3 spokes=24;gear c chain wheels=0,.3,32/.4,.35,16` |

---

## Group 1 · `geometry` (16 commands)

Creates closed, outward-wound, UV-mapped solids directly from parametric specifications. Deep-dive: [Geometry reference](geometry.md).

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

## Group 2 · `optimization` (4 commands)

Refines silhouette smoothness or reduces triangle counts cleanly to target game budgets. Deep-dive: [Surface refinement and triangle budgets](optimize.md).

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

## Group 3 · `animation` (21 commands)

Core skeletal rigging, binding, keyframe/track authoring, key reduction, bending checks, and clip transition blending. Deep-dive: [Skeletons, skinning and animation packs](rig.md).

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

## Group 4 · `scene-fx` (15 commands / 16 signatures)

Scene lighting presets, wall signs/flipbooks, floating holograms, particles, point lights, beams, waves, layered FX kits, and visual-focus measurement. Deep-dive: [Lighting, signs and effects](effects.md).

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

## Group 5 · `document` (81 commands / 78 signatures)

Core transforms, materials/PBR maps, procedural kits/mascots, linked instances, sockets, planar loops/regions, CSG booleans, UV/trim/paintmap tools, queries, quality gates, session controls, and exporters. Deep-dive: [Contract](contract.md), [Sessions](sessions.md), [Atlas](atlas.md), [Mapcraft](mapcraft.md), [Mascot](mascot.md), [Paintcraft](paintcraft.md), [PBR](pbr.md), [Studio](studio.md), [View](view.md), [Exchange](exchange.md).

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

## Group 6 · `topology` (43 commands)

Persistent polygon/n-gon cages with holes, semantic predicate selections, local face/edge/vertex tools, universal selective fillets, live non-destructive booleans, per-face material slots, weighted normals, live Catmull–Clark subdivision, open thickenable sheets, and quarantined staged mesh repair. Deep-dive: [Editable topology and live modifiers](topology.md).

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

## Group 7 · `texturing` (26 commands)

Physical-scale UV mapping, distortion/density gates, explicit seam/island manipulation, multi-page UDIM packing, multi-channel high-to-low projection baking, signed native cavity baking, 3D/UV layered stroke painting, landmark-registered AI texture repair, and distance mip filtering. Deep-dive: [Physical texture authoring and review](texturing.md).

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

## Group 8 · `kinematics` (43 commands)

Production rigging, local joint axes, control vs deform export separation, mirroring/templates, 2-bone & spline IK, aim/copy/twist constraints, damped secondary physics with collisions, anatomical retargeting, geodesic/brush/mirrored weight painting, dual-quaternion & corrective twist skinning with portable helper baking, procedural rolling wheels, full-clip strain sweeps, and velocity-continuous loop audits. Deep-dive: [Motion authoring and checks](kinematics.md).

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

## Group 9 · `profiles` (2 commands)

Pre-export submission/byte cost analysis and multi-profile optimized GLB delivery (`edit`, `playback`, `joint`, `gpu`). Deep-dive: [Compact GLB delivery and cost estimates](profiles.md).

**Why JoltCAD beats Blender here:** Blender's glTF exporter forces manual object joining (destroying part hierarchy) or ships hundreds of unbatched draw calls. JoltCAD's `deliver` compiles **non-destructive delivery profiles** directly from the authored scene—batching 1,480 vehicle parts into 72 joint-aware meshes or 1,750 dragon parts into 26 skinned meshes—with optional `EXT_mesh_gpu_instancing`, `KHR_mesh_quantization` (`snorm16`), `EXT_meshopt_compression`, DDS DX10 mip chains, lossless `Fallback.glb`, and exact triangle-to-source-part `ranges.json`.

```text
export_cost joint Drive by=prefix;deliver RoadTest joint Drive cache=on
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `deliver` | `deliver folder edit\|playback\|joint\|gpu [clip\|@pack] [panels=SECONDS\|off] [cell=meters] [keep=S,...] [limit=triangles] [weld=on\|off] [cache=on\|off] [quant=none\|snorm16] [compression=none\|meshopt] [textures=png\|dds]` | Standalone delivery exporter writing profiled `Model.glb`, `ranges.json`, `manifest.json` (plus `Fallback.glb` & DDS mips for `gpu`) into `folder`. |
| `export_cost` | `export_cost [edit\|playback\|joint\|gpu] [clip\|@pack] [deliver options] [by=prefix\|object] [filter=S] [offset=0]` | In-memory preflight comparing encoded GLB/bundle bytes, vertex compaction, cache misses and estimated draw submissions across profiles. |

---

## Group 10 · `paths` (32 commands)

Live 3D NURBS/Bézier/B-spline/arc curves, multi-hole 3D sections, landmark-aligned skin lofts, multi-branch swept profiles, surface-conforming inlays, hierarchical pattern arrays, cage warps, precision ornament/weapon generators (`bladegrind`, `runecut`, `quillwing`, `gemcut`, `gripwrap`), and screen-size-calibrated adaptive LODs. Deep-dive: [Editable paths, surfaces and ornament](paths.md).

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

## Group 11 · `organics` (34 commands)

Parametric anatomical landmarks and muscles, signed-distance implicit blending (`fleshblend`), localized adaptive subdivision (`dynpatch`), guide-based retopology & wrapping, persistent surface-rooted scales/plates, distance-tiered hair/fur/fin grooming, finger-spar wing membranes, and linked eye/lid/jaw/sleeve assemblies with motion contact gates. Deep-dive: [Organic surfaces and assemblies](organics.md).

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

## Group 12 · `sculpt` (7 commands · feature `sculpt`)

Non-destructive multi-resolution tangent-space sculpt layers with 8 brush types, mask protection, plane mirroring, and posed-space sculpting. Deep-dive: [Organic surfaces and assemblies](organics.md).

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

## Group 13 · `assemblies` (63 commands)

Physical engineering units and tolerances, oriented work planes and snap/pivot queries, constrained mechanical linkages with swept collision detection, sealed photo-reference camera calibration, Class-A Bézier/Coons body surface panels with G0/G1/G2 continuity, uniform panel gaps, flanges/gaskets/windows/cabin ergonomics, and zebra/curvature/light-leak surface inspection. Deep-dive: [Physical assemblies and body surfaces](assemblies.md).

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

## Group 14 · `light-fx` (10 commands)

Host/socket/surface/bone FX attachment, deterministic branching energy pulses, physically separated core/spill/bloom glow controls, HDR clipping diagnostics, and explicit per-target effect delivery mapping (`glb`, `studio`, `frames`, `trace`, `static`). Deep-dive: [Attached effects, glow and delivery](lighting.md).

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

## Group 15 · `inspection` (17 commands)

Repeatable lookdev lighting booths with color charts, locked review views (crops, section planes, material overrides, turntable/shutter timing), revision diffing, pixel-to-triangle picking, persistent surface pins & measurements, 10 diagnostic heat-map probes, animation timestamp synchronization checks, and multi-pass contact-sheet inspection. Deep-dive: [Locked inspection views and visual feedback](inspection.md).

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

## Group 16 · `finishes` (3 commands)

Independent material identity, HDR surface emission, and physically based optical surface controls with native Khronos glTF 2.0 extensions. Deep-dive: [Finish a surface and preserve its identity](finishes.md).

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

## Group 17 · `layers` (5 commands)

Reusable procedural material-blending recipes (wear, rust, dust, contact grime, edge chipping), grayscale height-to-normal conversion, and guarded geometry microdisplacement. Deep-dive: [Finish a surface and preserve its identity](finishes.md).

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

## Group 18 · `motion-lod` (2 commands)

Pose-, silhouette-, seam-, and deformation-preserving multi-level LOD generation for rigged and static assets. Deep-dive: [Choose a preview, a reference render or a lower detail model](rendering.md).

**Why JoltCAD beats Blender here:** Blender's Decimate modifier ignores skeletal animation, destroying joint silhouettes, UV seams, and corrective deformation masks when a character moves. JoltCAD's `lodcheck` and `motionlod` evaluate every candidate edge collapse **across actual sampled clip poses and saved cameras**, enforcing hard millimeter surface error, pixel silhouette error, and pop-mm thresholds while protecting seams, emitting materials and effect anchors.

```text
lodcheck wing 8000 hover samples=17 cameras=front,side error_mm=2 pixels=1 pop_mm=2;motionlod wing WingLODs 12000,8000 hover samples=17 cameras=front,side error_mm=2 pixels=1 pop_mm=2
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `motionlod` | `motionlod S NEW_FOLDER targetsCSV clip\|rest [samples=9 cameras=A,B error_mm=2 pixels=1 pop_mm=2 sharp=35 keep=A,B*]` | Standalone generator writing up to 6 strictly decreasing LOD GLBs (`Level0.glb`..) + `levels.json` while gating posed surface, silhouette and pop error. |
| `lodcheck` | `lodcheck S target clip\|rest [motionlod options]` | Batchable preflight validating one target triangle count against all pose, camera and deformation thresholds before export. |

---

## Group 19 · `compute` (1 command · `gpu` with CPU fallback)

Multi-pass hardware GPU vs CPU parity verification and per-pass timing diagnostics. Deep-dive: [Choose a preview, a reference render or a lower detail model](rendering.md).

**Why JoltCAD beats Blender here:** Rather than silently producing driver-dependent viewport artifacts or crashing headless servers without OpenGL/CUDA, JoltCAD runs deterministic CPU fallback everywhere and verifies hardware Vulkan/DX12/Metal compute kernels against CPU within `0.001` per channel (including upload/readback cost) via one query.

```text
gpucheck hero hover .25 backend=auto runs=5
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `gpucheck` | `gpucheck camera [clip time] [backend=auto\|cpu\|gpu] [runs=5]` | Benchmarks 8 compute/render passes (skinning, culling, material, lighting, AO, transparency, post, fused frame) and checks GPU-vs-CPU parity (`backend=gpu` requires hardware). |

---

## Group 20 · `offline` (1 command · feature `reference`)

Progressive seeded CPU HDR path tracer with finite area/emissive light sampling, nested volume refraction/absorption, bounded translucent scattering, edge-aware A-buffer denoising, and linear `.pfm` output. Deep-dive: [Choose a preview, a reference render or a lower detail model](rendering.md).

**Why JoltCAD beats Blender here:** Produces deterministic, headless, reproducible linear-light HDR reference plates (`linear.pfm`, `raw.png`, `beauty.png`, progressive pass PNGs, `manifest.json`) directly from a locked inspection crop or saved camera with zero Blender Cycles setup, zero GPU driver variance, and strict work-budget caps.

```text
reference @hero SteelProof 128 1701 every=32 bounces=6 denoise=on scatter=walk
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `reference` | `reference camera\|@lock NEW_FOLDER samples seed [bounces=6 every=N denoise=off radius=.1 scatter=single\|walk time=0 frame=0]` | Standalone progressive CPU HDR path tracer writing `linear.pfm`, `raw.png`, `beauty.png`, optional interval passes and `manifest.json` atomically into `NEW_FOLDER`. |

---

## Group 21 · `style` (2 commands)

Art style routing. The first command of a new build. Deep-dive: [Route a build by art style](styles.md).

**Why JoltCAD beats Blender here:** Blender leaves an agent to remember what a PlayStation prop or a realistic close-up needs. JoltCAD answers one word with the working order and budgets, applies the matching surface treatment and picture settings, and measures what still breaks the look.

```text
style psx;box wall 4 .2 2.6 @0,0,1.3;dress wall brick;stylecheck
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `style` | `style realistic\|semi\|cartoon\|lowpoly\|voxel\|pixel\|psx \| off` | Sets the document's look and returns its recipe. Accepts everyday words such as `photoreal`, `anime`, `minecraft` or `ps1`. Alone it repeats the recipe. |
| `stylecheck` | `stylecheck [S]` | Read-only JSON with `match` from 0 to 100 and up to a handful of `fix` lines, largest visible area first, each naming parts and a command. |

---

## Group 22 · `dress` (1 command / 2 signatures)

Complete procedural surfaces with matching color, roughness, metalness, relief and texture coordinates. Deep-dive: [Finished surfaces in one command](styles.md).

**Why JoltCAD beats Blender here:** One line replaces a node graph, UV projection, scale matching and a bake. The result is ordinary texture maps, so it survives GLB and Roblox export.

```text
dress table oak;dress wall* brick wear=.6;dress hull paint tint=2F6B8A
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `dress` | `dress S recipe [tint=RRGGBB] [scale=1] [wear=.35] [relief=1] [seed=1] [size=1024] [texels=per_metre] [grain=auto\|u\|v] [name=material] \| glass\|water\|velvet\|wax\|chrome.. [tint=RRGGBB] [rough=] [name=] \| feather\|foliage [tint= tip=RRGGBB]` | Dresses the selected parts in the current style. Run it after the shape is final. The second form makes surfaces of light alone, without pictures: glass frosted liquid water ice gem lens velvet satin wax porcelain lacquer car-paint chrome silver gold brass foil. `feather` and `foliage` lay a quill with barbs or a leaf with veins along each part, all on one picture. |
| `dress` | `dress recipes` | Lists the 28 recipes and the 18 looks of light alone. |

---

## Group 23 · `photo` (3 commands · feature `gpu` or `reference`)

Finished path traced pictures, transparent icons and camera moves. Deep-dive: [Finished pictures and films](photo.md).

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

## Group 24 · `intake` (4 commands)

Models from other programs, scans and image-to-3D generators. Deep-dive: [Models from elsewhere](assets.md#models-from-elsewhere).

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

## Group 25 · `autorig` (4 commands)

Skeletons and clips for people, four-legged animals and birds. Deep-dive: [Skeleton and animation](assets.md#skeleton-and-animation).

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

## Group 26 · `coat` (7 commands / 9 signatures)

Painted looks and carved patterns that know the form, and textures from an image generator. Deep-dive: [Finished surfaces](assets.md#finished-surfaces).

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

## Group 27 · `nature` (14 commands)

Trees, rocks, ground and planting with triangle budgets. Deep-dive: [Nature](assets.md#nature).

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

## Group 28 · `critic` (3 commands)

A second pair of eyes. Deep-dive: [Review](assets.md#review).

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

## Group 29 · `ship` (1 command)

Files that an engine takes in as they are. Deep-dive: [Ship to an engine](assets.md#ship-to-an-engine).

**Why JoltCAD beats Blender here:** Atlas, joining, detail levels, convex collision, engine names, channel packing and FBX axes are one command. In Blender each is a script or an add-on of its own.

```text
ship Crate engine=unity
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `ship` | `ship NEW_FOLDER [S\|*] [engine=any\|unity\|unreal\|godot\|roblox\|web] [name=asset] [format=glb\|fbx\|both] [atlas=1024\|keep] [lods=3\|1,.5,.2] [collision=auto\|hull\|box\|mesh\|none] [hulls=12] [merge=on\|off] [limit=triangles per mesh] [pivot=keep\|base] [clip=NAME\|@pack] [map=auto\|on\|off] [spawn=x,y]` | Standalone. Keeps the scene unchanged and writes meshes, pictures and import notes. A map with `engine=roblox` stores each house, tree and rock once, with a `.rbxmx` that places every copy with collision, spawn, edge walls, water, lamps and doors. |

---

## Group 30 · `details` (1 command)

`detail ID KIND at=x,y,z[/..] [w=m] [face=SIDE] [turn=deg] [on=S] [free=1] [lod=low] [OPTIONS] [:main,metal,dark,accent]` mounts hardware, glazing, moss, carvings and stocked furniture. Use `clutter theme=garage way=shelf` between two points or `strap on=S` through points in travel order. Copies share one object per finish. Use `detail kinds` for sizes and options. See [Surface hardware and controls](details.md) for corner sets, rows, printed controls, machinery, free runs and wheel centers.

---

## Group 31 · `script` (7 commands)

Loops, names, formulas, conditions, macros and random numbers. Deep-dive: [Scripts](script.md).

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
| `body` | `body ID ant\|bear\|beetle\|cow\|crocodile\|crow\|deer\|dog\|dolphin\|dragon\|eagle\|elephant\|fish\|fox\|frog\|giraffe\|goat\|griffin\|horse\|housecat\|human\|leopard\|lion\|lizard\|mantis\|monkey\|octopus\|owl\|panther\|parrot\|penguin\|pig\|rabbit\|raptor\|rat\|ray\|rhino\|shark\|sheep\|snake\|spider\|tiger\|tortoise\|whale\|wolf\|zebra (or husky pony bull trex gecko wyvern hawk ..) [h=m] [skin=..] [at=x,y,z] [build= ..] (finished: one skin ID, parts ID.*, front -Y, feet on z=0. human takes heads=7.5 (5 is stylized) sex=m\|f age= hands=grip wear=trench\|suit\|robe\|armor\|casual\|dress\|tunic\|overalls\|uniform\|tactical\|apron\|space main=RRGGBB second= trim= hair=short:RRGGBB beard= hat=. help body lists all. Then autorig ID,ID.*, moves. Insects, reptiles, birds, sea and small animals bring joints and clips: Walk or Swim, Idle, Attack or Fly)` | A tiger, wolf, horse, cow, elephant, stag, bear, dragon, crocodile, shark, frog or person as one closed skin, an eagle, owl or griffin in rows of feathers, or an insect or spider of shell plates, with eyes, lids, nose, claws and a painted coat, ready for `autorig`. [Options of each](assets.md#animals-and-people). |
| `seed` | `seed N (other dice: rnd() is 0..1, rnd(a) -a..a, rnd(a,b) a..b, randint(a,b), pick(a,b,c), shuffle(L). Same seed, same result)` | Sets the dice. |

---

## Group 32 · `budget` (2 commands)

A model inside a limit of triangles. Deep-dive: [Triangle limits](optimize.md#a-whole-model-inside-a-limit).

**Why JoltCAD beats Blender here:** One command takes a finished model of any number of parts to the number asked for, with new texture coordinates, baked pictures and see-through cards. In Blender this is a decimate modifier for each part, a hand-made low model, an unwrap, cages and a bake.

```text
budget * 5000;require 5000
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `budget` | `budget S triangles [texture=1024\|off] [sheet=needed\|all] [cards=on\|off] [focus=PART*:3]` | At most this many triangles for the selection, always. Call it once, last. Names, joints and clips stay. The reply names what was left out. |
| `card` | `card S [axis=auto\|x\|y\|z] [sides=1\|2] [texture=256] [name=ID]` | Replaces parts with one flat see-through picture of them. For spokes, fences, chains, grilles, leaves. |

---

## Group 33 · `gears` (1 command)

Moving parts for a machine of your own. Deep-dive: [Wheels, chains and sprockets](assets.md#wheels-chains-and-sprockets).

**Why JoltCAD beats Blender here:** The chain finds its own way around the sprockets and tensioners with whole links, and spokes are laced to the hub. In Blender each needs an add-on or an array on a hand-drawn curve.

```text
gear front wheel at=0,-.6,.37 r=.37 width=.055 tread=gravel spokes=28;gear c chain wheels=0,.3,32/.43,.37,17 x=-.045
```

| Verb | Exact signature | What it does & AI notes |
|---|---|---|
| `gear` | `gear ID wheel\|sprocket\|chain\|disc\|cassette [options] [lod=high\|mid\|low] [at=x,y,z] (axle along X, parts ID.*. wheel r=.35 width=.05 tread=slick\|gravel\|knobby\|street spokes=32 hub=.055 wire=.0011 tint=RRGGBB. chain wheels=y,z,teeth/y,z,teeth[,-1] x=0 pitch=.0127. sprocket teeth=32 pitch=.0127 thick=.003 bore=.05. disc r=.09 style=bicycle\|motor. cassette cogs=51,45,39 step=.0036)` | Parts in full detail with their materials. `budget` afterwards turns spokes and chains into flat pictures where that looks better. |

---

## Complete CLI subcommand and environment reference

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

### Environment variables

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

## Complete MCP protocol, envelope and preview-mode reference

Launch `joltcad mcp [SCENE.forge]` over local stdio. Protocol: newline-delimited UTF-8 JSON-RPC 2.0 (≤1 MiB/frame, up to 16 queued serial requests). Negotiates MCP `2025-11-25` (also accepts `2024-11-05`, `2025-03-26`, `2025-06-18`). Supports `initialize`, `notifications/initialized`, `notifications/cancelled`, `ping`, `tools/list`, `tools/call` (one tool: `joltcad`) and `_meta.progressToken` phase updates.

### Project handshake and task lifecycle

1. **Start blank or inspect existing:** Send `{"code":"start BATCH"}` for a guaranteed-blank build (auto-appends `require`), or `{"code":"workspace"}` first to inspect `project` (`blank`, `ask`, `confirmed`), `routing` (`active` or `pinned`) and `rev`.
2. **Existing-project guard (`project=ask`):** Ask the user whether to continue the named file or start fresh. Only after their reply send `{"code":"project continue","rev":"HEX"}` or `{"code":"project new"}` alone.
3. **Stage, inspect & commit:** Prefix risky edits with `trial ...` (returns `accept TOKEN` on unchanged `rev`), inspect `changes @TOKEN` or previews, then send `{"code":"accept TOKEN","rev":"HEX","op_id":"..."}` to commit atomically.
4. **Close task once at end:** After all edits, previews and final checks for the entire user request, end the last batch with `;done` or send `{"code":"done"}` (or `{"code":"cancel"}` if abandoning). Never send between intermediate steps.

### All 8 MCP tool arguments

| Argument | Type | Effect & constraints |
|---|---|---|
| `code` | `string` (required, ≤65,536 B) | Semicolon/newline-separated batch, optionally followed by file outputs and `done` as [further steps](sessions.md), or one standalone session operation. Empty string returns `stats`. |
| `rev` | `string` (16 lowercase hex) | Optimistic concurrency precondition checked against on-disk bytes before execution (required for `undo`, `redo`, `clear`, `replace`, `project continue`). |
| `replace` | `boolean` (default `false`) | Recompiles `code` from an empty scene, discarding prior history on success (requires `rev` and ≥1 edit). |
| `op_id` | `string` (1–64 safe ASCII) | Idempotent operation ID. Same `(op_id, request)` replays recorded outcome without duplicating writes; retryable pre-commit errors (`document busy`, `cancelled`, `deadline exceeded`, `active project changed`) allow clean retry. Recover after disconnect via `receipt OP_ID`. |
| `deadline_ms` | `integer` (`1..3600000`) | Cooperative wall-clock timeout from frame arrival (including queue time). |
| `metrics` | `boolean` (default `false`) | Appends `structuredContent.timings` (`elapsed_us`, `phases_us`, `cache`, `preview_hit`) with zero PII/content leakage. |
| `client_ms` | `object` | Optional client-measured durations (`generation`, `transport`, `queue`, `return`, `user_to_send`, `0..86400000` ms) logged alongside server phases. |
| `preview` | `string \| array \| object` | Appends one opaque PNG as a native MCP `image/png` block after staging and before commit (failed preview rolls back the batch). See all 18 modes below. |

On error, MCP returns `isError: true` plus `structuredContent.diagnostic` containing structured `category`, `repair` hint, failing command index, feature, item, corner/edge, `limit_m`, unit and tolerance.

### All 18 MCP preview modes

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

## Complete optional CLI workers and Studio bridges reference

The four optional Python 3.11+ CLI workers stay outside the core Rust binary (keeping the core engine self-contained and lightweight) and never connect to the focused viewport or MCP server. Each refuses overwriting existing outputs.

### 1. `joltcad designflow` (`scripts/designflow.py`) · [Designflow guide](designflow.md)

Parametric JSON recipes, dimensional formulas, dependency graphs, approval baselines, branches/merges, intent-based feature selection, and bounded automated repair sweeps. Requires standard-library Python 3.11+ only.

- **Subcommands (9):** `schema` (print JSON vocabulary), `selftest`, `example` (`guard` or `library`), `seal` (pin versioned library hashes), `init` (create `.jdesign`), `run` (single JSON request or `batch`), `serve` (hot persistent stdin loop up to 1,024 requests with warm caches), `export` (`.jolt`, `.forge`, `.glb`, `.json`, reference `.png`), `preview` (contact sheet, `--mask`, `--compare` diff, full-res crop).
- **Why vs Blender:** Gives AI a typed parameter/formula dependency graph with protected baselines (`only` edit scoping, word-scored `resolve` + mask-verified `apply`, bounded `propose` sweeps with `auto_repair`, and git-like `branch`/`checkpoint`/`merge`/`restore`) instead of hand-editing brittle Python generator scripts.

### 2. `joltcad precision` (`scripts/precision.py`) · [Precision CAD guide](precision.md)

Exact double-precision boundary-representation (B-rep) CAD solids via optional CadQuery/OpenCASCADE (`OCP`), SciPy 2D constraint-solved sketches, engineering drawings, STEP assemblies, and 3D-printable 3MF derivatives (`Trimesh`/`Manifold`/`lib3mf`).

- **Subcommands (6):** `example` (write two-eye link JSON without CAD deps), `solve` (solve 2D sketch constraints with Jacobian rank, DOF & minimal conflict isolation), `inspect` (measure exact B-rep area, volume, centroid, mass, face IDs on JSON or STEP), `build` (export `model.step`, A3 third-angle `drawing.svg`, `bom.csv`, `model.glb`, `model.jolt`, `print.3mf`, `report.json` with `--set`, `--suppress`, `--only`), `print` (prepare manifold/thickness/overhang-checked 3MF print derivative from GLB/STL), `selftest`.
- **Why vs Blender:** Blender is purely polygonal and cannot author exact analytic/rational NURBS B-reps, solve dimensioned 2D geometric constraint equations with DOF/conflict diagnosis, or output native STEP assemblies and dimensioned engineering drawings.

### 3. `joltcad interchange` (`scripts/interchange.py`) · [Interchange guide](interchange.md)

Offline multi-format import with explicit loss receipts, independent 3-tool validation (pinned Khronos `gltf-validator` + `@gltf-transform/core` + Blender round-trip), bidirectional Blender `.blend` parameter bridge/3-way merge + Alembic `.abc` cache, immutable content-addressed project ZIPs (full & delta), target-specific game bundles, and streamable multi-section assemblies beyond 4 MiB.

- **Subcommands (15):** `inspect` (plan glTF/GLB/OBJ/STL/PLY import with loss/blocker list & `accept` SHA-256), `import` (`--cages`, `--finishes`, `--exact-weights`, `--shell-mm`, `--snapshot-only`), `validate` (Khronos + glTF Transform + Blender round-trip + `--against`/`--ranges`/`--optimized` silhouette IoU/RMSE check), `bridge` (generate `.blend` with editable `jolt_*` custom properties + optional `--alembic`), `merge` (3-way merge `.blend` edits back into native `.jolt`/`.forge`/`.glb` preserving comments/clips and emitting conflict snapshots), `assets` (transitive dependency & license audit), `pack` / `unpack` (full or `--base` delta offline ZIP with `--thumbnail`, `--bake-maps`, `--rebuild`), `game` / `game-check` (detached delivery bundles with per-target budgets, pivots, colliders & markers for Roblox/Unity/Unreal/Godot/WebGL), `index` / `load` / `edit` (streamable content-addressed multi-section assemblies), `example`, `selftest`.
- **Why vs Blender:** Replaces error-prone manual import/export checklists with SHA-256-verified loss reports, automated 3-tool validation, conflict-safe Blender round-tripping, and offline content-addressed archival.

### 4. `joltcad evaluation` (`benchmarks/comparison/evaluation.py`) · [Evaluation guide](evaluation.md)

Preregistered offline JoltCAD-vs-Blender comparison, performance/footprint regression gating, and counterbalanced blind human visual review across 12 matched fixtures (3 development + 9 held-out). Standard-library Python 3.11+.

- **Subcommands (9):** `plan`, `run` (cold & warm resident trials across `model`/`native`/`shared`/`helper` routes), `summarize`, `gate` (5% binary / 10% counter regression gates on engine runs or `joltcad.clocks.v1` traces), `clocks` (4 separated clocks: `prompt_to_preview`, `edit_to_accepted`, `generator_to_model`, `generator_to_image`), `phases` (offline `timings.jsonl` analyzer), `blind` (offline randomized HTML/CSV review packets), `score` (10,000-resample bootstrap scoring), `self-test`.

### 5. Roblox Studio direct agent (`scripts/studio_agent.py`) & offline plugin (`JoltCAD.lua`)

- **`scripts/studio_agent.py`** ([Studio direct preview guide](agent-import.md)): Connects a local shell agent to the official Roblox Studio MCP server (`list_roblox_studios`, `get_studio_state`, `execute_luau`, `screen_capture`). Supports detached Edit-mode verification (`--bundle`, reports `parts`/`triangles`/`materials.pbr`/`inserted: false`), explicit temporary insertion (`--insert`), interactive 5–600 s live orbit inside `scripts/JoltCADStage.rbxlx` (`--live`), and real Roblox engine screenshot capture (`--native FRAME.png --view AZ EL SECONDS`) paired with `joltcad proof SCENE.forge FRAME.png --check`. Never uploads or publishes.
- **`JoltCAD.lua`** ([Roblox Studio plugin guide](plugin.md) · [Editable effects guide](bridge.md)): Offline Studio plugin assembled from `StudioMotion.luau`, `StudioEffects.luau`, `StudioPreview.luau` and `StudioPlugin.luau` (shipped in every release archive and Studio delivery folder). Provides **Preview** (local `EditableMesh` + `EditableImage` + `SurfaceAppearance` + live Edit-mode FX without any Roblox upload), **Apply FX** (attaches permanent `SurfaceGui`/`Beam`/`ParticleEmitter`/`PointLight` and client motion player to an imported native Model), and **Include lighting** (one-shot opt-in Realistic Studio lighting sync). Includes **`WeldStatic.luau`** for one-undo physical welding of static multi-piece imports.
