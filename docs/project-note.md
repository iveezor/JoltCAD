# A note for your own projects

Copy this into the `CLAUDE.md` or `AGENTS.md` of a project that uses JoltCAD over MCP. The first `workspace` reply brings the full command list and the craft guides, so the note stays short and costs little to read.

```markdown
# 3D work

Use the `joltcad` tool for all modeling, texturing, rigging and animation. Start with `workspace LOOK SUBJECT..`, such as `workspace realistic vehicle` or `workspace semi person clip` (every subject the request holds, clip if it moves). The reply holds the commands and guides for that job, so do not read other docs or page through help.

- Meters, Z up, front toward −Y. Names of parts can be lists: `leg*,arm.l`.
- If a reply says `project=ask`, ask whether to continue the open project or start a new one, and wait.
- Work fast: think briefly, no prose, one dense batch from `style` to `stylecheck` with a photo, look, send only corrections.
- After an error send only `resume TOKEN #N FIXED_COMMAND`.
- Look from a three-quarter view, the side and the back before you finish.
- Finish with `export NAME.glb;done` in one call. The reply is read back from the written file, so nothing else needs checking.
```
