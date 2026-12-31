# Organic surfaces and assemblies

Start with the proportions, add deformation controls, then grow detail on the resulting skin. Each example below starts in an empty scene. Coordinates and radii are world meters unless a command specifies a local frame. Angles use degrees. Vector components have commas and no spaces. Numbered points and roots start at zero. Use `help VERB` for the signature of any command here.

The animated examples keep a sparse source clip and use `actionlayer SOURCE SOURCE delivery mix 1 fps=60` to make a second, densely sampled clip for export. Select `delivery` when exporting those examples to Blender. Importers that linearly interpolate quaternion components can deviate from JoltCAD’s spherical interpolation between widely spaced rotation keys. Always check the resulting motion in the target application.

## What stays linked

A landmark, cross-section, surface guide, mask or sculpt edit rebuilds its dependent objects in order. Reissue a definition with the same ID to replace its settings. A generator creates a new ordinary scene object and refuses to overwrite an unrelated object. `organlink` and `patchlink` attach an existing child. Supply `:material` on a generator to set its material. The scene journal retains the controls. Exports contain the evaluated meshes and bindings.

- `orginfo ID` reports the current generator, construction measurements and mesh counts.
- After a regular scene edit such as `move`, `scale` or `bind` on a host, use `orgsync HOST` in the same batch to refresh its dependents. A generated output also refreshes its recipe. Keep generated geometry in its authored coordinate system. Edit its controls to reposition it.
- `orgrelease ID` keeps the object and removes its generator. Do this before replacing its mesh, independently editing inherited weights or deleting the output. A changed output mesh blocks an automatic overwrite. Release or redefine dependents before discarding their source.
- Inputs to blends, wrapping and detail transfer remain ordinary visible, exportable objects. Keep an editable master. In a delivery copy, release linked outputs before removing any construction objects you intend to exclude from export.

## Linked anatomy and surface coordinates

`landmark NAME PARENT|- X,Y,Z [RX,RY,RZ]` places a frame in the parent’s coordinates. A dash starts a world frame. The frames position the anatomy in the rest pose. Use separate `joint` commands for animation and update their rest pivots if you change the skeleton’s proportions.

`bodyring NAME LANDMARK RX RY [roll=DEG] [support=M]` describes an elliptical section. `muscle ID SIDES RING RING ... [volume=M3]` transports the section frame along 2–128 stations, starting from the first landmark’s X axis. Choose 4–128 sides. Roll turns the ellipse around the path. Support inserts extra rings at the given distance on either available side, useful at a bend. A volume target scales the radii together while keeping the centers fixed. `anatomycheck NAME` reports a landmark or section in world coordinates.

`flowguide NAME HOST path|loop POINT POINT ...` snaps 2–256 points to the closest triangles. Give a loop at least three points and omit the repeated closing point. `guideinfo NAME [INDEX]` returns a point, triangle indices and barycentric weights. The guide follows corresponding vertices through proportion changes. Subdivision projects anchors back to the active surface. Redraw guides after unrelated topology replacements.

`patchmask NAME HOST POINT RADIUS [strength=1] [invert=off]` anchors a radial protection zone. Strength runs from 0 to 1. Inversion protects the outside. Strokes and field operations apply smooth radial falloff. Growth treats positive-strength zones as footprint exclusions. A comma list can name up to 16 masks.

```text
landmark pelvis - 0,0,0
landmark neck pelvis 0,0,1
landmark skull neck 0,0,1
bodyring base pelvis .35 .27
bodyring hinge neck .25 .18 support=.08
bodyring top skull .2 .2
muscle body 16 base hinge top volume=.4
flowguide flank body path .4,0,.2 .35,0,1 .3,0,1.8
patchmask bend body .35,0,1 .14
plating scales body flank 13 .14 end=.056 rows=2 shape=scale avoid=bend
sphere foot .11
patchlink foot body .4,0,.18 lift=.05
landmark neck pelvis 0,0,1.4
bodyring base pelvis .46 .36
anatomycheck skull
guideinfo flank 1
rootinfo scales 3
orginfo body
organfit foot strict=on
require
```

## Implicit blends and cuts

`fleshblend ID CELL SMOOTH BASE OPERAND ...` samples the signed distances of closed, consistently outward solids in operand order. Use `+mass` for smooth union, `!horn` for sharp union, `-socket` for a hard cut and `~carve` for a smooth cut. One command takes up to 31 operands. Cell size sets the world lattice spacing. The smoothing width may be zero. Set a cell smaller than the thinnest feature you need to keep.

`zone=X,Y,Z,R` confines the smoothing width, tangential relaxation and optional local resampling. `protect=MASK,...` attenuates them at protected areas on any operand. The whole solid is contoured on a common grid. Changes outside a zone can still arise from discretizing the original inputs. `crease=60` preserves sharp shading transitions and freezes sharp vertices during cleanup. `relax=1` requests 0–5 tangential passes. With a zone, `reproject=1` through `3` evaluates the original signed fields again at movable points and corrects them toward the zero surface. `budget=N` caps output triangles.

`orginfo` compares the resulting signed volume with the hard Boolean contour on the same grid. `volume_delta_pct` measures the effect of blending and cleanup. It excludes the discretization error common to both contours. Compare different cell sizes and triangle counts to assess that error.

```text
sphere torso 1 16 8
sphere shoulder .64 12 6 @.8,0,.15
sphere socket .28 12 6 @0,-.9,.33
cone horn .22 .08 .65 12 @0,0,1.07
patchmask eye torso 0,-.9,.33 .35
fleshblend skin .145 .31 torso +shoulder -socket !horn zone=.85,0,.15,1.2 protect=eye crease=55 reproject=2 budget=30000
orginfo skin
require
```

## Sculpt layers

`sculptlayer NAME OBJECT [LEVEL]` saves a base on the first layer. Level 0 uses the base vertices. Levels 1–3 split every triangle into four per step. The highest enabled layer with actual detail determines the displayed resolution. All copies of a geometric point move together across split normals and UVs. If the object was cut or built again under the same name, the layer of that name starts over on the new shape and the reply says so.

`sculptstroke LAYER BRUSH CENTER RADIUS STRENGTH` records one stroke with strength from −1 to 1. Negative values reverse the movement. `x,y,z/x,y,z/..` as the center draws one stroke along a path, and `taper=0..1` thins it toward both ends. `mask=NAME,...` protects named areas on this object when the stroke is made. `mirror=x|y|z` reflects the center and direction through the chosen world coordinate plane. `pose=CLIP,SECONDS` uses the evaluated skin including dual quaternions and corrective regions, then applies the inverse point transform to store the movement in the rest surface. A singular frame or a collapsed or reversed face rejects the edit.

| Brush | Movement |
| --- | --- |
| `grab` | Translate by the required `dir=X,Y,Z` vector in meters, scaled by falloff and strength. |
| `clay` | Build up toward a raised plane. |
| `smooth` | Approach the mean of neighboring geometric points. |
| `flatten` | Move toward the plane through the brush center. |
| `inflate` | Move along each vertex normal. |
| `crease` | Pinch toward the axis while cutting a groove. |
| `scrape` | Remove material above a lowered plane. |
| `pinch` | Draw points toward the brush axis. |

The plane and axis brushes use the nearest surface normal or a supplied `dir`. `sculptset LAYER off|on|AMOUNT` reevaluates from the base. On sets 1 and amounts range from 0 to 2. Muting every layer restores the base, including its original skin assignment when the base is unchanged. `sculptinfo LAYER` reports displaced points and base and displayed triangle counts.

`sculptbase ID SX,SY,SZ` scales the base locally. `sculptbase ID from OTHER` replaces it with another local mesh of matching connectivity. Detail follows moving surface frames. Change a linked base through its own controls or release it first. `sculptfreeze ID` keeps the current result, drops the stack and releases its generator. Freeze before editing skin assignments or performing independent topology changes.

```text
sphere skull 1 16 8
joint root - 0 0 0
joint head root 0 0 0
bind skull head
clip turn 1
track turn head 0,0,0,0 1,0,0,90
sculptlayer face skull
sculptstroke face grab 0,1,0 .5 1 dir=0,.1,0 pose=turn,1
patchmask eye skull -1,0,0 .4
sculptlayer fine skull 1
sculptstroke fine inflate 1,0,0 .55 .3 mirror=x mask=eye
sculptbase skull 1.2,.8,1
sculptset fine off
sculptset fine on
sculptinfo fine
actionlayer turn turn delivery mix 1 fps=60
require
```

`sculptbake OBJECT [size=1024] [shade=.3]` ends the work: the fine levels become a normal map and a soft shade map on the low-poly base, and the stack is released. Unwrap first or let the command do it.

## Local topology and dense detail

`dynpatch ID CENTER RADIUS LEVELS` splits intersecting faces for 1–5 passes. It shares geometric edge decisions across UV seams and adds transition triangles to adjacent faces to keep the boundary closed. `edge=M` stops splitting edges at or below the target length. The original vertices remain in place. On bound meshes new points interpolate skin weights and retain corrective membership shared by both endpoints.

Pair `detail=SOURCE` with `cage=M` to project new points and normals to a denser mesh. If both meshes have skin, the new points also take source weights by default. `weights=keep` interpolates the target’s weights instead. `weights=detail` also transfers existing points inside the patch, or initializes every point on an unbound target. An unbound target requires full weight coverage.

`color=PIXELS` bakes a square 64–1024 pixel albedo texture on the existing target UVs. It samples the source inside the patch, feathers the outer fifth and samples the old target outside. Use clean, nonoverlapping UVs. `patchcheck ID` reports triangle growth, transition faces, projections, misses and color samples. `strict=on` rejects a miss in the same batch. By default missed projections retain the interpolated target detail.

```text
mat red FF0000
mat blue 0000FF
sphere low 1 16 8 :blue
sphere fine 1 32 16 :red
joint root - 0 0 0
joint head root 0 0 0
bind fine head
dynpatch low 0,-1,0 .4 1 detail=fine cage=.12 color=128 weights=detail strict=on
patchcheck low
require
```

## Guide-based retopology and wrapping

`retopostrip ID HOST SIDES GUIDE GUIDE ...` fits a capped strip through 2–64 ordered loops. It resamples each loop by arclength, aligns adjacent loops and projects intermediate rows. Choose 4–128 sides and `bands=1` through `12` per span. `poles=X,Y,Z/X,Y,Z` places the two end fans explicitly. Otherwise the strip extrapolates along the end tangents. For `mirror=x|y|z` give half-ring paths whose endpoints lie on the host’s local mirror plane and choose an even side count. The seam snaps to actual triangle intersections with the plane. Asymmetry, a failed projection or a folded result can require redrawing the guides. The authoring rows define quads, which become triangles in the scene and exports.

`wrapskin LOW HIGH CAGE` snaps an existing free mesh to the dense surface. The cage is the maximum permitted snap distance. The strip also accepts `cage=M`. Both tools project skin, source UVs, material and shading normals using triangle coordinates. `uv=keep` retains the low UVs. On an existing mesh, `normal=off` recomputes normals and `weights=off` keeps the low skin. The transfer can split corners at seams. It preserves a low UV triangle when the source projection degenerates. Inspect `uv_fallback` and `seam_splits` with `wrapinfo LOW` or `orginfo ID` for a strip. Review the result at UV islands that span multiple faces.

`flowcheck LOW HIGH [CLIP INTERVALS]` compares peak edge compression and fold positions, signed-volume error and each mesh’s loss from rest. `surface_m` is the largest bidirectional nearest distance sampled at vertices and face centers. `silhouette_m` compares 72 outline support directions across three orthographic views. These samples can miss narrow concavities. Use a finer sampling interval for fast motion.

```text
sphere high 1 24 12
joint root - 0 0 0
joint upper root 0 0 -1
joint lower upper 0 0 0
joint tip lower 0 0 1
skin high .34 upper lower
clip elbow 1
track elbow lower 0,0,0,0 .5,68,0,0 1,0,0,0
flowguide a high path 0,-.6,-.8 .6,0,-.8 0,.6,-.8
flowguide b high path 0,-1,0 1,0,0 0,1,0
flowguide c high path 0,-.6,.8 .6,0,.8 0,.6,.8
retopostrip low high 12 a b c bands=3 mirror=x poles=0,0,-1/0,0,1
orginfo low
flowcheck low high elbow 12
sphere cage .94 12 6
wrapskin cage high .15
wrapinfo cage
actionlayer elbow elbow delivery mix 1 fps=60
require
```

## Plates, scales, hair and fins

`plating ID HOST GUIDE COUNT WIDTH` builds staggered rows of closed plates. Set `shape=scale` for a curved profile. `end=M` tapers the width along the guide. `direction=DEG` turns the plate around its surface normal. `overlap=.15` controls its length and tip lift. `height=.12` is the crown height relative to width.

Both plating and grooming accept `rows=1` through `32`, `curve=.6` for curvature-driven narrowing, `spacing=1` and `avoid=MASK,...`. Count is 2–512 per row with at most 2,048 roots. On an open guide the count fixes the endpoint coverage. Spacing scales the row separation and a varying spacing redistributes roots along the guide. Supply a number or a start and end pair such as `spacing=.7,1.3` for spacing, direction, overlap, clump, curl or twist.

`rootinfo ID INDEX` reports each row-major root’s active flag, anchor, tangent, width, curvature, skin status and local controls. Exclusion and density leave stable indices for the remaining roots. Editing the host retains barycentric root positions. Redrawing the guide or replacing the growth definition lays out new roots. Generated elements inherit their root’s interpolated influences.

`groom ID HOST GUIDE COUNT LENGTH WIDTH` grows strands along the guide. `tip=M` supplies the final strand length and `end=M` the final width. `comb=X,Y,Z` adds a world vector to the root normal before normalization. `combend=X,Y,Z` varies this toward the end. Keep the result pointing out of the skin. `clump` ranges from 0 to .85, `curl` from −1 to 1 and `twist` from −360° to 360°. `density` and `fade` are the starting and ending retention probabilities in [0,1]. Fade defaults to density. `seed` makes thinning reproducible.

`groomcomb ID INDEX X,Y,Z LENGTH` overrides one root. Use `groomcomb ID INDEX reset` to remove the override. `cut=4,15` sets two increasing distance thresholds in meters. `distance=M` or `groomlod ID M` selects eight-segment tapered ribbons, two-segment cards or a closed shell between neighboring strands. An isolated far strand becomes a single segment. The selected tier is baked into the output mesh. Choose a tier explicitly for each delivery distance.

`groomcheck ID [AZ EL]` compares all tiers. It measures covered samples and average front-facing overdraw in a 128 × 128 orthographic view. `mesh_bytes` counts positions, normals, UVs, 32-bit indices and any four-influence skin buffers. `skin_influences` counts nonzero per-vertex weights. These are geometry estimates and exclude textures, engine overhead and GPU timing. `silhouette_m` compares outline support against the near tier.

```text
sphere back 1 24 12
joint root - 0 0 0
joint neck root 0 0 0
bind back neck
flowguide mane back path 0,-1,0 .7,-.7,0 1,0,0
plating crest back mane 9 .12 direction=0,35 overlap=.1,.25 spacing=.7,1.3
groom fur back mane 22 .4 .085 tip=.2 comb=0,0,.2 clump=.2 curl=.15 twist=35 cut=3,9
groomcomb fur 8 0,0,.3 .45
groomcheck fur 32 25
groomlod fur 12
rootinfo fur 8
require
```

## Finger spars and membranes

`webspar ID RADIUS LANDMARK LANDMARK ... [joint=NAME]` builds a round spar along 2–64 landmarks. `wingweb ID ALONG ACROSS THICKNESS SPAR SPAR ...` spans 2–16 adjacent spars in order from one edge of the wing to the other. Define each spar from root to tip. Bind all spars or leave all static. Use a uniform binding per spar. Every shared column follows its spar and only the free spans interpolate influences.

`ALONG` is 2–128 subdivisions along each spar and `ACROSS` is 3–96 subdivisions per bay. `camber=M` and `fold=M` control normal displacement. Increasing `pretension` from 0 toward 10 reduces both. `scallop` cuts back the free edge by a fraction from 0 to .75. `ribs=N rib=M` raises intermediate ribs and `veins=N vein=M` adds diagonal relief. Supply enough subdivisions to resolve the requested counts. Thickness, ribs and veins change the physical shell.

`webcheck ID [CLIP INTERVALS]` samples mid-surface attachment against the actual posed spar rings, tests face orientation against transported shading frames and scans edge extension and compression. `limit=20` means 20 percent strain and `gap=.0001` sets the maximum attachment gap in meters. The report gives high-strain sample and unique edge counts with up to eight individual edges, signed peaks and times. It locates the widest gap by spar, row and time, and names the first inverted face if one occurs. `strict=on` rejects excessive gaps, inversions or strain.

```text
landmark wrist - 0,0,0
landmark a wrist -.7,0,0
landmark atip a -.3,2,0
landmark b wrist 0,0,0
landmark btip b 0,2.1,0
landmark c wrist .7,0,0
landmark ctip c .3,2,0
joint root - 0 0 0
joint beat root 0 0 0
joint l beat -.7 0 0
joint m beat 0 0 0
joint r beat .7 0 0
webspar left .035 a atip joint=l
webspar middle .035 b btip joint=m
webspar right .035 c ctip joint=r
wingweb web 14 12 .014 left middle right camber=.11 pretension=.5 scallop=.09 fold=.018 ribs=2 rib=.009 veins=4 vein=.006
clip flap 1 loop
track flap beat 0,0,-95,0 .5,0,95,0 1,0,-95,0
track flap m 0,0,0,0 .25,6,0,2 .75,-4,0,-3 1,0,0,0
webcheck web flap 32
actionlayer flap flap delivery mix 1 fps=60
require
```

## Eyes, mouths and joint sleeves

`organlink CHILD PARENT OFFSET` attaches an existing object at a parent-local offset. Use `@LANDMARK` for a landmark frame. `rot=X,Y,Z` is a local rotation. `pivot=X,Y,Z` defaults to the offset and `axis=X,Y,Z` defaults to local X. `angle=DEG` rotates the part around that pivot. `organhinge CHILD DEGREES` updates this angle. A child inherits a uniformly weighted parent by default. Use `inherit=off` on a jaw or another part with its own joint. For a deforming host, `patchlink CHILD HOST POINT` projects a world point onto a triangle and uses its local tangent and surface normal. `lift=M` offsets the child along the normal. It also supports `rot` and `inherit`.

`eyelid ID EYE upper|lower OPENING THICKNESS` fits a thick front shell around a spherical or ellipsoidal eye facing local −Y. Set an opening of 0–75°, `gap=M`, `sides=24` and `bands=8`. `blink=0` is open. `eyeblink EYE FRACTION` updates both lids through full closure at 1. Blink and hinge values are rest-shape edits. Use joint tracks for animated rigid motion.

`organfit ID [CLIP INTERVALS]` checks pivot separation and forward-axis error on a mounted part, or attachment gaps along a sleeve. Defaults are `gap=.0001` m and `angle=.1` degrees. `organcontact FIRST SECOND [CLIP INTERVALS]` measures minimum and maximum separation, intersecting samples and maximum sampled interior vertex depth. Give closed outward solids. The test examines triangle crossings, vertex-to-face distances and edge pairs. The reported depth can be zero on an edge-only crossing. Use `min=M` for clearance and `max=M` for contact. Either check accepts `strict=on` to reject the batch.

```text
landmark skull - 0,0,1.5
joint root - 0 0 0
joint turn root 0 0 1.5
joint jaw turn 0 -.04 1.35
sphere head .4 16 8
bind head turn
organlink head @skull 0,0,0
sphere eye .08 16 8
organlink eye head .16,-.34,.1
sphere pupil .018 12 6
organlink pupil eye 0,-.078,0
eyelid upper eye upper 32 .002 gap=.0015
eyelid lower eye lower 22 .002 gap=.0015
eyeblink eye 1
box chin .45 .36 .06
bind chin jaw
organlink chin head 0,-.3,-.15 pivot=0,-.04,-.15 axis=1,0,0 inherit=off
box gum .24 .08 .04
organlink gum chin 0,-.1,.05
cone tooth .018 .008 .1 10
organlink tooth gum 0,0,.04
cone canine .008 .018 .1 10
organlink canine head 0,-.4,.065
clip close 1
track close turn 0,0,0,-40 .5,0,0,0 1,0,0,65
track close jaw 0,30,0,0 .5,0,0,0 1,30,0,0
organfit pupil close 12 strict=on
organcontact tooth canine close 16 min=.02 max=.4 strict=on
actionlayer close close delivery mix 1 fps=60
require
```

`skinbridge ID LOOP_A LOOP_B THICKNESS [steps=4] [bulge=M]` aligns two closed guides with equal point counts. Use 1–64 steps. The sleeve interpolates the two rings’ coordinates and skin influences. Bind both hosts or leave both static. The following example checks the two ends across a bend.

```text
cylinder a .25 .9 16 @0,0,-.6
cylinder b .25 .9 16 @0,0,.6
joint root - 0 0 0
joint arm root 0 0 -.6
joint elbow arm 0 0 0
bind a arm
bind b elbow
flowguide r1 a loop .25,0,-.15 0,.25,-.15 -.25,0,-.15 0,-.25,-.15
flowguide r2 b loop .25,0,.15 0,.25,.15 -.25,0,.15 0,-.25,.15
skinbridge sleeve r1 r2 .02 steps=6 bulge=.025
clip fold 1
track fold elbow 0,0,0,0 .5,30,0,0 1,0,0,0
organfit sleeve fold 8 strict=on
actionlayer fold fold delivery mix 1 fps=60
require
```

## Sampling and limits

Without a clip, checks use the rest geometry. Provide a clip and 1–240 intervals for equally spaced samples including both true endpoints, even for a looping clip. Use more intervals or inspect individual poses around a suspected peak. These checks measure the sampled meshes. Intersections or strain peaks between samples can escape detection.

Each organic input or output has a 250,000-triangle limit. The scene supports up to 4,096 organic records including layers, at most 64 layers per sculpted object, and a combined 65,536 guide points and growth roots. A field accepts 2–12 solids totaling up to 250,000 triangles. Its grid is bounded by 512 cells per axis, 500,000 samples and 1.6 million sample–operand pairs. Motion, projection and contact queries also have work limits. Reduce sample counts, simplify the source meshes or use a coarser grid if a limit is reached. Release named regions before changing connectivity. An invalid edit rejects the batch and keeps the previous scene.
