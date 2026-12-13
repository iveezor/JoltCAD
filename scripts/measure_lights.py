"""Local, like-for-like 24-bulb edit test. Run from the root after a release build.

uv run --no-project --with tiktoken python scripts/measure_lights.py
"""
import argparse
import hashlib
import json
import platform
from pathlib import Path
import statistics
import subprocess
import tempfile
from time import perf_counter_ns

import tiktoken

SHARED = "array bulb 25 .25 0 0"
CASES = {
    "separate": [f"copy bulb bulb.{n};move bulb.{n} {n / 4:g} 0 0" for n in range(1, 25)],
    "together": [SHARED],
}
REPEATS = 41
WARMUPS = 4
ENCODER = tiktoken.get_encoding("o200k_base")


def trial(binary, scene, edits):
    with subprocess.Popen([binary, "mcp", scene], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
        def message(method, params, index=None):
            m = dict(jsonrpc="2.0", method=method, params=params)
            if index is not None:
                m["id"] = index
            return (json.dumps(m, separators=(",", ":")) + "\n").encode()

        def check(line):
            msg = json.loads(line)
            if "error" in msg or msg["result"].get("isError"):
                raise ValueError(msg)
            return msg["result"]

        p.stdin.write(message("initialize", {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "marquee", "version": "1"}
        }, 1))
        p.stdin.flush()
        info = check(p.stdout.readline())["serverInfo"]
        p.stdin.write(message("notifications/initialized", {}))
        def call(i, code):
            return message("tools/call", {"name": "joltcad", "arguments": {"code": code}}, i)

        p.stdin.write(call(2, "stats"))
        p.stdin.flush()
        # Confirm only the disposable fixture created by this benchmark.
        stats = check(p.stdout.readline())["content"][0]["text"]
        if "project=ask" in stats:
            args = {"code": "project continue", "rev": stats.split()[0][4:]}
            p.stdin.write(message("tools/call", {"name": "joltcad", "arguments": args}, 0))
            p.stdin.flush()
            check(p.stdout.readline())
        requests = [call(i, code) for i, code in enumerate(edits, 3)]
        replies = []
        t = perf_counter_ns()
        for req in requests:
            p.stdin.write(req)
            p.stdin.flush()
            replies.append(p.stdout.readline())
        elapsed = (perf_counter_ns() - t) / 1e6
        for response in replies:
            check(response)
        p.stdin.close()
    if p.returncode:
        raise RuntimeError("MCP child failed")
    return info, elapsed, requests, replies


def sizes(messages):
    return sum(len(ENCODER.encode(line.decode())) for line in messages)


def run(binary, source):
    base, sep, tail = source.read_text().rpartition(SHARED)
    if not sep or tail.strip():
        raise ValueError("Expected the last marquee command")
    samples = {key: [] for key in CASES}
    data = {"platform": platform.system() + " " + platform.machine(),
            "source_sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
            "encoding": ENCODER.name, "trials_per_case": REPEATS,
            "warmups_per_case": WARMUPS,
            "timing": "First write to last reply over local stdio, including persistence. "
                      "Each trial uses a fresh process with the same preloaded arcade. "
                      "Excludes AI inference, initialization, loading, rendering and export.",
            "accounting": "Sum of tokens of raw JSON-RPC edit lines including LF, "
                          "excluding setup and stats. No billing or model response estimate."}
    with tempfile.TemporaryDirectory() as tmp:
        scene = Path(tmp) / "scene.forge"
        def glb_hash(p):
            out = Path(tmp) / "compare.glb"
            subprocess.run([binary, "export", p, out], check=True, stdout=subprocess.DEVNULL)
            h = hashlib.sha256(out.read_bytes()).hexdigest()
            out.unlink()
            return h
        data["glb_sha256"] = glb_hash(source)
        for step in range(-WARMUPS, REPEATS):
            for key in list(CASES)[::1 if step % 2 else -1]:
                scene.write_text(base)
                commands = CASES[key]
                info, ms, requests, replies = trial(binary, scene, commands)
                data["server"] = info
                if step < 0:
                    continue
                if step == 0:
                    data[key] = {
                        "commands": commands, "calls": len(commands),
                        "requests": [line.decode() for line in requests],
                        "replies": [line.decode() for line in replies],
                        "request_tokens": sizes(requests), "reply_tokens": sizes(replies),
                        "wire_tokens": sizes(requests) + sizes(replies),
                        "source_tokens": sizes([line.encode() for line in commands]),
                        "glb_sha256": glb_hash(scene)
                    }
                    if data[key]["glb_sha256"] != data["glb_sha256"]:
                        raise RuntimeError("Geometry export differs")
                samples[key].append(ms)
        for key, values in samples.items():
            data[key].update(samples_ms=values, median_ms=statistics.median(values))
        data["median_speed_ratio"] = data["separate"]["median_ms"] / data["together"]["median_ms"]
        data["message_size_ratio"] = data["separate"]["wire_tokens"] / data["together"]["wire_tokens"]
    return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scene", type=Path, nargs="?", default=Path("examples/arcade.forge"))
    args = parser.parse_args()
    print(json.dumps(run(Path("target/release/joltcad"), args.scene), indent=2))
