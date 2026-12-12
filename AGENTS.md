# JoltCAD handoff

Start with the first section of [API.md](API.md). It covers the shipped engine. [PLAN.md](PLAN.md) is a roadmap and benchmark report. Use the API as the authority on shipped commands.

- For modeling, use the local `joltcad` MCP tool or `./joltcad run design.forge '…'`. Inspect `stats;list` first. The installed viewer follows `studio.forge`. Use a new file for unrelated work. Never replace a user's existing scene to try a demo.
- Batch edits with semicolons. Z up, front −Y, meters, full dimensions, XYZ degrees. `help` returns the grammar. Use `help shapeName` for one signature. Use stable names and an expected revision. Edit changed parts only.
- Verify dimensions and triangle counts. End with `require` when a faulty batch must roll back. Inspect a three-quarter and profile view before handoff. Preserve the source file plus referenced PNGs. Export a new GLB for Blender.
- Use `help game`, `help optimize`, `help atlas` and `help motion` for compact workflows. Save a master before decimating. Finish geometry, unwrap, paint, bind, animate, then export. Request image previews at review points only.
- For general Roblox meshes, `studio_check` plans the 20,000-triangle limit **per mesh**. `require 20000` would instead cap the entire scene. Send `studio Folder` alone, or `studio Folder 20000 @pack` to select an animation set. Import with Meters and Merge Meshes off. Never publish as part of local verification.
- For Studio lighting, signs, flipbooks, holograms and particle emitters, read `help effects`. Place original PNGs beside the document. Send filenames and preview times through MCP. Use `studio NewFolder` for native effects and `export` for geometry and rigs alone. Read docs/agent-import.md before connecting to an editor. Validate detached first and never edit an unrelated place.
- When extending code, update signatures, tests and the relevant docs chapter together. Regenerate `API.md` with `python3 scripts/assemble_api.py`. Run the release tests and real SDK smoke test from README.md. The desktop window should remain a viewport with no panels or authoring chrome.
