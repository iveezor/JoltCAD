# Your AI sends the instructions

Type in the AI tool you already use. It translates your request into modeling commands and sends them to JoltCAD over a local connection called MCP. JoltCAD updates a file and returns a short result. An agent can request a still image to inspect its work. The optional viewport watches that same file. It has no chat box.

## Use the viewport shortcut

Open the project from **File**, then select **Connect your AI**. For Codex, use **Copy Codex config** and merge the server section into your Codex configuration. For clients using an `mcpServers` object, use **Copy MCP JSON** and merge the entry into their MCP settings. Preserve other server entries. Review the local paths before saving. Restart the server and ask for `workspace`.

The copied config uses `["mcp"]` and follows the most recently focused JoltCAD window. Remove a second argument pointing at an old project to enable this. An explicit second argument pins the session to a path. The clipboard buttons leave client settings unchanged.

## Get a first result quickly

Try asking your AI to “Build a dusk portal in a blank project using `start`, `kit` and `fx`. Show four frames from 0 to 1.5 seconds.” One call can check the document, build, validate and show motion. If a file already contains work, the AI will need your decision first. For an adjustment, ask it to “Try half-speed ripples with `trial` and show me before saving.” When you approve, it can use the short `accept` command.

## Check connection status

**Connected** means at least one local JoltCAD MCP server has a live client session for the visible file. It can stay connected between prompts. Its rainbow border keeps moving while idle. Click the pill to reopen setup. Opening the app or copying settings alone leaves the button at **Connect your AI**.

**Jolting...** means your AI has started work on this file. The lightning bolt and green glow stay visible through edits, previews, retries and pauses. Each connected AI starts a task with its first scene query or edit. Initialization, `workspace` and project selection leave the connection idle. Heartbeats and tool discovery leave the pill alone.

JoltCAD asks the AI to call the `joltcad` tool with `{"code":"done"}` after its final checks, or to end its last batch with `;done`. A chat reply alone is invisible to JoltCAD. If your AI finishes and the glow stays on, ask it to send that tool call in the same session. If abandoning a task, use `{"code":"cancel"}`. This clears the indicator for that client without interrupting a calculation or undoing edits. Disconnecting also clears that client's task. The glow stays on until every active client on the file has finished.

If the indicator stays off, restart the viewer and the MCP server with JoltCAD 0.9.0 or later. Check that both use the same project path and user cache. One-off CLI edits can refresh the model without creating an MCP session. A sandbox with an isolated or unwritable cache can prevent detection.

JoltCAD uses local locks on empty files named by a hash of the document path. It stores no client names, prompts or scene contents in these files. A separate local window record contains the active project path. Only live locks count. Stale files cannot keep the indicator on after a process exits.

## Build a different project

When needed, the standalone `workspace` tool command shares the active document and launcher paths with your AI. These can contain your local username. If the file contains work, the server tells the agent to ask you before editing. Choose to continue or start a blank project. The server blocks changes to the existing document until the client confirms its revision. The wording and presentation of that question depend on the AI client. A client with local file access can save scene commands in a sibling `.jolt` file, then send `build NewProject.forge Design.jolt`. This validates the full project in one pass. The session stays with the original file until you connect to the new one. Use `help workflow` for the short recipe, `help shots` for a camera tour and **Space** to inspect an animated pose.

## Connect one client

[Extract a desktop download](BUILDING.md) and open the viewer once. In your AI client, add a local MCP server named `joltcad` using stdio. Point the command at your extracted `joltcad` launcher on Linux or Mac and `joltcad-cli.exe` on Windows. Pass `mcp` as one argument. Do not use the graphical Windows executable as a server.

For a Windows client that accepts JSON, replace the example location with the actual absolute path.

```json
{
  "mcpServers": {
    "joltcad": {
      "command": "C:\\Tools\\JoltCAD\\joltcad-cli.exe",
      "args": ["mcp"]
    }
  }
}
```

To share a different document, add its full path as the second argument after `mcp` and open that same path with `view`. Keep linked PNGs beside the document. The shell examples below use macOS or Linux from the extracted JoltCAD folder.

### Codex

Use `./codex-joltcad` to start one Codex CLI session with the server configured for that process. For persistent registration, see the [Codex MCP documentation](https://developers.openai.com/codex/mcp/).

### Antigravity

The [Antigravity CLI](https://antigravity.google/docs/mcp/?tab=cli) registers a local process with the command below. This changes your MCP settings. Check for an existing server called `joltcad` before adding it.

```sh
agy mcp add joltcad -- "$PWD/joltcad" mcp
```

### Claude Code

Use the local process transport described in the [Claude Code MCP documentation](https://code.claude.com/docs/en/mcp). This registers the server for the current project.

```sh
claude mcp add --transport stdio joltcad -- "$PWD/joltcad" mcp
```

## Reduce time to the first useful result

For a numeric change, start with `inspect ID` and take the current transform from the result. Send a revision-checked trial, verify its coordinates, and use its acceptance token once. For a visual change, review the part in a fixed camera before accepting. This keeps exact positions independent of camera perspective and avoids unnecessary image requests.

Keep one MCP connection open for the project. Batch related edits and `require` in one call. Ask for `"preview":"quick"` on that call when you need a framing check. It returns a 320 × 256 draft with interactive shading. Omit images on intermediate edits and request a full view or material sheet before delivery. Send only changes by name. A separate export writes the accepted project to disk.

To time the engine after the prompt is translated, run `python3 benchmarks/latency.py target/release/joltcad --quick` from a release checkout. For a cold and warm GLB comparison with Blender on PATH, run `python3 benchmarks/planks_glb.py`. The two plank recipes use different bevel tessellation and array storage. Timings exclude language generation, network delay and human review.

## Try the same edit

Check the server list in your client. Ask the agent to read [API.md](../API.md), inspect the scene with `stats;list` and use its current revision before editing. Choose File → Open demo to try the car example.

> Turn the orange body panels blue. Keep the ivory stripes and the number. Show me a preview from the front corner.

That edit can be expressed as `mat paint 1E6AFF .24 .23;require`. If you use a different file, give the viewport and server the same absolute scene path. Opening the provided launcher leaves existing work intact.

<!-- film:start -->
## How the film was made

[Type it. Build it.](https://github.com/iveezor/JoltCAD/releases/tag/composer-cut) follows six requests in the Codex composer. The host graphic uses OpenAI’s [desktop image](https://images.ctfassets.net/kftzwdyauwt9/40AI6Un4G1ur1Cp8JELmLX/0f57e9ebe377af7d1da1af160c779da5/CodexMini.png) with animated project names, typing, pointer and replies. The first three marks identify possible clients. They come from [OpenAI](https://openai.com/codex/), [Google](https://antigravity.google/press/) and [Anthropic](https://claude.com/product/claude-code). JoltCAD is an independent project.

The conversation is staged. The car previews and model files come from real commands sent through local MCP sessions. The edit compresses the time between a request and its result. It does not measure the time a particular AI would take to design these models.

| Send time | Request in Codex | What changes |
|---|---|---|
| 00:09.6 | Build an orange race car with white stripes. | Twelve JoltCAD previews show R42 taking shape. The finished car has 722 parts. |
| 00:17.6 | Make it blue. Keep the stripes. | One paint material changes. The number, stripes and geometry stay in place. |
| 00:24.0 | Build a neon cat arcade. | Pixel Purr starts with 2,223 parts and a single bulb under the sign. |
| 00:30.4 | Add 24 lights under the sign. | One array command places all 24 linked copies. See the [edit test](marquee.md). |
| 00:41.6 | Build a castle on a rocky island. | The flight through Sunward Reach leads into the [timed comparison](../benchmarks/island/). |
| 01:00.8 | Export all three for Roblox Studio. | Three static GLBs preserve the blue paint, completed marquee and full island. |

The [film source](https://github.com/iveezor/JoltCAD/releases/download/composer-cut/JoltCAD-Film.zip) includes the project files, raw previews, timing data, music and the renderer used for the moving cameras, water, headlights and arcade glow. In the extracted folder, use `result/replay_studio.py` to regenerate the [Studio pack](https://github.com/iveezor/JoltCAD/releases/download/composer-cut/JoltCAD-Studio.zip) with the JoltCAD executable. The pack includes instructions and local geometry checks. Studio import remains untested.

<!-- film:end -->

## Rebuild the race car

The [replay](../benchmarks/car/replay.py) uses one temporary document per test. It checks both the preview pass and the three-request speed test against a separately exported reference GLB. For the speed test it times a prewritten car recipe over local MCP, including the saves and replies, with no image requests. The [recorded run](../benchmarks/car/car.json) took 10.05 ms at the median across 21 measured replays. It excludes AI design, startup, preview rendering and export.

To recreate the captures and measure your own machine, run the following from the repository root with a new output directory.

```sh
cargo build --locked --release
python3 benchmarks/car/replay.py target/release/joltcad examples/racer.forge captures
```

The [island timers](../benchmarks/island/) use a different measurement. The [24-light comparison](marquee.md) compares two ways of editing in JoltCAD alone.
