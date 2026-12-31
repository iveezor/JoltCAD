# Surface refinement and triangle budgets

Use `catmull` on box-like control cages, `subdivide` on triangle meshes and `shade` for a shading change alone. Build the detailed source before reducing it. Review the reduced silhouette and UVs, then unwrap, paint, bind and animate. Separate files for the master and the export variant make it easy to revisit the budget. JoltCAD operates in local mesh space, so design at the final proportions before a nonuniform scale.

## Quick character workflow

This batch takes a rounded textured form from 9,024 to 36,096 triangles, then reduces it to the 20,000-triangle character default. It runs as an automated integration test.

```text
mat cloth D58142 0 .62 linen
sphere suit .42 96 48 :cloth
subdivide suit
character suit
require 20000
```

Use `inspect suit` for the result and preview front and side views. `character` operates on one selected object. The default applies when you explicitly use this command. Creation, rigging and export do not silently decimate. For multiple body pieces, budget each by screen area and joint movement. Finish with `require` for a total-scene triangle limit or `studio_check` for the Studio per-part report. The native Studio exporter can partition dense geometry when keeping surface detail is more important than reducing draw calls.

## A whole model inside a limit

```text
budget * 5000
require 5000
```

`budget S N` brings the selection to at most N triangles, from 4 to 2,000,000. It never goes over. Model in full detail first, then call it once, last, on everything. Names, transforms, joints, skin weights and clips stay. Parts that move with a joint keep moving with it.

Every part offers coarser versions of itself, measured by how much of the visible surface would be wrong. Round parts get evenly divided shapes. Small parts can move into the picture of the surface under them. Spokes, chains, grilles and railings can become flat see-through pictures. Leaves, fur and scales are thinned evenly and the rest grow. Parts that sit on or in each other, such as tire, rim and hub or a cab and its windows, can share one closed skin, and then the windows are painted on. Linked copies stay linked. The triangles then go where they are seen. A part that has no place left is named in the reply:

```text
* 21954 to 2998 triangles of 3000, 36 small parts moved into the picture under them, 1 grown into the part they lie on, 10 left out (d.claw.fl4, ..)
```

| Option | Meaning |
|---|---|
| `texture=1024` | Largest side of a baked picture. `128` with `style psx` for a PS1 look. `off` keeps plain materials and uses no pictures, card pictures too |
| `sheet=needed` | Bakes a picture only where detail would be lost. `sheet=all` puts every part on one picture and the see-through cards on a second, which gives one image to repaint with an image generator and one material in the engine |
| `cards=on` | `off` keeps geometry everywhere |
| `focus=head*:4` | Counts errors on these parts four times |

Usual limits:

| Look | Triangles |
|---|---|
| PS1 | 300 to 800 for a prop, 500 to 1,500 for a vehicle |
| Low poly, mobile | 1,500 to 5,000 |
| Game ready | 8,000 to 20,000. Roblox takes 20,000 for each mesh |
| Hero close-up | 50,000 and more |

`card S` makes the flat picture by hand: `card wheel.spokes* sides=2`. Without `axis=` it looks along the thinnest direction.

Below a few hundred triangles a model of many separate parts loses some of them. Say what matters with `focus=`. `decimate` reduces one part and keeps its texture coordinates, but its seams set a lower bound. MCP batches switch to `budget` when a `decimate` cannot reach its number.

## Commands

| Command | Behavior |
|---|---|
| `subdivide id [levels=1 [crease=180]]` | Smooth the triangle mesh with 1–6 Loop subdivision steps. Each step multiplies triangle count by four. The input must fit the resulting scene limit of two million triangles. The crease threshold is a dihedral angle in degrees from 0 to 180. At 180 all edges smooth. Lower values protect edges sharper than the threshold. For instance, `subdivide housing 2 45` keeps square corners on a box. |
| `catmull id [levels=1 [crease=180]]` | Catmull-Clark subdivision, 1–6 levels with the same crease angle and scene limits. Recovers eligible coplanar triangle pairs as quads and treats the remaining triangles as three-sided faces. The first level produces four to six times the source triangle count. Each additional level inside this command multiplies by four. Prefer one multilevel invocation to repeated calls, because the mesh stored between commands is triangulated. |
| `decimate S target\|50% [polish=1]` | Reduce a part to an integer upper bound of 4–2,000,000 triangles, several parts to that many together, or with `50%` each to that share of what it has. Leaves and other open cards are thinned card by card and the rest grow a little. Of several parts, one whose seams allow no less goes as far as it can and is named. Each valid collapse removes two triangles, so odd budgets round down when reducing. If already under budget, retain the original mesh without changing its normals. |
| `character id [target=20000 [polish=1]]` | The same reduction with a per-object default budget. Use `character head 6000` for a smaller part. The operation does not invent a character, retopologize into quads or bind a skeleton. |

Each operation replaces the named mesh only. Existing copies keep their original geometry. Object transform, material and texture image stay in place. Set polish to 0 to keep the exact normals on surviving vertices. Set it to 1 for an angle-weighted normal pass after reduction. This step blends 35% of the rebuilt smooth normal into the surviving one when they agree within 60°. It respects split normals, smooths across matching UV-seam normals and never moves a vertex.

## Behavior and safeguards

- **Connectivity.** The engine welds positions by exact float value for adjacency, including signed zero. It keeps UVs and normals as separate corner attributes. Input and output require closed, consistently wound meshes with one cycle around each geometric vertex, finite attributes and noncollapsed geometry and UV triangles. Validate booleans and UV transformations before refinement.
- **Catmull-Clark.** A pair must share a long diagonal, agree on normals and UVs at both endpoints, and form a convex quad in geometry and UV space. Recovery is greedy in index order. Face points average corners, smooth edge points average endpoints and adjacent face points, and vertex points use (F + 2R + (n − 3)P) / n with mean face point F, mean edge midpoint R, original position P and valence n. Child faces are quads until the final triangulated result. A box benefits from this rule because it avoids the diagonal bias of smoothing its triangle cage. Recovered quads may differ from an original Blender cage.
- **Loop and creases.** Smooth interior edges use the Loop 3/8, 3/8, 1/8, 1/8 stencil. Creased edges use midpoints. A two-crease vertex uses 3/4 of its original point and 1/8 from each crease neighbor. Corners with three or more creases stay fixed. The engine recomputes creases at each level. UVs interpolate linearly on each triangle and keep seams. Normals are angle weighted over smooth fans. Long, thin triangles can force a local fallback toward a straight midpoint split to preserve winding. Smoothing can shrink the shape, particularly a very coarse cage. Check `bounds` after it.
- **Reduction.** The Rust reducer ranks directed edge collapses by accumulated double-precision plane quadrics, with penalties for length, normal change and UV displacement. Surviving positions and UV pairs come from the source. It checks the two common neighbors, minimum valences, compatible UV and normal splits, geometric and UV winding, sliver risk and local changes in UV area per surface area. A collapse may merge along a seam when its two sides have matching destinations. An unmappable UV or normal fan stays protected. Extremely high-valence endpoints above 1,024 corners are skipped. If no legal reduction reaches the requested budget in 64 passes, the error reports the remaining count and rolls back the batch.
- **Quality limits.** Decimation is lossy. Vertices, silhouette detail and interpolation can change. A seam can move along its contour. There is no global Hausdorff bound, self-intersection proof, baked detail recovery or animation-aware joint weighting in this reducer. For critical deformation areas, preserve extra loops, preview extreme poses and spend more triangles there. A lower budget with visible damage is a reason to raise it, retain the original and split at export, or revise the source.

Run `cargo test --release --test optimization -- --nocapture` to reproduce geometry, UV, winding, volume, crease and topology checks. Timings cover mesh operations only and vary with hardware and concurrent work.

## Static delivery levels

Send `lod SELECTOR NEW_FOLDER 1200 500` as a standalone session command for two GLBs, Level0.glb and Level1.glb. Each target is a per-mesh triangle ceiling. Supply one to six targets. Every level is computed from the original selection, with shared buffers reused within each level. Invalid topology or an unreachable target fails the entire folder. This command preserves the source and placements. It accepts static geometry without effects. Choose levels in the game using device and distance tests.
