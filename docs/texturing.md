# Physical texture authoring and review

Use `uvcheck` to separate distortion from inadequate sampling. Use `tilemap` or `stripmap` for repeated images. For unique artwork, keep the active UVs or run `unwrap` first. Bake masks and inspect the results before installing a permanent composite.

Every `texkit` command runs alone and writes a **new sibling folder**. It leaves the revision and current image untouched. Run one command through the client, or pass it as a quoted string to `./joltcad run asset.forge`. Source PNGs are versioned sibling files. Keep them beside the replayable document, including projection images, stencils and masks. There is no network step.

Here `S` selects an object, a prefix such as `Blade.*`, or `*`. An `id` is one object. Coordinates start at the top left of the image. Positions are in world meters unless noted. Angles are in degrees. Texture bake sizes are square integer sides of 64–4096 px. Padding is 0–32 px and below half the side length. Painting, projection receivers, cavity bakes and repairs require nonoverlapping UVs within 0–1. Operations on a single material require an object without per-face material overrides.

## Measure and control physical scale

```text
uvcheck S [size=W[xH]] [set=0] [scale=1] [limit=1.25] [min=1] [grain=equal|u,ratio|v,ratio] [band=z,min,max] [normal=y,.65] [island=id] [strict]
tilemap S repeat_mm[,v_mm] [frame=object|world|surface] [anchor=x,y,z] [angle=0] [offset=u,v] [set=0]
stripmap S repeat_mm[,v_mm] [axis=z] [seam=0] [anchor=seam|segment] [angle=0] [offset=u,v] [set=0]
tilemap S freeze
stripmap S freeze
uvset S save|use|drop channel
```

`uvcheck` can inspect a saved channel with `set=1` without activating it. It measures the singular values of the differential from physical surface distance to image pixels. The stretch ratio is the larger divided by the smaller. The median and p95 use clipped surface area as weight. The eight worst islands include a representative face and the maximum sampling direction in world XYZ. A collapsed face or p95 above `limit` flags stretch. Intentional directional grain such as `grain=u,5` permits five times as many pixels along U as V and keeps the uncorrected `raw_p95` visible.

The density in texels/mm is the square root of sampled UV pixel area divided by physical area. `minor_p05` measures the fifth percentile of the least-sampled direction. A value below `min` flags low density separately. Append `strict` to reject either warning and roll back a batch. The default dimensions come from the first available material map, falling back to a reported 1024 square. `size=2048x1024` overrides them. `scale` multiplies both dimensions for an external repeat factor. `band=z,.61,1.01` clips against two world planes. `normal=y,.65` accepts both faces with absolute normal Y at least .65.

`tilemap` accepts millimeters per repeat, optionally distinct U and V periods. `object` projects onto dominant object planes after scale. `world` locks the projection to world planes. `surface` uses each triangle's orthonormal frame and can introduce seams between noncoplanar faces. The anchor is in the chosen frame in meters. Offsets are in repeats. For a 512 px tile at 8 texels/mm use `tilemap steel* 64`.

`stripmap` expects complete ordered rings on parallel stations along the given local axis. Each pair of consecutive rings must have matching numbers of corresponding vertices. U follows cumulative distance around the section. V follows accumulated mean rail length between stations. The seam is a zero-based ring start. A numeric anchor places U zero at the midpoint of that segment counted from the seam. End caps use planar projection. Split off branching sections and poles. Set `angle=90` to turn the grain.

Live set 0 compiles into ordinary UVs for preview and export. It responds to scale, supported geometry edits and copies. World mapping also responds to movement and rotation. Freeze retains the coordinates. Explicit local UV edits and painting end live remapping. Use a separate selection for a fixed decal. A nonzero `set` stores a snapshot without replacing active artwork. Channels 1–7 can be saved, activated or dropped with `uvset`. Rebuild saved channels after changing local geometry. The project limit is six million saved UV corners.

### Scale review

```text
texkit review S NEW_FOLDER [ppi=96] [center=x,y,z] [axis=z] [equal=texels_mm] [scale=1] [band=z,min,max] [normal=y,.65] [frame=strip|surface] [anchor=seam|segment] [seam=0] [angle=0] [offset=u,v] [grain=equal|u,ratio|v,ratio] [aniso=8] [shade=lit|flat]
texkit flat S NEW_FOLDER [size=768] [axis=z] [aniso=8]
```

Review uses a square repeating image on each selected part. The sheet shows the full assembly with its existing mapping, then three temporary mappings at measured density, 8 and 16 texels/mm. Override the first target with `equal`. Each column shows front, 72° grazing, reverse and positive-axis tip crops. `manifest.json` records periods, areas, densities and crop centers. For a real-size check, supply the actual display or print resolution in pixels per inch and view at 100%. Verify the 10 mm ruler. The fitted overview has its own scale. The flat kit writes four unlit geometry views with tint and albedo only, useful for checking baked color without ambient occlusion or specular lighting.

For the Moonsteel study, assign the original 1024 px tile to the blade material. Check the selected ground faces and inspect a temporary comparison before committing a remap.

```text
uvcheck Blade.Whet* size=1024 scale=1.2 band=z,.61,1.01 normal=y,.65
texkit review Blade.Whet* ScaleStudy scale=1.2 band=z,.61,1.01 normal=y,.65 anchor=1 offset=.5,0 ppi=110 center=0,0,.775
stripmap Blade.Whet* 153.6 anchor=1 offset=.5,0
uvcheck Blade.Whet* size=1024 scale=1.2 band=z,.61,1.01 normal=y,.65 strict
```

The example retains the audit's external 1.2 repeat multiplier. For an unscaled 1024 px tile at 8 texels/mm choose 128 mm and leave `scale` at 1.

## Seams, islands and UV budgets

```text
uvislands id [offset]
uvname id island name|-
uvpin id vertex ... | clear
uvseam id face,edge ... | clear
uvcut id [du dv]
uvstitch id stationaryFace,edge
uvedit id island align u|v face,edge
uvedit id island straighten v0 v1 v2 ...
uvedit id island relax iterations
uvedit id island move du dv | rotate degrees | mirror u|v
```

`uvislands` lists up to 24 charts, their first face, corner indices and UV bounds. Use zero-based triangle, vertex and edge indices. Edge 0 runs from triangle corner 0 to 1, edge 1 from 1 to 2 and edge 2 from 2 to 0. Give a chart a nonnumeric name with `uvname`. A local split keeps the name on the fragment with the first face. Replacing geometry clears stale names and pin indices on that part. Remove one name with `-` before joining two named charts.

Mark a complete dividing chain of edges with `uvseam` and run `uvcut`. New pieces move by successive multiples of the supplied offset, defaulting to +1 U. Repack before a unique-image bake. For a cylindrical seam use `stripmap seam=` with a segment number. `uvstitch` keeps the requested face fixed and matches the neighboring island's edge. `align` turns the given edge toward increasing U or V. `straighten` projects the listed vertices onto the line through their endpoints. `relax` performs 1–100 spring iterations using physical edge lengths. Pins hold coincident UV corners still. Folded or collapsed results are rejected.

```text
uvdensity S group multiplier
uvreserve id island on|off
uvbudget S size texels_mm [set=1] [padding=4] [mip=0] [pages=1] [keep=on] [overlap=reject|identical] [tiles=off]
uvpack S size texels_mm [same options as uvbudget]
texkit pages S NEW_FOLDER [set=1]
texkit channels S NEW_FOLDER [sets=1]
```

Assign named density groups per selection. Changing a multiplier updates every member of that group. Then check `uvbudget`. It reports pages, coverage, waste, under-resolved islands with a triangle below one pixel of area, retained placements and stacked charts. `uvpack` stores the result on a secondary channel, keeping the original visible. Pass the whole intended set on updates. Compatible previous rectangles are kept when they still fit. Reserve an island **after** the first pack to require its previous rectangle. Disable `keep` to free all unreserved placements. Each side has at least `max(padding, 2^mip)` pixels of gutter, with `mip` from 0–5. The page count is a maximum of 1–64. `overlap=identical` permits only copies sharing the mesh, material, absolute scale and density.

`texkit pages` transfers base color, roughness and metallic values onto the packed charts, including scalar factors on materials without images. It also transfers tangent normals when present. Inspect the per-page masks and visible pixel counts. The manifest includes a zero-based page index for each triangle and the source of each stacked copy. If a stacked object changes material or scale, repack before writing pages. Separate pages use page-local 0–1 coordinates. With `tiles=on`, the UVs include ten-column tile offsets and base PNGs start at 1001. Use the manifest and a compatible tile shader for multiple pages. A page pass accepts up to 262,144 triangles, 16,384 islands and 64 million page pixels.

`texkit channels` exports a static `channels.glb` from current geometry and materials. `sets=2,1` writes active UVs as TEXCOORD_0, set 2 as TEXCOORD_1 and set 1 as TEXCOORD_2. The writer splits shared vertices at secondary seams on a private copy. Materials still sample set 0. This UV transfer omits skin, animations and effects. Use ordinary `export` for the full animated asset with the active channel.

## Cavity masks and tangent normals

```text
texkit cavity S NEW_FOLDER size radius_mm [recess=.55] [ridge=.18] [falloff=2] [padding=4] [composite=off]
cavity S size radius_mm [recess=.55] [ridge=.18] [falloff=2] [padding=4]
cavity S off
tangentcheck S [strict]
tangentfix S
normaly S flip
```

The cavity pass measures signed changes in geometric face normals across shared edges. Each texel receives the contributions of nearby, similarly facing creases on its connected shell. The physical radius is in millimeters. Contributions decrease as `(1 − distance / radius)^falloff`, weighted by the covered edge length and turning angle. Open edges and flat triangles contribute zero. Mirroring, hard normals, UV splits and face shading do not change the physical sign. Inconsistent winding and nonmanifold edges are rejected.

The kit writes sRGB `base.png`, linear grayscale `recess.png` and `ridge.png`, original `coverage.png`, and a manifest. The masks extend by the requested padding. Use `composite=on` for an additional sRGB preview. Each strength is 0–1. Falloff is 0.1–16. A single linear-light adjustment combines the two signed contributions. Use **either** base plus masks for relighting **or** the composite alone to avoid double shading. Compare with `texkit flat`.

`cavity` installs the composite. Repeating the command on that result starts from the retained original. `cavity S off` restores it while the composite is still active. Copies and mirrored instances retain the original even when the composite is visible. Turn cavity off before painting or repairing the source. Original data counts toward the scene texture budget.

Rebaking the same selection keeps its generated material ID when every user of the composite is selected. A partial edit leaves other copies on the old image. Removing the bake or the last paint layer restores the original ID if it is still free or still names the original finish. If another object has claimed that ID for a different finish, the restored image gets its own binding. This protects the other object's material.

Normal-mapped GLB geometry includes a unit tangent and handedness. Positive tangent-space Y points toward decreasing image V. Mirrored instance transforms stay on nodes. `tangentcheck` counts mixed-handed vertices, negative world frames and collapsed triangles. `strict` rejects mixed handedness or collapsed UVs. `tangentfix` splits the mixed vertices. Repair collapsed charts separately. `normaly S flip` inverts the green channel once on selected normal maps and leaves the source material of unselected objects untouched.

## Project high detail onto a proxy

```text
bakepair name low high [cage=id] [group=name]
bakepair name off
projectioncheck pair|@group size distance_mm [back=mm] [range=mm] [padding=4] [samples=1|4|9] [rays=8] [skew=0] [backface=reject|flip] [channels=all]
texkit projection pair|@group NEW_FOLDER size distance_mm [projection options]
multibake pair|@group size distance_mm [channels=normal,color,roughness,metallic] [projection options]
```

The receiver is one low object. `high` resolves a selector into up to 256 source IDs at definition time. A custom cage must match receiver triangle order and corner correspondence. For adjacent parts define separate named pairs in the same group. Each receiver samples only its assigned high geometry. A second acceleration tree counts where a closer neighboring part would have interfered.

The front ray distance and optional back distance are in millimeters. Back defaults to front. A cage limits the start to its corresponding point or the front distance, whichever is nearer. `skew` from 0–1 steers rays toward the receiver face normal. A regular 1, 4 or 9 sample grid shares contacts across channels. Reversed hits are flagged and rejected unless `backface=flip` is explicit. `range` defaults to twice the front distance and controls curvature, occlusion, bent normals and thickness. Use 1–64 hemisphere rays for occlusion and bent normals.

The review kit includes a PNG and a white-on-black miss map per requested channel, plus coverage, wrong-surface, filtered-neighbor and padding masks. The manifest lists source ID colors and missed face numbers. Increase cage clearance around the reported triangles. For isolated thickness misses, check the opposing surface and increase `range` beyond the full thickness. Inspect before installing. `multibake` rejects missed samples and supports the four standard material channels. Use `texkit projection` to retain any of the ten outputs.

| Channels | Encoding |
|---|---|
| `normal`, `bent` | Normalized tangent directions, XYZ mapped to 0–1 |
| `color`, `id` | sRGB albedo including tint, or exact source RGB label |
| `roughness`, `metallic`, `occlusion` | Linear scalar, white occlusion means fully open |
| `curvature`, `height` | Signed midpoint, brighter for convex or raised surfaces |
| `thickness` | Distance through the same source object divided by range |

Projection is bounded by the selected channels, samples and rays. A pass allows up to 524,288 source triangles, 224 MiB of map buffers per pair and 16,777,216 grouped output pixels. Reduce size, channels or samples if the estimate exceeds the work budget.

## Editable paint and registered repairs

```text
stroke id layer fill RRGGBB [options]
stroke id layer path RRGGBB radius_px x,y ... [options]
stroke id layer clone dx,dy radius_px x,y ... [options]
stroke id layer vertex vertex,RRGGBB ... [options]
stroke id layer project image.png x,y,z nx,ny,nz upX,upY,upZ width_mm height_mm [depth=5] [options]
stroke id layer hide|show|remove
stroke id layer opacity value
stroke id flatten
strokes id
```

Paint options are `size=512`, `opacity=1`, `blend=normal|screen|multiply|add`, `faces=0,1,...`, `island=name` and `stencil=mask.png`. A source image fixes the square image size. A blank surface starts from its material color. Masks intersect. Stencils use grayscale at the same dimensions. Path and clone strokes accept 1–256 pixel positions. A clone reads the underlying image at the destination plus the given pixel offset. Vertex colors interpolate over triangles. A projected decal uses a world-space center, outward normal and up direction, with physical dimensions and a depth tolerance in millimeters. Replay uses the part transform at placement time, so subsequent transforms keep the artwork fixed. Use a face mask for closely spaced parallel surfaces.

Repeat a layer name to replace that operation in place. The opacity control multiplies the brush opacity. The stack keeps a base image and compact replay arguments. Its limits are 64 layers, 64 KiB of arguments per stroke and 128 million layer pixels per object. Inspect with `strokes`. Flatten before a topology, base-image or UV change if you wish to keep only the current composite. Undo restores the previous stack and pixels.

```text
texkit repair id NEW_FOLDER rect=x,y,width,height [landmarks=auto|x,y,r|...]
texkit repair id NEW_FOLDER allow=mask.png [landmarks=auto|x,y,r|...]
texrepair id edited.png allowed.png [landmarks=auto|x,y,r|...] [shift=0] [seam=max_delta]
```

The repair kit writes the original sRGB pixels, UV coordinates, wire guide, object IDs, world normals, normalized world Y depth, coverage, allowed and protected masks, three reference views and editing instructions. Choose a rectangle or an exact black-and-white mask. Return an opaque RGB PNG with identical dimensions. Place both the edited PNG and an approved copy of `allowed.png` beside the document.

Automatic registration selects high-contrast patches. Or specify up to 16 landmarks with a radius of 2–16 pixels each, for example `landmarks=24,26,10|80,40,6`. Keep a margin of the radius plus eight pixels. The search compares normalized luminance patterns over offsets up to eight pixels per axis. It rejects ambiguous flat regions, correlation below .65 or displacement above the allowed 0–7 px. Only covered pixels marked pure white are copied. Supply `seam` for a final transactional `seamcheck` threshold. Prefer distinctive, unchanged landmarks outside the edit.

## Filter fine detail at distance

```text
texkit mips id NEW_FOLDER [alpha=mask.png] [cut=.5] [aniso=8] [steps=4] [gpu=off]
```

Use a square base texture. Normal, roughness and optional grayscale alpha inputs must have matching dimensions. The kit writes every level down to 1×1. Fractional box weights include odd-sized edges. Filtering uses alpha-weighted linear-light color, renormalized vectors and RMS roughness with unresolved normal variance. Alpha coverage at `cut` is preserved to the nearest representable pixel count. The CPU pullback uses trilinear filtering and 1–16 taps along the footprint's major axis. The review and flat kits also use this filter for square base textures. Choose 1–8 steps per doubling of camera distance. The manifest orders the pullback frames. Alpha composites over 18% gray in the CPU proof.

The manifest records each level's texture payload and the measured time for a 128×128 grazing sample frame. `gpu=on` requires a hardware adapter. It also measures a 256×256 color-texture draw for each level, reporting median encode, submit and fence time across five trials after warmup. Byte counts assume RGBA8 color and alpha, optional RGBA8 normals and R8 roughness. They exclude allocator overhead. These are texture measurements. Full-scene frame times depend on geometry, lighting and display resolution. The mip kit is a separate output. The ordinary viewer and GLB exporter keep their existing image paths.
