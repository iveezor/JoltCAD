# Choose a preview, a reference render or a lower detail model

For a finished picture or a camera move use [photo and film](photo.md). This chapter covers quick drafts, a reproducible reference and detail levels.

## A fast change check

For a framing check use `"preview":"quick"`. To inspect a moving part in a saved camera, request `"preview":"draft:CAMERA"` or `"preview":"draft:CAMERA:SECONDS"`. The draft follows the scene's displayed pose at the requested time. Its simplified shading omits effects, full material optics and shadows. Use regular saved views and [inspection](inspection.md) for surface approval.

The draft works at the saved camera resolution up to 1,048,576 pixels. It keeps frames below 65,536 pixels on the CPU. For larger frames it measures the first warmed GPU result for that size range against the CPU, including upload and readback. The GPU result must be finite, faster and within 0.001 per channel. The choice is cached for that worker and size range. Driver failure falls back to the CPU. Set `JOLTCAD_GPU=off` before starting JoltCAD to force CPU execution.

```text
gpucheck Hero backend=auto runs=11
gpucheck Hero Hover .25 backend=cpu runs=5
```

`gpucheck CAMERA [CLIP TIME] [backend=auto|cpu|gpu] [runs=5]` measures one pose with 1–31 runs. Use `backend=gpu` when a missing or failed adapter should fail the test. The JSON separates setup and visibility from compute. Look at linear skinning, frustum culling, material, lighting, ambient occlusion, transparency, postprocessing and fused frame cost. Each kernel uses common inputs. The frame pass begins after visibility and texture sampling. A kernel choice here describes this measurement. It does not switch the solver or the main viewport to another device.

## A repeatable linear-light crop

With a camera named Hero, run a standalone render into an unused sibling folder.

```text
reference Hero SteelProof 128 1701 every=32 bounces=6 denoise=on
```

Use `reference @LOCK NEW_FOLDER SAMPLES SEED frame=0` for an inspection lock with its saved crop and shutter samples. A plain camera takes `time=SECONDS` from 0 to 86,400. The seed is an unsigned 32-bit integer. Compare matching projections, shutter, exposure, materials and lights.

| Setting | Meaning |
| --- | --- |
| `SAMPLES` | 1–4,096 samples per pixel per shutter position |
| `bounces=6` | 1–16 path bounces |
| `every=N` | Accumulation interval, default final pass only. At most 64 passes per shutter position and 128 overall |
| `radius=.1` | Source radius in metres, from 0 to 10 |
| `scatter=single` | Approximate single scattering. Use `walk` for bounded random walks through translucent material |
| `denoise=off` | Set to `on` for edge-aware filtering guided by part, depth, normal and albedo |

The renderer samples finite sources and emissive surfaces, combines light and material sampling and handles glossy reflection, refraction, absorption and tinted shadows. Work is capped at 8 megapixels and 268,435,456 total pixel samples. Crop a small area before increasing samples. Output appears atomically when the job succeeds. Saved intermediate passes are progressive images, not resumable checkpoints.

- `linear.pfm` is unfiltered RGB float32, little endian and bottom up, before exposure or effect overlays. Compare errors in linear light.
- `raw.png` shows the unfiltered result mapped for display.
- `beauty.png` includes exposure, optional denoising, tone mapping and depth-tested effects.
- `manifest.json` records settings, per-pass progress and elapsed time. An interval smaller than the final count also writes pass PNGs.

A high-sample render from the same integrator can estimate convergence. It cannot establish accuracy against a measured material. Retain a separate reference when judging likeness. Builds without the `reference` feature still offer `trace` for a single PNG.

## Preserve movement during simplification

Run `lodcheck SELECTOR TARGET CLIP|rest [options]` first. The target applies to each selected mesh. Use `motionlod SELECTOR NEW_FOLDER TARGETS CLIP|rest [options]` for one to six strictly decreasing comma-separated targets between 4 and 2,000,000 triangles. Each level starts from the master. A rejected level leaves the document unchanged and publishes no partial bundle.

```text
lodcheck wing 8000 Hover samples=17 cameras=Front,Side error_mm=2 pixels=1 pop_mm=2
motionlod wing WingLevels 12000,8000 Hover samples=17 cameras=Front,Side error_mm=2 pixels=1 pop_mm=2
```

- `samples=9` accepts 2–64 motion samples. Use up to eight saved cameras. Omit the camera list when testing only world-space errors.
- `sharp=35` sets the crease threshold in degrees. UV boundaries, contact regions and corrective masks constrain collapses. Changing bone weights and deformation increase the cost of collapsing a vertex. Check named regions around feet and hinges explicitly.
- `error_mm=2`, `pixels=1` and `pop_mm=2` bound sampled surface distance, projected error and motion discontinuity. Passing a finite sample set cannot rule out artifacts between samples.
- `keep=letters*,gem` exempts those parts from reduction. Editable cages, emitting finishes and triangle-bound effect anchors require retention if their reduction would change protected data. The per-level work budget is 48 million samples.

Inspect `levels.json` for retained parts, locked vertices, measured maxima, times, full-scene triangle counts and bytes. Check the resulting `Level0.glb`, `Level1.glb` and later files in the destination viewer. For dense deformation, review [animated GLB sampling](exchange.md) separately.
