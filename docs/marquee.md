# Adding 24 lights to Pixel Purr

The last two commands of [the arcade](../examples/arcade.forge) create one yellow light and fill the row across the sign.

```text
sphere bulb .083 16 8 @-3.45,-2.507,3.664 :neonLemon
array bulb 25 .25 0 0
```

The array count includes the first bulb. The benchmark keeps that first light in place and removes the array from a temporary copy before every trial.

## Compare identical results

**One at a time** sends 24 requests. Each creates one linked copy and moves it by a multiple of 0.25 m along X. The first request is `copy bulb bulb.1;move bulb.1 0.25 0 0`. Two operations share one request and one save.

**All together** sends the single array instruction. The server does all 24 placements before saving. Both strategies run on JoltCAD 0.4.0. Neither transmits mesh coordinates. The script checks the end result of each strategy against the unedited arcade by comparing exported GLB SHA-256 hashes on the first measured pair.

| On this Linux x86-64 machine | Separate | Together | Ratio |
|---|---:|---:|---:|
| Median edit time | 19.781546 ms | 1.214459 ms | 16.29× |
| Message text in both directions | 2,369 tokens | 91 tokens | 26.03× |
| Modeling commands alone | 420 tokens | 10 tokens | 42× |

A token is a small unit of text used by an AI model. The film uses the **full exchange** for this edit. The script counts each raw JSON-RPC edit line including its newline with `o200k_base`. Tool discovery, instructions, conversation history, optional revision guards, images and setup messages are outside this count. Model providers may serialize or bill tool use differently.

## Repeat the experiment

From the project root, run the following with Rust, uv and Python 3.11+.

```sh
cargo build --release --locked
uv run --no-project --with tiktoken python scripts/measure_lights.py
```

The [script](../scripts/measure_lights.py) alternates the order of the two cases. Each trial opens an identical temporary scene in a fresh server and sends a setup query before starting the clock. Four warm-up runs per method are discarded. The elapsed time for each of 41 runs covers the first request write to the last reply over local standard input and output. It includes all file saves, excludes request construction, startup, loading, AI inference, rendering, validation exports and response parsing. The speed ratio divides the two medians. See [all samples and messages](marquee.json).

Timing varies with disk speed, machine load, scene size and the edit itself. This is a comparison between two specific ways to add the same lights. It says nothing about the overall cost of designing a car or world, a subscription price, or speed relative to another application.
