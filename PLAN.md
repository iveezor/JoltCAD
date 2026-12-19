# JoltCAD · engineering and production plan

## 1.1.0 · Combined release target

The [release notes](RELEASE.md) list the implemented scope. Run `tests/release_smoke.py` with Pillow alongside the real SDK smoke test on every extracted desktop archive. Compare exports under matching cameras and score tool-blind before making productivity claims. The workshop is a regression fixture. It is separate from the external Sundown benchmark. Native Studio import, Play performance and matching quality against Blender still require independent evidence.

MCP includes design cues for visual navigation, linked architecture, character variants, registered image editing, trim sheets and surface response. The [Mossbell example](examples/mossbell.forge) combines editable geometry, embedded image artwork and reusable motion. Your AI client handles external image generation. See the [command measurements](benchmarks/recipes/README.md).

## Historical build · 0.11.0

Review the shape of a model, measure skin stretch, find a transition in an authored clip pack and compare the visual weight of effects in a fixed shot. These local tools give the AI concrete feedback. Runtime motion controllers, automatic foot locking and training a model remain outside this release.

## Historical build · 0.10.0

Rust builds linked architectural kits and layered effects. MCP can start a checked blank build in one call, preview four times together and accept a draft by token. See [measurement notes](docs/fast-workflow.md).

## Historical build · 0.9.0

A launch creates a blank project. MCP follows the focused viewport and guards existing files. Hardware visibility and shadow passes share the existing shading pipeline. Linked assembly patterns and rectangular lofts reduce repetitive instructions. GLB exports include embedded still panels, with a preflight for unsupported live effects.

## Historical build · 0.8.4

Motion retains viewport resolution up to the renderer's pixel limit. Geometry and effect layers render in parallel. `build` validates generated files atomically. `shots` reuses one scene and reference frame across a camera track.

## Historical build · 0.8.3

Each MCP client keeps its task active across planning gaps until it sends `done` or `cancel`, or disconnects. Other clients on the same file finish independently.

## Historical build · 0.8.2

A green **Jolting...** pill and soft edge glow show local tool activity. The viewport reuses the stationary scene and redraws the controls and narrow edge strips.

## Historical build · 0.8.1

The desktop tracks MCP connections per document. A small animated outline shows connection and tool activity without rerendering a stationary model.

## Historical build · 0.8.0

The first local editing pass supports named planar loops, guarded offsets, matched concave lofts and unsaved trials. Linked meshes and typed positional sockets handle repeated parts. Skin corrections and clip reduction have explicit inspection commands. See [API.md](API.md) for the implemented scope.

Next tests should cover nonplanar selections, rigged contact targets and export budgets. Check world-space drift on faster actions before choosing tolerances. A smaller key count alone does not measure runtime performance.

## Historical build · 0.7.0

The [desktop preview](RELEASE.md) adds a calibrated perspective camera, Studio material previews and [native frame comparison](docs/agent-import.md#compare-with-the-roblox-engine). Recorded performance results below are from earlier versions.

The project is now JoltCAD. The [migration guide](docs/contract.md#migrating-a-03-project) covers the executable, MCP name, Rust crate and existing documents. [R42 Sunburst](examples/racer.forge) opens in a new installation. [Pixel Purr](examples/arcade.forge) provides a complete small environment and a [repeatable test of placing 24 lights](docs/marquee.md).

The 0.4 film compares an array instruction with one request per newly placed light. The array took 1.214459 ms versus 19.781546 ms for 24 requests, using 91 versus 2,369 tokens of JSON-RPC messages in this test. The result measures edit time and text traffic on one machine. It does not predict the price or overall time of generating a model. The original 0.3 benchmark below retains the prior tool name and scene hash.

## Historical build · 0.3.0

The [current release](API.md) supports 32,768 objects, 512 materials, two million triangles, four MiB of document source and 65,536 commands per file. MCP batches retain their 64 KiB input limit. Keep a compiled scene open. Reuse its revision and send the specific edit. The [migration notes](docs/contract.md#migrating-a-02-project) explain how to reopen 0.2 scenes.

[Sunward Reach](examples/sunward/) exercises the engine with 13,398 mesh instances and 686,718 triangles. The [measurement script](examples/sunward/measure_world.py) applies one material replacement, checks revision and undo, compares GLB instances, and reports the [original run](examples/sunward/benchmark.json). The seven-token source instruction changes 1,037 instances (57,992 triangles). The measured outgoing MCP request costs 51 tokens and its reply costs 47 tokens using o200k_base. A warm edit including persistence takes 6.826 ms median and 7.623 ms p95 over 20 trials on the development host. The time excludes model inference, scene loading, preview rendering, GLB export and undo. This measures an edit to a shared material. It does not measure the cost of generating a world.

The film and flight demo use a separate renderer with lights, water, atmosphere, cameras, presentation effects and a custom material pass. Those effects do not transfer in a GLB. A shippable game also needs draw-call budgets, occlusion, streaming, collision and target-device tests. Studio live import is unverified.

## Historical build · 0.2.0

[API.md](API.md) specifies the running application. It produces static props and skinned game characters, with a persistent MCP tool, embedded Rust API, headless CLI, replayable documents and an optional X11/XWayland viewport. It adds smooth subdivision, seam-aware reduction, UV packing and albedo transfer, weighted joint hierarchies, named animation packs and local GLB delivery to Roblox Studio. Operate on meshes in meters. Preserve the detailed source before any lossy edits.

The default general Studio budget is 20,000 triangles per mesh. Split for exterior detail or explicitly simplify to reduce draw calls. Studio delivery omits automatic publication. The remaining acceptance work includes a live Studio import in a dedicated test place, scale and texture verification, playback of all clips on one rig, collision and streaming checks, and measurements on target client hardware. The test asset is a custom character. Marketplace avatars require separate evaluation.

### Measured 0.2 behavior

[Local MCP samples](docs/measurements-0.2.txt) and [embedded Rust samples](docs/in-process-0.2.txt) were collected on the workstation below. Times exclude model inference and Studio import. A pose edit records the playback command. Rasterization is timed separately. The 3-clip job writes 3 GLBs and supporting files to a new local folder.

| Operation | Median | p95 | Trials |
|---|---:|---:|---:|
| Embedded Rust edit, no persistence | 0.0076 ms | 0.0085 ms | 1,000 |
| Two local edits batched with persistence | 0.0662 ms | 0.1135 ms | 200 |
| Same edits separately | 0.1457 ms | 0.1943 ms | 200 |
| Set a courier pose | 0.0736 ms | 0.0872 ms | 100 |
| Preview the courier at 640 × 512 | 40.6154 ms | 43.8807 ms | 20 |
| Export the courier's Studio pack | 11.4930 ms | 11.5631 ms | 10 |
| Plan and validate the 36,864-triangle split | 21.4867 ms | 22.0422 ms | 20 |

Using `o200k_base`, tool discovery costs 215 tokens, full help 691, `help game` 70 and `help studio` 22 including response text. The courier's 103 key statements require 1,410 source tokens. Expressing the same keys as 25 tracks requires 1,045, saving about 26% of motion source tokens. A small request can be slower to generate than to execute. Keep reference images on disk, use compact status results and avoid repeating full help. These measurements do not establish general speed or quality advantages over Blender.

The source of truth is a program yielding f32 triangle meshes. Blender scenes can contain editable curves, quads, constraints, simulations and material graphs outside this representation. Support for the same concepts helps an agent apply familiar techniques. No private training data is transferred and parity across arbitrary assets remains unverified.

## Why this architecture

1. **Keep the modeling state next to the tool.** An AI host that can link Rust can own `joltcad::Scene` and invoke `batch` in its own process. See [the in-process example](examples/in_process.rs). A standard MCP host launches the modeler once and writes to its pipes using the [MCP stdio transport](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports). All geometric commands in a batch are function calls inside one process. A cloud-hosted model still incurs its own inference and client latency. No local program can merge itself into that provider's runtime.
2. **Keep the wire small.** MCP [tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) carry a single compact schema. Commands have familiar verbs and stable names. Repeated patterns, material generation, calculations, validation and model export run locally. Return IDs, bounds, counts and issues. Never return vertex buffers or image strings as prompt text. Request the image block only at review points. This follows the context-management techniques discussed in [Anthropic's MCP engineering article](https://www.anthropic.com/engineering/code-execution-with-mcp). The Forge interpreter accepts modeling instructions only.
3. **Measure document cost separately.** The MCP process retains compiled geometry, checks disk for external edits and applies a batch to a shallow copy. Each commit writes a new journal image. The viewer polls at approximately 150 ms, replays changed documents and draws independently. The viewer may skip intermediate revisions. The CLI starts a fresh process per command. Neither viewer polling nor CLI startup sits inside the MCP geometry call.
4. **Choose a representation by required result.** [boolmesh](https://github.com/komietty/boolmesh) handles triangle booleans today. Mesh normals, UV seams, shared geometry, transforms and image bytes have independent tests. Precision CAD requires a separate boundary representation with surfaces, trims, topology and tolerances. Evaluate [Truck](https://github.com/ricosjp/truck) alongside [Open CASCADE](https://dev.opencascade.org/doc/overview/html/index.html) using identical fixtures before choosing. Open CASCADE would introduce a native C++ dependency behind the Rust API.
5. **Use Blender for comparison and finishing.** Blender already supports [background execution and bpy](https://docs.blender.org/api/main/info_advanced_blender_as_bpy.html). Compare against warm, batched bpy and optimized helper functions. A comparison to repeated cold Blender launches would greatly exaggerate gains. Maintain a supported export subset, inspect it with independent importers, and keep the original editable program.

## Historical baseline · 0.1.0

Local release build on this Linux x86-64 workstation, Ryzen 7 7800X3D, 8 visible CPUs. [Raw stdio results](docs/measurements.txt) and [direct Rust results](docs/in-process.txt) are included. These measurements exclude model inference, token streaming, policy checks and UI presentation. They are observations on one machine, with a warm file cache. They do not measure a Blender speedup.

| Test | Median | p95 | Trials |
|---|---:|---:|---:|
| Direct Rust, relative edit of one radio part without persistence | 0.0079 ms | 0.0086 ms | 1,000 |
| Warm stdio protocol ping | 0.0119 ms | 0.0438 ms | 200 |
| Warm stdio, 20-object stats | 0.0259 ms | 0.0632 ms | 200 |
| Rebuild and persist 20 planks | 0.0620 ms | 0.1076 ms | 200 |
| Two plank translations in one commit | 0.0736 ms | 0.1262 ms | 200 |
| Same translations in two commits | 0.1594 ms | 0.2477 ms | 200 |
| Rebuild and persist 126-part radio | 9.6680 ms | 10.0589 ms | 30 |
| Set one radio part's position and persist | 0.0839 ms | 0.1421 ms | 200 |
| Radio topology and UV report | 2.1062 ms | 2.1903 ms | 50 |
| Radio PNG including encoding and client JSON parse | 62.8626 ms | 65.1094 ms | 20 |

The transport test uses one local Python process, compact JSON, line-buffered pipes and five warmups per measurement. Repeated edits grow history. The translation comparisons start from the same plank program but one builds more revision markers. The direct Rust test is a separate workload with 50 warmups. Do not subtract these rows to infer isolated component costs.

### Token accounting

With `o200k_base` the [20-plank program](examples/planks.forge) uses **29** source tokens and the [bpy example](scripts/bench_blender.py) uses **200**, a reduction of **85.5% for the supplied code alone**. Both produce twenty 4 × 0.8 × 0.2 planks spaced 0.9 apart with a three-segment 0.035 bevel and the requested oak color. The axis-aligned overall size was 4 × 17.9 × 0.2. The Blender script uses one Array modifier, while Forge outputs individual instances. Their topology and editing capabilities differ.

The measured tool listing costs 196 tokens, full runtime help 434, the sample edit reply 22. A first call loading all three plus the program sums to 681 tokens before provider wrappers, reasoning or images. An illustrative crossover for source alone is four similar programs to repay 630 tokens at 171 saved per program. This assumes a single cached or retained introduction, constant examples and no equivalent helper library for Blender. Real clients may resend schemas, charge cached tokens differently or use a different tokenizer. Track total tokens to an accepted asset, including repairs, images, retries and instructions. The prior speculative 70–90% across all tasks and 3–10× workflow targets are unproven.

### Optimization order

- Keep previews deliberate. Generate a few angles after a meaningful block of work. Render metadata checks immediately. A stock preview costs far more local time than a tiny edit.
- Preserve normal, UV and material data through caches. Use shared meshes and one material name per finish. Use higher tessellation where silhouette deviation matters. Keep preview quality and export resolution independent.
- Profile replay and byte copies on long sessions. Replace linear journal scans with revision-indexed checkpoints and dirty object sets if they dominate p95. Key caches by engine version, source hash, dependency versions, tessellation tolerance and texture content hashes.
- Keep the text API stable. A binary in-process command representation is worthwhile only after a profile shows parsing dominates. A binary wire format cannot by itself reduce language-model input tokens.

## Release sequence and ownership

These are future proposals. For overlapping command names, the API defines the current behavior. Each milestone can ship independently after its gate. Assign one owner per interface and integrate with shared fixtures. No agent should change a command signature without also changing the example, parser, help and test.

### A · State, reliability and agent experience

**Runtime owner** builds an immutable feature graph indexed by stable IDs. Preserve the original source, assign creation IDs independently of display names, and keep a versioned snapshot after bounded replay intervals. Add structured errors with command index, machine code, involved IDs, expected units and a suggested smaller repair. Add per-operation deadlines, cooperative cancellation, CPU and memory budgets, texture invalidation, bounded undo/redo and filesystem recovery. Isolate pathological booleans and imported files in a resource-limited worker. Keep cheap primitives in process.

| Proposed signature | Contract |
|---|---|
| `param name value [min max]` | Bind a scalar referenced by $name in later numeric arguments. Reject cycles and out-of-range changes. Rebuild dependents only. |
| `set name value` | Edit a prior parameter. Return IDs of changed bodies and diagnostics. Roll back on an invalid dependent. |
| `diff revision [prefix]` | Report added, removed and changed IDs since a retained revision, paginated. Expired revision returns a specific error and current snapshot ID. |
| `group name id...` and `parent id group` | Add an assembly or reparent while preserving world placement. Reject cycles and unsupported shear. |
| `checkpoint label` and `restore label` | Save a recoverable immutable source plus asset hashes. Restore creates a new revision. Never silently discard newer history. |

**Gate** — simultaneous client tests, crash injection before and after rename, stale revision conflicts, interrupted exports, missing textures, malformed input fuzzing and a 10,000-edit soak. Require no corrupt acknowledged snapshots. No silent format migration. Benchmark empty, 100-part and 4,000-part scenes on a fixed host. Aim for warm edit p95 below 5 ms on 100 parts, excluding PNG and expensive geometry. Fail a performance change that loses topology, texture precision or revision guarantees.

### B · Precision solids and mesh editing

**Geometry owner** benchmarks a native Rust kernel and an Open CASCADE adapter behind a common f64 interface. Store exact curves and surfaces whenever the representation supports them, keep kernel tolerance explicit and preserve analytic source when tessellating. Tag every object as mesh or solid. A request for a solid operation on a mesh fails with an explanation. Avoid silent fallback to mesh booleans. Handle topology changes by stable feature provenance or an explicit ambiguity error.

| Proposed signature | Contract |
|---|---|
| `sketch id plane origin normal xdir` | Define a right-handed planar frame for 2D entities. Reject a zero normal or parallel direction. |
| `line sketch edge p0 p1`, `arc sketch edge center radius start sweep`, `circle sketch edge center radius` | Add named analytic curves in sketch units. Preserve endpoint identity and orientation. |
| `constrain sketch kind refs... [value]` and `solve sketch` | Support coincident, tangent, parallel, perpendicular, distance and radius. Return remaining degrees of freedom, residuals and conflicting IDs. |
| `pad body sketch depth` and `revolve body sketch axis angle` | Build a closed solid from solved, nested contours. Reject crossing loops and zero thickness. |
| `cut body tool`, `fuse body tool`, `common body tool` | Perform solid set operations in world space. Preserve tool by default. Require valid closed output. Report changed faces. |
| `fillet body edges radius`, `chamfer body edges distance`, `shell body removedFaces thickness` | Apply a named feature to stable selections. Reject ambiguous, inverted or self-intersecting results. |
| `tessellate solid mesh chord angle` | Derive a render mesh with bounded local chord deviation and normal change. Leave source solid untouched. |
| `step.write body file` and `step.read file prefix` | Export or import neutral geometry with units, provenance, assembly structure and a validity report. No automatic overwrites. |
| `inset mesh faces distance`, `extrude.faces mesh faces vector`, `bevel mesh edges width segments`, `subdivide.faces mesh faces levels` | Operate on a new half-edge mesh with edge loops, face materials and per-corner attributes. Enforce budgets before subdivision. |

**Gate** — analytic volume and surface tests, profile holes, fillet feasibility, disjoint and tangent cases, stable entity naming under edits, independent STEP reimport and mesh deviation checks across scale. Publish per-fixture tolerances and unsupported cases. No precision or manufacturing claims until measurement and independent review.

### C · Appearance and viewport

**Shading owner** works in parallel with B using an agreed position, corner attribute and material schema. Keep an offscreen reference path. Add optional GPU acceleration only after pixel comparisons. Preserve the single, unobstructed viewport with no editing panels. A dropped frame can use a coarser display mesh. Never write that mesh over the export asset.

| Proposed signature | Contract |
|---|---|
| `map material channel image [uvSet]` | Color and emissive inputs in sRGB. Normal, roughness, metallic, height and occlusion in linear data space. Reject missing channels. Define tangent handedness and normal Y convention. |
| `assign object faces material` | Store face-level material slots through cuts, smoothing and export. Select cut-surface materials explicitly. |
| `unwrap.advanced object method margin density` | Generate UV islands with seam policy, measured stretch and texel density. Keep authored UVs unless a new set is requested. |
| `bake low high channels resolution padding` | Use a specified cage and tangent basis. Report ray misses, overlaps and empty tiles. Persist image hashes and bake settings. |
| `review object views preset` | Return one contact sheet and bounds under a locked camera, lights, exposure and color transform. Preserve source materials. |
| `lod object ratios...` | Generate named levels with locked seams and silhouette error, retaining the original. Reject a requested budget if constraints cannot be met. |

**Gate** — run the same assets through independent glTF validation and Blender import. Verify base-color texels, normal handedness, UV seams, material assignments, mirrored transforms and triangle budgets. Compare silhouettes and linear-light images using matched camera, view transform, lighting and resolution. Have artists review style, proportions and surface readability. Track artifacts by category. An attractive render alone is insufficient.

### D · Production release and independent evaluation

**Integration owner** maintains a held-out set of prompts for fixtures, architectural details, product bodies, patterned surfaces and stylized props. Use four matched routes where supported: stock batched bpy, bpy with reusable helpers, Forge MCP and embedded Forge. Use the same model, time budget, prompt, cameras, acceptance rubric and retry policy. Randomize presentation to reviewers. Track accepted assets per hour, cold and warm wall time, p50 and p95 execution, peak memory, wire bytes, total input/output tokens, image tokens, failure rate, edits to acceptance and human quality scores. Include failures in the denominator.

Publish a capability matrix per asset class. Keep Blender available whenever a required feature is missing or a quality check fails. Require repeatable builds, dependency and license review, locked versions, installer tests, upgrade and rollback fixtures, and a named support matrix before distribution. A production release is a decision based on those results. Neither current demos nor a single token comparison establish parity.
