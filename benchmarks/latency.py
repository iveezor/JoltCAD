"""Time real requests on a persistent local MCP pipe. Run from the repository root."""
import argparse
import json
from pathlib import Path
import statistics
import subprocess
import tempfile
import time


def measure(name, task, n=11):
    task()
    samples = []
    for _ in range(n):
        start = time.perf_counter_ns()
        task()
        samples.append((time.perf_counter_ns() - start) / 1e6)
    print(f"{name:30} median {statistics.median(samples):9.4f} ms  n={n}", flush=True)


def bench(binary, folder, quick):
    with subprocess.Popen([binary, "mcp", folder/"latency.forge"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as server:
        def rpc(method, params):
            msg = dict(jsonrpc="2.0", id=1, method=method, params=params)
            server.stdin.write(json.dumps(msg).encode() + b"\n")
            server.stdin.flush()
            return json.loads(server.stdout.readline())["result"]

        def call(code, **options):
            reply = rpc("tools/call", dict(name="joltcad", arguments=dict(code=code, **options)))
            assert not reply.get("isError"), reply
            return reply["content"][0]["text"].split()[0][4:]

        print(rpc("initialize", {})["serverInfo"])
        print("tool schema bytes", len(json.dumps(rpc("tools/list", {}), separators=(",", ":")).encode()))
        planks = Path("examples/planks.forge").read_text().strip()
        revision = call("start " + planks)

        def rebuild():
            nonlocal revision
            revision = call(planks + ";require", replace=True, rev=revision)
        measure("20 planks rebuild + require", rebuild, 31)
        measure("one edit + commit", lambda: call("at plank 0 0 0"), 31)
        measure("two calls", lambda: (call("move plank 1 0 0"), call("move plank -1 0 0")), 31)
        measure("two batched edits", lambda: call("move plank 1 0 0;move plank -1 0 0"), 31)
        call(Path("examples/radio.forge").read_text(), replace=True, rev=call("stats"))
        angles = iter(range(10, 30))
        measure("radio unique preview", lambda: call("stats", preview=[next(angles), 25]), 9)
        measure("radio same preview", lambda: call("stats", preview=[32, 22]), 9)
        if quick:
            measure("radio quick + edit", lambda: call("move needle 0 0 .001", preview="quick"), 9)
        call("sphere dense 1 512 256", replace=True, rev=call("stats"))
        measure("dense check after move", lambda: call("move dense 1 0 0;check"))
        measure("dense repeat check", lambda: call("check"))
        call("done")
        server.stdin.close()
        assert server.wait(timeout=5) == 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--quick", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        bench(args.binary.resolve(), Path(tmp), args.quick)
