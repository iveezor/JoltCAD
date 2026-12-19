"""Compare the real MCP round trip on disposable, identical Switch journals."""
import argparse
import asyncio
import base64
from contextlib import asynccontextmanager
import hashlib
import math
from pathlib import Path
import re
import statistics
import sys
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "comparison"))
from common import check, save  # noqa: E402
from fixtures import fixture, jolt  # noqa: E402


def packet(text):
    return ";".join(text.splitlines())


def summary(rows):
    def stats(values):
        return {"median": statistics.median(values),
                "p95": sorted(values)[math.ceil(.95 * len(values)) - 1]}
    return {stage: stats([sample[stage] for sample in rows]) for stage in rows[0]}


@asynccontextmanager
async def disposable(engine):
    with TemporaryDirectory() as tmp:
        scene = Path(tmp) / "switch.forge"
        params = StdioServerParameters(
            command=str(engine), args=["mcp", str(scene)],
            env=dict(HOME=tmp, USERPROFILE=tmp, LOCALAPPDATA=tmp, XDG_CACHE_HOME=tmp,
                     JOLTCAD_NO_UPDATE="1", JOLTCAD_NO_DESKTOP="1", JOLTCAD_GPU="off",
                     JOLTCAD_TIMINGS="off", RAYON_NUM_THREADS="3"))
        async with stdio_client(params) as (r, w), ClientSession(r, w) as session:
            server = await session.initialize()
            check(server.serverInfo.name == "joltcad", "wrong MCP server")

            async def request(code, **kwargs):
                start = perf_counter_ns()
                reply = await session.call_tool("joltcad", dict(code=code, **kwargs))
                ms = (perf_counter_ns() - start) / 1e6
                check(not reply.isError, str(reply.content[0])[:300])
                body = reply.content[0].text
                check(body.startswith("rev="), "missing revision")
                image = None
                if "preview" in kwargs:
                    check(len(reply.content) == 2 and reply.content[1].mimeType == "image/png",
                          "expected quick preview")
                    image = base64.b64decode(reply.content[1].data, validate=True)
                    check(image.startswith(b"\x89PNG\r\n\x1a\n"), "invalid preview")
                return ms, body.split()[0][4:], body, image

            yield scene, request, server, session


async def measure(engine, trials):
    source, change = map(packet, jolt(fixture("switch", 400)))
    samples = []
    async with disposable(engine) as (scene, request, _, _):
        _, initial, _, original = await request("start " + source, preview="quick")
        journal = scene.read_bytes()
        expected = None
        for i in range(trials + 2):
            row, previous = {}, None
            for phase in ("trial", "repeat_trial"):
                row[phase], rev, text, frame = await request(
                    "trial " + change, rev=initial, preview="quick")
                token = re.search(r" accept ([0-9a-f]+)\b", text)
                check(rev == initial and scene.read_bytes() == journal, "trial changed source")
                check(token and token[1] != previous, "missing or stale acceptance token")
                previous = token[1]
                if expected is None:
                    expected = frame
                check(frame == expected and frame != original, "inconsistent trial preview")
            row["accept"], edited, _, frame = await request(
                "accept " + previous, rev=initial, preview="quick")
            check(frame == expected and edited != initial and scene.read_bytes() != journal,
                  "accept did not reproduce the trial")
            row["review"], rev, _, frame = await request("stats", rev=edited, preview="quick")
            check(rev == edited and frame == expected, "saved preview differs")
            row["undo"], rev, _, _ = await request("undo", rev=edited)
            check(rev == initial and scene.read_bytes() == journal, "undo changed source")
            if i >= 2:
                samples.append(row)
    return samples, {k: hashlib.sha256(v).hexdigest() for k, v in
                     (("original", original), ("edit", expected), ("journal", journal))}


async def run(args):
    if args.out.exists():
        raise FileExistsError(args.out)
    engines = {"baseline": args.before.resolve(strict=True), "candidate": args.after.resolve(strict=True)}
    samples = {tag: [] for tag in engines}
    digests = {}
    for block in range(4):
        for tag in (reversed(engines) if block % 2 else engines):
            rows, hashes = await measure(engines[tag], args.trials)
            samples[tag].extend(rows)
            check(hashes == digests.setdefault(tag, hashes), "output changed between runs")
    check(digests["baseline"]["journal"] == digests["candidate"]["journal"], "different inputs")
    stats = {tag: summary(rows) for tag, rows in samples.items()}
    save(args.out, {"milliseconds": stats, "sha256": digests, "samples": samples})
    print(stats)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("before", "after", "out"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--trials", type=int, choices=range(1, 101), default=25, metavar="1..100")
    asyncio.run(run(parser.parse_args()))
