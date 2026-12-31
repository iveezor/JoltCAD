# Get to a usable first result

JoltCAD can reduce how much an AI needs to write and how often it has to wait for a reply. The AI client still chooses a model and controls its reasoning budget. JoltCAD leaves those settings alone.

## Working loop

1. For new work, send an ordinary batch prefixed with `start`. The server checks for an empty file, stages edits, audits geometry and optionally renders a preview before committing. This removes a separate file lookup and validation request. For existing work, ask the user to confirm the file. Use `workspace` to see current counts and sample names. Never guess consent.
2. Use a kit to create named parts, or `pattern` for repeated geometry you designed. Start an effect group with `fx`. Use `help kit`, `help beam` or another specific command when you need detail.
3. Send the whole model as one dense batch and look at the picture that comes back. On an error, correct single commands by number with [`resume TOKEN #N`](sessions.md). End the last batch with the files you need and `done`, for example `...;stylecheck;studio Parts;done`.
4. Compare four evenly spaced moments in a single `preview`. For a refinement, submit a `trial` batch and inspect the result. Send the returned `accept TOKEN` once to commit. Rust replays the stored commands and checks for changes to the source and draft artwork. Finish with `done`.

A first-time agent tested an isolated MCP server with just its advertised tool description. It sent one `start` call with the portal, orange effects and a four-frame preview. After inspecting the result, it sent `done`. This demonstrates a possible workflow, not a guarantee about any client's behavior.

## What changed and why

- [OpenAI’s latency guidance](https://developers.openai.com/api/docs/guides/latency-optimization) distinguishes the wait for the first token from the time to finish generating an answer. Shorter generated batches and fewer calls address two different waits. Deterministic recipes take repetitive work out of generation.
- [Onshape configurations](https://cad.onshape.com/help/Content/PartStudio/part_studio_and_assembly_configurations.htm) and [Houdini digital assets](https://www.sidefx.com/docs/houdini/assets/intro.html) expose selected controls on a reusable construction. Kits expose dimensions, position, orientation and palette. The output is made of ordinary editable parts.
- [Blender geometry instances](https://docs.blender.org/manual/en/3.2/modeling/geometry_nodes/instances/instance_on_points.html) reuse underlying geometry. JoltCAD generates local links and uses [Rust reference-counted pointers](https://doc.rust-lang.org/std/sync/struct.Arc.html) to share meshes across instances and staged edits. A pending trial retains its commands and an artwork digest so it can release its temporary geometry.
- [VFX Apprentice’s timing experiment](https://realtimevfx.com/t/block-ins-and-timing/29830) shows how much an effect changes with timing alone. [Antonio Cappiello’s portal breakdown](https://80.lv/articles/portal-vfx-production) describes exposing rapid adjustments within a particle system. JoltCAD lets an artist retime, tint or move a group and inspect individual named layers. Delay, attack, decay and repeat leave a quiet interval between ripples.
- [Roblox Beam controls](https://create.roblox.com/docs/effects/beams) support unequal endpoint widths and changing color. A JoltCAD beam becomes native curved strips. Four curved segments trace each expanding ring. The viewport and Studio use the same timing equations. Ribbon sampling, lighting, glow and particle simulation differ across engines. Inspect the imported model in Studio Play.

## Measuring the benefit

Four models (a treasure chest, a car, a radio and a market stall) were each built from a one-sentence prompt by the same AI model, from prompt to finished file. These are averages of a few runs on one computer. Expect other models and tasks to differ.

| Setup | Runs | Time | Tokens written |
| --- | ---: | ---: | ---: |
| JoltCAD 1.2 | 8 | 227 s | 28,500 |
| Current version | 16 | 141 s | 15,600 |
| Current version, client on low effort | 8 | 118 s | 12,600 |

Almost all of the time is the AI writing. JoltCAD cannot raise the speed at which a provider sends tokens. It asks the AI to think briefly and send dense batches, and it saves the tokens that used to go into looking up commands, resending failed batches and fixing small mistakes. For the shortest wait, choose a faster model or a lower effort setting in your AI client.

The [reproducible comparison](../benchmarks/recipes/README.md) checks the output of short commands against the explicit geometry and effects they generate. The largest change is in command size. A human or AI could also hand-optimize the explicit version. Token ratios are unsuitable as estimates of wall-clock speed or billing.

To measure end-to-end latency for a specific client, compare the same tasks on fresh projects with the same model, reasoning settings and image size. Record the time from the user's prompt to a correct first preview, then time to approval, tool calls, retries, generated tokens and any reported reasoning tokens. Compare median and slow runs separately. Include custom builds outside the recipe set. Never log private prompts or artwork without consent.

To isolate CPU compositing for a cached frame, use `cargo test --release --locked --lib energy_benchmark -- --ignored --nocapture`. The result excludes initial geometry rendering, AI latency, Studio and network traffic.
