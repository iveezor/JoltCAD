# Optional precision CAD

Use this offline command-line tool to build a dimensioned solid, exchange STEP files, or prepare a mesh for print review. Keep the JSON design as the editable feature history. Open CASCADE stores double-precision boundary representations (B-reps) with analytic and rational surfaces. The desktop engine, GLB, JoltCAD mesh commands and 3MF use triangles. Only the JSON and STEP workflows produce solid geometry.

## Install once

Run from a source checkout. The desktop and ordinary JoltCAD commands have no dependency on this environment. Help and example generation work with standard Python 3.11+. The pinned CAD stack uses Python 3.12.

```sh
uv venv --python 3.12 target/design129/precision-py
uv pip install --python target/design129/precision-py/bin/python -r scripts/precision/requirements.txt
source target/design129/precision-py/bin/activate
python scripts/precision.py selftest
```

In Windows PowerShell use the same first command, then run the following commands.

```powershell
uv pip install --python target/design129/precision-py/Scripts/python.exe -r scripts/precision/requirements.txt
& ./target/design129/precision-py/Scripts/python.exe scripts/precision.py selftest
```

Use that interpreter in place of `python` below. The install needs compatible wheels for the host, including CadQuery, OCP, SciPy, Trimesh, Manifold and lib3mf. Commands never fetch packages, run a model as code or contact an editor.

When Python is outside the application path, set `JOLTCAD_PYTHON` to its absolute executable path, then run `joltcad precision selftest`. Intel macOS selects NumPy 2.3.5 and Numba 0.62.1 to use prebuilt LLVM wheels. The package list is separate from the Rust engine. Removing the optional environment leaves ordinary modeling and viewing available.

## Try the two-eye link

```sh
python scripts/precision.py example link.json
python scripts/precision.py solve link.json --set pitch=40
python scripts/precision.py inspect link.json --suppress Link.deburr
python scripts/precision.py build link.json delivery
python scripts/precision.py build link.json longer --set pitch=40 --only step drawing
python scripts/precision.py inspect delivery/model.step
python scripts/precision.py build delivery/model.step remesh --chord-mm 0.01 --angle-deg 10 --only glb 3mf
```

The default link measures 48 × 16 × 6 mm. Its two 6 mm bores are 32 mm apart. The sketch has 14 independent equations and zero remaining degrees of freedom. Suppressing `Link.deburr` leaves a volume of `(32 × 16 + π × (8² − 2 × 3²)) × 6` mm³. Increasing the pitch to 40 mm moves the right eye and recomputes both tangent lines.

Every output path must be new and its parent must exist. `solve` and `inspect` return a JSON report on stdout. `build` and `print` return a JSON summary and publish the completed files together in a fresh directory. Rejected jobs exit 2 and write an error on stderr. The source and earlier deliveries stay unchanged. Use `python scripts/precision.py COMMAND --help` for flags.

| Build output | Contents |
| --- | --- |
| `report.json` | Input SHA-256, units, applied parameters, residuals, face IDs, measurements, tolerances, exchange checks and mesh review |
| `bom.csv` | Counts by definition, occurrence paths, volume and optional mass per part |
| `model.step` | Millimetre STEP with exact surfaces, named faces, shared part definitions, nested assemblies and rigid placements |
| `drawing.svg` | A3 third-angle views, hidden edges, overall dimensions in mm, BOM and vertical bore centers and diameters when space permits |
| `model.glb` | Named triangles in metres with glTF Y up for Blender |
| `model.jolt` | Named Z-up mesh commands in metres with per-triangle UV islands and a final `require` |
| `print.3mf` | Millimetre triangle objects repositioned for print review, checked by lib3mf |

Use `--only step drawing 3mf glb jolt` with the desired subset. The report and BOM are always included. A design too large for JoltCAD's mesh command can still export STEP and GLB. The report explains an omitted JoltCAD file. Requesting only `jolt` makes that condition an error.

To open the editable triangle derivative in the main engine, use a new scene.

```sh
./joltcad build link.forge delivery/model.jolt
./joltcad run link.forge 'list;bounds;check'
```

## Design format

Provide UTF-8 JSON. IDs start with a letter and contain up to 48 ASCII letters, digits, underscores or hyphens. IDs are case-sensitive. Unknown fields, duplicate keys, unsupported operations and invalid numbers fail validation. Declare `name`, `unit` (`mm`, `cm`, `m` or `in`) and `tolerance` in the same length unit. All positions, dimensions and plane offsets in a design use its unit. Directions are normalized. Angles use degrees. Reports use mm, mm², mm³, kg and kg·m² as indicated by the field names.

Declare numeric `parameters` and refer to them with a whole string such as `"$width"`. Repeat `--set width=40` for distinct parameters. Substitution occurs before solving. No expressions or scripts are evaluated. The smallest standalone design is a single part.

```json
{
  "name": "Coupon",
  "unit": "mm",
  "tolerance": 0.0001,
  "parameters": {"width": 20},
  "parts": {
    "Block": {
      "density_kg_m3": 2700,
      "features": [
        {"id": "stock", "type": "box", "size": ["$width", 16, 10]},
        {"id": "bore", "type": "hole", "at": [5, 6, 0], "radius": 2, "depth": 10},
        {"id": "round", "type": "fillet", "edges": [["stock.xmax", "stock.zmax"]], "radius": [1, 3]}
      ]
    }
  }
}
```

### Sketches

The `sketches` object maps IDs to sketches. Use `example` for a complete sketch with an outer loop and two holes. These fields describe a sketch.

- `plane` optionally supplies `origin`, `normal` and `xdir`. Defaults are the origin, +Z and +X. The Y direction follows the right-hand rule. A zero normal or parallel X direction fails.
- `points` maps point IDs to initial `[x,y]` values in the local plane. Shared point IDs share variables.
- `curves` maps edge IDs to `["line",a,b]`, `["arc",start,center,end,"ccw"]` or `["circle",center,initialRadius]`. Use `"cw"` for clockwise arcs. Arcs maintain equal end radii. Circle radius is a variable until constrained.
- `constraints` maps individual rule IDs to the arrays below. Use quoted string IDs in JSON.
- `loops` lists arrays of curve IDs. List a single closed outer contour first, then disjoint holes. Construction geometry can stay outside the loops. Only feature creation needs a closed profile.

| Array | Effect |
| --- | --- |
| `["fix",p]` or `["fix",p,x,y]` | Lock to the initial point or a target |
| `["x",p,x]`, `["y",p,y]` | Set one coordinate |
| `["coincident",a,b]`, `["distance",a,b,length]` | Join points or prescribe their distance |
| `["radius",curve,r]` | Prescribe a positive arc or circle radius |
| `["horizontal",line]`, `["vertical",line]` | Orient a line in the sketch plane |
| `["parallel",a,b]`, `["perpendicular",a,b]` | Constrain two lines |
| `["symmetry",a,b,axisLine]` | Make two points mirror images about the line |
| `["tangent",a,b]` | Line and round curve, or external tangency of two round curves |
| `["tangent",a,b,"internal"]` | Internal tangency of two round curves |

Tangency applies to supporting curves. Share the endpoint or add coincidence when the contact must join two trimmed edges. Set plausible initial positions for the desired solution branch. The local SciPy least-squares solve reports the numerical Jacobian rank, equation count, degrees of freedom, solved points and residuals. Redundant equations do not consume extra freedom. An underconstrained sketch can build using its solved positions.

To test a conflict, add `"clash": ["distance","l","r",16]` to the example's constraints. `solve` reports `spacing` and `clash`, the residuals, and the rank and DOF at the inconsistent fit. Deletion trials isolate one locally conflicting set. Numerical nonconvergence is possible, especially from a collapsed initial sketch. The report does not prove global infeasibility.

### Parts and features

A part has an ordered `features` array and optional uniform `density_kg_m3`. Every feature needs a fresh `id` and `type`. Set `"suppressed": true` or pass `--suppress Part.feature` to skip it. Repeat that flag to skip dependents. Replaying a feature produces one connected, closed, valid solid. Empty, disconnected, open and non-manifold results fail. A failed feature returns `failed_feature` and the last valid volume, bounds and face IDs. No partial model is published.

| Type | Arguments and behavior |
| --- | --- |
| `box` | Positive `size` triple. Optional `at` is the minimum corner |
| `cylinder` | `radius`, `depth`, optional base `at` and `axis` |
| `sphere` | `radius`, optional center `at` |
| `pad`, `cut` | `sketch` and signed `depth` along its normal. A cut subtracts material |
| `revolve` | `sketch`, optional `at` and `axis` in part space, optional positive `angle` up to 360 |
| `hole` | `at`, `radius`, positive `depth` and optional `axis`. Set sufficient depth for a through hole |
| `boolean` | `tool` names a previously defined part. `op` is `add`, `cut` or `common`. The tool stays available |
| `fillet` | `edges` and positive `radius`. Supply `[startRadius,endRadius]` for a linear variable fillet along the OCCT spine |
| `chamfer` | `edges` and equal setback `distance` |
| `shell` | `faces` to open and positive inward `thickness` |
| `draft` | `faces`, pull `axis`, point `at` on the neutral plane and signed `angle`. The plane is perpendicular to the axis |
| `thread` | `at`, `radius`, `pitch`, `height`, radial `depth`, optional `axis`, `left` and `internal` booleans |
| `nurbs` | Convert the preceding solid to B-spline surfaces and preserve rational weights |

Default `at` is the origin and default `axis` is +Z where optional. Stock primitives, pads and revolves default to `op: add` and also support `cut` or `common` on existing stock. A thread sweeps a truncated V profile on a helical path, adding to a shaft or subtracting from an existing bore at the nominal radius. Its crest half-width is 0.065 pitch and its root half-width is 0.35 pitch. Leave that axial clearance at both ends. Depth must be below both pitch and radius. The profile has no fit class or thread-standard certification.

Read `features` and `instances.*.faces` in the report to select later operations. Use adjacent face pairs for `edges`, as in the coupon. Each pair must uniquely identify one edge. Box faces use `stock.xmin` through `stock.zmax`. Cylinders have `start`, `end` and `wall`. A pad has `start`, `end` and `side.curveID`. A shell exposes names such as `cup.inner.stock.xmin`. Shape history tracks unchanged, modified, generated and removed faces. Split descendants gain `#1`, `#2` and so on. Inspect again when topology changes. An old single-face selector fails on a split. Generated fallback names depend on geometry and cannot guarantee identity across arbitrary topology changes.

### Assemblies and measurements

With no `assembly`, each part appears once at its local origin. Supply an explicit list to exclude tool stock, reuse parts or nest groups. Each occurrence has an `id`, either `part` or `children`, and optional `at` and `rotate` triples relative to its parent. Use XYZ degrees and the document's length unit. The root name comes from the design. Paths for measurement exclude that root.

```json
{
  "assembly": [
    {"id": "Pair", "at": [0, 0, 2], "rotate": [0, 0, 90], "children": [
      {"id": "A", "part": "Block"},
      {"id": "B", "part": "Block", "at": [25, 0, 0]}
    ]}
  ],
  "measurements": {
    "gap": {"type": "interference", "instance": "Pair/A", "other": "Pair/B"},
    "slice": {"type": "section", "instance": "Pair/A", "at": [0, 0, 5], "normal": [0, 0, 1]},
    "probe": {"type": "distance", "instance": "Pair/A", "point": [0, 0, 5]},
    "pull": {"type": "draft", "instance": "Pair/A", "axis": [0, 0, 1], "faces": ["stock.zmin"]},
    "thickness": {"type": "wall", "instance": "Pair/A", "grid": 7}
  }
}
```

Merge these fields into the coupon. Alternatively, `--queries FILE.json` accepts just the measurement dictionary, with unique keys. Queries use world coordinates in document units for JSON or mm for STEP. `inspect` lists the available paths.

- B-rep integrals provide area, volume, centroid and an integration error estimate. Uniform density also yields mass, center of gravity and the inertia matrix about that center. Assembly mass counts each occurrence, including overlaps. Missing densities leave the total mass unknown.
- Sections intersect an infinite plane with a solid. The report includes regions, loops, analytic curve types, area and perimeter. Interference returns common volume, clearance and contact state.
- Signed distance is negative in material and positive outside, including inside a bore. The tolerance band returns zero.
- Draft uses the signed angle between the surface and pull direction. A wall parallel to pull gives zero and an upward cap gives +90°. Plane values are analytic. Curved faces use sampled normals.
- Wall analysis recognizes rectangular blocks, right circular cylinders, straight coaxial tubes and spheres and reports a closed-form `analytic_minimum_mm`. Otherwise this field is null. The independent `minimum_observed_mm` uses inward normal rays terminating on an opposed face. It is an upper bound from samples. The witness identifies both surfaces. Narrow regions and oblique walls can escape the grid. Wall and draft accept `grid` from 3 to 21, default 5.

## Exchange and print review

`inspect` and `build` accept self-contained STEP Part 21 files with declared units and one closed solid per leaf definition. STEP retains geometry, occurrences and face names. Keep the JSON for editable sketch constraints, feature ordering and material density. Imported names are normalized to safe IDs as needed. Every STEP export is reloaded before delivery. Checks cover units, hierarchy, face names, transforms, bounds, volume and sampled two-way distances from edges and face interiors. The timestamp in the STEP header is fixed for repeatable output.

Absolute tessellation defaults are `--chord-mm 0.03 --angle-deg 12`. The tool checks OCCT face deflection and samples triangle centers and edge midpoints against their supporting surfaces. It refines and retries up to four times. The report records observed deviations and signed mesh volume change. Sampling cannot prove a global maximum error. The GLB and JoltCAD derivatives lose analytic surfaces, feature history and double-precision coordinates.

GLB stores local vertices near the origin and puts the world offset on the node to preserve small details. Reports include per-object vertex rounding in mm for GLB, JoltCAD commands and the lib3mf readback. A conversion that collapses or reverses a face fails for that format. For distant objects with very small features, export only STEP and GLB or move the design closer to zero.

```sh
python scripts/precision.py print delivery/model.glb print-review --up auto
python scripts/precision.py print open.stl repaired --unit mm --repair --up=-z --overhang 50
```

Print input is a self-contained static triangle GLB in metres or an STL with explicit `--unit`. Both produce a fresh `print.3mf`, `report.json` and a byte-for-byte source copy. Revert using that copy. Positions on shared seams are welded at nine decimal places in mm. Repairs require `--repair` and can remove duplicate or degenerate triangles, fix winding, reorient shells and close three- or four-edge gaps. Check the before/after boundary counts, through handles, signed volume and sampled wall thickness, especially when a small opening was intentional. An open mesh's signed volume is diagnostic only.

Checks include edge incidence, consistent winding, one face fan per vertex, Manifold validation and strict lib3mf reimport. Disconnected solids become separate objects. Enclosed negative shells stay attached to their parent. `--up auto` compares six axis directions for lower overhang area and then greater plate contact. Default +Z preserves orientation. The report includes the placement matrix and its inverse. Overhangs use the angle from vertical and exclude plate-contact faces. The default limit is 45°. Drainage flags sealed cavities and estimates pockets by propagating reachable air upward on a 32³ grid. It assumes free space below the object. Grid resolution limits detection of small drains and pockets. Manifold checks are per object and do not certify material behavior, global self-intersection freedom, inter-object clearance or printability. Reports always set `manufacturing_certified` to false.

## Tolerances, limits and verification

The modeling tolerance spans 10⁻⁷ to 0.1 mm after conversion. For STEP input set `--tolerance-mm` directly, default 0.0001 mm. A kernel operation can give individual edges or vertices a looser tolerance. Check `kernel_tolerance_mm`, `within_model_tolerance` and `tolerance_exceeded` before relying on any dimensions.

Each job runs in a separate process with a 180-second timeout. Linux workers also cap virtual memory at 6 GiB and each file at 128 MiB. Inputs are limited to 4 MiB for JSON and 32 MiB for binary meshes or STEP. Designs allow 32 sketches and 32 parts, 48 points, 64 curves and 80 rules per sketch, 64 features per part, 32 thread turns, 1,200 faces per solid, 64 instances, eight assembly levels and 250,000 triangles total. The modeling envelope is ±1 km. Tessellation accepts 0.0001–100 mm and 1–60°. Use a simpler selection or coarser tessellation when a limit is reached.

```sh
python tests/precision.py
```

The tests use temporary directories, independent mathematical fixtures, OCCT STEPControl and CadQuery's separate assembly importer. With a release engine present, they build a real JoltCAD scene, check it, export GLB and prepare a 3MF from it. Set `JOLTCAD_PRUSA_SLICER` to an absolute path to a local PrusaSlicer CLI to also read the 3MF, compare dimensions and volume, and generate temporary toolpaths. That external check was exercised with PrusaSlicer 2.8.1 on Linux. The CLI itself never runs a slicer or sends a print job.
