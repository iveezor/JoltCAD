# JoltCAD 1.1.0 · AI modeling API

This document is self-contained. Give a new agent the first section for a quick start. Read the reference sections when an operation needs precision. Everything in this file targets the implemented Rust release. Production proposals live separately in PLAN.md.

## Start here

JoltCAD builds textured game meshes, rigs and animation clips. Work in meters, right-handed Z up, front toward −Y. Name every part. Send one `joltcad` MCP call per coherent edit. For a new build, send `start BATCH`. Otherwise send `workspace` alone first. If either reports `project=ask`, ask the user whether to continue the named project or start a new one. Wait for their reply. Only then send `project continue` with the returned revision or `project new` alone. For a blank file you can start immediately. Use `stats;list` to inspect an unfamiliar scene. Keep the returned `rev` for the next write.

After all edits, previews and final checks for the entire request, call the `joltcad` MCP tool once with `{"code":"done"}` before reporting completion. Never send it between steps. If abandoning the task, send `{"code":"cancel"}` instead.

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

### First result in one call

For an early proportion check, send `{"code":"start box seat 1 .6 .1;bevel seat .02","preview":"quick"}`. The 320 × 256 draft uses interactive shading at [32,22] with fewer shadow samples. Use the full preview for final appearance. The session remembers one committed preview up to 1 MiB. Changing the scene or preview parameters forces a new render. Trials and reference comparisons always render separately. Repeated checks reuse topology validation while still applying the requested triangle budget.

A fresh build can use `{"code":"start kit arch portal palette=dusk;fx glow gate 0 0 0;lighting studio 18","preview":[18,12,0,1.5]}`. The server checks for a blank document under the write lock and appends `require`. This works with any ordinary edit batch. It cannot replace a document or run standalone operations. If the user confirms an existing project, drop `start` and include `require` in your normal revision-checked edit.

The hall recipe is described under Modular game environments. For the other three kits use `kit ID tower|portal|bridge [at=x,y,z] [yaw=degrees] [scale=1] [palette=dawn|jade|dusk] [accent=RRGGBB]`. Options use literal `key=value` tokens in any order. Tower takes `tiers=2` (1–4). Its foot has radius 2.5 m with a floor at 0.6 m and tiers 2.4 m tall. Portal takes `radius=1.5` (1–5 m) and faces −Y. Its opening spans twice the radius with an apex 2 m plus radius above the base. Bridge takes `spans=2` (1–6). Its deck runs along X at height zero with length 5 m per span and width 2.6 m. Piers descend 2.4 m. Scale 0.05–100, rotate around Z and translate, in that order. Default origin and yaw are zero. The default palette is dawn. Use a new ID of up to 32 characters. The kit adds named `ID.*` parts, links and five materials. An occupied part or material prefix aborts the batch. Edit generated parts with ordinary commands and inspect actual IDs with `list ID.`.

### Review a design

Initialization and the tool description contain a short art checklist. Ask for `help craft` or one area with `help model`, `help acting`, `help clarity`, `help map`, `help mascot`, `help texture`, `help trim` or `help pbr`. MCP edits and trials can append tips for a mesh above 20,000 triangles, a looping track whose explicit end pose differs from its start, or effects hidden in Solid. The loop test compares absolute quaternion dot below 0.99999 or translation over 1 mm, allowing root travel. Tips leave the scene untouched. Revision and accept tokens stay on the first line.

Use `{"code":"stats","preview":"model"}` for one 640 × 512 PNG. The upper row shows orthographic front and right silhouettes without shadows or effects. The lower row pairs a solid three-quarter view with the saved lighting mode from the same direction. Studio perspective and effects may change the framing. The pose follows `pose`, or samples `play` at zero. A model sheet requires geometry. A failed preview rolls back the edit.

Block in large shapes first. Check whether gaps, limbs and the outline still read at thumbnail size. Inspect extreme poses before committing texture detail. Keep enough geometry around joints. Separate a silhouette problem from a surface problem by comparing the two rows. This follows the stages in [Blender Studio's Rain project](https://studio.blender.org/training/stylized-character-workflow/5d528ea95621b81baba49741/).

### All verbs at a glance

Brackets mark optional values with defaults. Supply values only. Choose one of the alternatives separated by a vertical bar. Full construction rules and triangle counts are under Geometry reference.

```text
text id width height depth WORDS_WITH_SPACES (Inter, XY, extrusion Z)
mesh id x,y,z,u,v ... / i,j,k ... (closed, zero based)
leaf id length width fold arc [steps=16]
sweep id radiusX radiusY twistDegrees sides x,y,z x,y,z ...
box id x y z [bevel=0 [segments=3]]
cylinder id radius depth [sides=32]
cone id bottom_radius top_radius depth [sides=32]
sphere id radius [sides=32 [rings=16]]
torus id major_radius minor_radius [sides=48 [tube_sides=12]]
extrude id depth x,y x,y x,y ...
lathe id sides radius,z radius,z ... (ascending z)
tube id radius sides x,y,z x,y,z ...
taper id z,w,d[,x,y] z,w,d[,x,y] ... (ascending z)
loft id z:x,y:x,y:x,y z:x,y:x,y:x,y ... (ascending z, matched simple rings)
subdivide id [levels=1 [crease=180]]
catmull id [levels=1 [crease=180]]
decimate id target [polish=1]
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
strain clip second [max_percent]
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
camera id eyeX eyeY eyeZ targetX targetY targetZ lens_mm sensor_mm width height [EV]
cameras [id]
bake low high size cageMeters [padding=4] (project tangent normals to low UVs)
maps mat normal.png rough.png metal.png (use - to omit a channel)
wear mat seed size amount (seeded brushed wear on plain material)
paint id mat
uv id u v [du dv] (relative)
bevel id radius [segments=3] (convex solids, 1..16)
deform id bend|twist degrees (along local Z)
shade id angle_degrees (0 flat)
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
help [command] (also preview/run/view/workspace/workflow/shots/mcp/game/motion/atlas/optimize/effects/craft/model/acting/clarity/map/mascot/texture/trim/pbr/mossbell/camera)
unwrap S [size=1024 [padding=4]]
paintmap S texture.png [padding=4 [size]]
seamcheck S [max_delta]
trim S|@id material row rows [repeat=1 [padding=2]]
uvflip id u|v|both [island index...]
play clip
pose clip second
rest
glb_check [panels=SECONDS|panels=off]
studio_check [limit=20000]
Session commands (alone)
workspace
project continue|new (MCP only, continue needs rev)
build NEW.forge SOURCE.jolt
trace camera NEW.png samples seed [lightRadius=.1]
lod selector NEW_FOLDER targetTris ... (static GLBs)
shots folder fps width height t,az,el,zoom[,panX,panY] ...
start batch... (MCP only, blank project + automatic require)
trial batch... (preview edits without saving)
accept token (MCP only, save last draft on its original revision)
source [offset]
export name.glb [clip|@pack] [panels=SECONDS|panels=off]
studio folder [limit=20000 [clip|@pack]]
uvkit S folder [size=1024 [padding=4]]
frames clip|fx:SECONDS folder [fps=24 [width height [az el]]]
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

For world-scale projects use the file as a shared source and send compact edits to named parts. A document may be 4 MiB while the maximum size of a single `code` argument stays at 64 KiB. A compact `stats` or `require` request can inspect the full scene. For a new generated model, use `build` to avoid splitting large sources across requests.

## Exact wire and file contract

### MCP

Launch `joltcad mcp PATH.forge` once as a local subprocess. Direct stdout is reserved for one UTF-8 JSON-RPC 2.0 object per line. Negotiate MCP 2025-11-25 via `initialize`, send `notifications/initialized`, then `tools/list` and `tools/call`. Compatible basic requests also accept versions 2024-11-05, 2025-03-26 and 2025-06-18. Supports `ping`. There is one tool and no HTTP port, remote service, prompts, resources or script interpreter. Requests execute serially. No cancellation of an active mesh computation. EOF stops the process.

```json
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"joltcad","arguments":{"code":"stats;list"}}}
```

**Task lifetime.** The first ordinary tool call opens a task for this connection and file. Pauses, failed edits and retries keep it open. End it with `{"code":"done"}` or `{"code":"cancel"}` alone. These MCP controls are idempotent and cannot be batched or combined with other arguments. They return `rev=HEX task=done` or `rev=HEX task=cancel` using the last session revision, without reading the file, editing it or changing undo history. Neither interrupts a running computation. Disconnecting ends only that client's task. Discovery, ping, workspace and project selection do not begin a task. Before the first document load the revision field on a finish reply is `none`.

| Argument | Type and effect |
|---|---|
| `code` | Required string, ≤65,536 UTF-8 bytes. Empty input returns stats. One batch or one standalone operation. |
| `rev` | Optional string of 16 lowercase hex digits from the last response. Equality precondition checked against current document text before execution, including reads. Required for clear, undo and replace. |
| `replace` | Boolean, default false. With true, compile the batch from an empty scene, discard old history on success and commit only new edits. Requires at least one edit. Back up the old source first. |
| `preview` | Optional `"quick"` for a 320 × 256 orbit at [32,22], `"review:CAMERA"` or `"review:CAMERA:reference.png"` for a comparison strip (see Saved views), `"model"` for a model review, `"material"` for day, dusk and data maps, `"view"` for the saved viewpoint, `{"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}` for a fixed camera, or [azimuth, elevation] in degrees or [azimuth, elevation, seconds] with a finite, nonnegative time. Use [azimuth, elevation, start, end] for four equally spaced samples on a 2 × 2 sheet, left to right, top to bottom, including endpoints. Require 0 ≤ start < end. Otherwise time defaults to zero. Adds one opaque PNG, 640 × 512 except for quick and comparison strips, after staging and before publication. Default is text only. Invalid angles or time cancel the batch. |

A successful scene call returns `result.content[0].text` containing `rev=HEX` and either query output or stats. The optional second block has `type=image`, `mimeType=image/png` and base64 `data`. Render this using the client's image channel. Feeding base64 back as plain text is wasteful. Tool failures return `isError=true` with text. RPC errors include −32700 for bad JSON, −32600 for invalid requests, −32601 for unknown methods and −32602 for unknown tool. Use string or integer request IDs. Omit the ID for notifications, which do not execute edits. Keep each frame within 1 MiB including the newline. An oversized line is discarded through the next newline with error −32600. The session stays open. Don't assume a timed-out write failed. Read the revision and source before replaying a relative operation.

### CLI

Run from the application directory. On Windows, substitute `.\joltcad-cli.exe` for `./joltcad` and keep `JoltCAD.exe` for the graphical viewer. On macOS, use the executable launcher beside the app. Every platform starts each new window in a fresh blank file under `~/JoltCAD/Projects` unless given a specific scene. Explicit paths are relative to the caller's directory. Use `cargo build --release --locked` for source builds.

| Command | Meaning |
|---|---|
| `./joltcad` | Create a fresh project in a new viewport. Select File → Open demo to load the car. |
| `./joltcad gpu` | Probe the hardware adapter with a visibility and shadow draw. |
| `./joltcad update [--check]` | Official downloads only. Verify the release record and stage an update for next launch. With `--check`, check availability without downloading the package. |
| `./joltcad workspace` | Print the active project path, or the headless path if no window is open. |
| `./joltcad view [SCENE.forge]` | Watch the named document or start a fresh one. |
| `./joltcad mcp [SCENE.forge]` | Persistent local standard I/O server. Follows the last focused window unless given a path. |
| `./joltcad run SCENE.forge [--rev HEX [--replace]] CODE` | One session request. Quote the code as one argument, or use `-` to read stdin. Prints the text result. Errors go to stderr and exit nonzero. |
| `./joltcad build NEW.forge SOURCE.jolt` | Validate and create a new project. The CLI accepts `-` for UTF-8 commands on stdin. |
| `./joltcad shots IN.forge NEW_FOLDER fps width height KEY KEY ...` | Render a camera sequence using saved playback and lighting. See Camera sequences. |
| `./joltcad render IN.forge NEW.png [width height [azimuth elevation [seconds]]]` | Output a new file. Defaults 1280 × 960, 32°, 25°, time zero. |
| `./joltcad export IN.forge NEW.glb [clip\|@pack] [panels=SECONDS\|panels=off]` | Write the whole evaluated scene with selected animation(s) or all by default. No existing file is overwritten. |
| `./joltcad studio IN.forge NEW_FOLDER [limit [clip\|@pack]]` | Partition for Studio and write a local delivery folder with one GLB per clip or one static GLB. Studio mode or attached effects add Effects.json and the native effects importer. |
| `./joltcad uvkit IN.forge 'S' NEW_FOLDER [size [padding]]` | Write aligned UV painting references for a selector. |
| `./joltcad frames IN.forge CLIP NEW_FOLDER [fps [width height [az el]]]` | Render a camera-stable PNG sequence. Use fx:SECONDS instead of a clip name for timed effects with the current scene playback. |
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

Scene limit is 32,768 objects, 2,000,000 displayed triangles including copies, 512 materials including default and 96 MiB of unique decoded texture bytes across named materials (one byte per roughness or metalness pixel, three for color or normals). Input documents hold at most 4 MiB and 65,536 nonempty commands. Query text within a batch is limited to 32 KiB. Edits are staged on a copy of the object and material tables. Existing geometry and textures are reference-counted. An ordinary copy detaches when edited. Explicit links follow their source mesh. Material updates by name propagate to all users. Successful edits append a normalized line to the scene with a reserved `// forge:batch` marker. The marker occupies its own line. For sources without a trailing newline, a second reserved line `// forge:no-eol` lets undo restore the exact text and revision. Read-only scenes reject edits. On Unix, new scene files default to owner-only access and edits preserve existing mode bits subject to the process umask. Queries and input comments are omitted from new lines. Human-authored comments elsewhere remain. A hand-written file is a replayable program. Keep session-only commands out of it.

The document is the authority. Cooperative writers use a sibling `.forge.lock` advisory lock, compare source again before commit and sync the staged file before renaming it. A busy writer returns a retryable error. Ordinary text editors can race this protocol. Use one writer when possible. The revision is a noncryptographic FNV-1a fingerprint of the source bytes. It is neither an authorization token nor a version counter. Reverting text can restore an older revision. Keep external images immutable and version filenames because the revision excludes their contents. Changing an image in place requires reloading the session and refreshing the viewer. Use a trusted working directory, especially for imported programs and textures.

## Previewing a change

Prefix any ordinary batch with `trial` to evaluate it against the open document. Include before and after queries in the same call. The answer gives the **unchanged** revision, trial stats and query results. An optional `preview` shows the draft. This leaves scene state, saved text, undo history and playback untouched. Trial is a session prefix. It cannot wrap `replace`, file outputs or other session commands.

```json
{"code":"trial bounds bay;reshape bay box 2.4 .2 3;bounds bay;links bay;require","preview":[32,25]}
```

On MCP, an editable draft returns `accept TOKEN`. Send that exact command to revalidate the saved instructions and commit them in one undo step. No need to regenerate the batch. Only one draft is retained per connection. Another trial, a successful edit, an observed source change, switching projects, `done`, `cancel` or disconnect clears it. Queries alone have no draft. Tokens cannot authorize work on an unconfirmed project. Accept checks staged artwork against the draft. Keep existing image files immutable as described above. On the CLI, repeat the batch without `trial` using the returned `rev`. If the document changed, read the new revision and inspect the affected objects before trying again. A failed guard discards the batch. Queries and guards run at submission time and are omitted from the saved program.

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
| `delete S` | Remove matched objects and panels attached to them. Materials and world-space effects remain defined. |

### Procedural assemblies

Use `pattern src dest LAYOUT` for one independent part or `pattern kit.* dest LAYOUT` for a set. The original is placement zero. Further IDs are `dest.1`, `dest.2` and so on. For a prefix selector, append a dot and the matched suffix. For example `kit.cap` becomes `row.1.cap` with `pattern kit.* row line 4 2 0 0`. Generated objects follow the original mesh and sockets. Each has its own transform and material assignment. Pattern creation omits rig bindings, attachments and effects. Use `unlink` to detach an individual copy.

| Layout | Placement |
|---|---|
| `line total dx dy dz` | Add the nonzero step times the placement index to each source position. |
| `grid nx ny dx dy` | Repeat on X then Y, with X changing fastest. Each repeated axis needs a nonzero step. |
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
| `glb_check [panels=SECONDS]` | Report embedded panels, frozen sheets and omitted effects by ID. Defaults to zero seconds. Use `panels=off` to omit all panel quads. |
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
| `export new.glb [clip\|@pack] [panels=SECONDS\|panels=off]` | Write a self-contained binary glTF beside the document. Same basename rules as textures, with .glb extension. Requires a nonempty scene, a new name and filesystem hard-link support. Cannot combine with preview or replace. |
| `undo` | Requires current rev. Remove the last server-appended batch and replay the prefix. No redo. A hand-written source with no marker has nothing to undo. |
| `clear` | Requires current rev. Permanently empty the document, including its undo history. Default material returns. |

A successful replace starts fresh history. Undoing that first replacement empties the scene. It does not recover the pre-replace file. Use separate documents or version control for long-lived revisions.

## Mapping Blender knowledge

| Blender habit | JoltCAD equivalent or boundary |
|---|---|
| Set Dimensions, apply scale, bevel | Give box the finished dimensions and radius at creation. Keep scale at one for a circular bevel. |
| Extrude, spin, screw, skin and bridge loops | Extrude a planar outline, revolve a height profile with lathe, sweep a tube or connect matched sections with loft. There is no arbitrary edit-mode selection. |
| Linked duplicate, Array, Mirror | copy, array, radial and mirror are snapshots. Later mesh edits detach. Named materials remain shared. |
| Set Origin, Object transforms | origin, at, move, rotate and scale. A global mirror plane passes through world zero. |
| Smooth by angle, UV Mapping node, Principled BSDF | shade, uv, mat. Use a checker before authored textures. Use maps for tangent normals and per-texel metallic and roughness. |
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
taper    id z,width,depth[,x,y] z,width,depth[,x,y] ...
loft     id z:x,y:x,y:x,y z:x,y:x,y:x,y ...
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
| `taper` | Connect 2–128 rectangular rings in strictly ascending Z. Supply positive full widths and depths and optionally each ring’s XY center (defaults to 0,0). Example `taper mast 0,.8,.8 2,.4,.4,.1,0 3,.35,.35`. Uses the same capped geometry, UVs and validation as a four-corner loft. | `8 × (rings − 1) + 4` |
| `loft` | Connect 2–128 simple XY sections in ascending Z. Each section has the same 3–128 vertices in matching order and winding. Uses planar triangles with flat normals and closes both ends. | `2 × sections × vertices_per_section − 4` |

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
| `text ID width height depth STOCK_ROOM` | Centered XY lettering with extrusion along Z. Fit the bundled Inter outlines within both limits. Use underscores for spaces, up to 64 characters. Missing glyphs fail. For engraving, overlap a solid with this mesh and use `boolean solid difference ID`. |
| `kit NAME plaque⎮door⎮clock` | Front faces −Y. Use at, yaw, scale, palette and accent as for architecture. The clock accepts hour=1..12. |

Replace both lines on a copy of the workshop scene with `reshape sign.title text .49 .073 .004 STOCK;reshape sign.subtitle text .49 .073 .004 ROOM;require`. The screws, arch and lettering pivots remain fixed.

## Modular game environments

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

`reduce clip new [degrees=.08 [mm=.2 [protect_second...]]]` creates an independent editable clip with the same duration and loop mode. The destination name must be unused. Local angular tolerance is positive through 180°. Translation tolerance is positive in millimeters. Keep first and last keys on each track plus any specified timestamps, preserving both surrounding keys for off-key times. Up to 256 protected times are allowed. Split spans at the largest normalized local rotation or translation error until every source key is within tolerance. The work limit is 16 million comparisons per reduction.

`drift clip candidate [fps=48 [max_mm]]` compares clips of equal duration and loop mode at 1–240 fps, including both endpoints. The last sample uses the terminal pose before looping. It measures world displacement for every bound vertex after the joint hierarchy and skinning. The result gives authored key counts, peak millimeters, object, zero-based mesh vertex, time in seconds and sample counts. The optional positive threshold rejects the entire batch at or above the limit. The work limit is 250 million combined vertex and joint samples. Run again at higher fps for fast motion. Values between samples may be larger. Local tolerances alone cannot guarantee contact in world space.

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

### Review and join authored clips

Try this in a copy of `examples/character.forge`. The trial searches the courier's other actions, blends out of idle and checks a bend just after the cut. It leaves the original clips intact. Check the transition at game distance and use the returned accept token only when satisfied.

```json
{"code":"trial match idle 1.2 @courier;joinclip intro idle 1.2 @courier;strain intro 1.3;play intro;require","preview":[32,15,1.1,1.5]}
```

- `strain CLIP SECOND [MAX_PERCENT]` samples a time inside the clip. It compares world-space triangle edge lengths of smooth skins against rest, ignoring rest edges below 0.0000001 m. The largest absolute change is reported as a percentage, plus object, zero-based vertex pair and posed/rest ratio. An optional nonnegative tolerance rejects the batch if exceeded. At least one usable skinned edge is required. Inspect deformation and weight painting at the named location. A clean sample cannot rule out intersections or problems at other times.
- `match SOURCE CUT TARGET|@PACK [FADE=.2 [FPS=30]]` is read-only. CUT is in seconds inside a keyed source. A pack excludes the source. An explicit clip may match itself. Unkeyed targets and clips shorter than FADE are skipped. Search starts at zero on the FPS grid. One-shots include the last valid start at duration minus FADE. Loops exclude the duplicate end. FADE is 0.01–10 seconds and FPS an integer 1–60. Narrow the pack or lower FPS if the search exceeds 4096 poses or 524288 joint samples.
- The lowest score wins. It averages per joint the squared distance of root-relative positions, squared difference of world travel, and rotation and turn differences (each 1 minus the absolute quaternion dot). Motion uses a 100 ms window, shifted back at the end or shortened for a shorter clip. Exact ties prefer pack order then earlier time. The score ranks this rig's candidates, with no universal passing threshold.
- `joinclip NEW SOURCE CUT TARGET|@PACK [FADE=.2 [FPS=30]]` repeats the search and writes a fresh one-shot. It preserves the source up to CUT, then crossfades its continuing pose into the matched motion with smoothstep easing, spherical rotation interpolation and linear offset interpolation. During the fade a finished source holds its end. The fade has at least four intervals. Target root translation is rebased at the cut and accumulates stride across the wrap. A one-shot runs to its end, a loop runs one full cycle from the matched phase. The result must fit 3600 seconds and 65536 keys, with at most 65536 inputs per target track. Earlier keys remain editable in the original clips. Export NEW directly or add it to a pack.

This is an offline adaptation of [Epic's pose search approach](https://dev.epicgames.com/documentation/en-us/unreal-engine/motion-matching-in-unreal-engine). Search the actions that make sense for the shot. Preview contacts, foot drift, root direction and loop seams. The tool has no runtime trajectory predictor or foot constraint solver.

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

| Control | Effect |
|---|---|
| Middle or left drag | Orbit around the model |
| Shift + middle drag or right drag | Pan |
| Wheel or Ctrl + middle drag | Zoom, 0.05× to 40× |
| Numpad 1, 3, 7 | Front, right and top in orthographic view. Hold Ctrl for the opposite side. |
| Numpad 5 or P | Switch between perspective and orthographic projection |
| V | Recall the saved viewpoint |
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

`camera ID ex ey ez tx ty tz lens sensor width height [EV]` stores a named Z-up perspective view. Eye and target are in world meters. Lens and horizontal sensor width are in millimeters. The horizontal field of view is twice atan(sensor / (2 × lens)). Set EV between −12 and 12. Use `cameras` to list IDs or `cameras ID` for JSON. The live viewport remains independently controllable.

```sh
./joltcad render examples/workshop.forge Close.png close
./joltcad proof examples/workshop.forge Close.png --camera close --check
./joltcad run examples/workshop.forge 'trace close Offline.png 16 17 .12'
```

Use `proof` with `--camera ID` to compare a full-resolution 8-bit RGB PNG against that camera. The dimensions must match. Omit `--check` to open the interactive comparison. Without a camera name, proof still reads the original Studio capture pose.

The standalone session command `trace CAMERA NEW.png SAMPLES SEED [RADIUS]` writes a new sibling file. It uses a CPU triangle hierarchy, up to three surface interactions, a sky and sun from the scene clock and disk sampling of local lights. Radius is in meters, default .1. Use 1–256 samples per pixel and at most 64 million samples total. It renders meshes at time zero. Panels, animated effects and emitters are rejected. Expect noise at low sample counts. Shading and exposure response differ from Studio.

In MCP request `"preview":"review:close"` with an edit, trial or query. The strip shows the accepted scene, proposed scene and four-times-amplified RGB differences. Each tile preserves framing up to 512 pixels on its longer side. Use `review:close:reference.png` for an opaque sibling reference with matching aspect ratio. Align the camera first. The report counts pixels differing by more than eight code values on any channel. It also lists up to 16 changed object IDs, mesh reuse, geometry checks and review time. Part changes cover object placement, geometry and materials. Lighting or animation can change pixels independently. The accepted image is cached per session and camera. Candidate images are rendered in full to cover changed shadows and reflections. The difference score measures change, not artistic quality.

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
- The effect image budget is 96 MiB for original PNG bytes plus decoded RGBA, separate from mesh texture storage. Uses of the same basename share one image. The Studio package copies the original PNG bytes, including any embedded metadata. Keep images beside the scene for replay and undo.
- Geometry queries cover the underlying meshes. Plain `export` includes mesh materials, skeletal animation and static panel snapshots. Use `glb_check` for an effects inventory. Send `studio Delivery` alone to include the effect data and original images. For a persistent Studio import, set image IDs accessible to the destination experience. The local preview can run without them. Check the Studio result before publishing.

### Check a visual cue

Give the player a clear focal point. Stage a small lead-in, legible impact and quieter tail. Following [Riot's visual hierarchy principle](https://www.leagueoflegends.com/en-us/news/dev/clarity-in-league/), compare the important effect against nearby distractions. In `examples/starwell.forge`, try the following draft.

```json
{"code":"trial fxcheck veil.* .6 18 12;fxfocus veil.* west.* .4;fxcheck veil.* .6 18 12","preview":[18,12,.2,1]}
```

`fxcheck PRIMARY [SECOND=0 [AZ=32 EL=25]]` compares three 224 × 144 renders with the same camera, bounds, emitter seeds and playback time. It needs Classic or Studio mode, a matching ID or prefix with `*`, a nonnegative time and elevation from −90 to 90 degrees. For each group the tool removes just those layers and measures how much the full shot changes. Support includes all remaining effects, including panels. Changed pixels count when the sum of absolute sRGB byte differences is at least 24. `primary_px` and `support_px` count those pixels. `primary_delta` and `support_delta` sum their differences. `unseen` means no primary pixels passed the threshold, `support-dominates` means the other layers have the higher total, otherwise `primary-leads`. Large background panels can dominate this measure. Check the actual preview from the player angle before deciding.

`fxfocus PRIMARY SUPPORT [FACTOR=.35]` protects the primary group and multiplies selected supporting beam and wave opacity, light brightness and particle emission rate by the factor (0.01–1, minimum 1 particle per second). Select by exact ID, `prefix*` or `*`. Panels and holograms keep their artwork. Missing primary or no eligible support fails the batch. Repeated edits compound. Preview a trial before accepting it.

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

The temporary model is marked `Archivable = false`. Its geometry and local image references are for visual inspection in this editing session. **Preview does not save assets for play or publishing.** Remove the model or undo the insert. For durable assets use [Studio's native importer](https://create.roblox.com/docs/studio/importer) and the [effects workflow](docs/bridge.md). Map permanent images before applying them. Test the motion player in Play mode.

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

Normal textures use glTF normalTexture. The metallicRoughnessTexture stores linear roughness in green and metallic in blue. Importers derive tangents from the mesh and TEXCOORD_0. The Studio manifest records the separate normalMap, roughnessMap and metalnessMap files. The latter two include their scalar factors. Check map slots after native import and verify them in Play. Studio preview uses temporary images and can report a fallback when the engine cannot allocate a surface.
