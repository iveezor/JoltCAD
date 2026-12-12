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

The helper confirms Edit mode, builds a detached Model in Studio, counts its instances and destroys the test model. The result includes `parts`, `triangles`, `localImages`, `instances` and `inserted`. A successful check reports `"inserted": false`. Inspect the totals against the bundle's `manifest.json`.

To place a visible preview in the chosen Workspace, run one explicit insertion.

```sh
.venv/bin/python scripts/studio_agent.py --server "$server" --studio-id "$studio_id" --bundle Prism --insert
```

The new model appears at its authored coordinates. Press **F** in Studio to focus the selection. Undo once to remove it. Each insertion adds a new copy. If the connection times out, inspect Workspace before retrying. Neither mode uploads, saves, publishes, starts a playtest or changes place lighting.

## Scope and limits

- Use the complete static export directory. The helper reads `Model.glb`, optional `Effects.json`, `TextureNNN.png` and unmapped `EffectNNN.png` files. It runs the importer shipped with this checkout. It ignores scripts in the chosen bundle.
- Mapped effects use their approved image IDs. Local PNGs become in-memory [EditableImage](https://create.roblox.com/docs/reference/engine/classes/EditableImage) objects. Pillow downsizes sheets larger than 1024 pixels per side for preview while keeping whole grid cells. Very fine details can soften. Original PNGs are unchanged.
- The transmitted Luau and data together must fit 30 MiB. Studio may impose a tighter memory budget. Use smaller sets, map images to approved asset IDs, or use the local plugin for larger previews.
- The preview has `Archivable` disabled. Use Studio's [native importer](https://create.roblox.com/docs/studio/importer) and then **Apply FX** for persistent assets, rigs or animation. Verify client motion from a player camera in Play mode.

To check the helper without opening Studio, run `.venv/bin/python tests/studio_agent.py`. The tests use an isolated local MCP fixture and synthetic data.
