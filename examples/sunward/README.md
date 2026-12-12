# Sunward Reach

A limestone citadel rises over a coastal archipelago. Two harbor towns flank the Heliarch's Palace, and a six-span viaduct runs south to the mainland. Above the spires, seven trading balloons cross the bay.

![The southern viaduct](../../docs/media/bridge.jpg)

## Edit the world

[SunwardReach.forge](SunwardReach.forge) is self-contained. Run these commands from the repository root with unused output names. The first command makes a working copy so the original remains available for comparison.

```sh
cp -n examples/sunward/SunwardReach.forge reach.forge
./joltcad run reach.forge 'stats;require;bounds;studio_check'
./joltcad run reach.forge 'mat p.ivory 164658'
./joltcad export reach.forge changed.glb
```

Use `./joltcad view reach.forge` to orbit the native scene. The camera fits the entire 1.83 km × 1.82 km landscape. Zoom toward the central island for the architecture or start with `./joltcad view examples/heliarch.forge` for the isolated palace.

<!-- film:start -->
For the film's moving water, day/night lighting and free camera, download the [cinema kit](https://github.com/iveezor/JoltCAD/releases/download/v0.3.0/Sunward-Cinema.zip) and run `uv run fly.py` in its extracted directory. The kit uses a snapshot. Its preview controls leave the editable scene alone.
<!-- film:end -->

## Six layers

| Source layer | Generator | Contents |
|---|---|---|
| `peaks` | [wilds.py](wilds.py) | Distant mountain silhouettes and snow caps |
| `isles` | [wilds.py](wilds.py) | Rock shelves, sea, waterfalls and approach |
| `groves` | [wilds.py](wilds.py) | Cypresses, deciduous trees and upland forests |
| `flotilla` | [wilds.py](wilds.py) | Ribbed balloon envelopes, rigging and baskets |
| `realm` | [realm.py](realm.py) | Both ports, regatta, bridge, gatehouse and fortifications |
| `palace` | [palace.py](palace.py) | Nave, cloisters, lancets, rose window, turrets and orrery |

The generators emit plain JoltCAD commands. The Rust engine evaluates those commands and exports the meshes. The scene uses right-handed Z up, with the main entrance facing −Y and all lengths expressed in metres. Water lies at z=0, the bridge at z=42 and the orrery center at z=139.48.

To rebuild from the scripts with Python 3.11+, use an unused file and directory. You can edit each layer independently and load only the parts you need.

```sh
python3 examples/sunward/assemble.py rebuilt.forge --layers districts
./joltcad run rebuilt.forge 'require'
./joltcad studio districts/palace.forge PalaceDelivery
```

![Construction study showing the triangulated geometry](../../docs/media/blueprint.jpg)

## The material edit in the film

The command `mat p.ivory 164658` changes a shared ivory material to deep teal and applies the command's default metal and roughness values. The benchmark compares pre- and post-edit GLB material factors by node name. Of 13,398 instances, **1,037 change**, including instances outside the camera view. They contain 57,992 triangles. The edit preserves the geometry.

[The recorded 0.3 run](benchmark.json) contains the literal command, tool request, reply, source fingerprint, timings and accounting boundaries. The original scene header and the captured messages keep the previous release name. A repeat with the 0.4 binary will report JoltCAD and can differ in token count and time. Build the release executable first.

```sh
uv run --no-project --with tiktoken python examples/sunward/measure_world.py \
  target/release/joltcad examples/sunward/SunwardReach.forge
```

## Before shipping a game

The complete exchange file contains **686,718 triangles** and 13,398 named instances. The largest mesh has 432 triangles. The world passes local topology, UV and Studio geometry checks. Loading all those instances at once can still be expensive. Stream districts, combine static details selectively, simplify distant silhouettes and build collision proxies. Verify collisions, lighting, import behavior and frame times on the target platform. No live Roblox Studio import or gameplay performance test has been performed.

The separate cinematic renderer adds lighting, water reflections, sky, surface variation, color grading, animation and graphic overlays. The GLB carries the authored geometry, transforms, UVs and material factors. The native viewport has its own lighting.
