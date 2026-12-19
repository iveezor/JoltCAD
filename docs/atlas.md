# UV atlases and AI texture painting

JoltCAD can unwrap a selection into one square UV atlas, transfer its existing base colors onto that atlas, and prepare aligned images for painting. The image generator runs separately. JoltCAD neither contacts a provider nor sends it your files.

## A complete texture round trip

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

## Commands

| Syntax | Behavior |
|---|---|
| `unwrap S [size=1024 [padding=4]]` | Replace the selection's UVs with a shared atlas. Reproject current albedo through the triangle corners, apply the original linear tint, encode as sRGB and bleed the borders. Keep each object's metallic and roughness factors. Construct new white-tint materials sharing the atlas image. |
| `uvflip id u\|v\|both [index ...]` | Reflect the specified UV islands about the centers of their individual UV bounding boxes. U mirrors left to right, V mirrors top to bottom. Omit indices to reflect every island of this one object. |
| `uvkit S folder [size=1024 [padding=4]]` | Standalone. Write a new sibling directory with the seven files below, without changing the document. Uses current UVs. Does not perform an implicit unwrap. |
| `./joltcad uvkit IN.forge 'S' NEW_FOLDER [size [padding]]` | Same output from the CLI. Replace S with an ID or selector. Quote any wildcard for the shell. |
| `paintmap S texture.png [padding=4 [size]]` | Supply size to reject a resized image. Replace base color on selected objects with the painted image using their current UVs. Clip to the selected islands, then extend their edge colors. Preserve geometry, transforms, metallic and roughness. Texture must be a sibling of the document. |

S is an exact ID, a prefix ending in a star, or `*` for all objects. Every selected instance receives separate space in the atlas. For intentionally repeated textures, unwrap one object before copying it. Select that source alone when generating a kit. Copies remain separate objects, so a later paint operation on one object does not automatically propagate to the others.

Size is an integer square side of 64–4,096 pixels. Padding is an integer 0–32, strictly less than half of size. It controls the border around each island. The unwrap aims for at least twice that distance between charts. Use the same selection, size and padding throughout. `paintmap` takes size from the PNG, so verify its dimensions against the manifest. A different resolution changes edge sampling and the effective border width.

## Files in the kit

| File | Purpose |
|---|---|
| `base.png` | Unlit RGB albedo, including tint. This is the image to edit. |
| `guide.png` | Colored parts, UV triangle edges and darker silhouettes. Keep this reference layer out of the finished texture. |
| `mask.png` | White marks selected surface samples. Black marks the background. Convert this to the editor's selection convention when needed. |
| `parts.png` | Exact RGB labels for the selected object IDs. Sample without interpolation. |
| `normals.png` | World-space normal directions encoded as RGB for orientation. This is a reference image and cannot serve as a tangent-space material normal map. |
| `manifest.json` | Object and island coverage, inclusive pixel bounds, mean normal directions, part color keys and count of unsampled islands. Coordinates start at the top left. Fetch only relevant entries for large assemblies. |
| `prompt.txt` | Editing instructions with the requested resolution and alignment requirements. Add the specific desired material and design. |

## Fixing the orientation of painted details

To correct a reversed motif, look up the matching part in the manifest. Each entry under `objects[].islands[]` contains a zero-based `index`, local to the object. Indices follow the first triangle encountered and can change after mesh edits. `bounds_inclusive` gives the painted extent as left, top, right and bottom in pixels. Ignore bounds of islands with zero pixels.

For example, `uvflip parcel v 2 4` flips the vertical direction on islands 2 and 4 of parcel. Run this after unwrapping and before the next `paintmap`. The operation changes UV coordinates and leaves the image file alone. A reflected irregular island can overlap a neighbor in a tightly packed atlas. If a new overlap appears, undo the edit and adjust the artwork instead. Regenerate the kit under a fresh folder name after UV edits.

## Technical behavior and checks

JoltCAD uses the Rust uvunwrap chart solver with the parallel feature. It merges obsolete UV splits at matching positions and normals, respects the mesh's transformed scale for texel density, and charts each selected part independently. Charts rotate for packing. For large selections or resolutions the faster row-based packer is used. A multi-page result fails with a suggestion to increase resolution, reduce padding or select fewer objects. UV seams can change the vertex count. The original ordered triangles, positions and normal vectors are retained.

The baker reads original UVs at matching barycentric coordinates. It samples repeating RGB images bilinearly in linear light. Samples at texel centers use a half-open edge rule. A second pass reserves uncovered texels for subpixel triangles. The edge bleed grows in simultaneous eight-neighbor rings. Background outside these rings is black. On an unchanged packed atlas, the kit copies full-resolution albedo pixels directly to avoid another interpolation pass.

Finish subdivision, decimation, shape edits and boolean cuts before creating the kit. Changing the UVs or repeating the unwrap after painting may invalidate alignment. Save the original high-resolution scene separately. Repacking and resampling cannot preserve unlimited detail. Unwrap detailed parts separately if the shared atlas gives them too few pixels.

Overlapping texel centers, UVs outside 0–1, collapsed UV faces and objects with no covered pixels cause an error. Subpixel overlaps can still escape a raster check. Review `unsampled_islands` and tiny island bounds in the manifest. Increase resolution for fine lettering. AI image editors can move or redraw details inside the mask. JoltCAD clips the background but cannot infer the correct position of a misaligned design. Check seams on the rendered model and again in the target engine.
