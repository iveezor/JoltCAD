# Designflow · parametric recipes and protected revisions

Use `scripts/designflow.py` when you want a reusable design, an approved baseline and small edits by stable ID. The optional tool runs offline with Python 3.11+ and its standard library. The native CLI builds, checks, exports and renders each candidate in a private temporary directory. It never connects to the focused window or MCP.

A portable JSON recipe describes a design. A `.jdesign` file holds its graph, references, decisions and local history. JoltCAD opens the exported `.forge`. You can also export `.jolt` commands, including verified local edit batches, or a binary GLB. A native file edited separately does not feed changes back to the recipe.

## First session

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

## Hot requests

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

### Local edits and intent selection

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

### Alternatives and repairs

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

### Revisions, variants and recovery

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

## Author a recipe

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

### Dimensions and formulas

Bare numeric lengths use `units` (default meters), angles use degrees and times use seconds. Explicit suffixes are `mm`, `cm`, `m`, `inch`, `ft`, `deg`, `rad`, `ms` and `s`. Camera lens and sensor values are always millimeters. The scalar type is dimensionless. Counts are integral. Colors are six hexadecimal digits. Booleans are JSON booleans.

Use `length`, `angle`, `time`, `scalar`, `count`, `color` or `bool` with a required `value` and optional numeric `min` and `max`. Start a formula with `=`. Numeric literals inside formulas are scalars unless given a unit. Addition and subtraction need matching units. Multiply by a scalar, divide by a scalar, or divide like quantities for a ratio. The language supports parentheses, names, `pi`, unary signs, `min`, `max`, `abs`, `mix(a,b,t)`, `sin`, `cos`, `round`, `ceil` and `floor`. Trigonometric inputs must be angles. There are no attribute lookups, imports, user functions, loops, file references or raw command escapes.

### Feature arguments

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

### Sealed libraries

Use `example library Library.json` for a working local chain. A `recipes` map contains `Name@positiveVersion` entries. Each has a `base` shape or pinned recipe, an `inputs` map of local names to types and an `args` template. Inputs also support `path` and `field` arrays. Bind them in the template with `=localName`. Types and dimensions are verified on use. Nested templates have their own closed scope.

Review a new version before running `seal Library.json Approved.json`. Sealing writes SHA-256 digests over the entry, ID and parent pin. These detect changed definitions and version mismatches. Verifying a person's identity requires a separate approval process. Import with `init New.jdesign Design.json --library Approved.json`. The library file may contain only the `recipes` map or a complete example. Conflicting pins fail. All definitions are embedded so reopening requires no library search or remote service.

## Approval gates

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

### Review images and native patches

A preview is at most 320 pixels on its longest side per tile. Add `--crop X Y W H` for a specific full-resolution rectangle, up to 524,288 pixels per tile. The comparison strip reads left to right as baseline, candidate, 4× RGB delta, and 4× delta outside the old and new visible footprints of directly changed objects and changed light owners. `--role guard` limits the fourth tile to the surrounding guard. The tool compares two native color passes to identify visible results, including occlusion. The extra pixels can include shadow, light, reflection and antialiasing differences. They are reported separately from direct GLB edits. The diagnostic is a projection, with no physical decomposition of indirect lighting.

`export DESIGN Update.jolt --base BASE_REV` emits a local batch against the exact `.forge` exported from that base. It returns the required 16-digit `native_rev`. The helper first runs the patch on a private copy, checks byte equality of the GLB and exact pixel equality for every saved view against the full target export. Keep the old native source safe. Apply only to the intended matching native document using its returned native revision, for example `./joltcad run Before.forge --rev NATIVE_REV - < Update.jolt`. Larger edits above 64 KiB, joint or clip rewrites and failed equivalence checks require a new full export. A patched native journal has its own revision even when its evaluated result matches a fresh build.

## Limits, costs and tests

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
