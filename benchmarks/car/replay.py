"""Replay an already-authored car through the real local MCP server."""
import argparse
import base64
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter_ns


@contextmanager
def server(exe, document):
    with subprocess.Popen([exe, "mcp", document], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        serial = 0

        def rpc(method, data, reply=True):
            nonlocal serial
            serial += 1
            msg = dict(jsonrpc="2.0", method=method, params=data)
            if reply:
                msg["id"] = serial
            proc.stdin.write((json.dumps(msg, separators=(",", ":")) + "\n").encode())
            proc.stdin.flush()
            if not reply:
                return
            resp = json.loads(proc.stdout.readline())
            if resp.get("id") != serial or "error" in resp or resp["result"].get("isError"):
                raise ValueError(resp)
            return resp["result"]

        info = rpc("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                  "clientInfo": {"name": "car-replay", "version": "1"}})
        rpc("notifications/initialized", {}, False)
        tool, = rpc("tools/list", {})["tools"]
        assert tool["name"] == "joltcad"
        revision = None

        def request(code, preview=None):
            nonlocal revision
            args = {"code": code}
            if revision:
                args["rev"] = revision
            if preview:
                args["preview"] = preview
            result = rpc("tools/call", {"name": tool["name"], "arguments": args})["content"]
            revision = result[0]["text"].split()[0].split("=")[1]
            return result

        request("stats")
        yield request, info["serverInfo"]
        proc.stdin.close()


def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def run(exe, source, out):
    out.mkdir(exist_ok=False, parents=True)
    lines = source.read_text().splitlines()
    if len(lines) != 761:
        raise ValueError("Use the R42 from JoltCAD 0.4.0")
    def blocks(indices):
        return ["\n".join(lines[a:b]) for a,b in zip([0]+indices, indices+[len(lines)])]

    visuals = blocks([37,68,114,143,170,275,380,485,590,664,736])
    fast = blocks([152,590])
    if max(len(x.encode()) for x in fast+visuals)>65536:
        raise ValueError("Oversized command")
    with TemporaryDirectory() as d:
        root = Path(d)
        def compare(path):
            glb = path.with_suffix(".glb")
            subprocess.run([exe, "export", path, glb], check=True)
            return digest(glb)
        original = root / "original.forge"
        original.write_bytes(source.read_bytes())
        expected = compare(original)
        anim = root / "animation.forge"
        history = []
        with server(exe, anim) as (call, info):
            for i,code in enumerate(visuals):
                text, render = call(code,[46,16])
                history.append(text["text"])
                (out/f"part{i:02}.png").write_bytes(base64.b64decode(render["data"]))
            if compare(anim) != expected:
                raise ValueError("Preview sequence differs from original")
            text, blue = call("mat paint 1E6AFF .24 .23;require",[46,16])
            (out/"blue.png").write_bytes(base64.b64decode(blue["data"]))
        timings = []
        for i in range(24):
            scene = root / f"test{i}.forge"
            with server(exe, scene) as (call, _):
                start = perf_counter_ns()
                for cmd in fast:
                    result = call(cmd)
                ms = (perf_counter_ns()-start)/1e6
            if i>=3:
                timings.append(ms)
            if compare(scene) != expected:
                raise ValueError("Replayed GLB differs")
        meta = dict(server=info, scene_sha256=digest(source), glb_sha256=expected,
                    preview_pass=history, end=result[0]["text"], requests=len(fast),
                    batch_bytes=[len(b.encode()) for b in fast], warmups=3, trials=len(timings),
                    median_ms=statistics.median(timings), times_ms=timings,
                    method="Local Rust MCP replay from an already-authored script on an empty scene, "
                           "including request serialization, three edits and saves, replies and parsing. "
                           "Excludes process initialization, AI, preview and export. "
                           "Animation uses a separate 12-preview replay of the same model.")
        (out/"car.json").write_text(json.dumps(meta, indent=2)+"\n")
        print(info, meta["median_ms"], meta["end"])


if __name__ == "__main__":
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("exe",type=Path)
    ap.add_argument("source",type=Path)
    ap.add_argument("out",type=Path)
    cfg=ap.parse_args()
    run(cfg.exe.resolve(),cfg.source,cfg.out)
