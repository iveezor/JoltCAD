# Discover commands, recover edits and measure latency

Use the [project handshake](contract.md) before editing. A resident MCP connection keeps the current document and its recent checkpoints in memory. Use a fresh document for a separate design. The tool remains usable with only a `code` argument.

## Ask the running build

The first `workspace` reply in a connection includes `manual`, every signature in every group with a craft guide, the common style guides and worked examples in one block (~40 KB). Say what you are about to make and it comes cut to that job, about 40% shorter: `workspace realistic vehicle`, `workspace semi person clip`, `workspace cartoon land animal`. The first word is the look (`realistic semi cartoon lowpoly voxel pixel psx`), the others are the subjects (`person animal land vehicle machine weapon prop building room clip`, or everyday words for them such as `tiger` or `car`). What is left out is named at the end. Words it does not know change nothing. `style NAME` does not repeat a guide that the manual held. Read it once and build from it; do not page through `capabilities GROUP` afterward just to discover command names, since that repeats the same text one page at a time and costs a round trip per page.

```text
capabilities fillet
capabilities topology 0
help fillet bevel cavity
```

Use `capabilities` queries for one group's limits or a specific command's exact signature. `help` accepts several topics in one call (`help fillet bevel cavity`); an unrecognized topic returns inline instead of failing the rest of the batch. The CLI also accepts `joltcad capabilities` with the same arguments. The versioned JSON index shares signatures with `help`. Its first page includes enabled groups, limits, target behavior, compiled features, fallback effects and the installation status of optional worker scripts. A script being present says nothing about its Python packages. Check it with the CLI before relying on it.

Use a group name to page through up to 16 signatures per request. Follow the returned `next` offset. A command lookup returns its own signatures or `available=false`. Group smoke steps run in order on a blank project. `help design` covers the extra modeling commands. Use the narrower form when supplying context to a model.

## Recover from a failed batch without resending it

A batch is atomic. If command 2 of 7 is wrong, nothing is saved. The server keeps the whole batch, reads on past the mistake and lists every other mistake that does not follow from an earlier one, up to eight:

```text
start box a 1 1 1;box b 1 1;fillet a .1 bogus=1;box c 1 1 1;move c 0 0 2;box d 1 1
command 2 (box b 1 1): usage: box id x y z [bevel=0 [segments=3]]
command 3 (fillet a .1 bogus=1): unknown option 'bogus'
command 6 (box d 1 1): usage: box id x y z [bevel=0 [segments=3]]
earlier: #1 box a 1 1 1
resume=181d681aee3c598d (nothing saved yet, the other commands are kept). Send only corrections by number: ...
```

`earlier` lists the commands that made or changed the parts in question, so nobody has to count. Send the corrections and nothing else:

```text
resume 181d681aee3c598d #2 box b 1 1 1;#3 fillet a .1;#6 box d 1 1 1
```

Commands after a number replace that command, so `#2 box b 1 1 1;move b 2 0 0` puts two in its place. `#3` with nothing after it drops the command. The corrected batch runs as one atomic edit. If something is still wrong, the reply has new numbers and a new token. Without a number, the text replaces the failed command and everything after it. A token holds for one revision. The last four failed batches stay correctable, and `#+ COMMAND` adds one to the end. An edit from elsewhere invalidates it, and sending the whole batch again always works. Batches begun with `start` or `trial` keep that meaning.

A corrected batch goes on from the last good state before the first change, so painting that took seconds is not done again. The result is the one a batch without the mistake would have had. A batch that read a picture from a file starts over, since the file may have changed.

### Repairs

Some mistakes have one sensible answer. MCP batches apply it and name it in the reply after `mended:`. The saved file holds the commands that ran. When five or more surfaces or parts went as asked, one line counts them, so the lines that remain are worth reading.

| Mistake | Repair |
| --- | --- |
| Another edit on a part with live cuts or fillets | `cage_apply` or `cage_release` first |
| `bind` to the root joint | A new child joint `ROOT_body` at the origin |
| `delete` of a part that copies follow | `unlink` for the copies, they keep their shape |
| `decimate` below what seams allow | `budget` at the same limit |
| `scatter` where nothing fits | A smaller `gap=` and a steeper `slope=` |
| `fillet` or `bevel` wider than the part allows | 90% of the reported safe radius |
| `bevel` on a part that is not convex | `fillet` with the same radius |
| Baking or painting before `unwrap` | `unwrap` at the requested size |
| `paint` with a recipe name such as `iron` | `dress` with that recipe |
| `stripmap` on uneven sections | `tilemap` at the same scale |
| Cutter faces that touch the part | The cutter grows by 0.15 to 0.55% |
| `loft` rings out of order | Sorted by height |
| `dress` or a cut on a linked copy | `unlink` first |
| `array` or `radial` with one copy | Skipped |
| `delete` of parts that are not there | The rest is deleted |
| `preview` as a command | Skipped, it is a field beside `code` |
| `check ID` | `check` of the whole scene |
| A pond wider than its hollow | The largest radius that fits |
| `reshape` of a linked copy | Its source takes the shape, all copies follow |
| Part names with spaces between them for `coat`, `dress`, `etch`, `facets` or `mat` | One list with commas |
| Several places in one `ring=` | One line for each |
| `tube`, `limb` or `lathe` points joined with `/` | Points with spaces |

A query that finds nothing, such as `bounds` of a missing part, reports that in place and does not undo the edits beside it. `require`, every `...check` and `strict` still do.

## Several steps in one request

Edits, files and the end of the task may share one MCP request:

```json
{"code":"start style cartoon;box crate .6 .6 .6;dress crate planks;stylecheck;icon crate Crate.png;studio Parts;done","preview":"photo"}
```

Steps run in order. The preview shows the scene after the last edit. If a step fails, the ones before it stay done and the reply lists what has not run. `op_id` and `replace` need a single step.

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
