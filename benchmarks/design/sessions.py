"""Compare two design_session output folders, including the complete exported meshes."""
import argparse
from collections import defaultdict
import csv
import json
import math
from pathlib import Path
import statistics
import struct


def glb(path):
    raw = path.read_bytes()
    if struct.unpack_from("<4sII", raw) != (b"glTF", 2, len(raw)) or raw[16:20] != b"JSON":
        raise ValueError(f"invalid GLB header in {path}")
    end = 20 + struct.unpack_from("<I", raw, 12)[0]
    if struct.unpack_from("<I4s", raw, end) != (len(raw) - end - 8, b"BIN\0"):
        raise ValueError(f"invalid BIN header in {path}")
    return json.loads(raw[20:end]), raw[end+8:]


def check_identity(before, after):
    old, a = glb(before)
    new, b = glb(after)
    if a != b:
        raise ValueError(f"{after.name} binary payload differs")
    additions = 0
    for lhs, rhs in zip(old["materials"], new["materials"], strict=True):
        # The previous build didn't emit stable IDs. Permit exactly those
        # labels as additions. A changed or missing old field still fails.
        if "name" not in lhs and "name" in rhs:
            name = rhs.pop("name")
            if not name or rhs["extras"].pop("joltMaterialId") != name:
                raise ValueError(f"{after.name} material ID mismatch")
            if not rhs["extras"] and "extras" not in lhs:
                del rhs["extras"]
            additions += 1
    if old != new:
        raise ValueError(f"{after.name} changed more than labels")
    return {"bin_bytes_identical": len(a), "new_material_labels": additions}


def samples(folder):
    groups = defaultdict(lambda: defaultdict(list))
    with (folder / "session.csv").open(encoding="utf-8", newline="") as source:
        for row in csv.DictReader(source):
            stage = row["stage"]
            if stage == "fresh_quick":  # earlier timing script
                stage = "after_commit_quick"
            bucket = groups[row["project"]][stage]
            value = float(row["elapsed_ms"])
            if int(row["iteration"]) != len(bucket) or not math.isfinite(value) or value < 0:
                raise ValueError("invalid sample or iteration sequence")
            bucket.append(value)
    return groups


def stats(values):
    if len(values) != 101:
        raise ValueError(f"expected 101 measurements, found {len(values)}")
    return {"median": statistics.median(values),
            "p95": sorted(values)[math.ceil(.95 * len(values)) - 1]}


def compare(before, after):
    old, new = samples(before), samples(after)
    projects = {"car", "sword", "dragon"}
    stages = {"stats", "trial", "trial_quick", "repeat_trial_quick", "commit", "check",
              "repeat_check", "after_commit_quick", "cached_quick", "undo"}
    if old.keys() != projects or new.keys() != projects:
        raise ValueError("incomplete fixture set")
    result = {}
    for name in sorted(projects):
        if old[name].keys() != stages or new[name].keys() != stages:
            raise ValueError(f"incomplete stages for {name}")
        if (before / f"{name}.forge").read_bytes() != (after / f"{name}.forge").read_bytes():
            raise ValueError(f"fixture differs for {name}")
        checked = check_identity(before / f"{name}.glb", after / f"{name}.glb")
        ms = {stage: {"baseline": stats(old[name][stage]), "candidate": stats(new[name][stage])}
              for stage in sorted(stages)}
        result[name] = dict(checked, milliseconds=ms)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("before", "after", "output"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    report = compare(args.before, args.after)
    with args.output.open("x", encoding="utf-8") as dest:
        json.dump(report, dest, indent=2)
        dest.write("\n")
    for task, row in report.items():
        print(task, "p95 milliseconds", {k: r["candidate"]["p95"] for k, r in
                                         row["milliseconds"].items() if k in ("commit", "undo")})
