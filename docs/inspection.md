# Locked inspection views and visual feedback

Use a lock to answer a specific review question over successive edits. A saved camera controls the framing. A lock adds a fixed film gate, lighting, display settings, pose time and optional material overrides. The mesh and ordinary finishes still follow the current revision. Locks, lighting profiles and surface marks are local to the document and replay with its journal.

## Review a guard

These commands assume a new, empty document. Use the normal project and revision checks when sending edits from a client.

```text
mat nickel D2D7DC .88 .17
box guard 2 .32 .52 .055 :nickel
camera front 0 -3 0 0 0 0 44 36 320 192
lookdev booth strip rotate=12 chart=on
lockview hero front full look=@booth samples=8 seed=11
markview stripe hero point 145,96 note=check_reflection
lockview detail front detail look=@booth focus=stripe zoom=2 size=256x192
```

Inspect a single pass with a preview. The optional final number selects a zero-based frame.

```json
{"code":"probeview hero curvature @stripe","preview":"inspect:hero:markup.stripe:0"}
```

Run each output command alone. This one writes a labeled contact sheet, the individual PNGs, a color chart and a machine-readable manifest in a new sibling directory.

```text
examine GuardReview detail passes=quick,trace,highlights,mask.stripe,markup.stripe,curvature,thickness,ids verify=on
```

In the desktop viewer press **I** to inspect. Click a surface and press **Ctrl+M** to save the point. The viewer chooses the first free name such as `pin.001` and records the active metric as its note. A click alone keeps the choice in the window. Saving uses the revision read at the click and refuses a changed file. Use the middle button to orbit, the right button to pan and Shift-click for the second surface along a ray. **H** cycles heat maps and **Shift+H** steps back. Pause playback with **Space** and release the camera to inspect a settled heat map. **I**, **Tab** or **Esc** dismisses inspection. Saved pins reappear with **I** after reopening the file.

Use `viewmarks` to find saved names. For example, `viewmarks pin.001 hero` gives the projected point and its visibility, `probeview hero thickness @pin.001` measures that same surface through an occluder, and `remarkview pin.001 gap_in_strip` attaches a short note. Desktop rings are orientation aids. Visibility in a specific camera is given by `viewmarks` and the corresponding mask. Ordinary saved views, geometry exports and materials stay free of pins and heat maps.

## Save and compare setups

`lockview ID CAMERA full|profile|detail|turntable` starts from an existing `camera`. Full, profile and detail keep the supplied direction. For a side profile use a side camera. A turntable orbits the target about world Z. It defaults to 24 angles, while the other kinds default to one frame. Options follow the view kind in any order.

| Option | Meaning |
|---|---|
| `size=1280x720` | Full film width and height, defaulting to the saved camera. Each axis accepts 1–4096 with up to 8,388,608 pixels. |
| `crop=80,60,240,180` | Top-left origin and width and height in full-film pixels. The crop retains the same rays, perspective, lighting and random sample locations. |
| `focus=stripe zoom=2` | Recenter on a saved point at the first frame. Store its world location when locking. Zoom changes the projected scale by 0.01–100. |
| `isolate=guard* cut=y,0,+` | Keep an object, prefix or `*`, and optionally the positive half-space on x, y or z. Use `-` for the negative side. Sections clip primary, shadow and reflection rays. There is no cap mesh. |
| `mat=guard*:nickel` | Copy a material onto matching inspection draws. Up to eight overrides apply in order. The last match wins, including on split material slots. Keep referenced images beside the project for replay. |
| `look=@booth` | Use a local profile or `scene`, `studio`, `daylight` or `strip`. The default is `scene`. |
| `rotate=35 ev=.5 transform=neutral` | Override rotation in degrees, total exposure in stops and display transform. Otherwise camera EV and profile EV add. Exposure is limited to ±12 stops and rotation to ±360°. |
| `clip=Hover t=.25` | Select a clip and initial time in seconds. `clip=rest` fixes the bind pose. Omitting `clip` follows the playback choice at lock creation, including a held time. Initial time is 0–10,000 seconds. |
| `frames=48 duration=2` | Choose 1–600 frames over 0.0001–600 seconds. Duration defaults to clip length or two seconds. |
| `samples=8 seed=11` | Use 1–128 spatial samples per traced pixel and a repeatable unsigned 32-bit seed. The defaults are four and one. |
| `temporal=4 shutter=.5` | Sample a fraction of the frame interval. Use 2–16 samples with a shutter greater than zero and at most one. The default is one sharp sample and zero shutter. |
| `fx=off` | Suppress effect layers and animated light controls while retaining the baseline scene lamps. The default is on. |
| `texels=1024 budget=20000` | Set the target density and nominal map side, 1–16,384, and the triangle budget per source mesh, 1–2,000,000. |

`viewlocks` lists locks and `viewlocks ID` returns the saved setup as JSON. Use `viewdiff ID` to compare the source camera, scene lights, light controls, profile, playback, geometry, materials and overrides with the current revision. `viewdiff A B` compares two captured baselines, including framing, timing, sampling and section choices. A model fingerprint includes rest positions, indices, transforms, normals and UVs. Separate fields report live effect recipe changes and the evaluated pose at the first locked instant. Use `timecheck` and posed images to review changes elsewhere in a clip.

A lock copies the scene lamp definitions, their bindings and pulse settings, the FX lens and the resolved profile. Bound lights still follow the evaluated host. Non-light effects, their spill and the animation keys follow the current revision. A removed required host or clip can prevent evaluation. Choose a new name to retain both baselines. `unlockview ID` releases one. A document holds up to 32 locks and 32 named lighting profiles.

## Inspect a finish under repeatable light

```text
lookdev bench studio ev=.25 rotate=20 transform=neutral chart=on area=-35,50,3,2,1,3,FFF4EA strip=45,20,2,.08,1.4,7,FFFFFF card=0,10,1,.12,1,0,000000
lockview soft front full look=@bench samples=12
lockview sky front full look=daylight samples=12
lockview lines front full look=strip samples=12
```

`lookdev ID BASE` creates or replaces a reusable profile. `viewlooks` lists names and `viewlooks ID` shows its values. Replacing a profile leaves existing locks intact. `scene` uses the procedural scene sky and lights. `studio` adds broad soft boxes and a black card. `daylight` uses a neutral sky and directional source. `strip` uses narrow bright rectangles against a dark environment. Scene point lights contribute in each setup.

Each extra `area`, `strip` or `card` takes azimuth, elevation, distance, width, height, relative linear radiance and an sRGB `RRGGBB` color. Angles are degrees about the locked target with azimuth zero at −Y and +90 at +X. Lengths are meters. Radiance accepts 0–10,000. A strip needs at least a 3 to 1 aspect ratio. A card affects reflections only and can have zero radiance to block a highlight. Up to eight rectangles can be added. Preset dimensions scale with the full film span. Custom rectangles keep their actual dimensions.

The `neutral` transform preserves gray and hue through a soft shoulder. `srgb` clips linear values at display white. `filmic` applies a stronger channel-wise curve. `chart=on` adds a separate 24-patch `chart.png` with declared linear values, encoded colors and center coordinates in the manifest. It includes an 18% gray and a step wedge through 16 times white.

Both `quick` and `trace` sample the material finish, including polish maps, brush direction, coat normals, thin-film color and emission. Rotating the brush changes the width of a reflected strip. A smooth top coat can carry a narrower reflection over that brushed base. The inspection renderer estimates transmission as a stack of thin sheets. Use the offline renderer to check a refracted silhouette or transport through a solid.

`highlights` reports exposed linear peak, above-white pixels, display clipping and potential discontinuities. Red marks clipping on a finish with metalness at least 0.75 and roughness at most 0.35. Amber marks other clipping. Purple marks a narrow dark notch between similar bright flanks with consistent normals on the same surface. The manifest includes example pixels for probing. An intentional groove or inlay can also trigger this heuristic. Measurements use the first shutter sample before screen effects.

## Pick, record and measure

Pixel coordinates use the original pass PNG, with `0,0` at the center of its upper-left pixel. For a crop they are relative to the crop. Fractional coordinates are accepted. Frame and triangle indices start at zero.

```text
pickview hero edge 144,82
markview corner hero face 144,82
markview patch hero region 125,80 159,104
markview loop hero lasso 125,82 158,82 160,103 136,109 through
markview other hero point 145,96 layer=1
measureview stripe other lock=hero frame=0
markfaces loop 0
viewmarks stripe detail
```

`pickview LOCK KIND ...` queries a selection. `markview ID LOCK KIND ...` records it. Use one point for `point`, `edge` or `face`, two opposite corners for `region`, or 3–64 polygon vertices for `lasso`. Edges snap to the nearest side of the hit triangle. A region or lasso records the whole source triangles hit by the covered pixel centers. Its representative point is the first hit in row order.

`layer=0` selects the nearest surface, including a transparent one. Layers 1–31 walk successive front and back intersections. `through` samples every layer in a region or lasso, with a 32-surface limit. Use `frame=N` to select an instant. `note=one_word` attaches a note of up to 160 bytes. `remarkview ID note` updates a note and `unmarkview ID` removes a mark. A selection can span 256 objects and 65,536 triangles. Totals are 128 marks, 4,096 object references and 262,144 triangle references.

`viewmarks ID [LOCK [FRAME]]` reports source identity, triangle, barycentric weights, UV, world coordinates and note. A locked query adds the projected pixel and visibility. `markfaces ID [OFFSET]` pages through 128 object and triangle pairs at a time. `measureview ID [OTHER] [lock=ID] [frame=N]` returns the selected triangle area, any selected edge length and, for a pair, the vector and distance between representative points in meters.

A mark follows its source through transforms, skinning and camera motion. A geometry fingerprint guards against picking the wrong face after a topology change. A stale result requires a fresh pick. Recreating an identical source ID, rest mesh and triangle order resolves to the same reference. The desktop writes `pinview ID OBJECT TRIANGLE B C FINGERPRINT [note]` using the returned source triangle and its second and third barycentric weights. This is also available to clients that already hold the exact reference.

## Read a local diagnostic

`probeview LOCK METRIC x,y [layer=N] [frame=N]` measures the same hit as the diagnostic pass. Replace the pixel with `@MARK` to evaluate a saved anchor. An anchor already selects the surface, so omit `layer`. The reply includes the measurement, unit, threshold, flag, identified object and linked source, source and display materials, normal, UV, stable anchor and suggested repairs. Heat maps run from blue through yellow to red. Purple indicates an unresolved measurement. For a flagged pass, copy the **Probe** coordinates from its contact sheet caption or read `probe_pixel` in the manifest alongside counts and the mean.

| Metric | Measurement and review threshold |
|---|---|
| `stretch` | Major to minor UV scale ratio on a triangle. Flag over 1.5. |
| `density` | Square root of UV texel area divided by geometric area. Flag below half or above twice the target texels per meter. |
| `flipped` | Flag winding opposed to interpolated normals or a back face exposed to the camera. Check open shells and inside views. |
| `thickness` | Follow the inward geometric normal to an exit on the same source object. Flag under 2 mm. Missing exits or inconsistent winding within 32 intersections are unresolved. |
| `curvature` | Greatest adjacent dihedral angle, with exactly coincident source vertices welded for this measurement. Flag over 45°. |
| `strain` | The signed edge length change of greatest magnitude against the rest triangle. Flag absolute changes over 10%. |
| `overdraw` | Distinct surface intersections along the pixel ray. Flag over four. More than 64 is unresolved. Coincident fragments can share a single intersection. |
| `seams` | Mark pixels within 1.5 pixels of a UV split along a welded two-face edge. |
| `aliasing` | Maximum projected footprint in texels per pixel on the local triangle plane. Flag over two. |
| `budget` | Source triangle count as a percentage of `budget`. Flag over 100%. |

Texture-based metrics use the largest map by pixel count, or the nominal square size in `texels` when no image is assigned. The thresholds are review aids. An open sheet can have no valid exit for the thickness test.

## Render and compare

`examine NEW_FOLDER LOCK [passes=...] [frame=N] [cache=on|off] [verify=on|off] [reference=NAME.png]` publishes into an unused directory beside the project. The default pass is `quick`. Omit `frame` for the full sequence. A single frame uses `PASS.png` and multiple frames use `PASS_0000.png` onward. In filenames `*` becomes `_all`. `sheet.png` presents up to 24 labeled panels and `manifest.json` records the setup, changes, exact sample times, files, pass statistics, cache hits and comparisons.

| Pass | Content |
|---|---|
| `quick` | Fast locked ray shading with direct shadows, reflected scene geometry, lights and reflection cards. |
| `trace` | Deterministic spatial sampling, soft area shadows, ambient occlusion and one shaded reflection bounce. Transparent surfaces use a bounded thin-sheet approximation. |
| `native` | The regular saved-view renderer at the same pose and effect time. Requires `look=scene` without extra panels, rotation, isolation or section cuts. Uses its own display response. |
| `fx` | The depth-tested effects layer on black at the same sample times. |
| `highlights` | Clipping and discontinuity candidates in the traced image. |
| `ids` | Exact source IDs in RGB, `R×65536 + G×256 + B`, zero for background. The manifest lists the current name mapping. The sheet uses preview colors for legibility. |
| `normal` | Interpolated world-space normal mapped from −1…1 to 0…255. |
| `depth` | Ray distance scaled over the visible range. Zero is background. Read `range_m` and the encoding in the manifest. |
| `object.S` | A binary visible mask for an object, prefix or `*`. |
| `mask.MARK` | A visible point, edge or selected-triangle mask in black and white. |
| `markup.MARK` | The quick image with an accent overlay and a ring for a visible point. |

All ten metric names also work as passes. Use `reference=before.png` for a single-frame pixel comparison against a sibling PNG of exactly the output dimensions. The order of preference is `trace`, `native`, `quick`. `difference.png` amplifies absolute RGB differences by four. Include object or selection masks for changed-pixel counts inside and outside each mask.

Each document has an independent inspection cache. Revisions of the same document can reuse static acceleration structures across camera and material changes. Static visibility and radiance caches cover up to 2,097,152 pixels. Moving geometry is intersected separately and invalidates radiance. A scene-light, material, cut or geometry change invalidates all affected shading, including reflected or shadowed surfaces outside a crop. Purely composited motion can reuse both shading paths. Native screen filters use a complete frame. The effects compositor uses full-film depth so offscreen bloom reaches the crop.

`cache=off` forces a fresh render. `verify=on` keeps caching enabled and compares every requested PNG pixel against a second uncached render before publication. Color, effects, IDs, normals and object masks are checked against the full film even for a crop. Crop-dependent passes such as normalized depth are checked in their own window. The manifest lists the full-film comparisons.

Choose up to 24 unique passes and 1,800 images. Per request, including verification, the limits are 128 × 1,048,576 pass pixels, 64 × 1,048,576 color samples and 256 × 1,048,576 posed triangles, plus an image working-set check. For an expensive job, use `frame=N`, a smaller film or fewer passes. A failure or cancellation leaves no published partial folder.

## Check a two-second loop

```text
lockview paired front full frames=48 duration=2 samples=4 seed=11
timecheck paired
```

```text
examine Motion paired passes=quick,trace,fx,ids
```

For the optional offline transport renderer use `reference @paired Ref17 16 11 frame=17`. This shares the saved film, crop, focus, time samples, pose, overrides, lamp controls, exposure and FX flag. It accepts scene lighting without added panels, rotation, isolation or a section cut. Its own sample count, seed, transport and display response apply. The unexposed linear file excludes screen effects.

The timeline is half-open. Frame `i` samples `t + i × duration / frames`, so the last sample at 24 fps is 47/24 seconds. Playback, lighting and effects share the clock. A shutter begins at the frame instant. Its evenly spaced midpoint samples cover the specified fraction of the interval. Diagnostic hits and selections use the sharp frame instant. On a turntable the same phase controls camera rotation. Scrub directly with `inspect:paired:trace:17` or `examine Single paired passes=trace,fx frame=17`.

`timecheck` reports the timestamps separately from what the scene does at those times. For a clip it measures maximum vertex displacement at the authored endpoints, immediately before wrap, exactly at the end and at the last rendered frame. It checks positional closure to 1 mm. The unwrapped authored endpoint exposes an incorrect final key even if playback wraps to zero. Point-light position and brightness deltas are reported separately. A black, depth-tested effects proxy with a maximum side of 128 pixels reports changed pixels and peak channel deltas. This proxy is a screening check. Use full-size `fx` and color frames to inspect small differences. The FX report distinguishes an exact repeat from closure within one RGB channel level. In a multi-frame export `first_last_equal` records pixel equality separately for each pass. Repeated images can be intentional holds, even with distinct timestamps.
