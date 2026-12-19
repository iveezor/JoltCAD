# Offline comparison and blind review

Use this optional suite to check a change against fresh local workloads. It keeps **engineering validity**, **elapsed time** and **visual preference** separate. The [protocol](../benchmarks/comparison/protocol.json) fixes budgets and decision rules before a run. The [saved pilot](../benchmarks/comparison/pilot.json) contains 20 pairs of measurements on a small switch and no human responses.

The driver uses Python 3.11+ with the standard library. No Python packages, model account, GPU, live editor or running server are required. The single-tool check needs a trusted JoltCAD release executable. Paired work additionally needs a local Blender 5.x executable with its bundled glTF add-on and Cycles CPU renderer. A warm run also uses a matching release Rust library and `rustc`. These tools stay outside the installed application.

## What the saved pilot measures

The [raw observations](../benchmarks/comparison/pilot.json) cover one seven-part switch on a shared Linux development host, with JoltCAD 1.1.0 and Blender 5.3.1. Both tools completed all 20 cold builds, guarded or native revisions and independent imports. Each also ran one separate resident block of 20 measured edits. The 95% Wilson interval for 20 out of 20 successful trials is 83.9–100% for each tool on this brief. Values below are milliseconds rounded after aggregation.

| Task and clock | JoltCAD median | JoltCAD p95 | Blender median | Blender p95 |
|---|---:|---:|---:|---:|
| Fresh generator through saved model | 9.16 | 19.45 | 1,292.01 | 1,366.83 |
| Change through re-export and local acceptance | 12.64 | 16.47 | 1,292.67 | 1,320.41 |
| Resident change and native save | 1.64 | 1.68 | 1.58 | 2.23 |

Startup dominates the Blender cold path. The resident result shows why those cold numbers cannot estimate interactive productivity. The two native saves also do different work. The saved JoltCAD binary omitted GLB material labels and passed the scalar-assignment contract only. Prompt response, finished images and human preferences were unmeasured in this particular run. The development host was not reserved exclusively for timing. Use the data to inspect the method, and rerun on the target host for a decision.

## First run

Work from the repository root. Every output path must be new. Use the native executable, including `joltcad-cli.exe` on packaged Windows installations. Quote paths with spaces. The examples use a locally built executable and an already installed Blender. Adjust the paths for your installation.

```sh
python3 -I benchmarks/comparison/evaluation.py --help
python3 -I benchmarks/comparison/evaluation.py self-test
python3 -I benchmarks/comparison/evaluation.py plan --out target/eval-plan
python3 -I benchmarks/comparison/evaluation.py run --joltcad target/release/joltcad \
  --fixtures all --out target/eval-smoke
python3 -I benchmarks/comparison/evaluation.py summarize \
  --input benchmarks/comparison/pilot.json --out target/eval-pilot-summary.json
```

`plan` writes a fixed reference sheet, named `design.jolt` and `edit.jolt` for each task. `run` creates its own copy of the plan before launching any measured case. A task selection accepts a comma-separated list, `all`, `development` or `heldout`. The default run is one `switch` trial. To replay the design separately, choose another new project.

```sh
target/release/joltcad build target/switch.forge target/eval-plan/cases/switch/design.jolt
target/release/joltcad export target/switch.forge target/switch.glb
```

A paired run writes `plan.json`, `protocol.json`, raw `results.json`, per-task `summary.json` and `runs/<brief>/<route>/<trial>/<tool>/` with logs, original and revised editable files and GLBs. The first trial includes a per-object UV layout. `--review` adds clay, profile, grazing and motion plates to the first trial of each image route. A result cannot silently select a better-looking later trial.

```sh
python3 -I benchmarks/comparison/evaluation.py run --joltcad target/release/joltcad \
  --blender /path/to/blender --fixtures switch,moth --routes shared --review \
  --width 400 --out target/eval-views
python3 -I benchmarks/comparison/evaluation.py run --joltcad target/release/joltcad \
  --blender /path/to/blender --fixtures flask --routes all --review \
  --out target/eval-finishes
```

Each case starts in a new directory. The driver accepts only built-in recipes for execution. It uses explicit process arguments, a fixed [Blender adapter](../benchmarks/comparison/blender_worker.py), factory startup, disabled automatic scripts, offline mode and disabled JoltCAD updates. It never opens a supplied scene, calls a model, contacts a reviewer or sends results. Only pass executables, Rust libraries and dependencies you trust. JSON and CSV inputs are data. File and directory outputs use exclusive creation. Keep each run folder, including failures.

## Cases and protected changes

The three historical comparison projects remain development references. The matching names below are new, compact regression exercises. They do not reproduce the large historical scenes or their timing claims. The nine other authored recipes are independent of the former comparison files. Once seen, they are public regression cases. Commission fresh, preregistered designs before making a held-out quality claim.

| Split | Category | Workload and requested revision |
|---|---|---|
| Development | Hand tools | `sword` widens the guard from 0.32 to 0.40 m |
| Development | Vehicles | `car` doubles both window trim heights |
| Development | Rigged characters | `dragon` extends both wings and moves attached markings |
| Held out | Hand tools | `adze` widens the cutting head, preserving the socket |
| Held out | Vehicles | `tram` changes the beltline strips under five window bays |
| Held out | Rigged characters | `moth` increases wing span while keeping a one-second beat |
| Held out | Commercial props | `radio` moves one pointer through the tuning scale |
| Held out | Product surfaces | `flask` lengthens the profiled stopper above a fixed seal |
| Held out | Organics | `rosette` enlarges the center inside three tiers of leaves and petals |
| Held out | Assemblies | `vise` moves the carriage jaw and its attached insert together |
| Held out | Scenes | `shelter` raises the marker without shifting platform, sign or seat |
| Held out | Small edits | `switch` moves a slider 48 mm between its stops |

Both generators use the [same geometric specification](../benchmarks/comparison/fixtures.py), text reference, material factors, transforms, units, target poses, saved cameras and change request. The JoltCAD side receives an already prepared command file. The Blender side builds native meshes from the corresponding numeric sheet. Neither builder imports its opponent's model. Native bevels, UV charts, triangulation, animation sampling, file formats and validation work can differ. The reference for likeness is a design description with swatches. It is not a photograph.

The original GLB must pass the automatic contract before revision. JoltCAD edits a copy under the original revision. Blender reopens the approved source and saves to a new file. The suite checks the named object set, principal-axis bounds within 0.1 mm, actual requested transformations, triangle and byte limits, nondegenerate faces and UVs, finite attributes, unit normals, assigned PBR factors and rigid joint weights. Revisions compare each protected part's geometry and all topology, UV, material, weight and animation fingerprints. The intended moving parts must actually change. Each tool must reproduce its original and revised GLB hashes across all cold repetitions and finishing routes. No manual fixes or retries are allowed.

Paired runs independently reimport **both** original and revised GLBs in Blender. A rig must keep all bones and mesh bindings. At five key poses the evaluator compares transformed vertices with the requested wing rotation, checks real excursion and enforces loop closure within 0.1 mm. The one-tool smoke route records import as unverified. This contract allows overlapping starter UVs and uses unique scalar material factors plus stable assignments and any exported labels. Add `--require-labels` to make native material names mandatory. A missing name is never repaired. These checks do not certify arbitrary glTF, seamless textures, watertight manufacture, collision clearance, smooth skin deformation or a Studio import.

## Cross-tool smoke results

One independent build per tool and brief passed the shared route with material labels required. The run used the development JoltCAD snapshot with executable SHA-256 prefix `77b40e825538` and Blender 5.3.1 with prefix `f2def588f8a4`. Run `--fixtures all --routes shared --review --width 320 --require-labels` to reproduce the checks. The saved switch timing pilot above used an earlier JoltCAD build.

| Brief | Parts in each model | Protected parts per revision | JoltCAD triangles | Blender triangles |
|---|---:|---:|---:|---:|
| `sword` | 15 | 14 | 4,624 | 4,688 |
| `car` | 27 | 25 | 4,212 | 4,756 |
| `dragon` | 18 | 12 | 13,528 | 13,528 |
| `adze` | 13 | 12 | 2,856 | 2,856 |
| `tram` | 34 | 32 | 5,304 | 6,072 |
| `moth` | 18 | 12 | 13,832 | 13,832 |
| `radio` | 40 | 39 | 4,656 | 5,520 |
| `flask` | 9 | 8 | 5,808 | 5,808 |
| `rosette` | 28 | 27 | 25,304 | 25,304 |
| `vise` | 11 | 9 | 3,324 | 3,516 |
| `shelter` | 31 | 30 | 2,388 | 2,772 |
| `switch` | 7 | 6 | 1,092 | 1,188 |

All 24 originals and all 24 revisions passed independent Blender import. Across the two rigged briefs, both tools and both states, the largest sampled pose error was below 0.000001 m and the measured loop seam was zero. One pass on a task has a 95% Wilson interval of 20.7–100%. These single runs verify the exercise and expose topology differences. They cannot rank reliability, visual quality or speed.

The text briefs include visual details outside the numeric checks. For example, both switch implementations use a raised track and fasteners despite the brief requesting recesses. The vise uses a simple guide in place of a machined dovetail. The shelter timetable has a yellow material without its own light. Keep these discrepancies visible when judging reference likeness. The automatic pass covers geometry, data preservation and interoperability.

### A measured tradeoff during development

The later measurements in the full package’s `benchmarks/design/README.md` use the optimized distribution build, check the original large assets and interleave old and new JoltCAD processes. The results below describe the earlier development snapshot.

In a separate model-only run, each of the nine new briefs had five fresh paired trials and 20 resident edits per tool on both snapshots. Both builds completed all 45 pairs. The development snapshot restored GLB material names on all nine cases. Its executable grew from 14,300,544 to 20,446,400 bytes, and its per-task median peak RAM grew by 39.7–50.2%. The unchanged Blender control stayed within 0.6% for median peak RAM. Four JoltCAD cases exceeded the 10% resident allocation-count margin. They were the adze, flask, vise and switch. The footprint gate failed.

The shared host also produced timing outliers. A follow-up on the radio, flask and shelter reversed the build order and used 20 fresh runs and 40 resident edits per build without Blender. The earlier resident commit timing flags did not recur. The memory increases persisted. These results apply to the named development snapshots and do not establish the performance of a later release.

## Finishing controls

| Route | Finished image and external work |
|---|---|
| `model` | Native editable source and original GLB only. The image clock is empty. |
| `native` | Each tool renders its own source with the same camera. Lighting models differ. Neither exported GLB receives fixes. |
| `shared` | Both untouched GLBs use identical Cycles CPU settings, cameras and lighting. |
| `helper` | The same shared stage also gives the signal material orange emission at strength 1.4 and adds a local accent light at the designated detail. |

`--routes all` selects the three image routes. The adapter's `stage` function contains every lighting and emission intervention. There are no texture maps, texture-packaging scripts, post-export geometry fixes or external composites. The helper changes only an in-memory render scene. The GLBs stay original. A helper on a native claim fails the policy check. The optional profile, clay, grazing and animation plates are common external **diagnostics** for every route. Only the lit hero image measures that route's finish. The driver records the worker hash and helper list.

The controls use three threads, CPU rendering, a 54 mm lens, a 36 mm horizontal sensor, a 5:4 frame at the default 400 × 320 resolution, 16 Cycles samples, fixed seed 509 and CPU OpenImageDenoise. The width range is 128–1024 pixels. Height rounds down. Each subprocess, the complete original build and the accepted edit have a 60 s budget each, reducible with `--timeout`. A finished image has two such intervals. Peak RAM above 2 GiB per measured process fails when available. This is an observed high-water gate, not a hard operating-system memory reservation. The GLB limit is 16 MiB and 100,000 displayed triangles. Runs allow 1–50 cold trials, up to 100 resident trials per case and 512 observations overall. The driver stops scheduling new work after the retained output exceeds 4 GiB.

## Clock definitions

| Field in `clocks_ms` | Start and stop |
|---|---|
| `prompt_to_preview` | User prompt to first explicitly useful preview. External observations only. |
| `edit_to_accepted` | Change request to committed native revision, revised GLB export and local protected-change validation. Acceptance in scripted runs is automatic. |
| `generator_to_model` | Launch with the prepared input to successful native save and GLB process exit. Subsequent contract failure invalidates the run. |
| `generator_to_image` | Same launch through first finished hero render and renderer exit, including any allowed finish helper. |

Local clocks use monotonic wall time. They include process launches, necessary reopens, file writes and shutdown. They exclude planning, AI inference, human approval, additional review plates and independent import verification. An import failure still fails the whole observation. The harness records the time for each process separately. A fresh process can reuse OS file caches. No measured generator time is substituted for a prompt time.

Use `clocks` to summarize an independent, privacy-minimized client trace. It reports the number of failed attempts. Add `--fail-on-error` to exit 1 after saving the report if any attempt failed, timed out, was abandoned or used a helper for a native or model-only claim. The input is a JSON object with `schema` set to `joltcad.clocks.v1` and up to 10,000 entries under `observations`. Each entry describes one attempt. Supply its unique `id`, `brief`, `category`, `tool`, `route`, `status` (`ok`, `failed`, `abandoned` or `timeout`), `helpers` list, `queue_ns`, `remote_ns` list of individual durations, `cache_hits` and `timestamps_ns`. Use short alphanumeric identifiers with hyphens or underscores. Use nonnegative integer counts, byte totals and nanoseconds. Endpoint values must be monotonic integer nanoseconds from one clock within the attempt. Omit unobserved endpoint pairs.

| Start endpoint | Corresponding end endpoint |
|---|---|
| `prompt` | `first_useful_preview` |
| `edit_requested` | `accepted_revision` |
| `generator` | `portable_model` and/or `finished_image` |

Optional fields include `failure_code`, `edits`, `manual_fixes`, `retries`, `tokens`, `peak_ram_bytes`, `peak_vram_bytes`, `binary_bytes`, `download_bytes`, `disk_write_bytes`, `allocations` and `allocated_bytes`. Token cost includes failed attempts divided by accepted assets in the same group. One missing counter makes this value unknown. Never enter a guessed zero. The separate `phases` command reads JoltCAD v1 request and viewer timing events. It keeps cold, warm, cached preview, cancelled and failed events apart. It does not infer a useful preview, a remote call or user approval from a server phase.

```sh
python3 -I benchmarks/comparison/evaluation.py clocks --input observations.json --out clock-report.json
python3 -I benchmarks/comparison/evaluation.py phases --input timings.jsonl --out phase-report.json
```

## Matched trials and regression checks

Use a quiet fixed host for a release gate. Register budgets and freeze each workload first. Run the same driver against each build in separate output directories. The optional resident harness needs an already built library with its matching dependencies and compiler. If needed, build that library alongside the binary using the repository's locked release toolchain.

```sh
cargo build --locked --release --lib --bin joltcad
python3 -I benchmarks/comparison/evaluation.py run --joltcad target/release/joltcad \
  --joltcad-lib target/release/libjoltcad.rlib --warm 20 --trials 20 \
  --blender /path/to/blender --fixtures switch --out target/eval-before
```

After changing builds, repeat with `--out target/eval-after` and the corresponding library. A saved library can use `--rust-deps target/release` to locate its matching dependency output. Optional `--joltcad-archive` and `--blender-archive` measure existing local downloads. No archive is fetched.

```sh
python3 -I benchmarks/comparison/evaluation.py gate --baseline target/eval-before/results.json \
  --input target/eval-after/results.json --out target/eval-gate.json
```

Run order alternates by pair and task. The [resident probe](../benchmarks/comparison/resident.rs) and matching Blender worker discard two warmups, reopen the approved source, time a guarded session edit or native edit and save, then time GLB export. Reopen, commit and export are distinct. Each retained GLB must equal the cold-run result byte for byte after the edit and again after reopening. The resident block runs once per case and route in a separate process. Rust counts allocation and reallocation requests, including zero-filled memory, during commit. Its counting allocator adds overhead. Blender's allocation count remains unknown.

The Linux driver uses GNU time when available. Its small process parent avoids charging the Python driver's resident high-water mark to short-lived commands. RSS is measured per subprocess. Disk writes count kernel output blocks in units of 512 bytes and may include logs or metadata. Artifact bytes measure native files, GLBs and the lit still separately. Resource summaries exclude verification, diagnostic plates and resident blocks. Other platforms without this probe leave unsupported counters null. GPU memory and AI token cost are unknown for these offline CPU scripts. An executable size excludes external libraries. A Snap launcher size is not counted as Blender's size.

The report gives medians, nearest-rank p95 after **20 successful samples**, missing and failed counts, Wilson 95% intervals for pass rates and signed elapsed differences for complete pairs. Trial intervals describe repeated execution of that brief. A category counts each brief once and requires every requested trial to succeed. Failure details are retained even when another tool succeeds. Each task counts checked and unchecked revisions separately and lists the affected parts for failed protected-change comparisons. No overall speed ratio or visual lead is produced.

The gate requires matching host, harness, registered cases, budgets, repetitions and routes. It rejects failures and fewer than five cold trials. A requested resident block must support p95. Growth over 5% in executable size or 10% in the other measured counters trips the corresponding per-task gate. Losing a previously available measurement also fails. Missing metrics on both builds are listed separately. `--require-all` blocks them too. An unobserved resource remains unverified even if the measured subset passes. Record quality improvements and resource costs separately before deciding whether a tradeoff is acceptable.

### Check measured client and GPU costs

The same `gate` command accepts two `joltcad.clocks.v1` client files. Use this path for measured prompt time, VRAM, downloads, tokens or other counters from an instrumented client. Put cold and warm trials in separate files. Pair the same attempt IDs across builds and keep each attempt's brief, category, route, tool and helper list the same. Include measured integer `manual_fixes` and `retries` on every attempt. A manual repair on a native or model-only claim fails the task.

Register the same top-level `controls` object in both files. The following is an example of settings only. It contains no observations.

```json
{
  "host": "lab-01",
  "model": "frozen-client-03",
  "workload": "product-briefs-04",
  "phase": "warm",
  "size": [400, 320],
  "time_limit_ms": 60000,
  "peak_ram_limit_bytes": 2147483648,
  "retry_limit": 0
}
```

Use short identifiers for the fixed host, exact model configuration and frozen workload. Set `phase` to `cold` or `warm`. Each successful measured clock must stay within `time_limit_ms`. Every observed RAM peak must fit the RAM limit. A cold group requires five matched successes and a warm group requires 20. The gate checks per-task medians and supported p95 times, median and maximum resource counters and tokens per accepted asset. It rejects partial coverage within a measured counter. `--require-all` also insists on complete clocks, tails and resource counters for both versions. A model-only route omits the finished-image clock. Client observations cannot establish GLB integrity, import success or visual quality.

```sh
python3 -I benchmarks/comparison/evaluation.py gate --baseline before-client.json \
  --input after-client.json --require-all --out client-gate.json
```

## Blind review

```sh
python3 -I benchmarks/comparison/evaluation.py blind --run target/eval-views --route shared \
  --reviewers 3 --out target/eval-ballots
python3 -I benchmarks/comparison/evaluation.py score --key target/eval-ballots/private/key.json \
  --out target/eval-pending.json
```

Keep the private key, seed, original files, paths and execution reports away from reviewers. Give each independent reviewer one distinct packet. Each HTML file works offline. It strips ancillary PNG metadata, shuffles brief order, randomizes the sides and assigns A and B independently for each pair. Two-reviewer blocks counterbalance both position and alias. A single frame counter drives the two animated views at 12 frames per second. Each ballot collects silhouette, finish, close detail, reference likeness, motion when applicable, explicit ties and optional comments. Reviewers can download a CSV or fill their corresponding blank form. The suite never recruits or contacts anyone. Renders can still have recognizable style differences.

Without CSVs, `score` reports zero responses and null scores. To score returned forms, pass one complete file per reviewer. Use `--independent` only after confirming independent reviewers, independent briefs and matched controls. Duplicate votes, mixed assignments, unknown IDs and partially filled forms are rejected.

```sh
python3 -I benchmarks/comparison/evaluation.py score --key target/eval-ballots/private/key.json \
  --ratings first.csv second.csv third.csv --independent --out target/eval-reviewed.json
```

An external study can use `blind --study study.json` in place of `--run`. Provide `schema` equal to `joltcad.visual.v1`, one `route`, `size` as [width, height] with each side at most 1024 pixels and 1–100 `briefs`. Each brief has an anonymous `id`, `category`, `split` (`heldout` or `development`), a neutral text `reference` and a boolean `motion`. Place matched 8-bit RGB or RGBA PNGs under `art/<id>/<tool>/` beside the JSON. Set a brief's `reference_png` to `true` to include a common, same-size `art/<id>/reference.png`. Remove identifying watermarks before registration. The tool folders are `joltcad` and `blender`. Include `clay.png`, `profile.png`, `lit.png`, `grazing.png` and, when moving, `motion-00.png` through `motion-11.png` for one second. The packet cap is 64 MiB of input pictures and 512 MiB across copies. Register one primary category in the study with `primary_category` before collection. A single-category study selects it automatically. In a multi-category study without that field, every result stays exploratory. Each key freezes the selected category, route and protocol hash. The scorer rejects protocol drift. Keep unrelated categories exploratory or adjust for multiple comparisons externally.

To compare two detail levels from the same tool, set `schema` to `joltcad.detail.v1`. Keep the other fields and use `art/<id>/master/` and `art/<id>/reduced/`. Omit variant labels from the reference. See the feather study in `benchmarks/design/README.md` in the full package for a working example. The resulting `reduced_score` gives a point when a reviewer prefers the reduced variant and half a point for a tie. This study is always descriptive. It cannot establish a preference between tools.

The primary visual endpoint is **reference likeness**. A JoltCAD preference scores 1, a tie 0.5 and a Blender preference 0. Average the ratings within each brief, then give briefs equal weight. The percentile 95% interval uses 10,000 seeded bootstrap resamples of whole briefs within a category and split. With one brief there is no interval. The primary rule requires all assignments, at least three independent reviewers and 30 independent external held-out briefs in that category. A lower bound above 0.5 favors JoltCAD. An upper bound below 0.5 favors Blender. Other cases are inconclusive. Other dimensions are descriptive. Public pilot fixtures cannot qualify. A visual preference alone supplies no engineering, resource or latency claim.

## CI

```sh
python3 -I tests/evaluation.py
python3 -I tests/evaluation.py --joltcad target/release/joltcad
python3 -I tests/evaluation.py --joltcad target/release/joltcad --blender /path/to/blender \
  --joltcad-lib target/release/libjoltcad.rlib
```

The tests use temporary directories. If the system temporary volume has a tight quota, point `TMPDIR` on Unix or `TEMP` on Windows at an existing writable folder with free space. The first command runs the offline tests. The second adds all 12 real native cases and deliberate GLB corruption checks. The last adds paired creation, editing, import, animation, review packet integrity and resident interoperability. The driver exits 0 for success, 1 for a failed measured check or gate, and 2 for invalid inputs or setup problems. Keep the raw reports as CI artifacts. Never use a public pilot from another host as a local performance baseline.
