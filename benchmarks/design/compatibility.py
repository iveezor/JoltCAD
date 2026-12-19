"""Check saved examples and the old CLI surface across two local builds."""
import argparse
import json
import math
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from sessions import glb  # noqa: E402


def additional_tangents(old, new, buf):
    """Validate separately added streams on static meshes, then compare the old layout."""
    extra = set()
    for left, right in zip(old["meshes"], new["meshes"], strict=True):
        for a, b in zip(left["primitives"], right["primitives"], strict=True):
            attrs = b["attributes"]
            if "TANGENT" in attrs and "TANGENT" not in a["attributes"]:
                slot = attrs.pop("TANGENT")
                extra.add(slot)
                item = new["accessors"][slot]
                count = new["accessors"][attrs["POSITION"]]["count"]
                if (item["componentType"], item["count"], item["type"]) != (5126, count, "VEC4"):
                    raise ValueError("bad tangent dimensions")
    if not extra:
        return buf, 0
    if "skins" in new or "animations" in new or any(
            "targets" in p for m in new["meshes"] for p in m["primitives"]):
        raise ValueError("expected static streams for the legacy tangent check")
    views = {new["accessors"][i]["bufferView"] for i in extra}
    new["accessors"] = [item for i, item in enumerate(new["accessors"]) if i not in extra]
    for mesh in new["meshes"]:
        for p in mesh["primitives"]:
            for item, keys in ((p, ["indices"]), (p["attributes"], p["attributes"].keys())):
                for key in keys:
                    if item[key] in extra:
                        raise ValueError("unexpected reuse of tangent accessor")
                    item[key] -= sum(i < item[key] for i in extra)
    for item in new["accessors"] + new.get("images", []):
        i = item["bufferView"]
        if i in views:
            raise ValueError("unexpected reuse of tangent storage")
        item["bufferView"] -= sum(v < i for v in views)
    for i in sorted(views, reverse=True):
        view = new["bufferViews"].pop(i)
        start, size = view["byteOffset"], view["byteLength"]
        for x, y, z, sign in struct.iter_unpack("<4f", buf[start:start+size]):
            if abs(sign) != 1 or not math.isclose(x*x+y*y+z*z, 1, abs_tol=1e-4):
                raise ValueError("bad glTF tangent")
        buf = buf[:start] + buf[start+size:]
        new["buffers"][0]["byteLength"] -= size
        for other in new["bufferViews"]:
            if other.get("byteOffset", 0) > start:
                other["byteOffset"] -= size
    return buf, len(extra)


def check_identity(before, after):
    """Compare every primitive's complete finish, including shared legacy slots."""
    old, buf = glb(before)
    new, actual = glb(after)
    actual, tangents = additional_tangents(old, new, actual)
    if buf != actual:
        raise ValueError(f"{after.name} changed geometry or texture bytes")
    labels = set()
    previous, current = old.pop("materials"), new.pop("materials")
    for material in current:
        extras = material.get("extras")
        if extras and "joltMaterialId" in extras:
            label = extras.pop("joltMaterialId")
            if not label or label != material.pop("name") or label in labels:
                raise ValueError(f"{after.name} invalid material identity {label}")
            labels.add(label)
            if not extras:
                material.pop("extras")
    # The old exporter combined same-valued materials. Resolve each primitive's
    # index independently to detect misassignment, including on shared meshes.
    for doc, slots in ((old, previous), (new, current)):
        used = set()
        for mesh in doc["meshes"]:
            for item in mesh["primitives"]:
                if "material" in item:
                    index = item["material"]
                    if not 0 <= index < len(slots):
                        raise ValueError(f"{after.name} invalid material index")
                    used.add(index)
                    item["material"] = slots[index]
        if used != set(range(len(slots))):
            raise ValueError(f"{after.name} contains unverified slots")
    if old != new or len(current) < len(previous):
        raise ValueError(f"{after.name} changed content beyond named material splits")
    return dict(retained_bin_bytes=len(buf), added_tangents=tangents, previous_slots=len(previous),
                current_slots=len(current), new_material_labels=len(labels))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("before", "after", "out"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    work = args.out.resolve()
    work.mkdir(parents=True)
    env = dict(os.environ, JOLTCAD_GPU="off", JOLTCAD_NO_UPDATE="1", JOLTCAD_NO_DESKTOP="1",
               JOLTCAD_TIMINGS="off", RAYON_NUM_THREADS="3")
    builds = [args.before.resolve(strict=True), args.after.resolve(strict=True)]

    def run(binary, *cmd):
        return subprocess.check_output([binary, *cmd], cwd=work, env=env, timeout=180)

    cli = [set(re.findall(r"^joltcad (\S+)", run(exe, "help").decode(), re.M)) for exe in builds]
    if cli[0]-cli[1]:
        raise ValueError(f"missing CLI forms {sorted(cli[0]-cli[1])}")
    report = dict(original_cli=sorted(cli[0]), examples={})
    # Keep lock files and all trial outputs outside the repository's examples.
    root = Path(__file__).resolve().parents[2]
    copies = work/"examples"
    shutil.copytree(root/"examples", copies, ignore=shutil.ignore_patterns("*.lock", "__pycache__"))
    for doc in sorted(copies.rglob("*.forge")):
        name = doc.relative_to(copies)
        source = doc.read_bytes()
        result = {}
        files, info = [], []
        for tag, binary in zip(("before", "after"), builds, strict=True):
            dest = work/tag/name
            dest.parent.mkdir(parents=True, exist_ok=True)
            info.append(run(binary, "run", doc, "require;bounds;stats"))
            run(binary, "export", doc, dest.with_suffix(".glb"))
            for angle in (0, 32, 90):
                run(binary, "render", doc, dest.with_suffix(f".{angle}.png"), "320", "256",
                    str(angle), "25" if angle == 32 else "0")
            files.append(dest)
        if info[0] != info[1] or source != doc.read_bytes():
            raise ValueError(f"{name} changed the report or source")
        result.update(check_identity(*(d.with_suffix(".glb") for d in files)))
        result["identical_png"] = {angle: files[0].with_suffix(f".{angle}.png").read_bytes() ==
                                   files[1].with_suffix(f".{angle}.png").read_bytes()
                                   for angle in (0, 32, 90)}
        print(name, result, flush=True)
        report["examples"][name.as_posix()] = result
    (work/"compatibility.json").write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
    if not report["examples"] or not all(all(row["identical_png"].values()) for row in report["examples"].values()):
        raise SystemExit("inspect differing views or missing examples")


if __name__ == "__main__":
    main()
