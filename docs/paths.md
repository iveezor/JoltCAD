# Editable paths, surfaces and ornament

A curve or a section is construction data. It creates no triangles by itself. A generator reads those sources and creates an ordinary scene object, including its UVs and optional face materials. Editing a source rebuilds its consumers on the staged scene. A failed fit, invalid cap, exceeded budget or failed `require` rolls back the batch. Saving a project records the commands, so reopening it restores the editable construction.

Use meters, full widths and heights, XYZ vectors separated by commas, and degrees. Indices start at zero. Use a fresh ID for each source, part, pattern and level. Supply positional arguments before `key=value` options. For new parts put `@x,y,z`, `^rx,ry,rz` and `:material` last. Each example below starts in a separate empty scene. Run each block as a batch. Use `help design` to browse the signatures and `help railform` for one of them.

## Curves and arc length

`curve3d id kind control ...` accepts up to 512 controls. A control is `x,y,z`. For `nurbs` it can include a positive fourth weight. Coordinates are authored in the frame where they will be used, normally world space. A mounted guide, an engraving stroke and a bend guide use their receiver's local frame.

| Kind | Construction |
| --- | --- |
| `line` | Polyline. `closed=on` supplies the return edge. |
| `bezier` | Cubic chain with 3n + 1 controls in anchor, handle, handle, anchor order. |
| `bspline`, `nurbs` | Clamped splines. `degree=3` by default, range 1–7. Optional `knots=u,...` needs control count + degree + 1 nondecreasing values with clamped endpoints. Interior multiplicity is at most the degree. Weights range from 0.0001 to 10,000. |
| `arc` | `curve3d id arc centerXYZ startXYZ axisXYZ angle=90` rotates the start radius about a perpendicular axis. A signed full turn closes the circle. The default angle is 360°. |

For a closed Bézier or spline supply matching endpoint positions and `closed=on`. `curvept id i x,y,z[,w]` preserves an omitted NURBS weight. With `smooth`, moving a Bézier anchor translates its handles and moving a handle reflects its opposite through the anchor. Edit a knot with `curveknot id i value`. `curvejoin dst start|end src start|end c0|g1|c1` moves the destination endpoint once. C0 matches position, G1 matches tangent direction and C1 also matches derivative magnitude in normalized parameter space. Use a free, editable destination endpoint.

`curveinfo id` reports controls, spans, closure and integrated length. Add `point i` or `span i` to inspect a control or nonempty source interval. Use `fraction s` for normalized travel, `distance m` for absolute travel or `parameter t` for a normalized curve parameter. Sample counts and camera settings leave these definitions unchanged.

```jolt
curve3d badge nurbs 1,0,0 1,1,0,.70710678 0,1,0 degree=2 knots=0,0,0,1,1,1
curve3d spine bspline 0,0,0 0,.1,.2 .16,.12,.4 .24,0,.5 .3,-.12,.67
curveknot spine 4 .58
curvept spine 2 .14,.09,.4
curveinfo badge fraction .5
curveinfo spine span 1
railform border badge width=.02 height=.012 repeat=.1
railform back spine width=0:.06,.6:.035,1:.007 height=.025 end=tip
require
```

## Swept profiles and fitted trim

`railform id path[,branch...]` uses a rotation-minimizing frame with a distributed seam correction around closed loops. Set an initial width axis with `up=x,y,z`. Choose `shape=oval|ribbon|chisel` or supply `profiles=section` or `profiles=0:base,.45:middle,1:tip`. Custom profiles use their local XY coordinates and origin. They support one closed contour and keep authored dimensions unless `width` or `height` overrides them. Use `sides` to fix an oval's cross-section resolution. Otherwise it adapts to the active quality.

Use constants or up to 64 increasing keys such as `width=0:.03,.6:.018,1:.004` for width, height, roll, bank and taper. Interpolation is linear in fractions of arc length. Taper multiplies both dimensions. Roll turns the profile around the tangent, bank tilts the section about its width axis and `twist` adds a total turn along the guide. `rails=left` points the width axis toward a support curve. `rails=left,right` takes the axis from left to right and, by default, the width from their separation. All curves are sampled at matching travel fractions. The path sets the center.

`start` and `end` accept `flat`, `round` or `tip`. The last two taper to one sealed pole within `caplen` meters. A closed loop needs matching dimensions and integral total turns at the seam. Split a reversing cusp into branches. A comma list of up to 32 paths produces individually closed shells in one object. `branch=.65` scales the secondary shells. Their endpoints determine contact. Intersecting branches remain separate shells. A linked mirror follows one edit to the master.

```jolt
mat gold E4B75D .92 .18
curve3d scroll bezier 0,0,0 .07,0,.09 .17,0,.1 .19,0,.02
curve3d sprig bezier .11375,0,.07375 .11,0,.104 .157,0,.127 .178,0,.102
railform guard scroll,sprig shape=chisel width=0:.013,.65:.009,1:.004 height=.007 roll=0:0,1:15 branch=.62 start=round end=tip caplen=.006 repeat=.03 :gold
link guard opposite
scale opposite -1 1 1
pathset guard taper=0:1,.7:.85,1:.36
pathinfo guard
require
```

`inlaywire id path[,branch...] host` casts the guide along `axis=0,0,-1` in host space. The host must be closed. The first front-facing hit must lie on the requested patch. `faces=0,4-7` uses current triangle indices. Recheck them after remeshing. The wire follows the local normal and the host transform. Choose oval, ribbon or chisel, set `embed`, minimum remaining `wall`, edge `clearance`, optional ray `reach` and up to 64 `keepout=x,y,z,r|...` spheres. Embedded tips converge on the surface. The fit checks the supported footprint, exposed relief and back wall at sampled stations and spans. Narrow openings between probes may need extra `steps`. Detach before moving the wire independently.

```jolt
sphere guard 1 48 24
curve3d trace line -.35,0,2 .35,0,2
inlaywire band trace guard width=.025 height=.015 embed=.004 wall=.002 clearance=.01 keepout=.6,0,.8,.03 steps=12
reshape guard sphere 1.1 48 24
pathinfo band
require
```

## Sections and lofts

`section3d id x,y[:label] ... / x,y ...` defines an outer boundary and up to 15 interior holes. Use `origin=x,y,z normal=x,y,z axis=x,y,z` to set the local frame. The axis is projected into the plane. Alternatively supply coplanar XYZ points throughout. The first point becomes the origin and the first edge defines local X. `sectioninfo id` reports the frame and landmark names. `sectioninfo id point contour index` returns local and world coordinates. `sectionpt id contour index x,y` edits in the local frame, preserving the original indices even for clockwise input.

`skinloft id section section ...` accepts 2–64 stations in travel order. Give each hole the same contour index throughout. Use matching, unique corner labels in consistent cyclic order. A labeled corner stays aligned when a ring starts at a different vertex. Unequal intervals receive the union of their arc-length breaks. Unlabeled contours align by local radial direction. Use labels to disambiguate symmetric profiles. Planes must cross the loft and centers must be distinct.

`guide=curve` adds centerline curvature. `rails=label:path,...` adds curvature at up to 16 outer landmarks and interpolates it around the rim. Both use departure from the guide's chord over each interval, so every authored station remains exact. `start=x,y,z` and `end=x,y,z` set end tangents. `tension=0` gives ruled intervals and `tension=1` gives smooth interpolation. `steps` sets a minimum per interval. Closed caps retain interior holes.

```jolt
section3d first -1,-1:A 1,-1:B 1,1:C -1,1:D / -.2,-.2 -.2,.2 .2,.2 .2,-.2
section3d mid 1,1:C -1,1:D -1,-1:A 0,-1.15 1,-1:B / -.15,-.15 -.15,.15 .15,.15 .15,-.15 origin=.15,0,1 normal=.1,0,1
section3d last 1,-1:B 1,1:C -1,1:D -1,-1:A / -.15,-.15 -.15,.15 .15,.15 .15,-.15 origin=.4,0,2 normal=.2,0,1
curve3d shoulder bezier 0,0,0 0,.03,.5 0,.03,1.5 0,0,2
skinloft body first mid last rails=A:shoulder start=0,0,1 end=.2,0,1 repeat=.2
sectionpt mid 0 3 0,-1.2
sectioninfo mid point 0 3
require
```

## Recipe layers and local deformation

`pathinfo id` reports the current mesh, construction parameters and layer indices. `pathset id [layer] key=value ...` replaces options on the named layer, defaulting to the last one. `key=-` removes an explicit option. A stack holds at most eight layers. `pathpop id` removes the last modifier. `pathdetach id` keeps the evaluated mesh and stops regeneration. For unrelated topology or UV changes detach first. An external mesh edit can leave the recipe marked `current=false`. Regeneration refuses to overwrite such edits. Edit a link's source. Keep separate names for source recipes and derived levels.

`cagewarp id mode [target] ...` preserves the input UVs, triangle indices and hard boundaries and refits the normals. Stack modifiers on a generator or start from an ordinary static, unpinned solid with editable UVs. Release an existing editable topology cage first. The source snapshot is retained for regeneration. Add enough subdivisions before deforming a coarse input.

| Mode | Settings |
| --- | --- |
| `lattice` | `grid=3,3,3` gives a Bernstein control lattice with 2–8 controls per axis. `controls=i,j,k:dx,dy,dz\|...` uses local displacements in meters. |
| `bend curve` | Maps axial distance onto an open curve. `up=x,y,z` sets the initial transverse direction. |
| `shrink host` | Projects along local `direction=x,y,z`. Set `reach`, signed normal `offset` and `miss=error\|hold`. The default rejects missed rays. Moving the host or receiver refits the projection. |
| `twist`, `taper` | Set total `angle` or terminal `factor`. |
| `squash`, `stretch` | Use `factor` at or below one for squash and at or above one for stretch. Their transverse scaling compensates for axial volume change before falloff or locks. |

All modes accept `axis=x|y|z` (default Z), `strength=0..1`, axial `falloff=0:0,1:1`, local `bounds=minXYZ|maxXYZ`, `anchors=x,y,z,r|...` and `symmetry=x|y|z`. Symmetry mirrors the positive half across the bounds center. `freeze=base,tip,rim` locks selected axial ends or transverse extremes. Individual bounds such as `xmin,zmax` are also valid. Check aggressive bends for self-intersections.

```jolt
box hood 2 1 .2
subdivide hood 2 0
cagewarp hood lattice controls=1,1,2:0,0,.15|2,1,2:.02,0,.02 symmetry=x freeze=base,rim
pathset hood controls=1,1,2:0,0,.21
curve3d blank line 0,0,0 0,0,1
curve3d bend bezier 0,0,0 0,0,.35 .1,0,.65 .3,0,1
railform horn blank width=.15 height=.15 steps=16 @1.5,0,0
cagewarp horn bend bend freeze=base
cagewarp horn taper factor=.32 freeze=base
curvept bend 3 .45,.2,.92
require
```

## Grinds, engraving and small fitted parts

`bladegrind id` grows from the base toward +Z. `length`, `width` and `height` give length, full edge-to-edge width and full ridge thickness. `style=flat|hollow|convex` selects the primary grind. `edge` is the micro-bevel radius, `ridge` the distance from the center to the ridge, `fuller` the flat channel width and `depth` the recess on each face. `point=.79` begins the terminal taper. The edge, shoulder, land, groove wall and floor share a continuous closed surface. Use `polish`, `land` and `floor` for separate material names. `grindslice id fraction` reports the analytic section before engraving or cage deformation. At the pole the dimensions converge to zero.

`runecut id stroke[,stroke...]` cuts an existing part. Choose `face=front|back|both|top|bottom|left|right` and `kind=v|u`. Front is −Y, back is +Y and `both` uses that pair. Strokes are projected onto the axis-aligned, connected planar patch below the first stroke. They must fit on the same material land on each requested face. Crossings and joins are combined as distance contours. The narrow floor retains a separate core even on the V cut. Set full `width`, maximum `depth`, minimum remaining `wall`, edge `margin`, `copies` and local `offset=x,y,z`. Use `wallmat`, `enamel` and `core` for independent materials. Emission is optional. Back-wall checks use the original dense contour samples before straight spans are simplified. Use a different operation on curved faces.

```jolt
mat steel 91ABC0 .85 .24
mat polish FFF8DA 1 .08
mat dark 273240 .8 .6
mat enamel 114478 .1 .15
mat core 65B6EC
bladegrind sword length=.8 width=.08 height=.012 style=hollow edge=.0003 fuller=.022 depth=.002 polish=polish floor=dark :steel
curve3d zig line -.004,0,.025 .004,0,.035 .004,0,.025 -.004,0,.035
runecut sword zig face=both kind=v width=.002 depth=.0008 copies=17 offset=0,0,.025 wallmat=polish enamel=enamel core=core
grindslice sword .4
pathinfo sword
intersections sword
require 20000
```

`quillwing id` makes 1–16 asymmetric feathers in one mesh. `hand=left|right`, `spread` in degrees and `overlap` control the fan. `layer` is the depth spacing between feathers. Adjust it for large bends. `asym` shifts the tapered spine, `bend` curves it sideways and `arc` curves it in depth. `marks` and `markwidth` cut fine chases across the vane. Assign `crest`, `trough` and `chase` materials. Each feather is closed.

The full package includes a feather study in `benchmarks/design/README.md`. It compares two detail levels with matched front, clay, profile and close views.

`gemcut id` takes `diameter`, polygon `sides`, crown and pavilion angles in degrees, a fractional `table`, girdle thickness and bezel width. `gap` measures downward from the lower girdle to the contact lip. Set `prongs`, claw radius `claw` and `metal`. The prongs contact actual facet midpoints and follow the crown slope. `fallback=material opaque=on` assigns an opaque stone finish while keeping the facets. The bezel, stone and claws are separate closed shells. The claw roots engage the bezel.

`gripwrap id` makes a closed leather surface on an oval taper with a rolled helical overlap. `taper` is the end-to-start scale. `pitch` follows the mean slant, `overlap` adds strip width, `roll` sets relief height and `seam` rotates the hidden UV seam. `stitch` gives target surface spacing. Each usable turn fits a whole number of stitches by measured 3D travel. Use `stitch=0` for plain leather. `thread` and `hole` are radii. Thread ends enter real recessed holes. Use `threadmat`, `holemat` and `edgemat` for finish slots. The overlap is relief on the continuous leather shell. Thread and claw contacts can appear in `intersections` reports.

```jolt
mat gold F9D677 .9 .16
mat shadow 422A17 .4 .65
mat satin C79745 .8 .43
mat blue 0F4185 .1 .14
mat navy 203860 .2 .24
mat flax E9D7AE
mat oxblood 52291A
quillwing right count=6 crest=gold trough=shadow marks=6 steps=38 @.023,0,0 :satin
quillwing left count=6 hand=left crest=gold trough=shadow marks=6 steps=38 @-.023,0,0 :satin
gemcut cut diameter=.04 sides=12 prongs=6 crown=32 pavilion=41 metal=gold fallback=navy ^90,0,0 :blue
pathset cut diameter=.044 opaque=on
gripwrap handle length=.114 pitch=.018 overlap=.0025 stitch=.008 threadmat=flax repeat=.014 @0,0,-.2 :oxblood
pathset handle length=.18
pathinfo cut
pathinfo handle
require
```

## Hierarchical arrays

`patharray id source domain [target] ...` creates linked occurrences named `id.0`, `id.1` and so on. The original stays in the scene. A template `group.*` nests the parts of an earlier array or a prefix selection. Example `wheels.0.2` is spoke 2 of wheel 0. Nested groups follow their parent in creation order.

| Domain | Placement |
| --- | --- |
| `path curve` | Equal arc distance. Local X follows travel. `up` orients local Z. |
| `boundary section` | Perimeter distance. `loop=0` is the exterior. Higher indices select hole rims. |
| `radial` | Set `center`, `axis`, reference radius direction `up`, `radius`, `start` and signed `arc` in degrees. Local X is radial. A full circle excludes the duplicate endpoint. |
| `panel section` | Area-weighted samples of the filled polygon, excluding holes. |
| `surface host` | Area-weighted samples of transformed triangles. Optionally filter by `normal=x,y,z cone=degrees`. Margins include patch boundaries and sharp edges. |

Choose one of `count=n`, `rule=name factor=n` or `spacing=m`. Spacing fits a whole count to the available length or estimates an area count from spacing squared. `arrayrule name n` creates or changes a shared integer. Use `margin`, spherical `footprint` radius, extra center clearance `gap`, exclusions `avoid=x,y,z,r|...` and `onhit=error|skip` on linear layouts. This is a center-spacing test. Allow enough radius for the largest rotated or scaled variant. Area layouts retry deterministic samples to fill the requested count. Use `seed` for reproducible scatter and `variants=obj,...` for additional source choices. `align=off`, `origin`, `offset` and `rotate` control orientation and pivot.

`arraytune id key=value ...` changes the layout. Use `key=-` to clear an option. `skip=i,j` leaves holes in the ordinals. `arrayitem id i` accepts `skip=on|off`, a listed `variant`, `offset`, `rotate`, uniform `scale` and `mat`. Use `arrayitem id i reset` to clear that override. Overrides survive reducing and restoring a count. Use `arrayinfo id` to inspect placement counts. `arrayrelease id` leaves ordinary linked objects. Release nested dependents first.

```jolt
box spoke .1 .01 .01
box spare .06 .03 .01
box post .01 .01 .04
curve3d grille line 1,0,0 3,0,0
arrayrule teeth 6
patharray row post path grille rule=teeth factor=2 margin=.05 skip=1
patharray spokes spoke radial radius=.24 rule=teeth seed=17 variants=spare
arrayitem spokes 2 variant=spare offset=0,0,.01
patharray wheels spokes.* radial count=2 radius=1.2
arrayrule teeth 8
arrayinfo wheels
require
```

## Adaptive levels and distance review

Generators share `quality=edit|render|delivery`, `chord` in meters, `turn` in degrees, `importance=.1..10`, `repeat` in meters per UV tile and `crease` in degrees. Increasing importance tightens chord and angular tolerances. The default chord and turn pairs are 0.25 mm and 12° for edit, 0.045 mm and 6° for render, 1 mm and 24° for delivery. Sampling checks intermediate bends, cross-section direction and profile landmarks. Explicit `steps` and `sides` continue to constrain a derived level. A straight section may retain support stations for tiny bevels, contact checks or material transitions.

U accumulates transverse distance and V follows longitudinal travel on strips and sweeps. A grip rounds transverse repeats to whole tiles at the mean circumference to match both sides of the seam. Caps use planar coordinates. Engraving extends the starting face's affine UV mapping. Cage deformation keeps the original UVs. Use an atlas before painting a unique image across overlapping or repeating islands.

`pathlod src new edit|render|delivery` evaluates a static copy at a new quality. Set `pixels=n span=m pixel=.5` for a projected error allowance or supply `camera=name` to use a saved camera's near object depth, sensor, lens and pixel width. A lower pixel density can relax the tolerances. `edgelevel src new radius quality` uses the same controls for a convex, single-material bevel with 1–16 segments. These are ordinary additional scene objects. Keep review copies out of the final export by using a separate delivery project or deleting unwanted copies before export. A master edit leaves existing snapshots unchanged.

`pathdetail id span=m sizes=64,256,1024` estimates feature widths in pixels at the chosen span. `detailmask src new pixels [span=m]` creates a colored review copy. Red means under one pixel, amber one to under two, green at least two. These are nominal width estimates. View angle, contrast and occlusion still affect readability.

`pathlod ... bake=256 cage=.003` unwraps the new mesh and projects the detailed source within a local cage. The map size can be 64–1,024 pixels. This transfers opaque base color, tangent-space normals, roughness, metallic and optional emission. It removes chased cuts and stitches from the receiver geometry. Real engravings remain unless `grooves=map` is requested. A stone can use `opaque=on` with its configured fallback on a geometry level. Transparency, subsurface and advanced optical layers cannot be flattened by the detail bake. Check `pathinfo new` for coverage, projection retries, nearest compatible samples and per-feature texel counts. A missed receiver texel or a lost thread, chase or core rejects the bake. Enlarge the map, adjust the cage or retain geometry for close views.

```jolt
mat gold E4B85B .9 .16
mat ink 301C12 .4 .52
quillwing quill length=.12 width=.036 height=.005 marks=6 markwidth=.0012 crest=gold chase=ink
pathdetail quill span=.12
detailmask quill p64 64 span=.12 @.06,0,0
detailmask quill p256 256 span=.12 @.12,0,0
detailmask quill p1024 1024 span=.12 @.18,0,0
pathlod quill small delivery pixels=64 span=.12 bake=256 cage=.003 @.24,0,0
pathinfo small
require
```

```jolt
mat dark 201620
mat blue 1E95CC
emission blue 1AA5F2 2
box tablet .12 .012 .12
curve3d sign line -.035,0,-.02 0,0,.026 .035,0,-.02
runecut tablet sign width=.009 depth=.002 wallmat=dark core=blue
pathlod tablet small delivery bake=256 cage=.003 grooves=map @.15,0,0
pathinfo small
require
```

A single generator is limited to 160,000 triangles and a guide to 4,096 adaptive stations. A pattern permits 1–4,096 placements. The scene's ordinary object, triangle, material, texture and retained-control budgets also apply. Use lower sampling density, fewer copies or separate assemblies when approaching those limits.
