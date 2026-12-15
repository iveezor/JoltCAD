# Sunward Reach · two ways to build the island

How long does it take to populate an empty scene once the design is ready? We measured the local build step for **13,398 named objects and 686,718 triangles** on one AMD Ryzen 7 7800X3D Linux workstation. Both programs were already running. Each trial started with an empty scene.

| Scripted route | Median wall time | Range across 15 trials |
|---|---:|---:|
| JoltCAD 0.4.0 · Rust | **21.91 ms** | 21.77–23.33 ms |
| Blender 5.3.1 · Python API | **1,373.94 ms** | 1,330.08–1,436.28 ms |

The Blender Python route took **62.71×** as long in this particular comparison. The inputs and work differ. JoltCAD reads the procedural instructions and constructs its mesh scene. Blender starts with prepared geometry and creates a native editable scene, including its dependency graph. These results apply to these two scripts and this island. They do not predict a prompt-to-model wait, a manual modeling session, the fastest possible Blender workflow, or rendering speed.

The film uses an illustrative build reveal. The two finish times come from the measured medians. Intermediate animation is not instrumented build progress.

## What the clocks include

- **[JoltCAD](sunward.rs)** starts after loading the original Sunward Reach text into memory. The timer covers parsing, geometry generation, materials, transforms, linked copies and collecting the named draw list with `Scene::batch` and `Scene::draws`. We compiled a release build with the locked dependencies.
- **[Blender](blender_run.py)** gets the same geometry in predecoded arrays. Before timing, a JoltCAD export provides the data, converted back to Z up and Blender UV orientation. The timer covers creating mesh datablocks, vertex positions, triangle topology, UVs, custom normals, material values, named objects, transforms, linking one completed collection and a single view-layer update. This script writes bulk arrays with `foreach_set`, shares repeated meshes and avoids per-object operators.
- **Both** omit designing the scene, AI generation, client communication, application startup, file access for the scene, preparing the comparison data, exporting, checking the finished result and drawing a frame. Tools can do different amounts of work to make an object editable. Changing the object count, grouping, hardware, software or script can change the outcome.

## Matching the outputs

The script checks every JoltCAD build against the same GLB byte for byte after stopping the clock. In Blender it checks the object count after every build and inspects every object and mesh on the final build of each block. All names, triangle indices, vertex positions, UV coordinates, mesh assignments and material factors matched the reference after coordinate conversion. The 13,398 objects share 6,663 mesh buffers and use 83 distinct combinations of color, metallic and roughness. The source also has aliases and unused material slots.

The largest absolute matrix-entry difference was 0.0000004172. The largest corner-normal component difference was 0.0005822778. The test allows up to 0.00002 per matrix entry, 0.000001 per material factor and 0.002 per normal component. Pixel appearance in different renderers is outside this comparison.

## Reproduce the test

Use Python 3.11+, a release-capable Rust toolchain with the JoltCAD Linux build dependencies, and a standalone Blender installation. The recorded run used JoltCAD commit [96dcf39](https://github.com/iveezor/JoltCAD/commit/96dcf39be39111bc39be58346f56f52e1e4dcf30). From this folder, supply the path to a clean checkout and a new report path.

```sh
python3 measure.py /path/to/JoltCAD --blender /path/to/blender --out rerun.json
```

The [driver](measure.py) uses the release binary and sunward example from Cargo or stages a temporary build for older releases and launches independent factory-empty Blender background processes. It runs six blocks in JoltCAD–Blender, Blender–JoltCAD, JoltCAD–Blender order. Each block uses a fresh process, discards two warmups and retains five measured builds. We divide the medians of all 15 measured wall times per route before rounding. [Raw results](results.json) include nanosecond samples, Blender phase timings, checks, versions and input fingerprints.

## Time a single material edit

Run from the repository root with a fresh output path.

```sh
cargo run --locked --release --example material_edit -- changed.glb
```

This loads Sunward Reach once, then repeatedly changes the ivory material from the same starting state. The command prints 50 timings in nanoseconds after five warmups. Each timed interval covers only the in-memory Rust batch. It excludes saving, producing draws, rendering, the AI round trip and export. The driver verifies that the edit affects the GLB and writes it for comparison. Use the same driver and scene on each revision and compare the resulting files byte for byte.
