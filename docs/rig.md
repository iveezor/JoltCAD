# Skeletons, skinning and animation packs

A scene supports one named joint hierarchy for a custom character or articulated prop. Build geometry in its rest pose, author a skeleton in the same world coordinates, assign objects, then animate the joints. The Rust engine performs forward kinematics, linear blend skinning and glTF animation export. Unbound parts remain stationary.

## First motion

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

## Edit commands

All names in the joint, clip and pack namespaces accept 1–60 ASCII letters, digits, dots, underscores and hyphens. A lone hyphen is reserved. Commands execute in order. Use existing object names and parent joints. A selector S matches a single object, a literal trailing-star prefix or `*`. An empty match fails. Selection covers objects present when the command runs. Later copies and mirrors need their own binding.

| Command | Contract |
|---|---|
| `joint id parent x y z` | Create a unique joint at an absolute world-space rest pivot in meters. First create `joint Root - 0 0 0`. The first joint can have a different name but must be at the origin. Every later joint names an existing parent. Rest axes default to world XYZ. Set a local frame with `jointframe`. Create at most 256 joints. Parent-first creation prevents cycles. |
| `bind S joint` | Give every vertex in each selected object a single 100% rigid influence. Replaces previous assignments. The root is excluded. Use for armor, hard-surface components and accessories. |
| `skin S radius [joint...]` | Compute smooth weights for the selected objects. Radius in meters is the Gaussian falloff width, from 0.000001 to 1,000,000. The optional space-separated list restricts candidates. Omitting it takes all current non-root deform joints. Each vertex gets at most four influences. Replaces previous bindings. |
| `unbind S` | Remove influence assignments from selected objects. Existing unbound objects are unchanged. Deleting an object forgets its binding. |
| `clip name seconds [once or loop]` | Create or update a clip, retaining keys. Default once. Duration 0.001–3,600 seconds inclusive. Cannot shorten past the last existing key. At most 128 clips. Requires a skeleton. |
| `key clip joint second rx ry rz [dx dy dz]` | Insert or replace one orientation relative to the local rest frame in XYZ degrees plus an optional translation offset in parent axes. Translation defaults to zero meters. Time must be inside the duration, including endpoints. A root key moves all bound descendants. |
| `track clip joint t,rx,ry,rz[,dx,dy,dz] ...` | Compact equivalent of multiple keys. Each tuple has four or seven numbers without internal spaces. Upserts only the specified times, sorts them and keeps the last value for equal times. Errors abort the batch. |
| `unkey clip joint second` | Delete one existing key at that exact f32 timestamp. Removes an empty track. A clip with no remaining keys cannot be exported. |
| `pack name clip...` | Create or replace a named ordered set of one or more unique existing clips. At most 128 packs. Refer to a pack as `@name` in an export selector. |

The first key on each track holds back to time zero. To start at rest, explicitly add a zero-angle key at zero seconds. Rotations take the shortest quaternion path between keys. For a full revolution, include intermediate keys separated by less than 180° or use `wheel` on a spindle. Translation interpolates linearly. Unkeyed joints retain their rest transform relative to their animated parent. Once-clips hold their last key and clamp playback at the duration. Loop-clips wrap time modulo duration. If the end key is missing, the last key interpolates back to the first pose at the end. An explicit, mismatched end key creates a jump at the loop seam.

## Queries and corrections

| Query | Response |
|---|---|
| `rig` | Joint, bound object, clip and pack counts followed by joint names in parent-first order. |
| `rig joint` | Parent, absolute rest pivot and bound object IDs. A tilde marks candidate objects for automatic skinning. |
| `clips` | Clip names, seconds, loop mode and authored key counts. |
| `packs` | Pack names and ordered clip members. |
| `keys clip [joint]` | Authored keys in joint order then time, with XYZ Euler decomposition and translation offset. Equivalent angles can differ from the input. |

Use `key` for a small correction and `track` for a motion phrase. Rebinding a selection changes its influence strategy without touching the animation. Use `jointframe` to change a pivot or orientation. To reparent joints, revise the corresponding joint lines in the source and replay a fresh document. The Motion authoring and checks chapter covers IK, weight painting, retargeting and animation layers. Rig creation still requires an authored skeleton.

## Inspect and correct a cuff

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

## Reduce a clip and measure the result

Start from a bound scene with an existing clip. This request tries the default 0.08° and 0.20 mm local tolerances and protects contact at 0.5 seconds.

```text
trial reduce Idle Lean .08 .2 .5;drift Idle Lean 48
```

Inspect the reported time using `trial reduce Idle Lean .08 .2 .5;pose Lean 0.5` with an MCP preview, substituting the reported time. To accept only when sampled drift stays **below** 1 mm, send `reduce Idle Lean .08 .2 .5;drift Idle Lean 48 1` with the trial revision. The source remains available. Select `Lean` explicitly for export.

`reduce clip new [degrees=.08 [mm=.2 [protect_second...]]]` creates an independent editable clip with the same duration and loop mode. The destination name must be unused. Local angular tolerance is positive through 180°. Translation tolerance is positive in millimeters. Keep first and last keys on each track plus any specified timestamps, preserving both surrounding keys for off-key times. Up to 256 protected times are allowed, including times supplied by named markers. Wheel clips preserve each baked spindle and its parent chain. Split spans at the largest normalized local rotation or translation error until every source key is within tolerance. The work limit is 16 million comparisons per reduction.

`drift clip candidate [fps=48 [max_mm]]` compares clips of equal duration and loop mode at 1–240 fps, including both endpoints. The last sample uses the terminal pose before looping. It measures world displacement for every bound vertex after the joint hierarchy and skinning. The result gives authored key counts, peak millimeters, object, zero-based mesh vertex, time in seconds and sample counts. The optional positive threshold rejects the entire batch at or above the limit. The work limit is 250 million combined vertex and joint samples. Run again at higher fps for fast motion. Values between samples may be larger. Local tolerances alone cannot guarantee contact in world space.

## Weighting and export fidelity

A joint influences points near its outgoing rest segments to children. A leaf contributes just its pivot. For each vertex, rank candidate joints by squared distance to those segments in world space. Keep the four nearest, breaking ties by joint creation order. For each retained joint compute `exp(-(d² - nearest²) / (2 × radius²))` and normalize the retained values to sum to one. Increasing radius spreads the blend. Radius is a falloff scale, so distant geometry still gets a binding. Restrict the candidates by body region to avoid opposite limbs affecting each other. Give a long terminal bone an extra tip joint to define its segment.

CPU previews reuse rigid meshes, cache smooth weights by source geometry and transform, and deform smooth positions and normals. Derived split pieces look up assignments by original object ID. The same world-space weighting function applies at newly cut vertices, so coincident cut vertices agree. They can still deviate from interpolated weights on the original, unsplit surface. Check extreme bends after subdivision, decimation or splitting. Linear skinning can lose volume under large twists. Use `skinmode object dual` during authoring and `skinbake` to validate a portable approximation.

The GLB writer bakes bound mesh transforms into rest vertices, corrects mirrored winding, and keeps UVs, outward normals and materials. One skin carries inverse rest matrices, joint hierarchy and four-slot normalized weights. Each joint matrix applies the animated parent transform, the local rest offset plus keyed translation, the local rest orientation and the keyed rotation. Multiplication by the inverse global rest matrix produces its deformation matrix. The writer converts positions, pivots and quaternions to glTF Y up. See [Khronos skinning mathematics](https://github.khronos.org/glTF-Tutorials/gltfTutorial/gltfTutorial_020_Skins.html).

Regular GLB export includes all clips in name order unless a clip or `@pack` is selected. Pack order is preserved. Clips have independent samplers and reuse matching timestamp arrays. An otherwise absent animated channel receives a reset track when switching actions could leak the previous pose. Loop intent appears as animation metadata. Configure looping in the target engine as needed. Exporting a skeleton requires at least one bound mesh. Bound meshes use world rest vertices, so their original object-space editing pivots are preserved only in the JoltCAD document.

Keep detailed rigs close to the scene origin. GLB stores vertex positions with single precision. At large world coordinates that rounding can collapse a small triangle, including a face created during a Studio split. Export and `studio_check` reject collapsed rest triangles and name the affected mesh. Move the mesh and its rig closer to the origin or enlarge fine details before retrying.

For Studio, follow the [Roblox general rigging requirements](https://create.roblox.com/docs/art/modeling/specifications), including a zero-position root, no root vertex influences and a maximum of four bones per vertex. Use a separate animation file per Studio clip. The included courier is a custom articulated game asset. Publishing an avatar body requires additional [character specifications](https://create.roblox.com/docs/avatar/character-bodies/specifications).

## Reproducible character example

`examples/character.forge` defines Pip, an original courier with 17 joints and 90 art objects. Rigid pieces follow their pivots. The flexible antenna blends across the mast. `@courier` groups a 2.8-second idle loop, a 2.4-second wave and a one-second walk in place. Inspect the wave at 1.06 s with a 19° azimuth and 10° elevation. The walk is a stylized motion sketch, with no IK or guaranteed foot locking.

Run the following from the project directory with Blender available. The Rust fixture exports animation GLBs, reference PNGs and posed bounds. Blender switches actions and compares world-aligned bounds of 90 objects at seven sampled times with a tolerance of 0.0001 m. This checks pose transfer for the sample, including smooth weights and mirrored pieces.

```sh
work=$(mktemp -d)
JOLTCAD_RIG_FIXTURE="$work" cargo test --release --locked --test rig
blender -b --factory-startup --python-exit-code 1 -P tests/rig_blender.py -- "$work"
```

## Review and join authored clips

Try this in a copy of `examples/character.forge`. The trial searches the courier's other actions, blends out of idle and checks a bend just after the cut. It leaves the original clips intact. Check the transition at game distance and use the returned accept token only when satisfied.

```json
{"code":"trial match idle 1.2 @courier;joinclip intro idle 1.2 @courier;strain intro 1.3;play intro;require","preview":[32,15,1.1,1.5]}
```

- `strain CLIP SECOND [MAX_PERCENT]` samples a time inside the clip. It compares world-space triangle edge lengths of smooth skins against rest, ignoring rest edges below 0.0000001 m. The largest absolute change is reported as a percentage, plus object, zero-based vertex pair and posed/rest ratio. An optional nonnegative tolerance rejects the batch if exceeded. At least one usable skinned edge is required. Inspect deformation and weight painting at the named location. A clean sample cannot rule out intersections or problems at other times.
- `match SOURCE CUT TARGET|@PACK [FADE=.2 [FPS=30]]` is read-only. CUT is in seconds inside a keyed source. A pack excludes the source. An explicit clip may match itself. Unkeyed targets and clips shorter than FADE are skipped. Search starts at zero on the FPS grid. One-shots include the last valid start at duration minus FADE. Loops exclude the duplicate end. FADE is 0.01–10 seconds and FPS an integer 1–60. Narrow the pack or lower FPS if the search exceeds 4096 poses or 524288 joint samples.
- The lowest score wins. It averages per joint the squared distance of root-relative positions, squared difference of world travel, and rotation and turn differences (each 1 minus the absolute quaternion dot). Motion uses a 100 ms window, shifted back at the end or shortened for a shorter clip. Exact ties prefer pack order then earlier time. The score ranks this rig's candidates, with no universal passing threshold.
- `joinclip NEW SOURCE CUT TARGET|@PACK [FADE=.2 [FPS=30]]` repeats the search and writes a fresh one-shot. It preserves the source up to CUT, then crossfades its continuing pose into the matched motion with smoothstep easing, spherical rotation interpolation and linear offset interpolation. During the fade a finished source holds its end. The fade has at least four intervals. Target root translation is rebased at the cut and accumulates stride across the wrap. A one-shot runs to its end, a loop runs one full cycle from the matched phase. The result must fit 3600 seconds and 65536 keys, with at most 65536 inputs per target track. Earlier keys remain editable in the original clips. Export NEW directly or add it to a pack.

This is an offline adaptation of [Epic's pose search approach](https://dev.epicgames.com/documentation/en-us/unreal-engine/motion-matching-in-unreal-engine). Search the actions that make sense for the shot. Preview contacts, foot drift, root direction and loop seams. Use `iksolve` to bake foot contacts offline. The tool has no runtime trajectory predictor.

## Dense delivery without modifying the action

Use `export animation.glb Hover fps=60` for an importer that interpolates sparse quaternion keys differently. Original keys, off-grid events and loop endpoints stay intact. The exporter samples changing rotations on a regular grid after wheel baking and control removal. Constant rotation and linear-only translation channels stay compact. The same option works with a pack, or with all clips when no selector is given. It accepts 1–240 Hz, up to 65,536 samples per track and 1,048,576 across the delivery. It requires animation. Omitting `fps` keeps the original sparse export. Validate in the destination at intermediate times before choosing a rate.
