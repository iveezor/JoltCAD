# Checking the design tools

Use the [129-item checklist](../../docs/design-status.md) to find a guide and a test suite. The [measurement record](results.json) collects local results on one machine. Most runs use scripted engine work. A separate experiment measures local inference with an actual vision model. None of these measures hosted provider latency, user thinking time or visual preferences. No original model or texture is embedded in the record.

## Local results

The baseline was the 1.1.0 integration commit `dc7b921`. The candidate was the Linux distribution build with GPU support, sculpting and the reference renderer. Both ran on the same Ryzen 7 7800X3D with three workers for the timing comparisons. The [record](results.json) includes exact executable fingerprints, build options, raw units, case summaries, unavailable observations and earlier regressions. All measurements below refer to this machine.

| Original project | Commit p95 before | Commit p95 after | Undo p95 before | Undo p95 after |
| --- | ---: | ---: | ---: | ---: |
| Grand Cherokee | 3.60 ms | 3.16 ms | 50.79 ms | 3.20 ms |
| Runic sword | 3.28 ms | 3.21 ms | 49.84 ms | 2.99 ms |
| Hovering dragon | 4.80 ms | 3.67 ms | 124.59 ms | 3.26 ms |

Each row covers 101 measured material changes per build on the original projects. The exported binary geometry and restored journal passed identity checks. In a second exercise, 800 warm edits on each of 12 smaller fixtures gave 9,600 edits per build. The median and p95 for commits, reopen and GLB export improved on all twelve. Median allocation counts fell by 52–68%.

The alternating launch test used 40 fresh processes per fixture and build. All 289 available comparisons met their budgets. The 49 missing comparisons cover peak VRAM, provider tokens and download size. A pass permits up to 5% growth for the executable and 10% for other measured costs. Some individual timings and memory measurements increased within those margins. The distribution executable was 13,976,600 bytes with assets beside it. The baseline was 14,300,544 bytes with art embedded. A normal developer release with embedded art grew to 21,973,952 bytes. Compare the complete archives separately when evaluating downloads.

Over 100 MCP trials per build the p95 for a repeated preview fell from 7.96 to 0.45 ms and acceptance from 9.56 to 1.99 ms. First previews took 8.03 and 7.93 ms at p95. The median review call rose from 0.333 to 0.346 ms. In a separate two-position switch task the local model made 6 of 6 correct choices with measured coordinates and 3 of 6 with an image alone. Accepted edits took a median of 558 ms and 1,721 ms respectively. See [experiment limits](#measure-the-ai-connection) before interpreting these timings.

## Verify the command surface

Run from a clean source checkout with Rust stable and Python 3.11 or newer. The catalog check uses a temporary build feature to count successful verbs during the tests. A normal build leaves the counter out. A reduced build omits specific groups and reports those omissions to the client.

```sh
python3 scripts/assemble_api.py --check
cargo test --locked --release --no-default-features
python3 tests/catalog.py
cargo build --locked --release --lib --bin joltcad
cargo test --locked --release
python3 tests/operation.py
```

The [platform checks](../../docs/BUILDING.md) cover the packaged executable, MCP SDK and optional workers. Precision, interchange, visual review and physical adapters have separate prerequisites. Failed or unavailable observations stay separate from successful tests.

## Check existing documents

The catalog test checks all 130 original commands against a fixed list as well as exercising the current signatures. The [compatibility driver](compatibility.py) takes the original integrated Linux 1.1.0 binary and a candidate binary. It copies the example documents and sidecars to a fresh output folder, checks the CLI forms, original bytes, bounds and counts, then compares the exported data and three CPU views. The comparison resolves material indices per primitive. A legacy export can merge identical finishes which now have independent names. New static tangent streams are checked for shape, unit length and handedness before comparing the original data.

```sh
python3 -I benchmarks/design/compatibility.py "$BEFORE/joltcad" "$AFTER/joltcad" target/compatibility
```

All 17 original examples retained their 56,110,052 bytes of GLB binary payload. All 51 PNGs at 320×256 matched byte for byte. The new metadata supplied 317 named material identities across the exports. The Workshop example also gained four tangent streams. Overall GLB files can therefore differ. The [three large project checks](#compare-large-documents) use a stricter comparison that allows only added names and IDs.

## Compare small edits

The [comparison guide](../../docs/evaluation.md) describes the Switch fixture, cold launches, local acceptance and blind review. Pin the machine, GPU setting, worker count, compiler and storage device. Keep the two build trees and all outputs separate. The CLI, library and dependency directory must come from the same build. Set `BEFORE` and `AFTER` to absolute build directories, with their corresponding dependency roots in `DEPS_BEFORE` and `DEPS_AFTER`. For a standard release these are the respective `target/release` directories. On Linux the following commands replay each version in a new folder.

```sh
export RAYON_NUM_THREADS=3 JOLTCAD_GPU=off JOLTCAD_TIMINGS=off
export JOLTCAD_NO_UPDATE=1 JOLTCAD_NO_DESKTOP=1
run_switch() {
    python3 -I benchmarks/comparison/evaluation.py run --fixtures switch \
      --joltcad "$1/joltcad" --joltcad-lib "$1/libjoltcad.rlib" --rust-deps "$2" \
      --blender "$BLENDER" --trials 25 --warm 100 --out "$3"
}
run_switch "$BEFORE" "$DEPS_BEFORE" target/switch-before
run_switch "$AFTER" "$DEPS_AFTER" target/switch-after
python3 benchmarks/design/paired.py target/switch-before target/switch-after \
  target/switch-blocks.json --before-runner target/switch-before/resident \
  --after-runner target/switch-after/resident
python3 -I benchmarks/comparison/evaluation.py gate \
  --baseline target/switch-before/results.json --input target/switch-after/results.json \
  --out target/switch-gate.json
```

The second measurement alternates which tool version goes first in eight blocks. Each block uses two warm-ups and 100 measured edits per version. It checks the source, edit, GLB metadata and binary payload across versions, allowing only the addition of matching material names and IDs. Each resident executable also verifies the complete bytes against its own CLI before and after reopening. Supply only trusted local executables. Allocation counts include reallocations during the edit. Requested bytes, live heap and peak resident memory measure different things.

The comparison gate checks the control tool and reports missing observations. It returns a failure for a measured overrun. Add `--require-all` to make absent measurements fail too. A local run with no model call supplies no token count. The harness never substitutes zero for missing hardware or provider data. Keep the full gate report even when examining a faster subset.

### Alternate fresh launches

The [cold driver](cold.py) uses the same generator, CLI, clock boundaries, validation and margins. It swaps the order of the two JoltCAD builds on each trial and keeps each block separately. With the default settings it runs four blocks of 50 Switch pairs. For independently tracked task results, include all twelve cases and a resident pass. A warm run requires `libjoltcad.rlib` beside each engine. Provide `--before-archive` and `--after-archive` to include comparable downloads.

```sh
python3 -I benchmarks/design/cold.py "$BEFORE/joltcad" "$AFTER/joltcad" target/cold-switch
python3 -I benchmarks/design/cold.py "$BEFORE/joltcad" "$AFTER/joltcad" target/cold-all \
  --fixtures all --blocks 1 --trials 40 --warm 100 \
  --before-deps "$DEPS_BEFORE" --after-deps "$DEPS_AFTER"
python3 benchmarks/design/paired.py target/cold-all/block-1/baseline target/cold-all/block-1/candidate \
  target/resident-all.json --fixtures all --before-runner target/cold-all/baseline/resident \
  --after-runner target/cold-all/candidate/resident
```

A fresh launch starts a new process. It does not flush the host's filesystem cache. Blender runs separately in the paired suite above. The alternating test cannot establish superiority over another tool.

## Measure the AI connection

Use the same Python MCP SDK environment as the [release checks](../../docs/BUILDING.md). The [stdio experiment](stdio.py) creates a disposable project for each block, disables automatic updates and starts both servers directly. It measures the client call through receipt of the response. Each of four alternating blocks uses two warm-ups and 25 trials per build. Each trial requests an image, repeats the draft, accepts the newest token, reviews the result and undoes the edit. It checks the file, revision, token rotation and PNGs. File comparisons and PNG decoding happen outside each timed call.

```sh
python3 -I benchmarks/design/stdio.py "$BEFORE/joltcad" "$AFTER/joltcad" target/stdio.json
```

The optional [local inference experiment](vision.py) takes an existing Qwen2-VL-2B-Instruct checkpoint. Its test environment used Python 3.12, PyTorch 2.8.0 CPU, torchvision 0.23.0, Transformers 4.57.3, Pillow and the Python MCP SDK. The checkpoint revision was `1860c46f12b7449d0f5b426a7474ab715342bc65`. The script uses local safetensors and disables remote code and network model loading. These dependencies and weights are outside the JoltCAD install.

```sh
python3 -I benchmarks/design/vision.py "$AFTER/joltcad" "$LOCAL_CHECKPOINT" target/vision.json
```

The prompt asks for a move to the opposite stop. The client supplies a preview, a measured X coordinate, or both. The model selects a destination. The client accepts only two named choices, translates them to fixed coordinates, rejects no-ops, trials the edit, checks the saved frame against the trial and measures the resulting transform. It undoes accepted edits outside the timer. Model initialization, schema size and fixture creation are separate from the edit. Input tokens include the actual image tokens. Output counts include end tokens. Setup tokens measure the discovery text with the same tokenizer and are separate from inference. No helper source or tool schema is appended to the model prompt.

The two starting states each run three times in rotated order. These are repeated deterministic decisions on one published fixture. Failed choices are counted even though they never reach the file. Accepted times include the final check and are conditional on success. This narrow experiment cannot estimate general design accuracy, other models' latency, or a hosted token bill.

## Compare large documents

The historical comparison originals are optional local inputs. Under `dist/Showdown` the three subdirectories `car`, `sword` and `dragon` each contain `joltcad/source.forge`. Keep these read-only. Use a new output directory for each command. In both source checkouts run the same [session driver](session.rs) with equivalent build flags. Copy only the driver into an older checkout if it predates this example, and register that example in its Cargo manifest.

```sh
cargo run --locked --release --example design_session -- target/new-session dist/Showdown
python3 benchmarks/design/sessions.py target/old-session target/new-session target/session-report.json
```

Each fixture receives five warm-ups followed by 101 measured iterations. The colors alternate. Every iteration verifies the revision after trial, commit and undo. A repeated proposal and its matching committed preview can reuse pixels. The first trial preview measures a new render. Final checks compare the original source, the restored file and the whole evaluated GLB within each build. The companion script checks binary identity across builds, rejects unexpected metadata changes and reports medians and nearest-rank p95 in milliseconds. The measured user actions run through the in-process Session interface with journal writes, outside an AI client.

## Verify exported identities and motion

The following checks use the same optional assets. The car needs `source.jolt` and `model.glb`. The sword needs `source.forge`, `materials.json` and the native `model.glb`. The textured version from a separate Blender pass is a different artifact. Use a standalone Blender 5.x process for the import checks.

```sh
python3 benchmarks/design/sword.py target/verify-sword
blender --background --factory-startup --python-exit-code 2 \
  --python benchmarks/design/sword_blender.py -- "$PWD/target/verify-sword/sword.glb"
python3 benchmarks/design/wheel.py target/verify-car
JOLTCAD_VEHICLE_AUDIT="$PWD/target/verify-car" cargo test --locked --release \
  --test profiles full_vehicle_profile_compares_every_corner -- --ignored
blender --background --factory-startup --python-exit-code 2 \
  --python benchmarks/design/wheel_blender.py -- "$PWD/target/verify-car/Wheel" \
  "$PWD/target/verify-car/blender.json"
cargo test --locked --release --test organics blender_imports -- --ignored --nocapture
```

The wheel fixture builds a ten-joint hierarchy with procedural travel, steering, reverse and one wheel on a stand. The Rust check reconstructs every original corner from the ranges file and checks attributes and animation. Blender independently compares every posed vertex against the intended path at 96 Hz. Static calipers and rotating discs must follow different transforms. The sword check reads original material intensities and reproduces them with native commands. Its GLB binary chunk must match the original exactly.

## Compare feather detail

The [feather driver](feathers.py) reads the same [source](feathers.jolt) as the Rust path test. It writes two new documents, GLBs, matched views and a blind study. Install Pillow in the benchmark environment. Use a new output folder each time.

```sh
python3 -I benchmarks/design/feathers.py "$AFTER/joltcad" target/feathers
python3 -I benchmarks/comparison/evaluation.py blind --study target/feathers/study.json \
  --route native --reviewers 3 --out target/feathers/review
python3 -I benchmarks/comparison/evaluation.py score --key target/feathers/review/private/key.json \
  --out target/feathers/pending.json
```

At 640×512, the triangle count fell from 25,704 to 14,120. Both levels retained six visible tips per wing and 36 marks per side. Their front silhouette intersection divided by union was 0.9983. The mask uses the warm metal against the cool studio background. Both GLBs imported into Blender 5.3.1 as two meshes with three named materials. These tests leave the question of visible finish differences to independent reviewers. The empty score file has zero responses.

## Check rendering and parallel work

The worker check uses GNU time on Linux. The convergence check uses small deterministic scenes and the CPU. The GPU check uses copies of the historical assets and requires a physical adapter. Clear the software-only environment variable before it runs.

```sh
python3 benchmarks/design/workers.py target/worker-results.json
RAYON_NUM_THREADS=4 python3 benchmarks/design/reference.py target/release/joltcad target/optics
unset JOLTCAD_GPU
RAYON_NUM_THREADS=3 python3 benchmarks/design/compute.py target/release/joltcad \
  dist/Showdown target/gpu-passes --backend gpu
```

The worker sweep compares output hashes across thread counts. The optical check uses a linear 40×40 crop and two independent 2,048-sample estimates of the same integrator. It records the disagreement between the references and compares 2, 16 and 128 samples per pixel. This measures convergence within JoltCAD. Absolute physical accuracy would need a separate calibrated reference. GPU kernel numbers include upload and readback when compared with the CPU. The combined pass begins after visibility and texture sampling. Viewport frame times also include geometry, rasterization and presentation.

The visual review system stores its key separately from the blinded packets. It requires real independent judgments. The public fixtures support regression testing. A new held-out experiment is needed to assess comparative artistic quality.
