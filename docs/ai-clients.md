# Your AI sends the instructions

Type in the AI tool you already use. It translates your request into modeling commands and sends them to JoltCAD over a local connection called MCP. JoltCAD updates a file and returns a short result. An agent can request a still image to inspect its work. The optional viewport watches that same file. It has no chat box.

## Connect one client

Build JoltCAD or unpack the [Linux release](https://github.com/iveezor/JoltCAD/releases/tag/v0.4.0). Run the commands in the JoltCAD directory. Start `./joltcad` to open the local working copy of R42. In another shell in the same directory, use the instructions for your preferred client.

### Codex

Use `./codex-joltcad` to start one Codex CLI session with the server configured for that process. For persistent registration, see the [Codex MCP documentation](https://developers.openai.com/codex/mcp/).

### Antigravity

The [Antigravity CLI](https://antigravity.google/docs/mcp/?tab=cli) registers a local process with the command below. This changes your MCP settings. Check for an existing server called `joltcad` before adding it.

```sh
agy mcp add joltcad -- "$PWD/joltcad" mcp "$PWD/studio.forge"
```

### Claude Code

Use the local process transport described in the [Claude Code MCP documentation](https://code.claude.com/docs/en/mcp). This registers the server for the current project.

```sh
claude mcp add --transport stdio joltcad -- "$PWD/joltcad" mcp "$PWD/studio.forge"
```

## Try the same edit

Check the server list in your client. Ask the agent to read [API.md](../API.md), inspect the scene with `stats;list` and use its current revision before editing. On a fresh working copy of the car, try the following.

> Turn the orange body panels blue. Keep the ivory stripes and the number. Show me a preview from the front corner.

That edit can be expressed as `mat paint 1E6AFF .24 .23;require`. If you use a different file, give the viewport and server the same absolute scene path. Opening the provided launcher leaves existing work intact.

## How the film was made

The opening illustrates one conversation starting in Codex. Antigravity and Claude Code appear as alternative places to start. The client graphics are illustrative. The preview sequence on the receiving side consists of **12 PNGs returned by the Rust MCP server** as it rebuilt the car. The film uses an authored sequence of commands to show how requests work. It does not record a live AI generating a full design from a sentence.

The [replay](../benchmarks/car/replay.py) uses one temporary document per test. It checks both the preview pass and the three-request speed test against a separately exported reference GLB. For the speed test it times a prewritten car recipe over local MCP, including the saves and replies, with no image requests. The [recorded run](../benchmarks/car/car.json) took 10.05 ms at the median across 21 measured replays. It excludes AI design, startup, preview rendering and export.

To recreate the captures and measure your own machine, run the following from the repository root with a new output directory.

```sh
cargo build --locked --release
python3 benchmarks/car/replay.py target/release/joltcad examples/racer.forge captures
```

The [island timers](../benchmarks/island/) use a different measurement. The [24-light comparison](marquee.md) compares two ways of editing in JoltCAD alone.
