# Portable interchange

Use `joltcad interchange` for file-based conversion, external checks, editable Blender exchange, offline project archives, game delivery and section loading. Each command runs on demand. It leaves the focused JoltCAD and Blender windows alone. The engine, native project format and Studio importer work without this module.

## Run a first example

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

### Optional tools

Pillow handles texture decoding, conversion and visual probes. Only `validate` and `selftest --external` need the pinned JavaScript packages and Node. Blender operations start a new background process with factory settings, offline mode and script auto-execution disabled. No command downloads tools, runs a package installer, publishes assets or sends a live editor command.

These exact opt-in installations were tested with CPython 3.12, Node 22.22.1 and Blender 5.3.1. Install dependencies once on a connected build machine. The CLI can then run offline. Use the virtual environment's Python for commands that need Pillow.

```sh
uv venv --python 3.12 target/design129/interchange-py
uv pip install --python target/design129/interchange-py/bin/python pillow==11.3.0
npm install --prefix target/design129/interchange-node --ignore-scripts --no-audit --no-fund --save-exact gltf-validator@2.0.0-dev.3.10 @gltf-transform/core@4.2.1 property-graph@3.0.0
target/design129/interchange-py/bin/python -I scripts/interchange.py selftest --external
```

Use `--node PATH`, `--node-modules PATH` or `--blender PATH` to override tool locations. The default modules path is `target/design129/interchange-node/node_modules` under the installation root. The runner checks SHA-256 hashes of all four executed distribution files and uses an isolated copy with fixed entry points. It ignores package entry points and installation scripts supplied by a model. Keep the tools and the installation directory trusted. The importer restricts untrusted resource paths and rejects URI schemes, traversal, symbolic links and special files. The Blender switches disable embedded scripts. Process isolation at the OS level remains advisable for untrusted binary files.

## Review losses and import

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

### Geometry and skinning

glTF 2.0 uses meters and Y up. The native conversion uses meters and Z up, with front toward −Y. It reads local percent-encoded resources, base64 data URIs, PNG and JPEG images, multiple buffers, sparse and interleaved accessors, normalized integers, indexed or unindexed triangles, strips and fans. Mesh instances share data through `link` where the native representation permits it. Signed TRS preserves reflections. The importer expands `EXT_mesh_gpu_instancing` transforms into linked placements with an instance-to-node map. Custom instance attributes stay in the original snapshot. Static hierarchy is evaluated to world placement and retained in the node map and snapshot. Shear is baked. Decode Draco or meshopt first. Only the default scene is converted. Custom metadata, extra UV sets, tangents, morph targets, unsupported material extensions and animation channels appear in the loss report when present.

The default native representation uses closed `mesh` parts and one named part per primitive. Normals are regenerated, including optional smooth shading. Missing or collapsed UVs receive a reported fallback. For an open surface, choose `--cages` for a native sheet or `--shell-mm 2` to generate an inward shell 2 mm thick. Check the resulting thickness and overlaps. These options are mutually exclusive.

On builds with polygon editing, `--cages` emits `polycage`, per-face `slot` assignments and corner UVs. It preserves supported static normals, vertex color, mask and auxiliary weight overrides for small parts of up to 256 triangles, within 1,200 corner commands per conversion. Coincident positions are welded. Invalid manifold edges and inconsistent winding block editable conversion. Use `--finishes` with a current optical-material build for supported alpha, emission, transmission, IOR, coat, sheen, anisotropy, volume and iridescence fields. Unsupported fields are itemized. Color tints use native 8-bit sRGB. Texture conversion decodes to RGB and splits packed roughness and metalness into scalar maps. Texture alpha, alternative UV sets and sampler changes are reported.

Rest positions use skin joints and inverse binds. A rigid bind transfers directly. Smooth weights default to a reported Gaussian radius fit. `--exact-weights` uses the current `weightbrush` command to paint each welded point, then checks every exported influence within 0.00001. It rejects more than four influences, conflicting weights on coincident seam copies, shell generation on a smooth mesh and over three million point-brush operations. The full original assignments stay in the snapshot. Linear translation and quaternion tracks on supported joints become named native clips. The importer rebases rest axes and inserts a nondeforming root when necessary. Scale, stepped, cubic, non-joint and morph animation remain in the snapshot. Rigs with unsupported rest scaling or over 255 active joints fall back to rest geometry with an explicit loss, or block in exact mode.

### Other input formats

```sh
joltcad interchange inspect Badge.obj --units mm --up Y
joltcad interchange inspect Scan.ply --units cm --cages
joltcad interchange inspect Casting.stl --units in
```

For these formats `--units` accepts `m`, `cm`, `mm`, `in` and `ft`. The default is `m`. `--up` accepts `Y` and `Z` with `Z` as the default. OBJ supports objects and groups, relative indices, simple planar polygons, UVs, normals, vertex colors and selected MTL fields including local `map_Kd`, `Kd`, `Pm`, `Pr` and opacity. STL supports ASCII and binary facets. PLY 1.0 supports ASCII and both binary byte orders, indexed faces, vertex normals, 8-bit colors, common UV names, face texcoords, object IDs and material indices. These are surface importers. Point clouds and curves need a separate meshing step.

## Validate delivery in independent tools

```sh
joltcad interchange validate Workshop/Rig.glb RigChecks
joltcad interchange validate Original.glb DeliveryChecks --against Reduced.glb --optimized --max-position .01
joltcad interchange validate Original.glb PlaybackChecks --against Playback/Model.glb --ranges Playback/ranges.json
```

For a native `deliver` bundle, `--ranges` verifies the source names, node and primitive references, material assignments, triangle permutations, vertex ownership and complete, non-overlapping coverage. It measures batched triangles under their original part names in `Delivery/SourceParts.json`. The two external readers still check the actual delivered nodes. For GPU instancing, the validator checks the original bytes and the external readers measure a portable expansion of the instance transforms. The report names the number expanded. Use the uncompressed fallback for meshopt streams.

The pinned Khronos validator checks the original glTF or GLB and its local resources. glTF Transform independently imports the embedded scene. Blender imports and measures it, re-exports `Blender.glb`, then both JavaScript tools check the returned file. `Validation.json` records versions, diagnostics, comparisons, editable losses, blockers and the overall result. Each asset directory also holds the detailed measurements, import plan and three-view comparison images. Validation errors, truncated issue lists and unexplained warnings fail the report. The sole explained warning covers target-generated tangent space on normal-mapped meshes.

Comparisons check object and clip identities, time ranges, used material slots, PBR factors and map presence, world bounds, UV and local normal moments, triangle counts, joints, weight sums, influence counts and per-joint spatial moments. Per-corner statistics tolerate seam splits and vertex reordering. For skinned meshes, world positions account for joint placement and inverse binds, including offsets in a combined assembly. The direct Blender measurement reads unlinked Principled factors. The GLB reimport checks the returned material channels. These statistical probes can miss localized changes. They check the rest mesh and clip timing, without a pose-by-pose animation comparison.

`--optimized` requires `--against`. It separates expected tessellation, sample distribution and influence-magnitude differences from errors. It keeps gates for identity, bounds, material slots, channel presence, active joints, normalized weights and timing. The default bounds tolerance is 0.0001 m with a small relative floating-point allowance. The visual check uses deterministic 160-pixel front, right and three-quarter views of opaque diffuse rest geometry with the base texture. Each view must meet `--min-iou .97` for silhouette overlap and `--max-rmse .1` for normalized RGB error on common pixels. Transparency, specular response and motion need separate review. Size counts the input and local resources independently of the visual result. A smaller file cannot compensate for a failed visual gate.

## Make a Blender edit and merge it

```sh
joltcad interchange bridge Workshop/Rig.jolt Checkout --alembic lift
joltcad interchange merge Checkout Artist.blend Review --current Workshop/Rig.jolt
```

Open `Checkout/Project.blend`, make supported changes and save a separate `Artist.blend`. Adjust an object's numeric custom properties such as `jolt_width` to change native dimensions. Keep `jolt_id`, `jolt_revision` and `jolt_material` intact. The checkout includes `Native/Original.jolt`, its dependencies, the compiled project, a GLB snapshot and a baseline capture. Revision hashes cover the source and all sibling PNGs. The optional `--current` supplies a newer native recipe for a three-way merge.

The merge updates numeric parameter tokens on supported shapes, direct coordinates on unchanged static `mesh` and `polycage` topology, unlinked Principled base color, metallic and roughness values, and named joint heads. It appends native placement commands for decomposable unskinned object transforms. Comments, original procedural commands, unrelated edits and clip definitions survive. Parameter properties do not rebuild Blender geometry during editing. Inspect the compiled result after merging.

`Diff.json` lists changes and conflicts. Success creates `Merged/Edited.jolt`, `Edited.forge` and `Edited.glb` with necessary dependencies. Changed topology, divergent seam copies, incompatible native changes, missing identifiers, unsupported transforms, shader graphs, UVs, skin groups and action curves cause review instead of recipe replacement. The review directory preserves `Edited.blend`, `Original.glb`, `Current.jolt` and source images even on a conflict. The bridge maps a defined subset of model edits. Keep the edited Blender file for Blender-only settings, lighting, drivers and other scene data.

`--alembic CLIP` also writes an evaluated `Motion.abc` for consumers that need a baked point cache. Blender reimports the cache and checks world bounds at the first, middle and last frames to 0.0001 m. `Cache.json` gives the error and losses. This path supports one armature, up to 600 frame intervals and five million sampled vertices. Keep the native source for editable rigs, materials and constraints.

## Move a project offline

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

## Deliver a game bundle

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

## Stream versioned assemblies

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

## Limits and verification

The interchange reader caps a model or single asset at 128 MiB, JSON at 16 MiB, a native journal at 4 MiB, the selected glTF scene at one million triangles and three million expanded vertices, and image conversion at 64 megapixels per job. Archive limits are 8,192 files and 1 GiB expanded. Assemblies allow up to 1,024 sections and 8 GiB of references, with a 1 GiB load limit. Each native section still obeys engine checks and the journal limit. A combined GLB must also fit the model limits.

```sh
python3 -I tests/interchange.py --engine target/release/joltcad -v
target/design129/interchange-py/bin/python -I tests/interchange.py --engine target/release/joltcad --modern --external -v
```

Use `--modern` for builds with polygon cages, finishes and weight painting. `--external` enables the pinned validator, separate glTF reader and background Blender tests. The tests use temporary files and include positive round trips, rejected stale edits, changed topology, tampered archives, missing blobs, over-budget deliveries and a visible material regression.
