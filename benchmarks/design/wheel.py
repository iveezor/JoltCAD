"""Rebuild the vehicle motion test from the local comparison's car source.

Only the parent motion and steering are keyframed. Wheel rotation comes
from the engine. The last quarter turn tests an independent drive on a stand.
"""
import argparse
import hashlib
import json
from math import pi
from pathlib import Path
import struct
import subprocess


def generate(exe, fixture, out):
    out.mkdir(parents=True, exist_ok=False)
    original = (fixture / "source.jolt").read_bytes()
    raw = (fixture / "model.glb").read_bytes()
    assert struct.unpack_from("<4sII", raw) == (b"glTF", 2, len(raw))
    doc = json.loads(raw[20:20 + struct.unpack_from("<I", raw, 12)[0]])
    names = {n["name"] for n in doc["nodes"] if "mesh" in n}
    axes = {"FP": ("", .83, -1.534), "FN": (".L", -.83, -1.534),
            "RP": (".rear", .83, 1.43), "RN": (".rear.L", -.83, 1.43)}
    wheels = sorted(n for n in names if all(n + suffix in names
                                             for suffix, _, _ in axes.values()))
    assert len(names) == 1480 and len(wheels) == 116
    assert {"ABS", "ABSpad", "Brake", "RotorGroove0"} <= set(wheels)
    radius = .3875
    commands = ["joint Root - 0 0 0", "joint Chassis Root 0 0 .4", "bind * Chassis"]
    for tag, (suffix, x, y) in axes.items():
        mount, roll = f"Mount{tag}", f"Roll{tag}"
        commands.extend([f"joint {mount} Chassis {x} {y} {radius}",
                         f"joint {roll} {mount} {x} {y} {radius}"])
        for part in wheels:
            joint = mount if part in ("ABS", "ABSpad") else roll
            commands.append(f"bind {part + suffix} {joint}")
    travel = [(3 * i, i / 4) for i in range(9)]
    travel += [(30 + 6 * i, 2 - i / 4) for i in range(5)]
    travel += [(60, 1), (72, 1)]
    commands += ["clip Probe 3 once", "track Probe Root " + " ".join(
        f"{f/24},0,0,0,0,{-turns*2*pi*radius:.9f},0" for f, turns in travel)]
    for tag in ("FP", "FN"):
        commands.append(f"track Probe Mount{tag} 0,0,0,0 2.5,0,0,0 3,0,0,15")
    for tag in axes:
        drive = " drive=2.25,2.5,90" if tag == "FP" else ""
        commands.append(f"wheel Probe Roll{tag} {radius}{drive}")
    commands.append("require 300000")
    batch = out / "wheel.jolt"
    batch.write_bytes(original + b"\n" + ("\n".join(commands) + "\n").encode("ascii"))
    for args in (["build", "wheel.forge", "wheel.jolt"],
                 ["run", "wheel.forge", "export Raw.glb Probe"],
                 ["run", "wheel.forge", "deliver Wheel joint Probe"]):
        subprocess.run([exe.resolve(strict=True), *args], cwd=out, check=True)
    assert (fixture / "source.jolt").read_bytes() == original
    manifest = json.loads((out / "Wheel/manifest.json").read_bytes())
    assert manifest["groups"] == 72 and manifest["triangles"] == 268164
    print("Input SHA-256", hashlib.sha256(original).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/joltcad"))
    parser.add_argument("--fixture", type=Path, default=Path("dist/Showdown/car/joltcad"))
    options = parser.parse_args()
    generate(options.binary, options.fixture, options.out)
