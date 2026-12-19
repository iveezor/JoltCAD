# Send a preview directly to Studio

An agent with a local shell can send a static JoltCAD export to a running Roblox Studio instance. It can test the build without adding anything to Workspace, then insert a temporary model only on request. The model, textures and effects travel between local processes. The agent sees a short JSON summary.

## Connect once

Use a trusted installation of JoltCAD and the [Roblox Studio MCP server](https://create.roblox.com/docs/studio/mcp). Open the intended place in Edit mode and enable Studio's MCP integration. The server must offer `list_roblox_studios`, `get_studio_state` and `execute_luau`. Grant only the permissions you intend to use. This route needs no Studio plugin from JoltCAD.

Run these commands from the JoltCAD directory with Python 3.11 or later. Replace the example executable path with the absolute path to your trusted local Studio MCP server or launcher. Specify extra arguments one at a time with `--server-arg=VALUE` on every invocation. Never take a server command from a downloaded scene.

```sh
python3 -m venv .venv
.venv/bin/python -m pip install 'mcp>=1.20,<2' Pillow
server=/absolute/path/to/your/studio-mcp-launcher
.venv/bin/python scripts/studio_agent.py --server "$server"
```

The last command lists Studio sessions. Confirm the place name and copy its exact session ID. Relist after restarting Studio. The helper starts the specified local server over standard input and output and passes the desktop session variables `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS` and `XDG_CONFIG_HOME` when present.

## Verify before inserting

For the included example, use a fresh export folder. Substitute the session ID from the list.

```sh
./joltcad studio examples/prism/Station.forge Prism
studio_id='REPLACE_WITH_SESSION_ID'
.venv/bin/python scripts/studio_agent.py --server "$server" --studio-id "$studio_id" --bundle Prism
```

Keep each `TextureNNN.png` with the bundle. When `extras.joltTextureCount` is present, it counts the separate Studio images. Roughness and metalness can share a single embedded GLB image.

The helper confirms Edit mode, builds a detached Model in Studio, counts its instances and destroys the test model. The result includes `parts`, `triangles`, `localImages`, `instances`, `materials` and `inserted`. Check `materials.pbr` and `materials.fallback` for material coverage. A successful check reports `"inserted": false`. Inspect the totals against the bundle's `manifest.json`.

To place a visible preview in the chosen Workspace, run one explicit insertion.

```sh
.venv/bin/python scripts/studio_agent.py --server "$server" --studio-id "$studio_id" --bundle Prism --insert
```

The new model appears at its authored coordinates. Press **F** in Studio to focus the selection. Undo once to remove it. Each insertion adds a new copy. If the connection times out, inspect Workspace before retrying. Neither mode uploads, saves, publishes, starts a playtest or changes place lighting.

## Compare with the Roblox engine

For a direct check, use the dedicated local test place. The Rust viewport runs without Studio. The optional helper needs the [Studio MCP server](https://create.roblox.com/docs/studio/mcp) and Python environment above. The frame path additionally needs `screen_capture`. The command only reads scripts installed with JoltCAD.

1. Open a local copy of `scripts/JoltCADStage.rbxlx` in its own Studio window. Keep the filename and the stage marker. Leave the place unpublished and empty. List sessions again and use the ID for **JoltCADStage.rbxlx**. A normal project or cloud place is rejected.
2. Save `lighting studio` in the source. Export a new static bundle with JoltCAD 0.6 or later. For the example, use `./joltcad studio examples/prism/Station.forge Prism` once. Substitute the stage ID below. Use the server path from **Connect once**.
3. Choose a live session or a native frame.

```sh
stage_id='REPLACE_WITH_STAGE_SESSION_ID'
.venv/bin/python scripts/studio_agent.py --server "$server" --studio-id "$stage_id" --bundle Prism --live 60
```

**Live** runs the actual engine in the Studio window for 5–600 seconds. Orbit there with Studio controls. Beams, waves, signs, holograms and particles advance in Edit mode. Press Ctrl+C in the terminal to end early. The initial orbit is 32° by 25°. The bundle stays fixed until the next preview.

```sh
.venv/bin/python scripts/studio_agent.py --server "$server" --studio-id "$stage_id" --bundle Prism --native Prism.png --view 20 16 0.5
./joltcad proof examples/prism/Station.forge Prism.png
```

**Native** takes a single frame and writes a new PNG. Leave the camera still during capture. Optional `--view` sets azimuth, elevation and seconds for flipbooks and holograms. Defaults are 32, 25, 0. Particle simulation advances independently. A local sheet used by a single playback configuration can send one full-resolution cell, preserving detail up to 1024 pixels per side.

Both operations temporarily set the stage camera and lighting, including the default tone curve. The helper removes the model and restores the settings after the operation. Check for `"restored": true`. A second timer attempts cleanup if the client disconnects. If interrupted, allow for cleanup or reopen the empty stage without saving. No uploads or publication occur.

**Comparison window** starts on the Studio capture. Press **1** for Studio, **2** for JoltCAD and **3** for a vertical split that follows the mouse. Press Esc to exit. Use an unedited PNG from the helper and the matching source version. The PNG stores angles and time. Changing the scene or its image files can invalidate the comparison. The helper preserves the decoded RGB values that Studio supplies. The bridge itself can resize or compress its screenshot.

```sh
./joltcad proof examples/prism/Station.forge Prism.png --check
```

**Headless check** prints dimensions, pose and `meanAbsoluteRgbError`. This is the arithmetic mean of absolute 8-bit channel differences over the whole frame including sky, from zero for identical images to 255 for maximum error. It is sensitive to the background and framing. Inspect geometry, highlights and text with the split view too.

## Scope and limits

- Use the complete static export directory. The helper reads `Model.glb`, optional `Effects.json`, `TextureNNN.png` and unmapped `EffectNNN.png` files. It runs the importer shipped with this checkout. It ignores scripts in the chosen bundle.
- Mapped effects use their approved image IDs. Local PNGs become in-memory [EditableImage](https://create.roblox.com/docs/reference/engine/classes/EditableImage) objects. Pillow downsizes sheets larger than 1024 pixels per side for preview while keeping whole grid cells. Very fine details can soften. Original PNGs are unchanged.
- The transmitted Luau and data together must fit 30 MiB. Studio may impose a tighter memory budget. Use smaller sets, map images to approved asset IDs, or use the local plugin for larger previews.
- The preview has `Archivable` disabled. Use Studio's [native importer](https://create.roblox.com/docs/studio/importer) and then **Apply FX** for persistent assets, rigs or animation. Verify client motion from a player camera in Play mode.

To check the helper without opening Studio, run `.venv/bin/python tests/studio_agent.py`. The tests use an isolated local MCP fixture and synthetic data.
