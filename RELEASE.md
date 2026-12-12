# JoltCAD 0.7.0 · Live viewport and verified updates

JoltCAD is a local mesh editor for AI-assisted game assets. Start with the [build guide](docs/BUILDING.md), then try the [client walkthrough](docs/ai-clients.md). Use `./joltcad --version` to check which binary is running.

## New in 0.7.0

- The live viewport starts in a perspective view based on Blender’s factory orientation and 50 mm lens. Middle-drag to orbit, Shift + middle-drag to pan, and scroll to zoom. Use **P** to switch to orthographic inspection. PNG, proof and Studio delivery cameras retain their existing behavior.
- Use **File** to open a .forge scene, start a separate R42 demo, or check for updates. The window title follows the selected filename. Linux packages register the JoltCAD icon and launcher. Press **Tab** to hide or show the controls.
- **Connect your AI** copies setup for the active scene. No client files are edited. Restart or reconnect the server after changing the configuration.
- Desktop downloads check for signed updates in the background. Anyone on 0.6.1 or earlier needs [one new download](README.md#download-joltcad-070). Read the [update and recovery instructions](docs/BUILDING.md#automatic-updates).

## New in 0.6.1

- The [license](LICENSE) allows free personal and commercial use of JoltCAD. You can sell your original work. The source code, bundled examples and artwork remain proprietary.
- [Get desktop downloads](README.md#download-joltcad-070) for Windows x64, Mac with Apple silicon, Mac with Intel or Linux x86-64. Each includes the viewport, MCP server, Studio plugin, examples and command reference.
- The Mac app and Windows viewer share a per-user scene with the MCP server. A missing default opens with the demo car. The launcher leaves existing scenes alone. Run `./joltcad workspace` or `.\joltcad-cli.exe workspace` to locate your project.
- The Linux launcher now selects the same default scene from any working directory. Give `view` and `mcp` an explicit path to follow a different file.
- CI exercises the extracted downloads with the MCP SDK, a PNG preview and a Studio export. The Windows app has no publisher signature. Mac apps have local ad hoc signatures only. No Apple notarization is included.

## New in 0.6.0

- Studio mode now uses a 50° perspective camera. The viewport, PNG previews, animations and Studio package share the same fit. Use Solid or Classic for orthographic inspection. Existing Studio scenes open with different framing and shading.
- The preview follows measured sun and moon directions, daylight, twilight and local light falloff. Studio previews use metallic and roughness maps when supported. Edit mode plays animated signs and holograms.
- [Open the native test stage](docs/agent-import.md#compare-with-the-roblox-engine) to orbit a temporary model in Roblox Studio or capture a reference image. Compare it using `./joltcad proof`. These optional operations use the Studio MCP bridge. The regular viewport works offline.
- **Include lighting** additionally sets the lighting style to Realistic, latitude to 41.733333°, environment scales to 1, exposure to 0 and shadow softness to 0.2. This affects the whole place. It remains off by default.
- Local previews estimate appearance. The graphics device, place lighting, reflections, sky, texture compression and particle simulation can change individual pixels. Native frames come from a separate test place. Verify your saved project in Play mode.

## Changes in 0.5.0

- Use the viewport keys **1**, **2**, **3** and **0** for Solid, Studio, Classic and document lighting. Send `help effects` for the [command list](docs/effects.md).
- Set time in an MCP preview with `[azimuth,elevation,seconds]`. Capture a sequence with `frames fx:2 Frames 24 640 480 25 20`. Existing two-number previews still work.
- Import a transparent image, put a flipbook on a wall, float a hologram, add a point light or place fire, smoke and sparks. Keep the PNGs with the source. Older releases cannot replay these new commands.
- Export [Prism Station](examples/prism/Station.forge) for the [Studio plugin](docs/plugin.md) or [AI helper](docs/agent-import.md). The optional preview uses temporary mesh and image data. Keep using the native GLB path for persistent models and animation.
- A detached Studio check built all 193 station MeshParts, 32,440 triangles, two local images, five lights and five emitters plus the wall display and hologram. This verifies instance creation in Edit mode. It does not certify image-level parity, Play mode, saving or publication.

## Changes in 0.4.1

- Undo restores the original text and revision even when a hand-written scene has no trailing newline. Inline comments cannot accidentally become undo boundaries.
- Read-only scene files reject saves. New scenes are private to the owner by default on Unix. Updates respect existing Unix access bits and the process umask.
- Invalid request IDs cannot change a scene. The MCP server reports a line over 1 MiB, discards it and resumes with the next request.
- Moving a pivot now fails if it would flatten or flip a triangle. Subdivision checks the remaining scene budget earlier. An unnecessary decimation keeps shared meshes linked.
- Rigged exports check for triangles lost to rounding in the rest pose. Studio checks include rotated parts whose local axes exceed the size budget. Split meshes still use **20,000 triangles per mesh** by default.
- The launchers handle stale builds and concurrent demo initialization. Packages use staged files, a fresh example scene and SHA-256 checksums. CI tests extracted downloads on Ubuntu 24.04.

## Upgrade safely

Keep your original project and its PNGs together. Extract into a new folder. Try `./joltcad run /path/to/copy.forge 'require;studio_check'` on a copy first. Existing documents keep their extension, commands and history. An edit that previously damaged a face may now fail when replayed. Move the pivot closer to the object or place fine rigged details nearer the origin. Divide oversized parts before delivery.

## What to verify before distribution

| Area | Scope |
|---|---|
| Linux | x86-64 GNU/Linux. Use the Ubuntu 24.04 CI build or compile locally. The 0.6.1 archive requires glibc 2.34 or newer. X11 or XWayland is needed for the viewport. |
| Windows | Portable x64 ZIP. Use `JoltCAD.exe` for the viewer and `joltcad-cli.exe` for commands or MCP. |
| macOS | macOS 13 or newer. Choose the ZIP matching your Mac. The live viewport requires Metal. |
| Roblox | GLB, plugin and effects transfer. Test saved import, scale, seams, textures, animation and performance in Studio before shipping. See the [Studio checklist](docs/studio.md). |
| Blender | Mesh and animation interchange. Advanced shaders, sculpting tools and rig constraints are outside the current editor. |
| Benchmarks | Measures specific scripted edits and builds. The [island comparison](benchmarks/island/) uses different starting inputs. It does not measure total AI generation time. |

Release maintainers should run the [verification steps](docs/BUILDING.md#verify), inspect the archive and checksum, review the repository history and release attachments for private data and clear any third-party promotional assets. Keep the [proprietary license](LICENSE) with the code, original examples and binaries. The [dependency notices](THIRD_PARTY.txt) cover third-party components.
