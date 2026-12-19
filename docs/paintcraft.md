# Paint a unique prop or reuse a wall texture

Use `help texture` for a fixed layout and `help trim` for a repeating strip. Choose the representation before making copies. A unique prop gets individual space for each face. Repeating trim deliberately reuses UV space, so keep a separate source if you also need a unique atlas.

## Check an AI-painted texture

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

## Reuse architectural trim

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

### Trim an entire linked hall in one edit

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
