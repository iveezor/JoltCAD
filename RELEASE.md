# JoltCAD 0.4.1 · Linux preview

JoltCAD is a local mesh editor for AI-assisted game assets. Start with the [build guide](docs/BUILDING.md), then try the [client walkthrough](docs/ai-clients.md). Use `./joltcad --version` to check which binary is running.

## Changes since 0.4.0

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
| Linux | x86-64 GNU/Linux. Use the Ubuntu 24.04 CI build or compile locally. Check the minimum glibc symbol version printed for each build. X11 or XWayland is needed for the viewport. |
| macOS and Windows | Planned targets. No verified native installers, launchers or runtime tests in this release. |
| Roblox | Local GLB and manifest generation. Test import, scale, seams, textures, animation and performance in Studio before shipping. See the [Studio checklist](docs/studio.md). |
| Blender | Mesh and animation interchange. Advanced shaders, sculpting tools and rig constraints are outside the current editor. |
| Benchmarks | Measures specific scripted edits and builds. The [island comparison](benchmarks/island/) uses different starting inputs. It does not measure total AI generation time. |

Release maintainers should run the [verification steps](docs/BUILDING.md#verify), inspect the archive and checksum, review the repository history and release attachments for private data and clear any third-party promotional assets. Keep the [all-rights-reserved notice](LICENSE) with the code, original examples and binaries. The [dependency notices](THIRD_PARTY.txt) cover third-party components.
