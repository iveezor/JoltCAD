# JoltCAD 0.4.1 · AI modeling API

This document is self-contained. Give a new agent the first section for a quick start. Read the reference sections when an operation needs precision. Everything in this file targets the implemented Rust release. Production proposals live separately in PLAN.md.

## Start here

JoltCAD builds textured game meshes, rigs and animation clips. Work in meters, right-handed Z up, front toward −Y. Name every part. Send one `joltcad` MCP call per coherent edit. The server owns one .forge document and remembers its contents. Ask for `stats` first on an unfamiliar scene. Keep the returned `rev` for the next write.

```json
{"code":"mat clay C45A33 .1 .34;box tile 1 .65 .08 .02 :clay;array tile 4 1.06 0 0;require 800","preview":[32,25]}
```

On an empty document this creates four rounded tiles, 624 triangles. It fails as a unit if the budget or a structural check fails. A reply starts with `rev=`. Supply just the value after the equals sign in `rev`. The following edit keeps the other tiles intact.

```json
{"code":"reshape tile.2 box 1 .65 .14 .02;move tile.2 0 0 .03;inspect tile.2;check"}
```

- Statements run left to right. Separate by semicolon or newline. `//` comments out the rest of a line. Whitespace separates arguments. Omit punctuation around argument lists. Names are case-sensitive.
- Create with `shape id dimensions... @x,y,z ^rx,ry,rz :material`. Suffixes are optional. Use XYZ degrees and full lengths, except for radii. `copy src dst` shares mesh data. `move` adds world distance. `at`, `rotate` and `scale` set absolute values. `array` and `radial` include the source as instance zero and append `.1`, `.2`, etc.
- Use `help` for signatures, `help lathe` for one, `list` for names, `bounds` for size, `materials` for the palette. Use `source 0` alone for the first 24 commands. Never send raw vertices through the model when a profile will do.
- For game assets use `help game`, `help optimize`, `help atlas` or `help motion` to fetch a small workflow. S means an exact object ID, trailing-star prefix or `*`. Finalize geometry before unwrapping and skinning. Keep a high-detail source. The `character` command simplifies explicitly. The `studio` command preserves detail by partitioning meshes over 20,000 triangles.
- End with `check` to report defects or `require 50000` to reject defects and excess triangles. Review the silhouette with `"preview":[0,0]` and a three-quarter view. Use `export asset.glb` by itself. For Roblox call `studio_check` for the **per-mesh** plan and `studio Delivery` alone to write it. Use a fresh output name.
- A tool error leaves the document unchanged. Fix the numbered command, then retry the complete failed batch. A stale revision means someone else edited the file. Reinspect before retrying. Never clear a user's scene merely to run an example.
- The desktop is a live viewer. `./joltcad run work.forge 'box base 1 1 .1;check'` uses the identical language. `./joltcad view work.forge` shows the result. Headless operation requires no display or running Blender.

### All verbs at a glance

Brackets mark optional values with defaults. Supply values only. Choose one of the alternatives separated by a vertical bar. Full construction rules and triangle counts are under Geometry reference.

```text
box id x y z [bevel=0 [segments=3]]
cylinder id radius depth [sides=32]
cone id bottom_radius top_radius depth [sides=32]
sphere id radius [sides=32 [rings=16]]
torus id major_radius minor_radius [sides=48 [tube_sides=12]]
extrude id depth x,y x,y x,y ...
lathe id sides radius,z radius,z ... (ascending z)
tube id radius sides x,y,z x,y,z ...
loft id z:x,y:x,y:x,y z:x,y:x,y:x,y ... (ascending z, convex rings)
subdivide id [levels=1 [crease=180]]
catmull id [levels=1 [crease=180]]
decimate id target [polish=1]
character id [target=20000 [polish=1]]
joint id parent|- x y z (first root at 0 0 0)
bind id|prefix* joint
skin id|prefix* radius [joint...]
unbind id|prefix*
clip name seconds [loop|once]
key clip joint second rx ry rz [dx dy dz]
track clip joint t,rx,ry,rz[,dx,dy,dz] ...
unkey clip joint second
pack name clip...
rig [joint]
clips
packs
keys clip [joint]
append @x,y,z ^rx,ry,rz :mat to shapes/copy. Z up, m, XYZ degrees
mat name RRGGBB [metal=0 [rough=.48 [oak|linen|brushed|checker|file.png]]]
at|move|rotate|scale id x y z (absolute except move)
paint id mat
uv id u v [du dv] (relative)
shade id angle_degrees (0 flat)
reshape id shape args...
copy src dst [@x,y,z] [^rx,ry,rz] [:mat]
mirror src dst x|y|z
array src total dx dy dz (incl src, copies src.1, src.2, ...)
radial src total [arc=360] (world Z, incl src)
boolean target union|difference|intersect tool (consumes tool)
delete id
list [prefix] [offset]
inspect id
bounds [id|prefix*]
materials [name]
origin id x y z (world pivot, bake local offset)
require [triangle_budget] (abort if check flags issues)
check [triangle_budget]
stats
help [command] (also preview/run/view/mcp/game/motion/atlas/optimize)
unwrap S [size=1024 [padding=4]]
paintmap S texture.png [padding=4]
uvflip id u|v|both [island index...]
play clip
pose clip second
rest
studio_check [limit=20000]
Session commands (alone)
source [offset]
export name.glb [clip|@pack]
studio folder [limit=20000 [clip|@pack]]
uvkit S folder [size=1024 [padding=4]]
frames clip folder [fps=24 [width height [az el]]]
undo (rev required)
clear (rev required)
Use prefix* with at/move/rotate/scale/paint/delete. Separate by ; or newline. // comment.
```

## Migrating a 0.3 project

The executable, Cargo package and MCP tool are now named `joltcad`. Replace `tesseralto` in paths, tool calls and Rust imports. Start the updated server on the same document and refresh the MCP tool list. If you installed 0.4 in a new folder, keep the original absolute scene path to preserve your edits. Files retain their `.forge` extension and journal.

## Migrating a 0.2 project

1. Rebuild with `cargo build --locked --release`. The current launcher is `./joltcad`. Replace `./codex-forge` with `./codex-joltcad` for the optional Codex launcher.
2. Update the MCP command path from `forge` to `joltcad` and change calls to use the advertised tool name `joltcad`. Keep the `mcp` argument and your existing scene path. Restart the client and refresh its tool list. Embedded Rust callers now import `joltcad::Scene` in place of `forge_cad::Scene`.
3. Open the original `.forge` file in place with its texture files. The document extension, undo marker and `forge.uvkit.v1` interchange identifier remain stable. Large scenes saved with 0.3 may exceed the limits in older builds.

For world-scale projects use the file as a shared source and send compact edits to named parts. A document may be 4 MiB while the maximum size of a single `code` argument stays at 64 KiB. A compact `stats` or `require` request can inspect the full scene. Split a large new source into files or write a complete local document before opening the session.

## Exact wire and file contract

### MCP

Launch `joltcad mcp PATH.forge` once as a local subprocess. Direct stdout is reserved for one UTF-8 JSON-RPC 2.0 object per line. Negotiate MCP 2025-11-25 via `initialize`, send `notifications/initialized`, then `tools/list` and `tools/call`. Compatible basic requests also accept versions 2024-11-05, 2025-03-26 and 2025-06-18. Supports `ping`. There is one tool and no HTTP port, remote service, prompts, resources or script interpreter. Requests execute serially. No cancellation of an active mesh computation. EOF stops the process.

```json
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"joltcad","arguments":{"code":"stats;list"}}}
```

| Argument | Type and effect |
|---|---|
| `code` | Required string, ≤65,536 UTF-8 bytes. Empty input returns stats. One batch or one standalone operation. |
| `rev` | Optional string of 16 lowercase hex digits from the last response. Equality precondition checked against current document text before execution, including reads. Required for clear, undo and replace. |
| `replace` | Boolean, default false. With true, compile the batch from an empty scene, discard old history on success and commit only new edits. Requires at least one edit. Back up the old source first. |
| `preview` | Optional two-number array [azimuth, elevation] in degrees. Adds one opaque PNG, 640 × 512, after staging and before publication. Default is text only. Invalid angles cancel the batch. |

Success returns `result.content[0].text` containing `rev=HEX` and either query output or stats. The optional second block has `type=image`, `mimeType=image/png` and base64 `data`. Render this using the client's image channel. Feeding base64 back as plain text is wasteful. Tool failures return `isError=true` with text. RPC errors include −32700 for bad JSON, −32600 for invalid requests, −32601 for unknown methods and −32602 for unknown tool. Use string or integer request IDs. Omit the ID for notifications, which do not execute edits. Keep each frame within 1 MiB including the newline. An oversized line is discarded through the next newline with error −32600. The session stays open. Don't assume a timed-out write failed. Read the revision and source before replaying a relative operation.

### CLI

Run from the application directory. The release executable is `target/release/joltcad`. The local wrapper `./joltcad` builds it on first use if absent. Use `cargo build --release --locked` after source changes.

| Command | Meaning |
|---|---|
| `./joltcad` | The wrapper opens the project's studio.forge in a viewport. The raw binary with no arguments follows studio.forge in the current directory. |
| `./joltcad view [SCENE.forge]` | Watch a document, default studio.forge in the working directory. |
| `./joltcad mcp [SCENE.forge]` | Persistent local standard I/O server. Same default. |
| `./joltcad run SCENE.forge [--rev HEX [--replace]] CODE` | One session request. Quote the code as one argument, or use `-` to read stdin. Prints the text result. Errors go to stderr and exit nonzero. |
| `./joltcad render IN.forge NEW.png [width height [azimuth elevation]]` | Output a new file. Defaults 1280 × 960, 32°, 25°. |
| `./joltcad export IN.forge NEW.glb [clip\|@pack]` | Write the whole evaluated scene with selected animation(s) or all by default. No existing file is overwritten. |
| `./joltcad studio IN.forge NEW_FOLDER [limit [clip\|@pack]]` | Partition for Studio and write a local delivery folder with one GLB per clip or one static GLB. |
| `./joltcad uvkit IN.forge 'S' NEW_FOLDER [size [padding]]` | Write aligned UV painting references for a selector. |
| `./joltcad frames IN.forge CLIP NEW_FOLDER [fps [width height [az el]]]` | Render a camera-stable PNG sequence. |
| `./joltcad help [topic]` | Show grammar or a signature. `-h` and `--help` show full help. |

### Language and state

Commands use lowercase verbs. Names use 1–64 ASCII letters, digits, underscore, dot or hyphen. Separate namespaces for materials and objects. New objects require unused IDs. There is no hidden selection or cursor. Mesh transforms are independent. Joints have explicit parents. Identifiers and numeric tuples have no spaces. Numbers parse as finite f32 with magnitude ≤1,000,000 unless a narrower range is given. Decimal and exponent notation work. Integer counts use unsigned base 10. Optional arguments always trail required ones. Brackets indicate syntax only.

A geometry command creates a sealed local mesh with position, normal, UV and triangle indices. The scene stores an independent translation, rotation, scale and material name per object. The default matrix is identity. A point maps to world space as `T · Rz · Ry · Rx · S · p` using column vectors. Positive rotations follow the right-hand rule. All rotations use degrees. Scale precedes rotation. Scale and rotation act about the local origin. Positions are limited to ±1,000,000 per axis. Rounding becomes visible far from the origin. Use realistic dimensions near zero.

Scene limit is 32,768 objects, 2,000,000 displayed triangles including copies, 512 materials including default and 96 MiB of unique decoded RGB across named materials. Input documents hold at most 4 MiB and 65,536 nonempty commands. Query text within a batch is limited to 32 KiB. Edits are staged on a copy of the object and material tables. Existing geometry and textures are reference-counted. A changed mesh detaches from its siblings. Material updates by name propagate to all users. Successful edits append a normalized line to the scene with a reserved `// forge:batch` marker. The marker occupies its own line. For sources without a trailing newline, a second reserved line `// forge:no-eol` lets undo restore the exact text and revision. Read-only scenes reject edits. On Unix, new scene files default to owner-only access and edits preserve existing mode bits subject to the process umask. Queries and input comments are omitted from new lines. Human-authored comments elsewhere remain. A hand-written file is a replayable program. Keep session-only commands out of it.

The document is the authority. Cooperative writers use a sibling `.forge.lock` advisory lock, compare source again before commit and sync the staged file before renaming it. A busy writer returns a retryable error. Ordinary text editors can race this protocol. Use one writer when possible. The revision is a noncryptographic FNV-1a fingerprint of the source bytes. It is neither an authorization token nor a version counter. Reverting text can restore an older revision. Keep external images immutable and version filenames because the revision excludes their contents. Changing an image in place requires reloading the session and refreshing the viewer. Use a trusted working directory, especially for imported programs and textures.

## Edits

In the table, `S` is an exact object ID or a trailing-star prefix such as `leg*`. `*` alone means all objects. Empty matches fail. Matching is literal, case-sensitive and sorted by ID. Every other object argument requires one exact name.

| Syntax | Operation and constraints |
|---|---|
| `at S x y z` | Set each world origin to the same point. A prefix here collapses spacing. Use move to preserve spacing. |
| `move S dx dy dz` | Add a world-space displacement, regardless of rotation or scale. |
| `rotate S x y z` | Replace each local XYZ orientation about its own origin. To orbit copies around world Z, use radial. |
| `scale S x y z` | Replace local multipliers. Each magnitude must be 0.00001–1,000,000. Negative entries reflect axes. Nonuniform scaling also stretches bevels. |
| `origin id x y z` | Relocate the pivot to world coordinates without moving visible vertices. Bakes the inverse-transformed offset into local positions. Each result coordinate must stay within ±1,000,000. A pivot edit that collapses or reverses a triangle fails atomically. UVs and normals stay fixed. A later reshape builds around this new origin. |
| `reshape id shape args...` | Replace one mesh using the generator's arguments after its ID. Preserve object name, transform and material. Discard old UV edits, shading edits, pivot offsets inside the mesh and boolean cuts. No suffixes. |
| `copy src dst [@x,y,z] [^rx,ry,rz] [:mat]` | Snapshot the source. Share geometry until changed. Optional suffixes replace individual fields. Scale always carries over. |
| `mirror src dst axis` | Reflect the entire posed object across the world plane perpendicular to x, y or z through zero. Keep the source. Implemented with a reflected translation, conjugated rotation and one negative scale factor. |
| `array src total dx dy dz` | Create total−1 copies in world space at source + i × step for i=1…total−1. Names are src.1, src.2, etc. Total 2–32,768. Duplicate names or exceeded limits roll back the batch. |
| `radial src total [arc=360]` | Same naming and count. Rotate position and orientation about world Z by i × arc / total degrees. Upper endpoint excluded. Negative arcs reverse direction. Offset the source from the axis first. |
| `boolean target mode tool` | Combine distinct objects as transformed closed solids. Modes `union`, `difference` (target minus tool), `intersect`. Consume tool on success. Target retains transform, name and material. See details below. |
| `delete S` | Remove matched objects. Materials remain defined. No cascading deletes. |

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

Texture is `oak`, `linen`, `checker`, `brushed` or a sibling PNG basename. Procedural patterns are deterministic 512 × 512 grayscale color multipliers. Oak has lengthwise grain, linen has a woven pattern, checker has 8 × 8 squares and brushed has fine striations. Patterns do not create displacement or normal maps. PNG input must be a regular, nonsymlink file up to 64 MiB with each side ≤4,096. Use opaque 8-bit RGB, opaque RGBA or grayscale. Palette inputs expand before checking. Animated PNGs are unsupported. Basenames use the ID character set, ≤128 bytes, may not start with a dot and must end with lowercase .png. Sampling repeats. Use white `FFFFFF` to preserve image albedo. Color tint multiplies decoded texture in linear light. Preview lighting is approximate.

## Queries and quality gates

Queries see all preceding edits in a batch. They are silent on replay of a saved session log. Multiple answers appear in order, one per line. A query before a later edit describes the intermediate state. The revision always refers to the final committed text.

| Syntax | Response |
|---|---|
| `stats` | Object, triangle and material counts, including unused materials. Also the default reply for edit-only batches. |
| `list [prefix [offset=0]]` | Up to 32 lexicographically sorted IDs starting with prefix. Use `list * 32` for page two. Ellipsis means more. Empty pages say (empty). |
| `inspect id` | Name, material, triangle count, world origin, XYZ Euler decomposition, scale and exact sampled world bounds. Equivalent Euler triples can differ around singularities. |
| `bounds [id or prefix*]` | World axis-aligned minimum, maximum and size over transformed mesh vertices. Defaults to all. An empty selection fails. |
| `materials [name]` | All material names or one linear color, metallic, roughness and texture dimensions. Use source for the image name. |
| `check [budget=2000000]` | Stats plus flagged object count, number of triangles over budget and the first eight offending objects. Reports only. |
| `require [budget=2000000]` | Same checks, but a flag or excess triangles rejects the entire batch. Put it last. |
| `help [topic]` | Compact syntax or one signature. Additional topics include render, preview, run, mcp, view, game, optimize, motion and atlas. |

`edges` counts local undirected edges without exactly one directed edge each way after welding exact matching positions, including signed zero. `degenerate` counts zero-area local triangles. `uv0` counts zero-area UV triangles. Validation caches shared meshes within one query. These checks do not certify physical fit, self-intersections, UV overlap, texel density, flipped whole shells, outward orientation, surface finish or manufacturing readiness. The camera fits every scene. Use bounds to verify scale.

## Standalone session operations

Pass exactly one of these as the entire code string. For file and folder outputs omit preview and replace. No trailing semicolon, extra comment or batch. The same document stays open after completion.

| Syntax | Effect |
|---|---|
| `source [offset=0]` | Return up to 24 noncomment source statements, at most 32 KiB. Ellipsis means more. Offset is a zero-based statement index. |
| `studio folder [limit [clip\|@pack]]` | Write a Studio bundle. Default 20,000 triangles per mesh. |
| `uvkit S folder [size [padding]]` | Write a UV kit using the current UVs. Defaults 1,024 pixels, 4 pixels of padding. |
| `frames clip folder [fps [width height [az el]]]` | Write a PNG sequence. Defaults 24 fps, 640 × 640, 32°, 18°. |
| `export new.glb [clip\|@pack]` | Write a self-contained binary glTF beside the document. Same basename rules as textures, with .glb extension. Requires a nonempty scene, a new name and filesystem hard-link support. Cannot combine with preview or replace. |
| `undo` | Requires current rev. Remove the last server-appended batch and replay the prefix. No redo. A hand-written source with no marker has nothing to undo. |
| `clear` | Requires current rev. Permanently empty the document, including its undo history. Default material returns. |

A successful replace starts fresh history. Undoing that first replacement empties the scene. It does not recover the pre-replace file. Use separate documents or version control for long-lived revisions.

## Mapping Blender knowledge

| Blender habit | JoltCAD equivalent or boundary |
|---|---|
| Set Dimensions, apply scale, bevel | Give box the finished dimensions and radius at creation. Keep scale at one for a circular bevel. |
| Extrude, spin, screw, skin and bridge loops | Extrude a planar outline, revolve a height profile with lathe, sweep a tube or connect convex sections with loft. There is no arbitrary edit-mode selection. |
| Linked duplicate, Array, Mirror | copy, array, radial and mirror are snapshots. Later mesh edits detach. Named materials remain shared. |
| Set Origin, Object transforms | origin, at, move, rotate and scale. A global mirror plane passes through world zero. |
| Smooth by angle, UV Mapping node, Principled BSDF | shade, uv, mat. Use a checker before authored textures. The local shader supports base color, scalar metallic and scalar roughness. |
| Subdivision Surface and Decimate | Use `catmull` or `subdivide`, then `character` or `decimate`. JoltCAD keeps triangles. |
| UV unwrap, layout export and image texture | `unwrap`, `uvkit`, `paintmap`. Review with a preview before exporting. |
| Armature, weight groups, actions, keyframes | `joint`, `bind` or `skin`, `clip`, `key` or `track`, `pack`, `play`. |
| Sculpt, hand-retopologize, use IK constraints, bake high-to-low normals or build shader graphs | Export the GLB and finish the evaluated geometry in Blender. Save the original JoltCAD program for future parameter edits. |

The same design reasoning carries over. Blender Python, modifiers, training data and material nodes do not automatically transfer. No model training or external AI service is bundled with JoltCAD.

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
extrude  id depth x,y x,y x,y ...
lathe    id sides radius,z radius,z ...
tube     id radius sides x,y,z x,y,z ...
loft     id z:x,y:x,y:x,y z:x,y:x,y:x,y ...
```

Lengths are positive unless a zero is explicitly allowed. Coordinates can be negative. Inputs are finite 32-bit floats with absolute value at most 1,000,000. Counts are integers. Every `sides` value is 3–512. Model near the origin with dimensions large enough to survive rounding. The builder rejects collapsed triangles, triangles facing against their average normal, and collapsed or flipped UV triangles.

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

### How the shapes work

| Command | Shape, constraints and shading | Triangles |
|---|---|---|
| `box` | Full X, Y, Z dimensions. Bevel is a radius in `[0, min(x,y,z)/2)`. Zero keeps sharp edges. With a bevel, 1 segment produces flat chamfers, 2–32 produce rounded edges and spherical corner patches. Bounds are preserved. | 12 sharp, otherwise `12 + 24s + 8s²` for s segments |
| `cylinder` | Z axis, full depth, smooth wall with flat end caps. | `4n − 4` |
| `cone` | Radius at −depth/2 followed by radius at +depth/2. Either can be zero for a tip. Both positive give a frustum. Smooth wall, flat cap at each nonzero end. | `2n − 2` with a tip, otherwise `4n − 4` |
| `sphere` | UV sphere with n longitude intervals and 2–256 latitude intervals from south pole to north pole. Smooth radial normals. | `2n(rings − 1)` |
| `torus` | Centerline radius R in XY and circular tube radius r. Require R > r > 0. Outer radius R + r, inner radius R − r. Tube sides 3–256. Smooth radial tube normals. | `2n × tube_sides` |
| `extrude` | A single simple XY polygon, 3–512 points, either winding. Extends from −depth/2 to +depth/2. Concave outlines work. Omit the repeated closing point. Holes, touching edges, crossings and consecutive collinear points are invalid. Hard side edges and flat caps. | `4p − 4` |
| `lathe` | Revolve 2–512 radius and height pairs around Z. Heights strictly increase. A zero radius is allowed only at an endpoint, with at least one positive radius in the profile. Ends close automatically. Smooth around each band, sharp at profile breaks. | `2n(p − 1) − nt + (2 − t)(n − 2)` for t tips |
| `tube` | Sweep a circular section along 2–512 open polyline points. Flat caps, smooth sides. Each section lies normal to the bisector of adjacent unit tangents. The first and last sections follow their end segments. The first and last points must differ. The frame rotates minimally between successive tangents. | `2np − 4` |
| `loft` | Connect 2–128 strictly convex XY sections in ascending Z. Each section has the same 3–128 vertices in matching order and winding. Uses planar triangles with flat normals and closes both ends. | `2 × sections × vertices_per_section − 4` |

Here n is `sides` and p counts supplied points. Both `tube` and `lathe` require `n × p ≤ 65,536`. Revolved profiles start at +X and advance toward +Y. Choose multiples of four around full circles and even latitude counts to sample the principal extrema exactly.

#### Troubleshooting

- **Loft twists too far.** Pair matching corners first. Each corresponding edge pair must turn less than 90°. After conversion to counterclockwise winding, an edge in either ring must have a positive 2D cross product with the next edge in the other ring. These checks let the engine choose diagonals that preserve convex slices. Add a matching intermediate section or change the starting vertex.
- **Folded tube.** Keep successive points distinct, avoid reversals and choose a radius smaller than the bend clearance. A valid local triangle check does not guarantee global clearance between distant parts of a path. Inspect tight bends visually.
- **Unexpected cap or wall.** Lathe and tube generate solid volumes. For a hollow profile, model a separate cutter and use `boolean target difference cutter`. For an exact circular loop use `torus`.
- **Visible facets.** Shading changes normals. Increase the relevant side, ring or segment count to improve the silhouette. For a circular section of radius R, the maximum chord deviation at n sides is `R × (1 − cos(π/n))`.

### UV layout and topology

UV origin is the top-left of the image. U increases rightward, V downward. Normals point outward and exterior triangles wind counterclockwise. UV seams, hard edges and poles can give multiple vertices the same position. Weld by position for connectivity checks while preserving split attributes for rendering.

- Box uses a 3-column by 2-row atlas. Columns are X, Y and Z face pairs. Positive faces occupy the top row. The vertical walls run upright. Each edge and corner patch projects into an adjoining face cell. A narrow strip is reserved even for small bevels to keep UV triangles distinct.
- Sphere U follows longitude, V runs from the north pole to the south. Torus U runs around Z, V decreases through a complete tube turn starting at the outer equator.
- Extrude, lathe, tube and loft reserve V from 0 to 0.25 for caps, with the lower or starting end on the left. Side walls use V from 1 to 0.25. Extrude U follows perimeter from the first vertex, counterclockwise. Lathe and tube U follow section angle, with V proportional to profile or path distance. Loft U advances equally per edge and V follows height.
- These are deterministic starter charts with no padding for texture baking. Check seams and texel scale with a checker material. Use `uv` for tiling and offset. For authored textures that require a particular unwrap, inspect the exported model before relying on the mapping.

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

### Commands

| Command | Behavior |
|---|---|
| `subdivide id [levels=1 [crease=180]]` | Smooth the triangle mesh with 1–6 Loop subdivision steps. Each step multiplies triangle count by four. The input must fit the resulting scene limit of two million triangles. The crease threshold is a dihedral angle in degrees from 0 to 180. At 180 all edges smooth. Lower values protect edges sharper than the threshold. For instance, `subdivide housing 2 45` keeps square corners on a box. |
| `catmull id [levels=1 [crease=180]]` | Catmull-Clark subdivision, 1–6 levels with the same crease angle and scene limits. Recovers eligible coplanar triangle pairs as quads and treats the remaining triangles as three-sided faces. The first level produces four to six times the source triangle count. Each additional level inside this command multiplies by four. Prefer one multilevel invocation to repeated calls, because the mesh stored between commands is triangulated. |
| `decimate id target [polish=1]` | Reduce to an integer upper bound of 4–2,000,000 triangles. Each valid collapse removes two triangles, so odd budgets round down when reducing. If already under budget, retain the original mesh without changing its normals. |
| `character id [target=20000 [polish=1]]` | The same reduction with a per-object default budget. Use `character head 6000` for a smaller part. The operation does not invent a character, retopologize into quads or bind a skeleton. |

Each operation replaces the named mesh only. Existing copies keep their original geometry. Object transform, material and texture image stay in place. Set polish to 0 to keep the exact normals on surviving vertices. Set it to 1 for an angle-weighted normal pass after reduction. This step blends 35% of the rebuilt smooth normal into the surviving one when they agree within 60°. It respects split normals, smooths across matching UV-seam normals and never moves a vertex.

### Behavior and safeguards

- **Connectivity.** The engine welds positions by exact float value for adjacency, including signed zero. It keeps UVs and normals as separate corner attributes. Input and output require closed, consistently wound meshes with one cycle around each geometric vertex, finite attributes and noncollapsed geometry and UV triangles. Validate booleans and UV transformations before refinement.
- **Catmull-Clark.** A pair must share a long diagonal, agree on normals and UVs at both endpoints, and form a convex quad in geometry and UV space. Recovery is greedy in index order. Face points average corners, smooth edge points average endpoints and adjacent face points, and vertex points use (F + 2R + (n − 3)P) / n with mean face point F, mean edge midpoint R, original position P and valence n. Child faces are quads until the final triangulated result. A box benefits from this rule because it avoids the diagonal bias of smoothing its triangle cage. Recovered quads may differ from an original Blender cage.
- **Loop and creases.** Smooth interior edges use the Loop 3/8, 3/8, 1/8, 1/8 stencil. Creased edges use midpoints. A two-crease vertex uses 3/4 of its original point and 1/8 from each crease neighbor. Corners with three or more creases stay fixed. The engine recomputes creases at each level. UVs interpolate linearly on each triangle and keep seams. Normals are angle weighted over smooth fans. Long, thin triangles can force a local fallback toward a straight midpoint split to preserve winding. Smoothing can shrink the shape, particularly a very coarse cage. Check `bounds` after it.
- **Reduction.** The Rust reducer ranks directed edge collapses by accumulated double-precision plane quadrics, with penalties for length, normal change and UV displacement. Surviving positions and UV pairs come from the source. It checks the two common neighbors, minimum valences, compatible UV and normal splits, geometric and UV winding, sliver risk and local changes in UV area per surface area. A collapse may merge along a seam when its two sides have matching destinations. An unmappable UV or normal fan stays protected. Extremely high-valence endpoints above 1,024 corners are skipped. If no legal reduction reaches the requested budget in 64 passes, the error reports the remaining count and rolls back the batch.
- **Quality limits.** Decimation is lossy. Vertices, silhouette detail and interpolation can change. A seam can move along its contour. There is no global Hausdorff bound, self-intersection proof, baked detail recovery or animation-aware joint weighting in this reducer. For critical deformation areas, preserve extra loops, preview extreme poses and spend more triangles there. A lower budget with visible damage is a reason to raise it, retain the original and split at export, or revise the source.

Run `cargo test --release --test optimization -- --nocapture` to reproduce geometry, UV, winding, volume, crease and topology checks. Timings cover mesh operations only and vary with hardware and concurrent work.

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
| `paintmap S texture.png [padding=4]` | Replace base color on selected objects with the painted image using their current UVs. Clip to the selected islands, then extend their edge colors. Preserve geometry, transforms, metallic and roughness. Texture must be a sibling of the document. |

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
| `joint id parent x y z` | Create a unique joint at an absolute world-space rest pivot in meters. First create `joint Root - 0 0 0`. The first joint can have a different name but must be at the origin. Every later joint names an existing parent. Rest axes align to world XYZ. Create at most 256 joints. Parent-first creation prevents cycles. |
| `bind S joint` | Give every vertex in each selected object a single 100% rigid influence. Replaces previous assignments. The root is excluded. Use for armor, hard-surface components and accessories. |
| `skin S radius [joint...]` | Compute smooth weights for the selected objects. Radius in meters is the Gaussian falloff width, from 0.000001 to 1,000,000. The optional space-separated list restricts candidates. Omitting it takes all current non-root joints. Each vertex gets at most four influences. Replaces previous bindings. |
| `unbind S` | Remove influence assignments from selected objects. Existing unbound objects are unchanged. Deleting an object forgets its binding. |
| `clip name seconds [once or loop]` | Create or update a clip, retaining keys. Default once. Duration 0.001–3,600 seconds inclusive. Cannot shorten past the last existing key. At most 128 clips. Requires a skeleton. |
| `key clip joint second rx ry rz [dx dy dz]` | Insert or replace one absolute local orientation in XYZ degrees plus an optional translation offset in parent axes. Translation defaults to zero meters. Time must be inside the duration, including endpoints. A root key moves all bound descendants. |
| `track clip joint t,rx,ry,rz[,dx,dy,dz] ...` | Compact equivalent of multiple keys. Each tuple has four or seven numbers without internal spaces. Upserts only the specified times, sorts them and keeps the last value for equal times. Errors abort the batch. |
| `unkey clip joint second` | Delete one existing key at that exact f32 timestamp. Removes an empty track. A clip with no remaining keys cannot be exported. |
| `pack name clip...` | Create or replace a named ordered set of one or more unique existing clips. At most 128 packs. Refer to a pack as `@name` in an export selector. |

The first key on each track holds back to time zero. To start at rest, explicitly add a zero-angle key at zero seconds. Rotations take the shortest quaternion path between keys. For a full revolution, include intermediate keys separated by less than 180°. Translation interpolates linearly. Unkeyed joints retain their rest transform relative to their animated parent. Once-clips hold their last key and clamp playback at the duration. Loop-clips wrap time modulo duration. If the end key is missing, the last key interpolates back to the first pose at the end. An explicit, mismatched end key creates a jump at the loop seam.

### Queries and corrections

| Query | Response |
|---|---|
| `rig` | Joint, bound object, clip and pack counts followed by joint names in parent-first order. |
| `rig joint` | Parent, absolute rest pivot and bound object IDs. A tilde marks candidate objects for automatic skinning. |
| `clips` | Clip names, seconds, loop mode and authored key counts. |
| `packs` | Pack names and ordered clip members. |
| `keys clip [joint]` | Authored keys in joint order then time, with XYZ Euler decomposition and translation offset. Equivalent angles can differ from the input. |

Use `key` for a small correction and `track` for a motion phrase. Rebinding a selection changes its influence strategy without touching the animation. To move or reparent joints, revise the corresponding joint lines in the source and replay a fresh document. The engine does not provide an IK solver, manual vertex painting, retargeting, animation blending or a universal R15 avatar generator.

### Weighting and export fidelity

A joint influences points near its outgoing rest segments to children. A leaf contributes just its pivot. For each vertex, rank candidate joints by squared distance to those segments in world space. Keep the four nearest, breaking ties by joint creation order. For each retained joint compute `exp(-(d² - nearest²) / (2 × radius²))` and normalize the retained values to sum to one. Increasing radius spreads the blend. Radius is a falloff scale, so distant geometry still gets a binding. Restrict the candidates by body region to avoid opposite limbs affecting each other. Give a long terminal bone an extra tip joint to define its segment.

CPU previews reuse rigid meshes, cache smooth weights by source geometry and transform, and deform smooth positions and normals. Derived split pieces look up assignments by original object ID. The same world-space weighting function applies at newly cut vertices, so coincident cut vertices agree. They can still deviate from interpolated weights on the original, unsplit surface. Check extreme bends after subdivision, decimation or splitting. Linear skinning can lose volume under large twists.

The GLB writer bakes bound mesh transforms into rest vertices, corrects mirrored winding, and keeps UVs, outward normals and materials. One skin carries inverse rest matrices, joint hierarchy and four-slot normalized weights. Each joint matrix applies the animated parent transform, the local rest offset plus keyed translation, and the keyed rotation. Multiplication by the inverse global rest matrix produces its deformation matrix. The writer converts positions, pivots and quaternions to glTF Y up. See [Khronos skinning mathematics](https://github.khronos.org/glTF-Tutorials/gltfTutorial/gltfTutorial_020_Skins.html).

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

The exporter is local. It never inserts into an active place, creates asset IDs or publishes. `Import.txt` travels with every export. `manifest.json` records the source-to-part mapping, triangle/vertex counts and base-color factors in **linear** RGB, metallic, roughness and image name. `Texture001.png` and subsequent files are lossless backups of the embedded base images before material tint. Check each assignment in Studio and use these for repair. For a pre-tinted base map use `unwrap` before delivery. See [Roblox texture specifications](https://create.roblox.com/docs/art/modeling/texture-specifications). JoltCAD supports one material per mesh, opaque albedo and scalar metallic and roughness. It does not transfer arbitrary Blender shader nodes or guarantee the same appearance under different lighting.

### What happens above budget

The limit is an integer in 128–20,000. Each input must pass the local edge, triangle and UV checks. The exporter works on a separate copy of the geometry plan. Under-budget meshes keep their buffers. For an oversized mesh it recursively cuts across local coordinate planes between existing vertex coordinates. It interpolates exterior positions, normals and UVs and triangulates opposing internal caps, including contours with holes. Children retain the object's transform and material. Names acquire `_Part001`, `_Part002` and so on. Caps and new exterior triangles count toward the limit. Smooth skin weights are evaluated for the new vertices from the source binding. Inspect bends at cut boundaries.

The example torus goes from 36,864 triangles to 43,008 in three sealed pieces, largest 19,584. Splitting avoids intentional simplification but increases triangle count and can increase draw calls, collision cost or visible seams. Internal caps should stay hidden. For runtime savings, simplify explicitly with `decimate` or `character` before splitting. Keep the detailed source.

Each piece must fit within 2,048 studs on every world axis. For unbound meshes JoltCAD also checks the scaled local axes, so rotating a long beam cannot hide an oversized dimension. Bound meshes use world-space rest positions. Preflight checks these positions after splitting and rejects triangles that collapse from rounding far from the origin.

Failed topology checks, an unsuccessful sealed partition, zero thickness, more than 65,535 vertices per piece, split name collisions and object suffixes `_Att`, `_InnerCage` or `_OuterCage` also reject delivery. See the [artist onboarding limits](https://create.roblox.com/docs/onboarding/artists). A failure leaves the source intact. Repair the named mesh, separate its components, reduce its detail or change scale as appropriate. Geometric audits cannot exclude every intersection, interior face, bad collision shape or Studio-specific rejection.

All folder writers (`studio`, `uvkit`, `frames`) stage files together, allow up to 1 GiB of file contents per export, and require an unused destination. Session names use at most 128 ASCII letters, digits, dots, underscores and hyphens, with no leading dot or directory separator. Use the direct CLI for other destination paths.

## Viewport and image inspection

`joltcad` follows `studio.forge` in the working directory. `joltcad view chair.forge` follows a specific scene. The resizable window contains only the model on a studio backdrop. The viewport polls the scene file about every 150 ms when idle. An invalid edit leaves the last valid model visible and prints the error in the terminal. Change the scene text to trigger a reload after editing a referenced texture. The camera stays local to the window.

| Control | Effect |
|---|---|
| Left drag | Orbit the scene |
| Right or middle drag | Pan |
| Wheel | Zoom, 0.05× to 40× |
| F | Center the scene and fit it at the current angles |
| Home | Reset to the default three-quarter view and fit |
| Esc | Close the window |

On Linux the window requires X11 or XWayland. If the desktop input service is unavailable, try `XMODIFIERS=@im=none joltcad view chair.forge`. Rendering PNGs and running the MCP server work without a display.

### Playback

| Scene edit | Effect |
|---|---|
| `play clip` | Start the named clip at time zero in the live window. Follow its loop or once mode. A scene reload restarts playback. |
| `pose clip second` | Hold one pose at a nonnegative time. Loop clips wrap, once clips clamp. |
| `rest` | Stop playback and show the bind pose. |

These edits persist in the document. Static previews and `joltcad render` sample a playing clip at time zero. Use `pose` for exact frames. Queries such as `bounds` and geometry exports refer to rest geometry. The window uses draft resolution during motion.

Use standalone `frames clip folder [fps [width height [az el]]]` or `./joltcad frames IN.forge CLIP NEW_FOLDER [fps [width height [az el]]]` to write a new sequence from the named clip regardless of display state. Use complete argument pairs for dimensions and angles. Defaults are 24 fps, 640 × 640, 32°, 18°. Limits are 1–60 fps, up to 600 frames, 1–4,096 pixels per axis and 2,097,152 pixels total per frame. Files begin at `0000.png`. Frame i samples i/fps seconds. The count is ceil(duration × fps), excluding the endpoint. Camera fitting uses a common envelope sampled at 17 times. Very fast excursions can still leave that frame. For example, run `./joltcad frames examples/character.forge wave WaveFrames 24 720 800 19 10`.

### Headless previews

`joltcad render IN.forge NEW.png [width height [azimuth elevation]]` writes a new opaque RGB PNG. The defaults are 1280 × 960 and angles 32°, 25°. Dimensions are integers from 1 through 4096 with a combined limit of 8,388,608 pixels. The output path must be unused. Camera parameters apply to this image only.

MCP calls can include `"preview":[32,25]` to return one 640 × 512 PNG with the text response. Omit it for text alone. Use `"code":"stats"` with a preview to inspect the current model without edits.

| View | Azimuth, elevation |
|---|---|
| Front | 0, 0 |
| Right | 90, 0 |
| Back | 180, 0 |
| Left | -90, 0 |
| Top | 0, 90 |
| Bottom | 0, -90 |
| Default | 32, 25 |

Orthographic projection preserves parallel lines. Azimuth in degrees starts on −Y and turns toward +X. Elevation ranges from −90° to +90° above the XY plane. Each preview fits the projected scene into 81% of the limiting dimension. Compare dimensions with `inspect` because this automatic fitting changes pixel scale across views. An empty scene displays the background alone.

### Appearance and limits

The CPU renderer uses interpolated normals, two-sided shading, an upper-left key light, a cool rim, soft shadows and screen-space ambient occlusion. It samples repeating base-color textures bilinearly in linear RGB with UV (0, 0) at the upper left. A highlight rolloff and sRGB encoding finish the image. Metallic and roughness control approximate reflections. The backdrop, lights and ground shadow are preview-only. Lighting, shadows and tone mapping can differ in Blender. For final material judgments inspect the exported GLB under the intended lighting.

Navigation uses a lower-resolution draft. After a short pause the full frame replaces it. Final views use 2 × 2 supersampling through 2,097,152 output pixels and one sample per pixel above that threshold. Very fine textures can alias and screen-space occlusion can miss hidden geometry. Preview cost grows with overlapping geometry, texture sampling and image area. No preview step changes mesh resolution or exported textures.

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
| Optional RGB texture | Embedded lossless 8-bit sRGB PNG, multiplied by linear tint after decoding | Packed image texture. Verify with Material Preview or Rendered shading. |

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
