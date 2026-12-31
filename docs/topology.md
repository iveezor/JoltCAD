# Editable topology and live modifiers

An editable cage holds ordered polygon loops, shared vertices, marked edges and independent attributes on each face corner. Triangles are derived for display and delivery. Ordinary objects keep their existing storage and the convex `bevel` command remains available. Use local meters and angles in degrees.

## A live headlamp reveal

Submit these lines in order on a new document. The cutter stays addressable while hidden from rendered views, native GLB and Studio. Moving it re-evaluates the opening and the selected fillet.

```text
mat copper CC6622 .6 .2
mat face 14354A
box panel 6 5 1 :face
cylinder lamp 1.2 1 20 @0,0,.65
cut_preview panel reveal difference lamp slot=copper
cutlive panel reveal difference lamp slot=copper
fillet panel .08 4 edges=rim:reveal
move lamp .25 .3 0
fillet_edit panel segments=6
fillet_info panel
intersections panel
require
```

Use `slot_bake panel 1024 4` for a single Studio surface. Native GLB export retains the material slots.

## Construct, promote and inspect

```text
cage id [planes|quads|triangles]
polycage id solid|sheet x,y,z ... / i,j,k[,l][|hole...] ... [@x,y,z] [^rx,ry,rz] [:material]
cage_info id [faces|edges|vertices [offset]]
cage_face id fN [offset]
boundaries id [offset]
intersections id
cage_apply id
cage_release id [flatten]
```

`cage` promotes an existing mesh, including a `mesh` import. By default, `planes` merges compatible coplanar tessellation. UV breaks, split normals and interior vertices can prevent merging. `quads` pairs compatible neighboring triangles, preferring long diagonals. `triangles` keeps the original faces. Many editing commands promote an uncaged solid automatically. Edit the source of a linked family. Copies and mirrors keep the evaluated cut geometry and a snapshot of the remaining modifiers.

`polycage` creates a new object. Indices begin at zero. Each space-separated polygon has a counterclockwise outer loop seen from outside, followed by oppositely wound hole loops separated by `|`. Write `i:u:v` in place of each vertex index for explicit UVs on a polygon. If omitted, its UVs are projected in the face plane. One shared vertex may have different UVs on different faces. Avoid repeated vertices, unused points, folded faces and collapsed UV triangles. Solids must close with consistent outward winding.

Persistent IDs are `vN` for a vertex, `eA-B` for the unordered edge between two vertices and `fN` for a face. They can have gaps after deletion. Read IDs from `cage_info`. The face view includes the source face, owner, material and corner values. Pages contain at most 32 entries. Offsets count entries from zero. `intersections` checks the active display surface and returns up to 32 face pairs, with a final boolean indicating coplanar contact.

`cage_apply` freezes the active level, live cuts and modifiers into a new cage. This releases the cutters. `cage_release` keeps the current triangles and ends cage editing. Supply `flatten` to acknowledge discarding additional slots, colors, masks and custom weight channels. Give sheets thickness first. A change that would destroy a live modifier, seam selection, named region or pinned coordinate can fail. Resolve the affected IDs or freeze the relevant modifiers before retrying.

## Name a selection

```text
pick id name face|edge|vertex predicate [or|and|minus predicate ...] [invert]
picked id name [offset]
unpick id name
```

Use an explicit comma list of like IDs, a range such as `f0-11`, `all`, a named set such as `@guard`, or one predicate from the table. Operations run left to right. `invert` complements the set in the current cage. Stored sets retain IDs. Each use checks that every ID remains present. Reselect if a cut or a local operation removes those IDs. For moving features, pass a predicate such as `rim:reveal` directly to the fillet to resolve it again on every evaluation.

| Domain | Predicates | Meaning |
| --- | --- | --- |
| Any | `x:min`, `y:max`, `z:.4` | All points of the element lie on the stated local axis plane |
| Face | `material:gold`, `owner:reveal`, `source:f3` | Effective slot, generating feature or source ID |
| Face | `normal:+z`, `island:f0`, `incident:guard` | Axis-facing polygons, edge-connected component or faces touching named edges |
| Edge | `boundary:lid`, `rim:reveal`, `open` | Boundary of named faces, perimeter of a generating feature or open border |
| Edge | `loop:e0-1`, `ring:e0-1` | Continue through nonadjacent faces at each vertex, or cross opposite edges of quads |
| Edge | `angle:30[:90]`, `curvature:-100:-80` | Absolute or signed dihedral angle bands, inclusive, with an omitted maximum of 180 |
| Edge | `sharp`, `weighted` | Marked split or positive bevel weight |
| Vertex | `of:guard` | Points used by any named set |

An ambiguous continuation reports the vertex or face where the walk failed. For a guard, use `pick guard lid face z:max` followed by `pick guard rim edge boundary:lid and angle:30`. Inspect `picked guard rim` before `fillet guard .025 4 edges=@rim`.

## Local face, edge and vertex tools

```text
edit_preview id face|edge|vertex operation arguments...
face_edit id inset faces width [region|individual] [slot=material]
face_edit id extrude faces signedDistance [region|individual] [slot=material]
face_edit id recess faces width depth [region|individual] [slot=material]
face_edit id poke faces [distance=0]
face_edit id subdivide faces
face_edit id bridge fA,fB [twist=0] [slot=material]
face_edit id rip faces dx dy dz
edge_edit id split edges fraction
edge_edit id loopcut eA-B fraction
edge_edit id knife fN vA|eA-B:t vC|eC-D:t
edge_edit id bisect faces x|y|z coordinate
edge_edit id rotate eA-B
edge_edit id dissolve edges
edge_edit id fill edges [material]
vertex_edit id move vertices dx dy dz
vertex_edit id merge vertices distance
vertex_edit id slide vertices +x|-x|+y|-y|+z|-z fraction
vertex_edit id constrain vertices +x|-x|+y|-y|+z|-z coordinate
```

The preview executes the same local operation on a temporary scene. It reports triangle counts and the affected face and vertex IDs. Follow `edit_preview hood face recess @lid .5 .3 slot=dark` with `face_edit hood recess @lid .5 .3 slot=dark` to commit that operation. Both preserve the rest of the document on failure.

Inset, extrusion and recess keep the selected working face IDs and assign new IDs to the side bands. A region shares its boundary and averages incident normals. Use `individual` to treat the selected polygons separately. Positive recess depth travels inward after the inset. Poke fans a single outer loop to its average point. Local subdivision adds edge and face points without smoothing the rest of the cage. Bridge removes two faces with equal loop sizes and connects their rims. Twist is an integer offset in corners. Rip separates the selected faces with a nonzero translation and marks the object as a sheet.

Fractions are strictly between zero and one. Split is measured from the lower vertex ID. Loop cuts follow a quad ring from the seed, carrying the fraction across faces. Knife joins two points on a simple face. Each endpoint can be an existing corner or a position such as `e4-5:.25`. Cut edges are split on both incident faces with per-side interpolation. Bisect connects the two crossings of a plane through a selected face. Rotation flips a shared triangle diagonal. Dissolve merges compatible faces. Protected seams and creases prevent unsafe merges. Fill needs complete open loops. Vertex merge acts only on the requested points, with a maximum of 4,096 per operation. Slide and constrain choose the incident edge most aligned with the stated direction, excluding the selected neighbors. Ties report the candidate IDs. A constraint must be strictly inside the support edge.

## Fillets and live cuts

```text
fillet id size [segments=3] [edges=angle:30] [measure=radius|width] [profile=.5] [end=flat|arc] [inner=flat|arc] [outer=arc|flat] [harden=on|off] [slot=material]
fillet_edit id [segments=N] [radius=R|width=W] [other options...]
fillet id off
fillet_info id
bevel_weight id edges weight
cut_preview id feature union|difference|intersect cutter [slot=material] [map=source|planar]
cutlive id feature union|difference|intersect cutter [slot=material] [map=source|planar]
cutstack id feature up|down|remove
cutstack id apply
cuts id
```

The fillet follows selected nonflat edges on a closed cage. A radius gives the circular setback at the default profile. Width sets the face setback directly. Use 1–32 segments. One segment makes a chamfer. Profile spans .05–.95, with .5 circular. A positive edge weight scales the chosen size. Select `edges=weighted` to exclude unmarked edges. Choose end treatment for single-edge terminations and inner or outer treatment at junctions. Arc junctions use a common sphere where the incident supports admit one and a stitched fan elsewhere. Hardened normals blend across the strip while preserving adjacent faces. A supplied slot covers the band, otherwise it inherits the adjacent finishes.

`fillet_edit` changes only the specified options. Set `slot=-` to restore inheritance. `fillet_info` reports selected edges, concave edges, junction counts and the local collapse bound. Nonlocal collisions can occur earlier. A rejected size reports an offending edge and `limit_m` when known, or a smaller tested value if one succeeds. Rollback keeps the previous surface and stack intact.

Live cuts run in list order in target coordinates. Every feature name on a target must be unique. Target fragments trace their source polygon and interpolate corner values. Tool walls inherit their own finish and UVs unless `slot=` or `map=planar` overrides them. A tool can serve multiple targets. Its transform, mesh or finish change invalidates dependents. Cycles, open operands, ambiguous results and near-tangent fragments are rejected. Separate touching surfaces or offset the cutter beyond the reported tolerance. Use `cutstack id apply` before directly changing cut faces. After the final feature using a tool is removed or applied, that tool becomes visible again.

## Materials, normals and delivery

```text
slot id faces material|-
slot_bake id [size=1024 [padding=4]] | off
corner_attr id fN vN uv u v
corner_attr id fN vN color r g b
corner_attr id fN vN mask value
corner_attr id fN vN weights w0 w1 w2 w3
corner_attr id fN vN normal x y z
sharp id edges on|off
face_strength id faces strength
normals_weighted id areaExponent angleExponent [limitDegrees=180] | off
normal_transfer id source [maxDistance [faces]]
```

`slot` assigns an existing material. A dash restores inheritance from the object's base material. Native GLB groups runs as named material primitives under the original part node. Primitive extras include `joltSlot` and `joltFaceIds`. Per-corner colors are linear `COLOR_0` values. Masks and normalized four-component weights use `_JOLT_MASK` and `_JOLT_WEIGHTS`. These custom channels are separate from the rig's joint bindings. Use values in 0–1, with a positive weight sum. Rig weights on cut surfaces use exact coordinate matches and barycentric transfer for new points. The standard normal bake on the host also applies to its slots. Ordinary `unwrap` transfers the host texture set. Run it before adding textures to explicit slots. Authored material names remain available for selection after an unwrap or a normal bake.

For Studio, request `slot_bake` on a solid with multiple finishes or corner colors. It validates and stores an export recipe for an opaque PBR atlas. Every Studio preparation uses the current export surface, including its UVs, albedo, corner colors, roughness, metalness and reoriented tangent normals. It keeps the editable UVs and native GLB intact. Use sizes 64–2,048 pixels and padding 0–32 below half the size. Advanced optical finishes and subsurface effects require native delivery. Studio's sealed-part checks and split limits still apply.

Sharp edges split the smoothing fan. Weighted normals use exponents from 0 to 2, strengths from 0 to 10,000, and a dihedral cutoff from 0 to 180 degrees. Explicit corner normals stay independent. Normal transfer samples the source in world space with inverse-transpose normal transforms. A sample beyond the supplied maximum distance rejects the operation.

## Sheets, thickness and independent levels

```text
polycage wing sheet 0,0,0 6,0,0 6,6,0 0,6,0 2,2,0 2,4,0 4,4,0 4,2,0 / 0,1,2,3|4,5,6,7
boundaries wing
mat brass DD9911
membrane wing .1 outside rim=brass
require
```

An explicit sheet permits unbranched open boundaries. Its native GLB material is double-sided and the node carries `joltSheet`. The membrane adds an offset back surface and closes every outer and inner rim. Choose `inside`, `center` (default) or `outside`. Turn it off to recover the original sheet. Overlap and inversion checks apply to the generated surface.

```text
membrane id depth [inside|center|outside] [rim=material]
membrane id off
crease id edges weight
corner_crease id vertices weight
subsurf id preview sculpt export
cage_level id preview|sculpt
subsurf_info id
```

Creases and corner weights range from 0 to 1. Each Catmull–Clark level starts from the cage and its modifiers. Levels 0–5 are allowed within resource limits. `cage_level` switches the active display. Both native GLB and Studio use the export level. Rig pins address exact coordinates. For hand-painted pins, align the active and export levels or apply the final geometry before painting weights. Polygons with holes are decomposed only in the subdivision working copy. The evaluation order is live cuts, membrane, fillet, subdivision, normals and relative UV transforms.

## Repair with stable IDs

```text
repair_stage newID from source
repair_stage newID solid|sheet vertices / polygons
diagnose id [offset]
repair_preview draft operation arguments...
repair draft drop faces
repair draft loose vertices
repair draft weld vA vB
repair draft junction eA-B vN
repair draft orient fN
repair draft flip fN
repair draft fill eA-B
repair draft move vertices dx dy dz
repair_back draft
repair_apply draft [@x,y,z] [^rx,ry,rz] [:material]
repair_discard draft
```

A repair draft is quarantined outside the display and delivery graph. Use the same coordinates and loops as `polycage`, or clone a source control cage into a new draft. `diagnose` identifies duplicate and loose elements, junctions, winding, nonmanifold edges and vertex fans, inverted shells, slivers, unexpected holes, intersections and coplanar overlap. `repair_preview` reports added and removed issues. Use explicit IDs to remove a face, remove unused points, weld a coincident pair, split a support through a T-junction, orient one connected shell, reverse a face, fill a boundary by seed edge or move selected points. Moving points reprojects affected faces. `repair_back` toggles the most recent repair. Journal undo covers earlier transactions. Only a clean draft can become a new object through `repair_apply`.

Each cage supports at most 524,288 corners or vertices and each polygon at most 2,048 total corners. Imported display meshes are limited to 524,288 indices before merging. Each live boolean operand is limited to 20,000 triangles with up to 32 features per target. Selection storage allows 512 names and 524,288 memberships per cage. Shared control cages and selections are counted once against six million retained entries per document. Intersection and junction searches have bounded candidate counts. Split a dense assembly or lower the subdivision level if a bound is reached. Finish edits before a final unwrap and check the result with `require`.
