# Recipe command size

How much command text does a recipe save compared with replaying the exact edits it generates? Both representations produced byte-identical GLBs and PNG previews in each of these two cases.

| Scene | Input | Commands | UTF-8 bytes | `o200k_base` tokens |
|---|---|---:|---:|---:|
| Observatory kits | Recipe | 3 | 175 | 58 |
| Observatory kits | Expanded | 295 | 28,476 | 13,623 |
| Gate with effects | Recipe | 3 | 75 | 26 |
| Gate with effects | Expanded | 65 | 8,118 | 4,245 |

The [Rust driver](compare.rs) takes only the three `kit` lines from [observatory.forge](../../examples/observatory.forge). Together the tower, bridge and portal contain 280 objects and 17,632 triangles. The second scene has 45 objects, 1,718 triangles and 14 effect layers.

```text
kit arch portal palette=dusk;fx glow gate 0 0 0 1 FF7929;lighting studio 18
```

The driver replaces each `kit` with the literal output of `joltcad::kits::expand`, including generated names, coordinates and links. It replaces the gate's `fx` command with the replayable edits returned by `effects ID` for each layer in ID order. The lighting command stays in both versions.

Each batch starts from an empty in-memory scene. The driver compares GLB bytes and checks the PNG bytes at 0, 0.5 and 1.25 seconds with a fixed 512 × 384 camera at 25° azimuth and 18° elevation. It also checks that successive frames change for the gate and stay identical for the static kits.

The [counter](measure.py) tokenizes each complete batch once, with a single semicolon between commands and no trailing newline. Counts exclude queries, prompts, tool wrappers, responses and previews. The expansion is one specific baseline. Handwritten commands could use shorter names, rounded numbers or other modeling strategies. These measurements cover command size only and give no estimate of AI generation time.

## Reproduce locally

From the repository root, use the default Cargo target directory, a Rust toolchain that builds JoltCAD and `uv`. The recorded run used Linux, Rust 1.100.1 and tiktoken 0.14.0. The offline command assumes that both tiktoken and its `o200k_base` vocabulary are cached. For a first run with network access, omit `--offline`.

```sh
cargo build --release --locked --lib
uv run --offline --with tiktoken python benchmarks/recipes/measure.py
```

The script compiles the driver in a temporary directory and prints results only after both comparisons pass. The inputs follow the checkout's example and generators, so recipe changes can change the measurements.
