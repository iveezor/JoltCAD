# Physical assemblies and body surfaces

The commands in this chapter edit the native scene. A saved project replays the construction, mates and measurements. Ordinary mesh queries, rendering and GLB export see the current evaluated geometry and pose. The diagnostic images stay separate. Each example starts from an empty document unless marked as a continuation. Send a group of lines as one semicolon-separated batch when a later check should roll back an earlier edit.

## Dimensions and work planes

```text
units mm
allowance reveal 3 .2
sized box SUV 200cm 4914 1.8m
sized box brightwork .3 1in $reveal @0,0,1cm
units in
partsize SUV m
partsize brightwork mm
unitvalue 1in mm
units m
require
```

- `units` reads the current setting. `units mm|cm|m|in` changes the default for physical lengths in this chapter. It leaves geometry, stored dimensions, legacy commands and exports in meters. Use suffixes on individual lengths to override the default. Angles use degrees and accept `deg`. Direction vectors, indices, ratios, pixel counts and fractions are unitless.
- `allowance name nominal tolerance` records a positive length and an absolute tolerance from zero to the nominal value. Use `$name` wherever a physical length is expected. Use the plain name for a clearance argument in `panelfit`, `windowfit` or `panelgap`. `unitvalue length unit` converts a length and reports any associated tolerance.
- `sized` accepts the existing `box`, `sphere`, `cylinder`, `cone`, `torus`, `move`, `at`, `origin` and `rotate` grammars, with physical dimensions and positions. Keep segment counts as integers. `partsize S [unit [datum]]` projects the selected mesh vertices onto the requested axes. The defaults are the current unit and the fixed `world` frame.
- `datum name originXYZ xDirectionXYZ normalXYZ` creates an oriented plane. Give each triple as one comma-separated token. The normal defines local +Z. The projection of the X direction into the plane defines +X. `onframe id datum localXYZ [rx,ry,rz]` sets a part's origin and orientation in that frame. `turnabout S datum angle` rotates a selection about its normal through the frame origin.

Use `pointread FEATURE` to inspect a position in meters, `snappoint id FEATURE` to move a part's origin there, or `pivotref id FEATURE` to move the pivot while leaving the geometry in place. Changing a pivot has the same mesh restrictions as `origin`. Set pivots before adding local hardpoints and photo landmarks.

| Feature | Point returned |
| --- | --- |
| `point XYZ` or `local datum XYZ` | World or frame coordinates |
| `vertex id i` | Evaluated mesh vertex |
| `edge id triangle k t` | Fraction from triangle corner k to the next corner |
| `face id triangle u v` | Weights 1−u−v, u and v on the three corners |
| `nearest id XYZ` | Closest point on a triangle |
| `curve t XYZ XYZ ...` | Fraction of an explicit polyline's length |
| `path id t` | Arc-length fraction on a named curve, sampled at 4,095 positions |
| `boundary id:edge t` | Arc-length fraction along a panel edge |
| `planes A B C` | Unique intersection of three datums |
| `pierce datum XYZ directionXYZ` | Intersection of an infinite line with a datum |

Indices start at zero. Fractions are in [0,1]. A triangle edge index runs from 0 through 2. Mesh indices can change after retessellation.

## Hood and fender

```text
allowance reveal 3mm .2mm
bodypatch hood 20 24 2mm -1,-1,0 -.5,-1,.05 0,-1,0 -1,0,.08 -.5,0,.18 0,0,.1 -1,1,0 -.5,1,.07 0,1,0
bodypatch wing 20 24 2mm .005,-1,0 .505,-1,-.15 1,-1,-.21 .005,0,.1 .505,0,-.05 1,0,-.11 .005,1,0 .505,1,-.15 1,1,-.21
joinreport wing:u0 hood:u1 50 32 25
panelfit wing:u0 hood:u1 g2
bodypoint hood 5 0,0,.14
joinreport wing:u0 hood:u1 50 32 25
panelfit wing:u0 hood:u1 g2 reveal
gasket seal hood:u1 wing:u0 .8mm 10
bodypoint hood 5 0,0,.16
bodypoint hood 8 .018,1,.04
panelgap wing:u0 hood:u1 reveal 50 strict
require
```

`bodypatch id nu nv thickness XYZ ... [:mat]` samples a square Bézier control net of 4, 9 or 16 points. U varies fastest. The cross product of increasing U and V points toward the front skin. Thickness extends behind it. Choose 4–256 intervals per axis and at most 32,768 cells. All commands creating a panel or fitting accept a final `:mat`. `bodypoint id index XYZ` edits one local control and rebuilds dependent parts. `bodyinfo id` shows inputs and tessellation. `panelat id u v` samples the displayed front triangles at normalized grid coordinates and rejects the inside of a cutout.

Write edges as `part:u0`, `part:u1`, `part:v0` or `part:v1`. The digit fixes the named parameter at the beginning or end. The other parameter increases along the edge. Append `r` to reverse traversal, as in `hood:v1r`. Check corresponding endpoints before fitting.

- `bodyfill id nu nv thickness U0 U1 V0 V1` builds a Coons patch from four edges or `@curve` paths. Opposite boundaries run in the same direction. The corners must agree within 0.001 mm. Authored curve changes rebuild the fill. `scanbody id hostS datum width height reach nu nv thickness` captures a grid of first hits along local −Z. A miss rejects the scan. This grid is a snapshot.
- `panelfit follower:edge master:edge g0|g1|g2 [allowance]` matches position, adds a common tangent plane for G1, and matches cross-boundary normal curvature for G2. The follower needs at least six intervals across the join and the same number of stations along it as the master or an integer multiple. The solver distributes the change across the follower and preserves the opposite three rows. A new fit on the same edge replaces the old fit. Cycles and contradictory corner constraints fail.
- `bodyblend id A:edge B:edge steps thickness g1|g2` spans separate boundaries with a quintic blend, using 8–128 intervals. `panelround id A:edge B:edge radius0 radius1 steps thickness` cuts two unscaled hosts at a coincident corner and adds a circular fillet with linearly varying radii. Supply 6–128 steps. Both commands require equal station counts. Fillet cross-sections must be coplanar and have room for the tangent points. Use a blend when section planes disagree.
- `paneltrim id edge width [endWidth]` cuts back along the actual sampled cross-sections, with optional linear variation. The allowance form of `panelfit` first fits the join and then searches each section for the requested distance to the master edge. Cut physical gaps before scaling. `flange id host:edge width angle thickness` forms a separate return. Zero continues outward and positive angles bend toward the back. `gasket id A:edge B:edge radius sides` routes a tube midway to the nearest opposite boundary. Check its solid clearance with `partclear`.
- `joinreport A:edge B:edge [stations [az el]]` compares corresponding parameter samples including both endpoints. It gives the peak distance in mm, angle between evaluated front normals, cross-curve curvature difference in inverse meters, and reflected-direction error in degrees. Every peak includes its station and world location. Defaults are 50, 32° and 25°. Check smoothness before cutting a reveal.
- `panelgap A:edge B:edge allowance [stations [strict]]` samples 2–256 positions at uniform arc length along A and measures each to the closest point on the entire B polyline. It reports both corner gaps, all values and the worst error. The default is 50 stations. Append `strict` after the count to reject a failed batch.

These are discrete surface and derivative measurements. Retest with a finer grid near tight radii. A fit stores the assembly frames at creation so opening a door does not recut its gap. Live measurements follow the current world pose. Apply a rigid mate to any separate return or fitting that should move with its parent. Use `bodyrelease S` to keep the evaluated meshes and discard their construction history before direct mesh replacement or UV edits. Include dependent panels in the release or release them first.

## Door travel and contact

```text
box chassis .2 .2 .8
box door 1 .04 .8
box stop .09 .09 .4 @.5,.5,0
hardpoint post chassis 0,0,0 1,0,0 0,0,1
hardpoint pin door -.5,0,0 1,0,0 0,0,1
mechanism swing hinge pin post 0 95deg
sweepjoint swing 0 90 90 door stop
drivejoint swing 25
jointstate swing
partclear door stop 3mm
require
```

- `hardpoint name object|- localXYZ xDirectionXYZ axisXYZ` creates a local frame or a fixed world mount with `-`. `hardpointinfo name` reads its world pose. `unport name` removes an unused mount.
- `mechanism id fixed childPort parentPort` aligns both frames. For `hinge` and `slider`, add `minimum maximum [initial]` after the ports. The default initial value is zero and must be inside the limits. Rotation and translation use the parent's local +Z. Each driven part has one parent. Release legacy socket attachments before mating a driven part.
- `drivejoint id value` sets an absolute position. `gearlink follower driver ratio [offset]` evaluates driver × ratio + offset. Ratios use degrees and meters, including mixed drives. Offset uses the follower's units. Every dependent limit must hold. `ungear follower` keeps the current value. `explodejoint id XYZ` adds an offset in the parent mount frame. Use `0,0,0` to reassemble. `jointstate id` reports the pose and residuals. `unmount id` disconnects the child at its current pose.
- `partclear S T [minimum]` finds the nearest triangle witnesses between disjoint selections. Touching within 0.00001 mm, intersections and solid containment count as contact. Use closed, consistently wound solids for containment. `surface_mm` is the distance between skins and `gap_mm` becomes zero in contact. A requested clearance can fail before contact.
- `sweepjoint id from to intervals movingS obstacleS [minimum]` checks a cloned scene in travel order. The initial 1–512 intervals subdivide when the maximum relative travel could hide an interference. A hit reports the first pair, position, bracket and witness points. `sample_min_mm` on a clear sweep is the smallest sampled gap. The bracket is a numerical refinement interval. Mesh resolution and floating-point pose precision also affect accuracy. A near tangency that cannot be resolved, or exhaustion of the work budget, can fail the query. Shorten the range or select fewer parts. The limits include 4,096 pairs, 250,000 selected triangles, 4 million accumulated pose triangles and 4,096 poses.

## Locked photo measurements

```text
camera frontCam 0 -5 1 0 0 1 36 36 900 600
photoguide frontRef front frontCam
refpoint axleL - -.9,0,1
refpoint axleR - .9,0,1
refpoint roof - 0,0,1.8
rulerref track axleL axleR 1800mm 1mm fit
rulerref diagonal axleL roof 1205mm 2mm test
refscale fit
correspond frontRef axleL 269.5 299.5 .5 fit
correspond frontRef axleR 629.5 299.5 .5 fit
correspond frontRef roof 452.5 143.5 .5 test
calibview frontRef lens
sealguide frontRef
photoinfo frontRef
reproject frontRef test
metricerror diagonal
```

`photoguide id front|side|rear|threequarter camera [image.png|- [mask.png|-]]` snapshots a saved perspective camera. Referenced opaque PNGs must be beside the document and match its pixel dimensions. A mask accepts pixels with mean channel value at least 128. Keep the source files beside the project for replay. `photoinfo id` gives the pose, intrinsic parameters, scale, count, lock state and SHA-256 digest of the decoded reference inputs.

`refpoint name object|- XYZ` defines an object-local landmark or a world point. `correspond guide point x y sigma fit|test` records one image observation per point. The top-left pixel center is (0,0), X increases right and Y down. Supply positive pixel uncertainty. `rulerref name A B length sigma fit|test` stores a physical dimension and its length uncertainty. `refscale fit` solves one global scale from fit rulers by inverse-variance weighting. This scales landmark positions about the world origin for measurements and calibration only. The exported mesh stays at its modeled size.

`calibview guide lens|radial|pose|full` uses only fit correspondences and their uncertainties. Lens solves focal length. Radial also solves the first radial coefficient k1 on normalized camera coordinates, multiplying the projected offset by 1 + k1·r². Pose solves six extrinsic parameters. Full solves all eight. The minimum fit counts are 1, 2, 4 and 6 respectively. Use distributed landmarks with depth variation and start near the camera pose. Singular data, a folded radial model at a measured point or a failed solve rejects the edit. Calibration belongs to the guide and leaves the saved render camera intact.

Use `sealguide guide [digest]` after calibration. Supply the digest from `photoinfo` whenever the guide uses a file. The lock freezes the guide's calibration, observations and shared reference scale, and replay verifies the image content. An entire held-out view can use a known camera with only test observations. `markpixel guide point` projects one current landmark. `reproject guide [test|fit|all [offset]]` reports RMS and maximum errors in pixels, RMS divided by uncertainty, mask misses and up to 96 individual residuals per page. It defaults to test observations. `metricerror ruler` separately gives the raw and calibrated lengths and signed error in mm.

## Cabin and glazing

```text
allowance window 3mm .2mm
allowance skin 2mm .05mm
mat clear F5FAFF 0 .04
finish clear transmission=.95 ior=1.45 thickness=.004
bodypatch frame 16 12 $skin -1,-1.5,.2 1,-1.5,.2 -1,-1.5,1.8 1,-1.5,1.8
cutwindow frame 2 3 14 10 12mm 10mm
windowfit glass frame window 4mm 1mm :clear
offsetskin lining frame -30mm $skin
bodypatch seat 10 10 55mm -.6,0,.65 .6,0,.65 -.6,.7,.7 .6,.7,.7
stitchrail piping seat:v0 10mm 7mm .5mm
datum chair 0,.35,.54 1,0,0 0,0,1
seattracks rails chair .6 .75 32mm 24mm
bodypatch dash 16 10 3mm -.8,-.95,.64 .8,-.95,.64 -.8,-.4,.72 .8,-.4,.72
cutwindow dash 6 3 10 7
flange trim dash:v0 12mm 90 1mm
camera front 0 -4 1.8 0 .3 .8 40 36 240 160
throughglass front seat glass 48
cabinfit glass frame trim dash .2mm
datum footwell 0,-.675,1 1,0,0 0,0,1
lightleak dash footwell 1.4 .4 1 36 12
require
```

- `cutwindow body u0 v0 u1 v1 [lip depth]` cuts one rectangular grid opening with a closed return. Leave at least one outside cell and span at least two intervals per direction. A lip and depth form a stepped rebate. `windowfit id body allowance thickness [seatGap]` fits a glass patch along the same surface, allowing lateral clearance and a gap to the landing. The material controls optical transmission. `offsetskin id body signedOffset thickness` creates a lining along the surface normals and carries through an existing opening.
- `stitchrail id body:edge pitch stitchLength radius` centers up to 2,048 separated stitches along the actual edge. `seattracks id datum length gauge width height` places two rails along local +Y at the requested center spacing, with `id.left.slide` and `id.right.slide` hardpoints.
- `throughglass camera cabinS glassS [samples]` counts geometric sightlines through the selected panes to the nearest other part. It treats all other parts as occluders. Check `opaque_glazing` and render the view to verify the glazing finish. `cabinfit glassS surroundS trimS backingS maxFloat` checks solid contact and counts trim pieces whose closest distance to their backing exceeds the limit.
- `lightleak S datum width height reach nx ny [strict]` casts a rectangular grid of rays from a datum down local −Z. It reports misses, estimated open area, first uncovered ray, direction and view angles. Aim the datum at the region expected to block light. Smaller holes can lie between rays. `strict` rejects any miss.

## Review surfaces and highlights

Use `bodymap S zebra|lines|curvature|sections|deviation az el [referenceS|- [range]]` for a 64 × 64 text view and quantitative summary. Azimuth 0° faces the front from −Y, 90° looks from +X and elevation 90° looks down from +Z. Vary the angles with the same selection to move the reflected lines across a join.

Send `bodysheet NEW_FOLDER S az el [referenceS|- [range [size]]]` alone to write `zebra.png`, `lines.png`, `curvature.png`, `sections.png` and `review.json` to a new sibling folder. The default size is 512 pixels square, with a range of 64–1,024. The curvature image estimates signed normal change on the visible skin. The sections image shows world-height contours. Supplying a reference adds `deviation.png`, which compares frontmost orthographic depths at shared pixels. Red is toward the eye, blue away, violet only in the selection and gold only in the reference. The default color range is ±3 mm.

- `bodydeviation S reference [tolerance]` measures unique test vertices to the nearest triangles of one reference object, with a default tolerance of 0.2 mm. It gives a one-way distance and the worst witness in world space.
- `bodycomb id u|v row [gain [offset]]` reports signed normal curvature in inverse meters, the peak station and world-space base and tip of each whisker. The default gain is 10 mm per inverse meter. Pick a row that does not cross an aperture. Offset pages through 96 interior stations at a time.
- `bodysection S datum [offset]` intersects meshes with the datum plane and reports unique segments, length, open ends, branches and coplanar face count. Offset pages through 96 segments at a time.
- `clipreport camera [threshold]` counts pixels reaching the threshold in any channel or all channels in the saved-camera PNG, including the background. The default is 254 on an 8-bit scale. This checks display clipping after rendering.
