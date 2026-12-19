# JoltCAD 1.1.0 design checklist

This index follows the 129 requested improvements. Each row links to its working interface and primary regression suite. The [measurement notes](../benchmarks/design/README.md) distinguish automated results, optional fixtures and outstanding evidence. Comparisons with Blender require matched tasks and independent quality ratings.

The normal build includes the modeling engine. Design graphs, precision CAD, interchange and paired evaluation run as explicit local workers. See [build options](BUILDING.md) for reduced builds and the dependencies of each worker.

## Four starting points

- Use [selective fillets](topology.md) on named edges of extrusions, lofts and cut solids. Inspect the support and radius before accepting.
- Use [signed cavity baking](texturing.md) for independent recess shading and edge highlights.
- Choose the [joint delivery profile](profiles.md) to combine compatible meshes while keeping independently animated parts separate.
- Use [wheel motion](kinematics.md) to derive roll from signed travel and radius. Bind a brake caliper to the mount and its rotor to the roll joint.

## AI requests, editing and recovery

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| A01 | [Tell the model what is actually available](sessions.md) | `capabilities` pages the enabled signatures and explains build limits. The catalog suite checks successful execution of every advertised verb. | [Tests](../tests/capabilities.rs) |
| A02 | [Keep high-level procedural recipes](designflow.md) | Parameterized guard, wire and feather recipes produced 107,276 command bytes from a 453,044-byte fixture. Setup and helper costs are measured separately. | [Tests](../tests/designflow.py) |
| A03 | [Retain a dependency graph](designflow.md) | Typed formulas and a dependency graph rebuild affected parts. A width change refits dependents while protected features keep their fingerprints. | [Tests](../tests/designflow.py) |
| A04 | [Edit stable selections by intent](designflow.md) | Intent queries rank named features and preview exact affected IDs. Ties require a disambiguated selection. | [Tests](../tests/designflow.py) |
| A05 | [Send concise structured diagnostics](sessions.md) | Structured errors identify the command, available units, limit and repair. An excessive bevel returns its limiting corner. | [Tests](../tests/operation.py) |
| A06 | [Store reference and design constraints](designflow.md) | Project constraints store references, masks, required dimensions, cameras, notes and keep-outs for the next session. | [Tests](../tests/designflow.py) |
| A07 | [Build a proposal and repair loop](designflow.md) | Bounded alternatives and repairs are ranked under immutable checks. Changing the camera or lowering a target cannot rescue an invalid option. | [Tests](../tests/designflow.py) |
| A08 | [Protect approved regions](designflow.md) | Object, seam, material and rig locks separate direct changes from surrounding light spill in image masks. | [Tests](../tests/designflow.py) |
| A09 | [Reduce requests and image traffic](designflow.md) | A persistent process caches graph products, checks and images. The local vision experiment counts actual text and image tokens. Hosted usage requires provider telemetry. | [Tests](../tests/designflow.py) |
| A10 | [Handle interrupted requests safely](sessions.md) | Cooperative deadlines and cancellation guard atomic writes. `receipt` recovers journaled operations and rejects mismatched retries. | [Tests](../tests/operation.py) |
| A11 | [Build reusable procedural libraries](designflow.md) | Versioned local recipe dependencies reproduce seeded gold wire, grille trim and vein variations offline. | [Tests](../tests/designflow.py) |
| A12 | [Measure the real user loop](sessions.md) | Optional client durations complement server phase, interruption, cache and desktop readiness events. Unknown user or provider times stay unknown. | [Tests](../tests/operation.py) |

## Mesh editing and topology

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| M01 | [Keep a real editing cage](topology.md) | `polycage` and `cage` retain polygon loops, holes, face IDs, directed edges and corner data across journal replay. | [Tests](../tests/topology.rs) |
| M02 | [Select by meaning and shape](topology.md) | `pick` creates named sets using face, ring, island, ownership and geometric predicates. `picked` shows the result before an edit. | [Tests](../tests/topology.rs) |
| M03 | [Use multiple finishes per mesh](topology.md) | `slot` assigns materials to faces. GLB carries the slot splits and source identity. `slot_bake` supports a flattened delivery. | [Tests](../tests/topology.rs) |
| M04 | [Add local face operations](topology.md) | `face_edit` supports region and individual inset, stepped recesses and normal extrusions. `edit_preview` checks the proposed result. | [Tests](../tests/topology.rs) |
| M05 | [Add edge and vertex operations](topology.md) | `edge_edit` and `vertex_edit` support local cuts, loops and topology changes. Ambiguous crossings and incompatible bridge loops fail. | [Tests](../tests/topology.rs) |
| M06 | [Universal bevel modifier](topology.md) | `fillet` and `fillet_edit` change selected cage edges on extrusions, lofts and boolean rims. Invalid width or ambiguous support fails atomically. Keep `bevel` for fast convex work. | [Tests](../tests/topology.rs) |
| M07 | [Control highlight normals](topology.md) | `normals_weighted`, `face_strength`, `sharp` and `normal_transfer` control highlight continuity across transformed parts. | [Tests](../tests/topology.rs) |
| M08 | [Keep cutters editable](topology.md) | `cutlive`, `cutstack` and `cut_preview` keep named cutters and dependencies editable. Failed intersections preserve the previous output. | [Tests](../tests/topology.rs) |
| M09 | [Preserve attributes through booleans](topology.md) | Boolean provenance transfers surviving corner data and assigns cut-wall slots. Inspect generated UVs and tangents before delivery. | [Tests](../tests/topology.rs) |
| M10 | [Keep subdivision controls live](topology.md) | `subsurf`, `crease` and `cage_level` evaluate from the original cage with separate working and delivery levels. | [Tests](../tests/topology.rs) |
| M11 | [Support sheets and open boundaries](topology.md) | `boundaries` identifies intentional open sheets. `membrane` adds thickness while ordinary solids retain closed-edge checks. | [Tests](../tests/topology.rs) |
| M12 | [Repair locally and reversibly](topology.md) | `diagnose` and staged repairs isolate defects. Preview, back out, discard or apply a repair without modifying unrelated geometry. | [Tests](../tests/topology.rs) |

## Curves, panels and assemblies

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| C01 | [Keep splines as source geometry](paths.md) | `curve3d`, `curvept`, `curveknot` and `curvejoin` preserve control data separately from tessellation. | [Tests](../tests/paths.rs) |
| C02 | [Sweep arbitrary profiles](paths.md) | `section3d` and `railform` carry changing profiles along stable frames with measured spacing and twist. | [Tests](../tests/paths.rs) |
| C03 | [Loft across arbitrary sections](paths.md) | `skinloft` joins aligned section stations. Edit labels and point correspondence before generating a new surface. | [Tests](../tests/paths.rs) |
| C04 | [Match curvature at panel boundaries](assemblies.md) | `bodypatch`, `bodyblend` and `joinreport` measure gaps, normal mismatch and curvature jumps along panel joins. | [Tests](../tests/assemblies.rs) |
| C05 | [Expose surface defects in review](assemblies.md) | `bodycomb`, `bodydeviation`, `lightleak` and `bodysheet` locate planted dents, seams and leaks. | [Tests](../tests/assemblies.rs) |
| C06 | [Keep panel gaps consistent](assemblies.md) | `panelgap`, `panelat` and `panelfit` verify the 3 mm clearance at 50 stations after crown and lamp changes. | [Tests](../tests/assemblies.rs) |
| C07 | [Edit in real units and local frames](assemblies.md) | `units`, `allowance`, `sized`, `datum` and `pivotref` give physical dimensions and local frames while legacy lengths stay in metres. | [Tests](../tests/assemblies.rs) |
| C08 | [Constrain moving assemblies](assemblies.md) | `mechanism`, `gearlink` and `sweepjoint` constrain moving parts and report the first interfering pair and sampled angle. | [Tests](../tests/assemblies.rs) |
| C09 | [Support deformable design cages](paths.md) | `cagewarp` deforms a protected region while retaining its boundary, UVs and independent source. | [Tests](../tests/paths.rs) |
| C10 | [Build hierarchical pattern tools](paths.md) | `arrayrule`, `patharray` and `arrayitem` expose counts, margins, exclusions and per-instance overrides. | [Tests](../tests/paths.rs) |
| C11 | [Match locked references quantitatively](assemblies.md) | `calibview`, `correspond` and `reproject` separate image-space landmark error from physical dimension error. | [Tests](../tests/assemblies.rs) |
| C12 | [Build interiors from connected surfaces](assemblies.md) | `cutwindow`, `windowfit`, `seattracks`, `cabinfit` and `throughglass` check an actual cabin assembly for contacts and missing surfaces. | [Tests](../tests/assemblies.rs) |

## Sword and ornament

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| S01 | [Map strips by physical distance](texturing.md) | `stripmap` uses cumulative perimeter and rail distance. `uvcheck` measures physical scale and unwanted stretch. | [Tests](../tests/texturing.rs) |
| S02 | [Judge the material at its intended scale](texturing.md) | `texkit` includes full-object and calibrated detail views for both faces, tip and grazing-angle review. | [Tests](../tests/texturing.rs) |
| S03 | [Taper filigree along a path](paths.md) | `railform` carries variable-width ribbon, oval, chisel or changing sections into tapered scrolls and branches. | [Tests](../tests/paths.rs) |
| S04 | [Fit ornament to curved metal](paths.md) | `inlaywire` keeps a wire on its host patch after curvature and transform changes. | [Tests](../tests/paths.rs) |
| S05 | [Make the blade grind editable](paths.md) | `bladegrind` and `grindslice` separate fuller, bevel, tip and section thickness controls. | [Tests](../tests/paths.rs) |
| S06 | [Cut genuine rune recesses](paths.md) | `runecut` joins crossing strokes and preserves negative space. Tests measure 17 genuine recesses per face with emission disabled. | [Tests](../tests/paths.rs) |
| S07 | [Make feather ridges catch light](paths.md) | `quillwing` gives six overlapping feathers separate ridges, troughs and material slots. The [two-level test](../benchmarks/design/README.md#compare-feather-detail) retains twelve tips with 45.1% fewer triangles. Independent ratings remain open. | [Tests](../tests/paths.rs) |
| S08 | [Seat gems and prongs accurately](paths.md) | `gemcut` fits a crown, pavilion, bezel and prongs to the chosen cut. Tests resize the stone from 40 to 44 mm. | [Tests](../tests/paths.rs) |
| S09 | [Wrap grips with physical pitch](paths.md) | `gripwrap` integrates physical pitch, rolled edges and recessed needle holes along a tapered grip. | [Tests](../tests/paths.rs) |
| S10 | [Vary detail by viewing distance](paths.md) | `pathdetail`, `detailmask` and `pathlod` measure projected detail at 64, 256 and 1,024 pixels without overwriting the master. | [Tests](../tests/paths.rs) |

## UVs, painting and baking

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| T01 | [Detect stretched UVs before approval](texturing.md) | `uvcheck` separates intended grain from stretch, directional error and texels per millimetre. | [Tests](../tests/texturing.rs) |
| T02 | [Make material scale independent of UVs](texturing.md) | `tilemap` assigns physical repeat length, angle and per-instance phase on a chosen UV set. | [Tests](../tests/texturing.rs) |
| T03 | [Expose seam and island control](texturing.md) | `uvseam`, `uvcut`, `uvpin`, `uvstitch` and `uvedit` edit named islands and preserve pinned points. | [Tests](../tests/texturing.rs) |
| T04 | [Pack to a texture budget](texturing.md) | `uvbudget`, `uvreserve`, `uvdensity` and `uvpack` plan pages, overlaps, gutters and retained chart positions. | [Tests](../tests/texturing.rs) |
| T05 | [Bake several surface channels together](texturing.md) | `multibake` shares projection samples across normal, color, roughness, metallic, AO, curvature, thickness, height, ID and bent-normal passes. | [Tests](../tests/texturing.rs) |
| T06 | [Give artists control of projection](texturing.md) | `bakepair` and `projectioncheck` constrain high-to-low groups, cages, ray ranges, backfaces and skew. | [Tests](../tests/texturing.rs) |
| T07 | [Standardize tangents and handedness](texturing.md) | `tangentcheck`, `tangentfix` and `normaly` address handedness and mirrored maps. Independent import checks cover split seams. | [Tests](../tests/texturing.rs) |
| T08 | [Add local painting and masking](texturing.md) | `stroke` and `strokes` support decals, path and vertex painting, stencil, island, clone and blend operations. | [Tests](../tests/texturing.rs) |
| T09 | [Keep AI artwork registered](texturing.md) | `texrepair` checks returned artwork against aligned guides, landmarks and masks. Protected pixels must survive unchanged. | [Tests](../tests/texturing.rs) |
| T10 | [Treat fine detail correctly at distance](texturing.md) | Mip filtering preserves alpha coverage, filters color in linear light and normalizes normals. GPU cost depends on the target. | [Tests](../tests/texturing.rs) |
| T11 | [Native cavity baking](texturing.md) | `cavity` bakes separate signed recess and crest masks into UV space. Tests include flat, grooved, rounded and mirrored surfaces. | [Tests](../tests/texturing.rs) |

## Organic modeling

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| O01 | [Control anatomy with linked sections](organics.md) | `landmark`, `bodyring` and `muscle` link anatomical sections. `anatomycheck` and `orgsync` support rest-shape edits. | [Tests](../tests/organics.rs) |
| O02 | [Blend primary forms](organics.md) | `fleshblend` samples signed distances to the input triangles. Inspect volume and surface budget after the blend. | [Tests](../tests/organics.rs) |
| O03 | [Keep sculpt detail in layers](organics.md) | `sculptlayer`, `sculptstroke` and `sculptset` retain sparse offsets in moving tangent frames. Muting the stack restores original geometry and bindings. | [Tests](../tests/organics.rs) |
| O04 | [Refine only the active region](organics.md) | `dynpatch` refines a selected area and projects it against a dense surface. `patchcheck` reports local cost and misses. | [Tests](../tests/organics.rs) |
| O05 | [Retopologize for deformation](organics.md) | `flowguide`, `retopostrip`, `wrapskin` and `flowcheck` fit loops, transfer deformation and compare posed surfaces. | [Tests](../tests/organics.rs) |
| O06 | [Grow scales and plates on surfaces](organics.md) | `plating` varies plate scale and direction from persistent surface roots and exclusion masks. `rootinfo` shows attachments. | [Tests](../tests/organics.rs) |
| O07 | [Give membranes real structure](organics.md) | `webspar`, `wingweb` and `webcheck` control camber, attachment and tension and check deformation across a beat. | [Tests](../tests/organics.rs) |
| O08 | [Build eyes, mouth and flexible joints as assemblies](organics.md) | `organhinge`, `eyelid`, `eyeblink`, `skinbridge` and `organcontact` exercise fitting, blinks and clearance. | [Tests](../tests/organics.rs) |
| O09 | [Support hair, fur and fins](organics.md) | `groom`, `groomcomb`, `groomlod` and `groomcheck` expose guide overrides and a cost estimate for hair and fins. | [Tests](../tests/organics.rs) |

## Rigging and animation

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| R01 | [Separate control and export bones](kinematics.md) | `controller`, `jointframe`, `rigmirror` and `rigexport` separate control structure from the delivered skeleton. | [Tests](../tests/kinematics.rs) |
| R02 | [Add constraint and IK solvers](kinematics.md) | `iksolve`, `splineik`, `aimjoint`, `copyrot` and `ikcheck` solve and sample reach, poles, limits and flips. | [Tests](../tests/kinematics.rs) |
| R03 | [Keep weights on the correct limb](kinematics.md) | `geoskin`, `weightedit`, `weightbrush` and `weighttransfer` localize edits with barriers and masks. | [Tests](../tests/kinematics.rs) |
| R04 | [Preserve volume under twist](kinematics.md) | `skinmode`, `twistjoint`, `corrective` and `skinbake` preserve twist volume. Portable helper joints must fit the skeleton limit. | [Tests](../tests/kinematics.rs) |
| R05 | [Check the entire motion automatically](kinematics.md) | `strainsweep` includes frame times, key times and actual endpoints. It reports worst stretch, compression, inversion and volume changes. | [Tests](../tests/kinematics.rs) |
| R06 | [Test loop velocity as well as pose](kinematics.md) | `loopcheck` compares endpoint pose and one-sided hierarchical velocities including tip motion. | [Tests](../tests/kinematics.rs) |
| R07 | [Provide precise animation editing](kinematics.md) | `curvekey`, `retime`, `actionlayer`, `marker` and `posekeep` edit curves, layers, events and pose libraries. | [Tests](../tests/kinematics.rs) |
| R08 | [Model secondary motion and contact](kinematics.md) | `secondary` bakes reproducible damped motion with preroll, displacement and contact constraints. Recompute after driver changes. | [Tests](../tests/kinematics.rs) |
| R09 | [Retarget by anatomy](kinematics.md) | `retarget` and `retargetcheck` map anatomical branches and measure drift. Lock critical effectors explicitly. Free tips can diverge on larger wings. | [Tests](../tests/kinematics.rs) |
| R10 | [Procedural wheel animation](kinematics.md) | `wheel` integrates signed travel per hub and supports independent drive, slip and lift. `wheelcheck` compares sampled motion to the expected path. | [Tests](../tests/kinematics.rs) |

## Materials, lighting and effects

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| P01 | [Carry native material identity and emission](finishes.md) | `emission` and `finish_info` preserve independent emission, maps and stable names. Native export reproduces all 24 sword materials and nine emitters. | [Tests](../tests/finishes.rs) |
| P02 | [Make effect loss explicit and actionable](lighting.md) | `fxreport` and `fxmap` identify what a delivery target keeps, bakes, approximates or drops. | [Tests](../tests/lighting.rs) |
| P03 | [Give metal a directional response](finishes.md) | `finish` supports tangent-relative anisotropy, rotation, brush maps and grayscale polish. Export packs adjusted roughness. | [Tests](../tests/finishes.rs) |
| P04 | [Layer clearcoat and base finishes](finishes.md) | Clearcoat has its own strength, mask, roughness and normal. GLB exports the applicable clearcoat extension. | [Tests](../tests/finishes.rs) |
| P05 | [Model glass and gems as transparent media](finishes.md) | Transmission, index of refraction, absorption, thickness and alpha controls support glass and gemstone media. Review refraction offline. | [Tests](../tests/reference.rs) |
| P06 | [Improve translucent materials](finishes.md) | `subsurface` and per-channel scattering lengths drive approximate preview and bounded offline scattering. GLB carries metadata. | [Tests](../tests/reference.rs) |
| P07 | [Layer materials with reusable masks](finishes.md) | `layer`, `layercheck` and `layerbake` combine physical masks. The cache reports dirty parts and byte cost before baking. | [Tests](../tests/finishes.rs) |
| P08 | [Offer material-specific detail controls](finishes.md) | `heightnormal`, `microdisplace`, triplanar mapping, sheen, flake and thin-film controls separate surface shading from geometry. | [Tests](../tests/finishes.rs) |
| P09 | [Make lightning follow the object](lighting.md) | `fxbind` attaches effects to parts, sockets, triangles or bones. `fxpulse` and `fxpath` produce seeded moving branches. | [Tests](../tests/lighting.rs) |
| P10 | [Design readable emission and bloom](lighting.md) | `fxglow`, `fxlens` and `fxexposure` separate core, spill, bloom and exposure with a measurable clipping check. | [Tests](../tests/lighting.rs) |
| P11 | [Offer portable animated effects](lighting.md) | `fxmap` offers destination-specific stills, moving ribbons, flipbooks and sequences. Check supported mappings before export. | [Tests](../tests/lighting.rs) |

## Viewing, feedback and rendering

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| V01 | [Lock a review setup per asset](inspection.md) | `lockview` freezes the review setup. `viewdiff` isolates camera, appearance and model changes across revisions. | [Tests](../tests/inspection.rs) |
| V02 | [Expose local visual diagnostics](inspection.md) | `probeview`, `pickview` and `examine` locate diagnostic samples and affected geometry. Measurement overlays stay separate from delivery. | [Tests](../tests/inspection.rs) |
| V03 | [Support direct visual feedback](inspection.md) | `markview`, `pinview` and `markfaces` connect desktop picks to persistent model references. Stale revisions are rejected. | [Tests](../tests/inspection.rs) |
| V04 | [Make preview work proportional to change](inspection.md) | Incremental inspection compares changed regions with a full render and invalidates wide lighting or reflection changes. | [Tests](../tests/inspection.rs) |
| V05 | [Expand GPU acceleration selectively](rendering.md) | `gpucheck` measures eight passes and accounts for transfers. Hardware timing and loss recovery were exercised on Vulkan. Direct3D and Metal still need physical GPU measurements. | [Tests](../tests/compute.rs) |
| V06 | [Provide material inspection lighting](inspection.md) | `lookdev` stores review lighting. Neutral, studio and strip views expose clipping and broken highlights. | [Tests](../tests/inspection.rs) |
| V07 | [Offer an optional reference renderer](rendering.md) | `reference` supports progressive HDR, multiple light-sampling paths, colored shadows and filtering. High-sample comparisons measure convergence within the same renderer. | [Tests](../tests/reference.rs) |
| V08 | [Match motion and effects between render paths](inspection.md) | `timecheck` and locked review sheets align 48 half-open timestamps. The original Blender sword was static. Matched effects used Blender-derived geometry. | [Tests](../tests/inspection.rs) |

## Performance and delivery

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| F01 | [Reuse identical vertex records at export](profiles.md) | `deliver` reuses complete compatible vertex records. Tests reread indexed attributes, including split corners, joints and morph deltas. | [Tests](../tests/profiles.rs) |
| F02 | [Offer edit, playback and target profiles](profiles.md) | Edit, playback, joint and GPU profiles retain different grouping rules. The dragon playback fixture reduced 1,750 mesh nodes to 26 at 270,336 triangles and 59 bones. | [Tests](../tests/profiles.rs) |
| F03 | [Explain cost before export](profiles.md) | `export_cost` reports actual encoded sizes and potential submissions by group. Runtime draw and import timing are measured separately. | [Tests](../tests/profiles.rs) |
| F04 | [Make undo local and bounded](sessions.md) | Bounded checkpoints share immutable data. Undo restores exact journal and evaluated GLB bytes. Evicted scenes replay from source. | [Tests](../tests/history.rs) |
| F05 | [Reuse constraint, validation and skin data](sessions.md) | Mesh audits, local extents and skin bindings follow the inputs they depend on. Material changes reuse solved weights. | [Tests](../tests/history.rs) |
| F06 | [Limit the cost of small edits](sessions.md) | Revisions extend from the committed prefix. Incremental writes share unchanged tables and still compare all journal bytes before publication. | [Tests](../tests/history.rs) |
| F07 | [Use adaptive tessellation](paths.md) | `pathlod` and `edgelevel` use curvature and projection to vary sampling independently of the source path. | [Tests](../tests/paths.rs) |
| F08 | [Protect deforming and visible features in LODs](rendering.md) | `lodcheck` and `motionlod` protect seams, regions and corrective masks and reject sampled pose, pop and camera errors. | [Tests](../tests/motionlod.rs) |
| F09 | [Reuse compatible instances and spatial groups](profiles.md) | GPU instancing and spatial cells reduce submissions for repeated grille and scale meshes. Finer cells trade draw count for culling precision. | [Tests](../tests/profiles.rs) |
| F10 | [Improve cache locality and optional compression](profiles.md) | Optional cache order, quantization and mesh compression have explicit decoder requirements. A lossless route remains available. | [Tests](../tests/profiles.rs) |
| F11 | [Parallelize independent heavy operations](BUILDING.md) | Bounded parallel mesh generation, texture jobs, validation and independent socket trees use stable result order. Worker sweeps compare GLB hashes and memory. | [Tests](../tests/parallelism.rs) |
| F12 | [Protect the lightweight install](BUILDING.md) | Optional features, external packaged art, an optimized distribution profile and on-demand Python workers keep normal modeling self-contained. | [Tests](../tests/platform_smoke.py) |
| F13 | [Mesh batching by joint](profiles.md) | A joint-aware delivery groups 1,480 vehicle parts into 72 meshes. All 268,164 triangles and ten joints survive. Calipers follow the steering mount. | [Tests](../tests/profiles.rs) |

## Precision and fabrication

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| D01 | [Add exact representations when required](precision.md) | An optional CadQuery and Open Cascade worker keeps analytic solids, explicit units and tolerances separate from tessellation. | [Tests](../tests/precision.py) |
| D02 | [Build dimension-driven sketches](precision.md) | Dimensioned sketch constraints report remaining degrees of freedom, conflicting IDs and recomputed dependencies. | [Tests](../tests/precision.py) |
| D03 | [Support solid features](precision.md) | Solid operations include extrusions, revolves, sets, cuts, holes and edge features. Invalid operations preserve the last valid output. | [Tests](../tests/precision.py) |
| D04 | [Measure production properties](precision.md) | B-rep area, volume, centroid and uniform-density mass are separated from sampled measurements and uncertainty. | [Tests](../tests/precision.py) |
| D05 | [Add engineering interchange and drawings](precision.md) | STEP assemblies, drawing outputs and independent reimport checks cover units, hierarchy, placement and tessellation boundaries. | [Tests](../tests/precision.py) |
| D06 | [Prepare printable derivatives](precision.md) | Printable derivatives check topology, orientation, thickness and openings. Independent slicer checks keep the artistic source untouched. | [Tests](../tests/precision.py) |

## Interchange and reliability

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| I01 | [Automate validation and round trips](interchange.md) | A pinned glTF validator, a separate glTF reader and Blender check delivered data and round-trip losses. | [Tests](../tests/interchange.py) |
| I02 | [Import geometry with an explicit loss report](interchange.md) | Import preserves the portable snapshot, reports lost channels and converts supported geometry, slots and bindings to editable commands. | [Tests](../tests/interchange.py) |
| I03 | [Exchange editable projects where possible](interchange.md) | A Blender edit can return as an explicit patch. Changed topology or unsupported edits trigger conflict reporting and preserve the snapshot. | [Tests](../tests/interchange.py) |
| I04 | [Package a portable project](interchange.md) | Dependency hashes, relative resources, optional thumbnails and license records travel with a portable project. Offline relocation is tested. | [Tests](../tests/interchange.py) |
| I05 | [Add versioned branches and recovery](designflow.md) | Immutable revisions, compressed deltas, checkpoints and branches support undo, redo, conflict checks and recovery after interruption. | [Tests](../tests/designflow.py) |
| I06 | [Define target-specific game delivery](interchange.md) | Game delivery plans component limits, pivots, collision and effect data. Detached rehearsals use local assets and do not publish. | [Tests](../tests/interchange.py) |
| I07 | [Test platforms and resource failures](BUILDING.md) | Native jobs exercise startup, edit, undo, recovery, paths, texture limits and CPU fallback on Linux, Windows and both Mac architectures. | [Tests](../tests/platform_smoke.py) |
| I08 | [Make large projects streamable](interchange.md) | A versioned content-addressed assembly index supports bounded section reads, edits and missing-asset diagnostics beyond one 4 MiB journal. | [Tests](../tests/interchange.py) |

## Comparison and acceptance

| ID | Improvement and guide | Implementation and evidence | Checks |
| --- | --- | --- | --- |
| Q01 | [Separate the four clocks](evaluation.md) | The harness distinguishes prompt to preview, edit to accepted result, generator to model and generator to image. Replay alone supplies no inference time. | [Tests](../tests/evaluation.py) |
| Q02 | [Create an acceptance suite before optimizing](evaluation.md) | Twelve paired fixtures include nine unrelated designs. Published exercises are regression cases. Fresh held-out inputs can be added. | [Tests](../tests/evaluation.py) |
| Q03 | [Compare native and shared finishes separately](evaluation.md) | Matched native, common-finish and disclosed helper routes separate portable output from postprocessing. | [Tests](../tests/evaluation.py) |
| Q04 | [Run blind paired visual review](evaluation.md) | Counterbalanced blind packets, separate review categories and brief-level statistics are implemented. Independent human ratings remain outstanding. | [Tests](../tests/evaluation.py) |
| Q05 | [Test the cost of revision](evaluation.md) | Revision exercises change a guard, window trim and wing span while checking protected attributes and loop behavior. | [Tests](../tests/evaluation.py) |
| Q06 | [Enforce speed and footprint budgets](evaluation.md) | Matched timing and resource gates preserve failures, missing measurements and the declared margins. A missing metric cannot establish a lead. | [Tests](../tests/evaluation.py) |
| Q07 | [Publish by task and disclose limits](evaluation.md) | Per-task JSON summaries separate engineering checks, footprint and human judgments. They do not assign an overall winner. | [Tests](../tests/evaluation.py) |
