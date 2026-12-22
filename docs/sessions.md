# Discover commands, recover edits and measure latency

Use the [project handshake](contract.md) before editing. A resident MCP connection keeps the current document and its recent checkpoints in memory. Use a fresh document for a separate design. The tool remains usable with only a `code` argument.

## Ask the running build

The first `workspace` reply in a connection includes `manual`, every signature in every group in one block (~25 KB). Read it once; do not page through `capabilities GROUP` afterward just to discover command names, since that repeats the same text one page at a time and costs a round trip per page.

```text
capabilities fillet
capabilities topology 0
help fillet bevel cavity
```

Use `capabilities` queries for one group's limits or a specific command's exact signature. `help` accepts several topics in one call (`help fillet bevel cavity`); an unrecognized topic returns inline instead of failing the rest of the batch. The CLI also accepts `joltcad capabilities` with the same arguments. The versioned JSON index shares signatures with `help`. Its first page includes enabled groups, limits, target behavior, compiled features, fallback effects and the installation status of optional worker scripts. A script being present says nothing about its Python packages. Check it with the CLI before relying on it.

Use a group name to page through up to 16 signatures per request. Follow the returned `next` offset. A command lookup returns its own signatures or `available=false`. Group smoke steps run in order on a blank project. `help design` covers the extra modeling commands. Use the narrower form when supplying context to a model.

## Recover from a failed batch without resending it

A batch is atomic: if command 9 of 12 is wrong, nothing from that call is saved, including commands 1 through 8. Resending all 12 to fix one line wastes most of the reply. Instead:

```text
fillet case .002 bogus=1
command 4 (fillet case .002 bogus=1): unknown option 'bogus'
resume=181d681aee3c598d (3 of the earlier commands already worked). Resend only the fixed command and everything after it: resume 181d681aee3c598d FIXED_COMMANDS...
```

Send `resume TOKEN` followed by the corrected command and every command after it (the ones not yet tried). The server replays the commands that already succeeded and applies the new ones as a single atomic batch. A token is valid only for the exact current revision and is replaced by the next failure; an edit from elsewhere or an unrelated call invalidates it, and the original full batch still works as a fallback.

## Review a small change

For exact placement, ask for `inspect ID` first. Use the returned transform and bounds. Reserve image input for checks such as alignment in a particular view, silhouettes or a reflected highlight. A saved trial preview can be reused on acceptance when the revision, commands, camera and timing agree.

1. Send the changed commands in a single `trial` with the expected `rev`. Request a quick preview if the change needs a visual check.
2. Read `changes @TOKEN` with the token issued by the trial. The response includes the base revision, total, changed IDs, reused mesh count and next offset. `changes @TOKEN 32 16` starts at item 32 and requests 16 IDs.
3. Send `accept TOKEN` once with the original revision and an operation ID. A new trial supersedes the old one. A changed file or mismatched artwork invalidates acceptance.
4. Use `changes` without a token to compare with the retained previous revision. The default page contains 32 IDs and the maximum is 128. This query describes added, removed, transformed, re-meshed or resurfaced parts. Check animation, cameras and effect changes with their own queries. Rebuilt but equivalent parts can appear as changes.

On a tool error, inspect `structuredContent.diagnostic`. It supplies a category, repair hint and the available command index, feature, item, corner, edge, unit and tolerance. Fields without evidence are null. An excessive convex bevel reports `limit_m`. Retry a smaller radius on the named part with a fresh ID. A revision conflict requires inspecting the current workspace before retrying.

## Interruptions and receipts

The following is a sample MCP tool argument object. Substitute the current revision and an existing part ID.

```json
{
  "code": "move housing .002 0 0",
  "rev": "REPLACE_WITH_CURRENT_REVISION",
  "op_id": "adjust-17",
  "deadline_ms": 3000,
  "metrics": true,
  "client_ms": {"generation": 194, "transport": 8}
}
```

- Choose a unique `op_id` of 1–64 ASCII letters, digits, periods, underscores or hyphens. Avoid a leading period. Retry the exact request with the same ID. Timing fields and deadlines may change. A different command or revision with the same ID conflicts. A replay reports the recorded outcome and revision. It does not regenerate a previous image.
- Query `receipt adjust-17` on its own after a disconnect. The connection holds up to 128 recent outcomes for the selected document. Journaled edits also carry hashed operation markers. A saved marker can be recovered after restart while its batch still exists. Undo, clear, replacement or manual history edits can remove markers. Queries, errors, cancellations, undo, redo and separate file deliveries rely on connection-local outcomes. After an unknown result inspect the revision and any output folder before issuing another operation.
- `deadline_ms` accepts 1–3,600,000 and starts when the complete request frame arrives, including queue time. Use the MCP `notifications/cancelled` notification with the JSON-RPC request ID. The optional MCP `_meta.progressToken` receives phase notifications. Jobs check for cancellation cooperatively. An in-flight kernel or system call may finish first. A cancellation arriving after atomic publication cannot roll back that publication.
- The reader accepts frames up to 1 MiB and queues up to 16 requests. Evaluation and commits stay serial. Scene commands are still limited to 64 KiB. Use `build` for larger generated files. Send task completion controls alone.

## Read timings without collecting content

`metrics=true` adds `structuredContent.timings` to the response. `elapsed_us` measures server time from receipt through response preparation. `phases_us` groups time by the phases visited, including opening, revision checks, parsing, evaluation, validation, preview, export, publication, history and encoding. `cache` describes the session and `preview_hit` records actual image reuse. Rejected, cancelled, expired and replayed calls are recorded too.

A client can supply measured `client_ms` durations named `generation`, `transport`, `queue`, `return` and `user_to_send` in the range 0–86,400,000 ms. Omit unknown durations. Avoid adding overlapping intervals. The server cannot infer model generation time or when the user first saw a frame. The desktop reports reload-to-frame and, when recent, file-write-to-frame latency in separate viewer events.

Timing rows are local and best effort. They contain no command text, paths, part IDs, operation IDs, image bytes or prompts. JoltCAD rolls its own `JoltCAD/timings.jsonl` at about 2 MiB in the platform cache directory. On Linux this is under the XDG cache or `~/.cache`, on macOS under `~/Library/Caches` and on Windows under local app data. Set `JOLTCAD_TIMINGS=off` to disable persistence. A custom `.jsonl` destination accepts only an empty file or a recognized timing stream and stops appending at the limit.

## Bound interactive memory

The saved command journal remains authoritative. Recent checkpoints share geometry, materials and cameras. Immutable mesh identities cache topology results and local socket extents. A material edit can reuse solved skin weights. Geometry, attachment transforms and binding changes invalidate the relevant inputs. During a batch, repeated primitive dimensions reuse construction work. Each separate object keeps independent geometry. Use `link` for an intentional instance.

A cached undo or draft acceptance checks the content of sibling PNGs read by the scene. Unchanged images avoid a full replay. Changed or uncertain dependencies trigger a fresh evaluation. The `replay_artwork` phase identifies this work on acceptance. If the reviewed artwork changed, review a new trial. Missing or evicted checkpoints fall back to replay. Redo retains removed suffixes within the current session.

The history keeps at most 16 entries in each direction with an estimated 48 MiB shared budget for retained scenes. Set `JOLTCAD_HISTORY_MIB=0` to force replay, or lower the budget to 1–48. It is an estimate for checkpoints, not a process memory limit. The session may retain a committed PNG and an exact trial PNG up to 1 MiB each. Changing the trial body, camera, time or revision prevents inappropriate reuse. Image-reading trials and external review references bypass trial reuse.
