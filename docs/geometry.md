# Geometry reference

Each command builds **one closed triangle mesh in local coordinates**. Use meters in a right-handed frame with +Z up. The object origin stays at local `0,0,0`. Box, cylinder, cone, sphere and torus are centered there. Extrude keeps the supplied XY positions, lathe keeps the supplied heights, and loft and tube keep all supplied coordinates. This matters for rotation and scale.

Append `@x,y,z` for world position, `^rx,ry,rz` for XYZ rotation in degrees or `:material` for an existing material. Omit them for the origin, zero rotation and `default`. Supply each once at most, in any order, after all shape arguments. Use a new object ID. To replace only the local mesh, use `reshape id shape args...` without suffixes. This rebuilds normals and UVs too.

## Signatures

Brackets mark trailing optional positional arguments. The value after `=` is the default. Type only the value. Each comma-separated point or colon-separated section must be one token. The final ellipsis means that more points or sections can follow.

```text
box      id x y z [bevel=0 [segments=3]]
cylinder id radius depth [sides=32]
cone     id bottom_radius top_radius depth [sides=32]
sphere   id radius [sides=32 [rings=16]]
torus    id major_radius minor_radius [sides=48 [tube_sides=12]]
extrude  id depth [smooth] x,y x,y x,y ...
lathe    id sides [smooth] radius,z radius,z ...
tube     id radius sides [smooth] x,y,z x,y,z ...   (last point = first point closes a ring)
taper    id z,width,depth[,x,y] z,width,depth[,x,y] ...
loft     id [smooth] z:x,y:x,y:x,y z:x,y:x,y:x,y ...
limb     id sides x,y,z,r[,high] x,y,z,r[,high] ...
sheet    id thickness row row ...   (row = x,y,z/x,y,z/...)
```

Lengths are positive unless a zero is explicitly allowed. Coordinates can be negative. Inputs are finite 32-bit floats with absolute value at most 1,000,000. Counts are integers. Every `sides` value is 3–512. Model near the origin with dimensions large enough to survive rounding. The builder rejects collapsed triangles, triangles facing against their average normal, and collapsed or flipped UV triangles.

## Bevel an existing solid

Use `bevel id radius [segments=3]` before painting. The radius is in local meters. One segment gives a flat chamfer and 2–16 segments round the edges. For example, `cylinder cap .3 .18 32;bevel cap .025 4;require` softens the rim and the vertical edges. On a link family, edit the source. The operation preserves transforms and materials, rebuilds normals and planar UVs, and updates linked copies. Run `unwrap` for a unique atlas.

The tool offsets face planes on closed convex meshes with three planes meeting at each corner. It accepts up to 4,096 input triangles and 258 planes. Concave shapes, oversized radii, collapsed patches, pinned weights and active regions can prevent a bevel. For a new rectangular part, the built-in box radius is cheaper and has a dedicated UV layout. For subdivision surfaces, use `catmull` or `subdivide` instead.

## Working examples

These lines can be submitted together on an empty scene. Their nominal triangle counts total **2,860**.

```text
box panel 2 1 .2 .04 3 @-4,-3,0
cylinder post .35 2 24 @0,-3,0
cone shade .8 .35 1 32 @4,-3,0
sphere globe 1 @-4,0,0
torus ring .9 .15 @0,0,0
extrude angle .4 0,0 2,0 2,.4 .4,.4 .4,2 0,2 @3,-1,0
lathe vase 32 .5,0 .8,.7 .3,1.4 .35,1.5 @-4,3,0
tube rail .06 12 0,0,0 0,0,1 1,0,1 1,0,0 @0,3,0
loft taper 0:-1,-1:1,-1:1,1:-1,1 2:-.5,-.5:.5,-.5:.5,.5:-.5,.5 @4,3,0
check
```

## Smooth limbs and sheets

`limb` runs one smooth body through every point and swells or narrows to every radius. Two numbers per point give half the width across the path and half the height. Ends are round, and radius 0 at an end makes a tip. Straight even stretches get no extra rows, bends get as many as the sides need. A bend that is tighter than its own thickness is narrowed there.

`sheet` is a curved solid skin through rows of points. All rows have the same number of points. A point given twice in a row is a hard corner. A row whose points are all the same makes a fan, such as a wing that opens from its wrist.

```text
limb horn 10 0,0,0,.05 0,.06,.18,.035 0,.02,.34,0 :bone
limb thigh 16 .1,0,.9,.1,.16 .16,-.04,.6,.08,.12 .16,.06,.3,.05
mirror thigh x
sheet awning .02 -1,0,2.2/0,0,2.3/1,0,2.2 -1,-.6,2/0,-.6,2.1/1,-.6,2 -1,-1.1,1.7/0,-1.1,1.8/1,-1.1,1.7
```

For a creature draw every part as a limb, add the other side with `mirror S x`, then melt all of it into one skin with `remesh b.* 12000 name=body blend=.05`. The result is ready for `etch`, `coat` and `autorig`.

## Curves through a few points

Write `smooth` before the points of `loft`, `extrude`, `lathe` or `tube`, and one curve runs through all of them. A point given twice stays a corner. The curve gets as many steps as it needs, and the surface is shaded smooth up to 40 degrees.

```text
lathe vase 32 smooth 0,0 .3,0 .3,0 .5,.4 .2,.9 .3,1.1 @-2,0,0
extrude window .02 smooth -.6,0 .6,0 .7,.2 .5,.5 -.4,.52 -.62,.25 ^90,0,0
tube rim .02 10 smooth .5,-1,.5 0,-1,.9 -.5,-1,.5 0,-1,.1 .5,-1,.5
loft hood smooth 0:.7,0:.7,0:.68,.5:.4,.75:0,.8:-.4,.75:-.68,.5:-.7,0:-.7,0 1:.65,0:.65,0:.62,.45:.38,.7:0,.76:-.38,.7:-.62,.45:-.65,0:-.65,0 1.5:.45,0:.45,0:.42,.35:.25,.5:0,.55:-.25,.5:-.42,.35:-.45,0:-.45,0 @2,0,0 ^90,0,0
```

A smooth `loft` curves around its rings and from one ring to the next. Eight points per ring and four or five rings make the cabin of a car, a hull, a helmet or the head of a robot. `boolean` cuts windows into it. A smooth `lathe` that starts or ends on the axis meets it level, as a dome does. Give that point twice for a sharp tip. A circle needs eight points.

## How the shapes work

| Command | Shape, constraints and shading | Triangles |
|---|---|---|
| `box` | Full X, Y, Z dimensions. Bevel is a radius in `[0, min(x,y,z)/2)`. Zero keeps sharp edges. With a bevel, 1 segment produces flat chamfers, 2–32 produce rounded edges and spherical corner patches. Bounds are preserved. | 12 sharp, otherwise `12 + 24s + 8s²` for s segments |
| `cylinder` | Z axis, full depth, smooth wall with flat end caps. | `4n − 4` |
| `cone` | Radius at −depth/2 followed by radius at +depth/2. Either can be zero for a tip. Both positive give a frustum. Smooth wall, flat cap at each nonzero end. | `2n − 2` with a tip, otherwise `4n − 4` |
| `sphere` | UV sphere with n longitude intervals and 2–256 latitude intervals from south pole to north pole. Smooth radial normals. | `2n(rings − 1)` |
| `torus` | Centerline radius R in XY and circular tube radius r. Require R > r > 0. Outer radius R + r, inner radius R − r. Tube sides 3–256. Smooth radial tube normals. | `2n × tube_sides` |
| `extrude` | A single simple XY polygon, 3–512 points, either winding. Extends from −depth/2 to +depth/2. Concave outlines work. Omit the repeated closing point. Corners on a straight side are dropped. Holes, touching edges, crossings and points that double back are invalid. Hard side edges and flat caps. | `4p − 4` |
| `lathe` | Revolve 2–512 radius and height pairs around Z. List them along the surface from the bottom up. Flat steps and undercuts are allowed. For a hollow part go up the outside and down the inside, ending on the axis for a cup (`lathe cup 32 0,0 .4,0 .5,1 .45,1 .35,.05 0,.05`) or beside the start for an open ring. A zero radius is allowed only at an endpoint, with at least one positive radius in the profile. The outline may not cross itself. Ends close automatically. Smooth around each band, sharp at profile breaks. | `2n(p − 1) − nt + (2 − t)(n − 2)` for t tips |
| `tube` | Sweep a circular section along 2–512 open polyline points. Flat caps, smooth sides. Each section lies normal to the bisector of adjacent unit tangents. The first and last sections follow their end segments. The first and last points must differ. The frame rotates minimally between successive tangents. | `2np − 4` |
| `taper` | Connect 2–128 rectangular rings in strictly ascending Z. Supply positive full widths and depths and optionally each ring’s XY center (defaults to 0,0). Example `taper mast 0,.8,.8 2,.4,.4,.1,0 3,.35,.35`. Uses the same capped geometry, UVs and validation as a four-corner loft. | `8 × (rings − 1) + 4` |
| `loft` | Connect 2–128 simple XY sections in ascending Z. Each section has the same 3–128 vertices in matching order and winding. Corners may be straight and may bend the other way in the next section if no side passes through another. Uses planar triangles with flat normals and closes both ends. | `2 × sections × vertices_per_section − 4` |
| `limb` | Smooth curve through 2–257 points with a radius, or half width and half height, at each. The width lies level and across the path. Round caps reach past an end by its radius, radius 0 makes a tip. Rows are added only where the curve needs them. Too tight a bend is narrowed. | Depends on the curve, `2 × sides` per row |
| `sheet` | Smooth surface through 2–256 rows of points with a thickness centered on it. Smooth front and back, flat rim. Creases sharper than smooth shading can show become hard edges. | Depends on the curve, 12 when flat |

Here n is `sides` and p counts supplied points. Both `tube` and `lathe` require `n × p ≤ 65,536`. Revolved profiles start at +X and advance toward +Y. Choose multiples of four around full circles and even latitude counts to sample the principal extrema exactly.

### Troubleshooting

- **Loft twists too far.** Pair matching corners first. Each corresponding edge pair must turn less than 90°. After conversion to counterclockwise winding, matching corners must both turn inward or both turn outward. The cross product with the next edge in the opposite ring must retain that turn. Concave sections also check for contact between nonadjacent side strips. Add a matching intermediate section or change the starting vertex.
- **Folded tube.** Keep successive points distinct, avoid reversals and choose a radius smaller than the bend clearance. A valid local triangle check does not guarantee global clearance between distant parts of a path. Inspect tight bends visually.
- **Unexpected cap or wall.** Lathe and tube generate solid volumes. For a hollow profile, model a separate cutter and use `boolean target difference cutter`. For an exact circular loop use `torus`.
- **Visible facets.** Shading changes normals. Increase the relevant side, ring or segment count to improve the silhouette. For a circular section of radius R, the maximum chord deviation at n sides is `R × (1 − cos(π/n))`.

## Named edge loops

Use a named loop to revise a cap, cuff or reveal without rebuilding the rest of the object. This example makes a tapered L-shaped part. Submit each numbered step as one request.

1. `loft wall 0:0,0:3,0:3,1:1,1:1,3:0,3 1:0,0:2,0:2,.8:.8,.8:.8,2:0,2;loops wall z max`
2. `region rim wall z max;region_info rim`
3. `trial region_info rim;offset rim 0 0 .002;region_info rim;require`
4. With the same revision, send `offset rim 0 0 .002;require`. The rim rises from 1 to 1.002 m. Send `undo` with the new revision to restore it.

`loops id axis level` finds closed loops of **existing** edges in a local X, Y or Z plane. Use lowercase `x`, `y` or `z` and `min`, `max` or a coordinate in meters. A triangle with exactly two vertices in the plane contributes its edge. This skips cap diagonals. The plane tolerance is 0.000001 m. Each result lists unique points, stored vertices including seam copies, incident triangle count, bounds and one seed. Extrude and loft report crossing segment numbers starting at one.

`region name id axis level [seedX,seedY,seedZ]` saves exactly one loop on an independent object or link source. If a hollow part has two rims, copy the desired seed triple from `loops` without the `seed=` prefix. It must match a point within 0.000001 m. Ambiguous, missing, open or branching selections fail. Use `region_info` to list names and `region_info name` for current local bounds. Combined region storage is limited to six million vertex references.

`offset name dx dy dz` translates the whole loop in local meters. Scale affects world distance. The operation moves every split copy together, preserves triangle indices and UVs, and updates affected normals within their existing smoothing groups. It rejects coincident destinations, collapsed faces and faces turned by 90° or more. Check distant surfaces visually for intersections. This operation translates an existing loop and cannot create a new cut.

A named region follows further offsets even when the loop leaves its original plane. Translation, rotation, scale, material and UV edits preserve selection. Mesh replacement, deletion, subdivision, decimation, shading rebuilds and unwrapping require releasing affected selections with `unregion name` first. Reselect on the new mesh. Releasing a region keeps previous edits and weight corrections. For a smooth skin, use `unpin name` first to release the correction as well.

## UV layout and topology

UV origin is the top-left of the image. U increases rightward, V downward. Normals point outward and exterior triangles wind counterclockwise. UV seams, hard edges and poles can give multiple vertices the same position. Weld by position for connectivity checks while preserving split attributes for rendering.

- Box uses a 3-column by 2-row atlas. Columns are X, Y and Z face pairs. Positive faces occupy the top row. The vertical walls run upright. Each edge and corner patch projects into an adjoining face cell. A narrow strip is reserved even for small bevels to keep UV triangles distinct.
- Sphere U follows longitude, V runs from the north pole to the south. Torus U runs around Z, V decreases through a complete tube turn starting at the outer equator.
- Extrude, lathe, tube and loft reserve V from 0 to 0.25 for caps, with the lower or starting end on the left. Side walls use V from 1 to 0.25. Extrude U follows perimeter from the first vertex, counterclockwise. Lathe and tube U follow section angle, with V proportional to profile or path distance. Loft U advances equally per edge and V follows height.
- These are deterministic starter charts with no padding for texture baking. Check seams and texel scale with a checker material. Use `uv` for tiling and offset. For authored textures that require a particular unwrap, inspect the exported model before relying on the mapping.

## Shaped parts and fitted lettering

Use the regular placement suffixes on each of these builders. All create closed meshes. Use `reshape` to replace geometry while keeping its placement and material.

| Command | Behavior |
|---|---|
| `mesh ID x,y,z,u,v ... / i,j,k ...` | Indexed mesh with top-left UVs, outward triangles and zero-based indices. Split seams by repeating a position with another UV. Requires closed, consistently wound edges and nonzero UV and geometric areas. Starts flat shaded. |
| `sweep ID rx ry twist sides x,y,z x,y,z ...` | Transport an elliptical section along an open polyline. The twist in degrees accumulates with distance. Use intermediate points around bends. |
| `leaf ID length width fold arc [steps]` | Thin closed blade along Z. Positive fold raises the central ridge. Arc is the displacement along local Y. Steps range from 2 to 127, default 16. |
| `deform ID bend⎮twist degrees` | Bend toward local X or twist about Z by up to ±360°. The lowest Z stays fixed. Subdivide first for smooth curvature. Repeated edits accumulate. |
| `text ID width height depth STOCK ROOM [curve=6]` | Centered XY lettering with extrusion along Z. `curve=2` keeps small letters light for games. Fit the bundled Inter outlines within both limits. Up to 64 characters. Spaces and underscores both give a space. Missing glyphs fail. For engraving, overlap a solid with this mesh and use `boolean solid difference ID`. |
| `kit NAME plaque⎮door⎮clock` | Front faces −Y. Use at, yaw, scale, palette and accent as for architecture. The clock accepts hour=1..12. |

Replace both lines on a copy of the workshop scene with `reshape sign.title text .49 .073 .004 STOCK;reshape sign.subtitle text .49 .073 .004 ROOM;require`. The screws, arch and lettering pivots remain fixed.
