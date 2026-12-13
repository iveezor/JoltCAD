"""Time a guarded material update in a disposable Sunward Reach scene.

python3 measure_world.py path/to/joltcad path/to/SunwardReach.forge
uv run --with tiktoken measure_world.py path/to/joltcad path/to/SunwardReach.forge

The input scene must be self-contained like the assembled Sunward Reach demo.
Only a temporary copy is mutated. Measured operations commit to disk.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import platform
import statistics
import struct
import subprocess
import tempfile
from time import perf_counter_ns

EDIT = "mat p.ivory 164658"
WARMUPS = 3
TRIALS = 20


def factors(path):
    """Resolve rendered base-color and surface factors for each named mesh node."""
    with path.open("rb") as glb:
        magic, version, size, length, chunk = struct.unpack("<4sIII4s", glb.read(20))
        if (magic, version, size, chunk) != (b"glTF", 2, path.stat().st_size, b"JSON"):
            raise ValueError(f"Invalid GLB header in {path}")
        doc = json.loads(glb.read(length))
    facets = {}
    for node in doc["nodes"]:
        if "mesh" not in node:
            continue
        name = node["name"]
        if name in facets:
            raise ValueError(f"Duplicate GLB node {name}")
        mesh = doc["meshes"][node["mesh"]]
        primitive, = mesh["primitives"]
        pbr = doc["materials"][primitive["material"]]["pbrMetallicRoughness"]
        count = doc["accessors"][primitive["indices"]]["count"] // 3
        facets[name] = (pbr["baseColorFactor"], pbr["metallicFactor"], pbr["roughnessFactor"], count)
    return facets


def run(binary, world, edit):
    with tempfile.TemporaryDirectory(prefix="joltcad-") as folder:
        scene = Path(folder) / "bench.forge"
        data = world.read_bytes()
        if not data.endswith(b"\n"):
            data += b"\n"  # The session always terminates a journal line.
        scene.write_bytes(data)
        with subprocess.Popen([str(binary), "mcp", str(scene)],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            def rpc(method, params, request=1):
                msg = {"jsonrpc": "2.0", "method": method, "params": params}
                if request is not None:
                    msg["id"] = request
                wire = (json.dumps(msg, separators=(",", ":")) + "\n").encode()
                start = perf_counter_ns()
                proc.stdin.write(wire)
                proc.stdin.flush()
                if request is None:
                    return
                reply = proc.stdout.readline()
                elapsed = (perf_counter_ns() - start) / 1e6
                if not reply:
                    raise RuntimeError("No response from local MCP process")
                doc = json.loads(reply)
                if doc.get("id") != request or "error" in doc or doc["result"].get("isError"):
                    raise RuntimeError(doc)
                return doc["result"], elapsed, wire, reply

            hello = rpc("initialize", {
                "protocolVersion": "2025-11-25", "capabilities": {},
                "clientInfo": {"name": "world-sampler", "version": "1"}
            })[0]
            rpc("notifications/initialized", {}, None)
            tools = rpc("tools/list", {})[0]["tools"]
            tool, = (item["name"] for item in tools)

            def call(code, rev=None, request=1):
                args = {"code": code}
                if rev is not None:
                    args["rev"] = rev
                result, dt, tx, rx = rpc("tools/call", {"name": tool, "arguments": args}, request)
                text = result["content"][0]["text"]
                return text, dt, tx, rx

            stats = call("require")[0]
            initial = stats.split()[0][4:]
            if "project=ask" in stats:
                call("project continue", initial)  # Only the temporary benchmark copy.
            material = edit.split()[1]
            original = call("materials " + material)[0].split(" ", 1)[1]
            call("export before.glb")
            before = factors(scene.parent / "before.glb")
            values = []
            for i in range(WARMUPS + TRIALS):
                response, dt, tx, rx = call(edit, initial, 100 + 2*i)
                if i == 0:
                    updated = call("materials " + material)[0].split(" ", 1)[1]
                    call("export after.glb")
                    after = factors(scene.parent / "after.glb")
                    if before.keys() != after.keys() or any(before[k][3] != after[k][3] for k in before):
                        raise RuntimeError("Geometry changed during the material test")
                    changed = [name for name, v in after.items() if v != before[name]]
                    if not changed:
                        raise RuntimeError("Material edit affected no visible mesh instances")
                if i >= WARMUPS:
                    values.append(dt)
                undo = call("undo", response.split()[0][4:], 101 + 2*i)[0]
                if undo.split()[0][4:] != initial or scene.read_bytes() != data:
                    raise RuntimeError("Temporary scene did not restore byte for byte")
            proc.stdin.close()
            if proc.wait() != 0:
                raise RuntimeError("Local MCP process failed")

    tokens = None
    try:
        import tiktoken
    except ImportError:
        pass
    else:
        enc = tiktoken.get_encoding("o200k_base")
        tokens = {name: len(enc.encode(value)) for name, value in [
            ("source_command", edit), ("wire_request", tx.decode()),
            ("wire_reply", rx.decode()), ("reply_text", response)
        ]}
    return {
        "server": hello["serverInfo"], "platform": platform.system() + " " + platform.machine(),
        "protocol": hello["protocolVersion"], "temporary_scene_bytes": len(data),
        "temporary_scene_sha256": hashlib.sha256(data).hexdigest(),
        "scene_check": stats, "mesh_instances": len(before),
        "scene_triangles": sum(v[3] for v in before.values()),
        "command": edit, "before": original, "after": updated,
        "changed_mesh_instances": len(changed),
        "triangles_on_changed_instances": sum(before[k][3] for k in changed),
        "warmups": WARMUPS, "trials": TRIALS,
        "median_ms": round(statistics.median(values), 6),
        "p95_nearest_rank_ms": sorted(values)[math.ceil(.95 * len(values)) - 1],
        "samples_ms": values,
        "wire_request_bytes": len(tx), "wire_reply_bytes": len(rx),
        "wire_request": json.loads(tx), "wire_reply": json.loads(rx),
        "o200k_base_tokens": tokens,
        "method": [
            "Existing scene, one warm local stdio MCP process, guarded command, no preview.",
            "Time from writing prepared JSON through newline reply, including engine validation and file save.",
            "Undo and verify original temporary bytes after each edit, outside the timer.",
            "Compare pre/post GLB material factors by named instance, including instances outside the camera.",
            "Wire sizes include JSON-RPC and trailing newline. Token counts are separate, not additive.",
            "Excludes startup, client JSON encoding/decoding, export, inference, rendering and scene generation.",
            "These timings describe this machine, filesystem, workload and scene only."
        ]
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("world", type=Path)
    parser.add_argument("--edit", default=EDIT, help="A single material command.")
    args = parser.parse_args()
    if not args.edit.startswith("mat ") or len(args.edit.split()) < 3 or any(c in args.edit for c in ";\r\n"):
        parser.error("--edit must be one material command")
    print(json.dumps(run(args.executable.resolve(strict=True), args.world, args.edit), indent=2))


if __name__ == "__main__":
    main()
