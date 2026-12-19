# Roblox Studio delivery

JoltCAD targets general game meshes. Roblox's [general mesh rules](https://create.roblox.com/docs/art/modeling/specifications) allow **20,000 triangles per individual mesh**. A 20,000-triangle mesh passes unchanged. Two such meshes in a model also pass unchanged. Avatar bodies, accessories and cages have their own requirements. JoltCAD does not certify Marketplace eligibility.

## Export in one request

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

## Import once and move as a unit

1. Open the destination place. Choose **File → Import** and select the GLB. Use the general model workflow and keep the hierarchy. The [Studio importer](https://create.roblox.com/docs/studio/importer) supports GLB.
2. Set **Scale Unit** to **Meters**, leave **Merge Meshes** off, keep children and imported pivots enabled. Disable **Upload to Roblox** for local inspection. Use a custom rig for Pip. Review any warnings before importing.
3. The parent Model holds aligned MeshParts. Select the Model to move the assembly by its pivot. Retain the separate pieces so each stays within budget. Verify orientation, bounds, lighting, seams, collision and motion. Check scale against [Roblox's unit reference](https://create.roblox.com/docs/physics/units). One stud corresponds to 0.28 m under the standard conversion.
4. For fixed scenery keep the parts anchored. If a multi-piece static prop should move as one physical assembly, select only the freshly imported Model in edit mode, inspect the included `WeldStatic.luau` and run it in the Studio Command Bar. It chooses the PrimaryPart or largest part by size magnitude, anchors that root, welds all others to it and unanchors them in one undo recording. It rejects rigs, constraints and non-mesh parts. Only unanchor the root if physics is intended. Skip this step for skinned assets.

The exporter is local. It never inserts into an active place, creates asset IDs or publishes. `Import.txt` travels with every export. `manifest.json` records the source-to-part mapping, triangle/vertex counts and base-color factors in **linear** RGB, metallic, roughness and image name. `Texture001.png` and subsequent files are the individual color images before tint and any separate roughness, metalness and normal maps. The manifest lists filenames under `texture` and `maps`. Check each assignment in Studio and use these for repair. For a pre-tinted base map use `unwrap` before delivery. See [Roblox texture specifications](https://create.roblox.com/docs/art/modeling/texture-specifications). JoltCAD supports one material per mesh, opaque albedo, scalar or mapped metalness and roughness and tangent-space normals. It does not transfer arbitrary Blender shader nodes or guarantee the same appearance under different lighting.

## What happens above budget

The limit is an integer in 128–20,000. Each input must pass the local edge, triangle and UV checks. The exporter works on a separate copy of the geometry plan. Under-budget meshes keep their buffers. For an oversized mesh it recursively cuts across local coordinate planes between existing vertex coordinates. It interpolates exterior positions, normals and UVs and triangulates opposing internal caps, including contours with holes. Children retain the object's transform and material. Names acquire `_Part001`, `_Part002` and so on. Caps and new exterior triangles count toward the limit. Smooth skin weights are evaluated for the new vertices from the source binding. Inspect bends at cut boundaries.

The example torus goes from 36,864 triangles to 43,008 in three sealed pieces, largest 19,584. Splitting avoids intentional simplification but increases triangle count and can increase draw calls, collision cost or visible seams. Internal caps should stay hidden. For runtime savings, simplify explicitly with `decimate` or `character` before splitting. Keep the detailed source.

Each piece must fit within 2,048 studs on every world axis. For unbound meshes JoltCAD also checks the scaled local axes, so rotating a long beam cannot hide an oversized dimension. Bound meshes use world-space rest positions. Preflight checks these positions after splitting and rejects triangles that collapse from rounding far from the origin.

Failed topology checks, an unsuccessful sealed partition, zero thickness, more than 65,535 vertices per piece, split name collisions and object suffixes `_Att`, `_InnerCage` or `_OuterCage` also reject delivery. See the [artist onboarding limits](https://create.roblox.com/docs/onboarding/artists). A failure leaves the source intact. Repair the named mesh, separate its components, reduce its detail or change scale as appropriate. Geometric audits cannot exclude every intersection, interior face, bad collision shape or Studio-specific rejection.

All folder writers (`studio`, `uvkit`, `frames`) stage files together, allow up to 1 GiB of file contents per export, and require an unused destination. Session names use at most 128 ASCII letters, digits, dots, underscores and hyphens, with no leading dot or directory separator. Use the direct CLI for other destination paths.
