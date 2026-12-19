"""Compare the included plank recipes from process launch through a saved GLB.

Run from the repository root with Blender and a release build on this machine.
Cold timings include process startup and shutdown. Warm timings use MCP for
JoltCAD and in-process Python for Blender. Neither measures AI or image rendering.
The array and bevel recipes have different tessellation and instancing.
"""
from pathlib import Path
from statistics import median
from subprocess import run, Popen, PIPE
from tempfile import TemporaryDirectory
from time import perf_counter
import json
import os

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target/release" / ("joltcad.exe" if os.name == "nt" else "joltcad")
PLANKS = (ROOT / "examples/planks.forge").read_text().strip()
BLENDER = (ROOT / "scripts/bench_blender.py").read_text().strip()


def joltcad(out):
    requests = [
        {"method": "initialize", "id": 1, "params": {}},
        {"method": "notifications/initialized", "params": {}},
    ]
    for i, code in enumerate(("start " + PLANKS, "export " + out.name, "done"), 2):
        requests.append(dict(method="tools/call", id=i,
                             params=dict(name="joltcad", arguments=dict(code=code))))
    stream = "".join(json.dumps(dict(jsonrpc="2.0", **r)) + "\n" for r in requests)
    replies = run([BINARY, "mcp", out.with_suffix(".forge")], input=stream, text=True,
                  capture_output=True, check=True, timeout=90).stdout.splitlines()
    assert len(replies) == 4 and all(not json.loads(r)["result"].get("isError") for r in replies)


def blender_script(out):
    return ("import bpy\nbpy.ops.object.select_all(action='SELECT')\nbpy.ops.object.delete()\n"
            + BLENDER + f"\nbpy.ops.export_scene.gltf(filepath={str(out)!r}, export_apply=True)")


def blender(out):
    script = blender_script(out)
    run(["blender", "-b", "--factory-startup", "--python-exit-code", "1", "--python-expr", script],
        check=True, capture_output=True, timeout=90)


def check(out):
    data = out.read_bytes()
    assert data[:4] == b"glTF"
    doc = json.loads(data[20:20+int.from_bytes(data[12:16], "little")])
    assert doc["meshes"] and doc["materials"]
    return len(data)


def warm(folder):
    samples = []
    with Popen([BINARY, "mcp", folder/"warm.forge"], stdin=PIPE, stdout=PIPE, text=True) as proc:
        def request(method, params):
            msg = dict(jsonrpc="2.0", id=1, method=method, params=params)
            proc.stdin.write(json.dumps(msg) + "\n")
            proc.stdin.flush()
            reply = json.loads(proc.stdout.readline())["result"]
            assert not reply.get("isError"), reply
            return reply

        def call(code, **options):
            return request("tools/call", dict(name="joltcad", arguments=dict(code=code, **options)))

        request("initialize", {})
        revision = None
        for i in range(8):
            out = folder/f"warmj{i}.glb"
            start = perf_counter()
            if i:
                call(PLANKS, replace=True, rev=revision)
            else:
                call("start " + PLANKS)
            reply = call("export " + out.name)
            samples.append((perf_counter() - start) * 1000)
            revision = reply["content"][0]["text"].split()[0][4:]
            check(out)
        call("done")
        proc.stdin.close()
        assert proc.wait(timeout=10) == 0
    print("warm joltcad median ms", round(median(samples[1:]), 3))
    script = "from time import perf_counter\n"
    for i in range(8):
        script += "start = perf_counter()\n" + blender_script(folder/f"warmb{i}.glb")
        script += '\nprint("plank-ms", (perf_counter() - start) * 1000)\n'
    result = run(["blender", "-b", "--factory-startup", "--python-exit-code", "1",
                  "--python-expr", script], check=True, capture_output=True, text=True, timeout=90)
    samples = [float(line.split()[1]) for line in result.stdout.splitlines()
               if line.startswith("plank-ms ")]
    assert len(samples) == 8
    for i in range(8):
        check(folder/f"warmb{i}.glb")
    print("warm blender median ms", round(median(samples[1:]), 3))


if __name__ == "__main__":
    # Use a home directory path even with a sandboxed Blender distribution.
    with TemporaryDirectory(dir=ROOT/"target") as folder:
        warm(Path(folder))
        tasks = [joltcad, blender]
        durations = {task: [] for task in tasks}
        for i in range(8):
            for task in tasks:
                out = Path(folder)/f"{task.__name__}{i}.glb"
                start = perf_counter()
                task(out)
                elapsed = (perf_counter()-start) * 1000
                size = check(out)
                if i:
                    durations[task].append(elapsed)
                print(task.__name__, f"{elapsed:.3f} ms", size, "bytes")
            tasks.reverse()
        for task in tasks:
            print(task.__name__, "median ms", round(median(durations[task]), 3))
        print("Recipe bytes without transport", len(PLANKS.encode()), len(BLENDER.encode()))
