# Compact GLB delivery and cost estimates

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

## Choose a profile

| Profile | Use it for | Grouping |
|---|---|---|
| `edit` | Picking individual parts in another editor | Keeps the exported node hierarchy, names, transforms, skins, materials and mesh sharing. Compacts complete vertex records within each source primitive. |
| `playback` | A character whose surfaces share a skin | Batches compatible triangle primitives by material, attribute layout, skin, bind transform and optional spatial cell. One surface can span several joints because every vertex retains its full joint and weight data. |
| `joint` | Wheels, doors, rigid armour or mechanical rigs | Batches only single-joint rigid pieces with matching material, layout, skin, transform and cell. Reads the actual nonzero joint influence at every vertex. Unbound parts, mixed weights and changes of joint within a piece keep separate nodes. |
| `gpu` | Repeated static geometry in a compatible player | Instances shared geometry with matching material and layout inside each cell. Keeps skinned parts, reflections and transforms that cannot be reconstructed exactly as positive scale, rotation and translation on ordinary nodes. Includes the original native `Fallback.glb`. |

For a wheel, bind the hub and rotor to its spindle and both caliper parts to the steering mount. The mount and spindle may share a pivot position. The `joint` profile keeps their different joints distinct. Use `playback` when a single skinned surface per compatible material is preferable to one node per rigid motion.

Batching preserves source-local coordinates. Two static nodes at different transforms keep their own matrices. Shared mesh buffers remain shared, including when just one finish needs tangent data. Independent animation targets, hierarchy parents and children, sockets, snapped parts, panel layers, blended or transmissive surfaces, multi-primitive meshes, morphs and parts carrying authoring metadata retain separate nodes. A material ID remains significant even if two finishes look identical.

## Options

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

### GPU delivery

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

## Read the bundle

- `Model.glb` contains the chosen copy. Materials, referenced images, inverse binds, joint hierarchy and clip samplers come from the native export.
- `ranges.json` maps each source node name to its zero-based output `node`, mesh label `mesh`, `mesh_index`, `primitive`, `material`, `first_tri`, `triangles`, `first_vertex` and `vertices`. A multi-material node has one span per entry in `primitives`. An instance also has an `instance` index and shares its mesh range. `source_node` identifies the original exported node. Optional `joint`, `skin`, `cell` and `kept` fields explain grouping.
- For a hit on triangle `t`, find the matching node, primitive and instance. Select the span where `first_tri <= t < first_tri + triangles`. Its local triangle index is `i = t - first_tri`. When cache ordering changed that span, use `source_triangles[i]` for the original local triangle. Otherwise use `i`.
- `manifest.json` records the profile, selection, limits, counts, required extensions, byte totals, cache estimates and measured quantization error. The GPU profile also writes `Fallback.glb` and any requested DDS files.

## Interpret the cost report

`export_cost` defaults to `playback`. It performs the selected export in memory, including optional sidecars. `model_bytes` is the resulting GLB size and `bundle_bytes` includes the map, manifest, fallback and sidecars. `decoded_binary_bytes` counts decoded buffer data, including embedded image files before PNG decompression. These figures exclude importer and driver overhead.

The first rows compare the full scene and the estimated submissions for each profile. The estimate counts one submission per remaining mesh primitive or instanced primitive. A real player may merge, split, cull or repeat draws. Actual draw counts and import time are marked unmeasured until tested separately in that player.

By default the report groups names before their first dot and sorts by object count, triangle count and name. `by=object` shows individual nodes. `filter=Blade*` limits the rows while leaving scene totals intact. Use the returned `offset` for the next 24 rows. Shared geometry and image bytes count once within each row and once in the scene total, so row totals may overlap.

`records` compares source and output vertices. `duplicate_records` counts byte-identical records. `splits` counts additional distinct records at identical positions. `geometry_bytes` includes vertex and index buffers before optional wire compression.

The summary counts all declared materials. The scene and part rows count only materials in use, with the first eight indices listed in `material_ids`. `textures` counts distinct sampled images and `slots` counts material texture bindings across source primitives.

`transformed` counts nonidentity node transforms and `instances` counts additional nodes using the same mesh definition. Of the `skinned` nodes, `rigid` counts only those whose vertices all follow one joint across every material slot. Cache misses simulate indexed vertex reuse independently of measured hardware timing.
