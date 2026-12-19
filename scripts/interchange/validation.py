"""Offline validator and independent import probes. No runtime package installation."""

from __future__ import annotations

from collections import defaultdict
import os
from pathlib import Path
import tempfile

from .common import (
    HERE,
    ROOT,
    MIB,
    blender,
    decode,
    digest,
    directory,
    executable,
    finite,
    integer,
    read,
    relative,
    require,
    run,
    write,
    write_json,
)
from .editable import Plan
from .geometry import zup
from .gltf import Model, glb
from .measure import MeshStats
from . import visual

DEFAULT_MODULES = Path(
    os.environ.get("JOLTCAD_INTERCHANGE_MODULES") or (ROOT / "interchange-node/node_modules")
)
WARNING_POLICY = {
    "MESH_PRIMITIVE_GENERATED_TANGENT_SPACE": "JoltCAD exports normals and UVs. The target computes tangents for the normal map.",
}


def delivery_ranges(source, model, mapping):
    """Audit the native compactor's range map before assigning source names."""
    expected = {source.name(i): i for i, *_ in source.parts}
    require(expected.keys() == mapping.keys(), "delivery ranges do not cover the source names")
    require(len(expected) == len({i for i, *_ in source.parts}), "duplicate source names in range map")
    table = {(i, slot): (prim, points, faces) for i, slot, prim, points, faces in model.parts}
    spans = defaultdict(list)
    for name, row in mapping.items():
        require(integer(row["source_node"]) == expected[name], f"{name}: incorrect source node")
        i = integer(row["node"])
        if "instance" in row:
            key = (i, integer(row["instance"]))
            require(key in model.instances, f"{name}: unknown GPU instance")
            i = model.instances[key]
        node = model.get("nodes", i)
        require(node.get("mesh") == integer(row["mesh_index"]), f"{name}: incorrect target mesh")
        total = 0
        for span in row.get("primitives", [row]):
            slot = integer(span["primitive"])
            require((i, slot) in table, f"{name}: missing target primitive")
            prim, points, faces = table[i, slot]
            require(prim.get("material") == span.get("material"), f"{name}: incorrect material")
            first, count = integer(span["first_tri"]), integer(span["triangles"], 1)
            base, length = integer(span["first_vertex"]), integer(span["vertices"], 1)
            require(
                first + count <= len(faces) and base + length <= len(points),
                f"{name}: delivery span is out of bounds",
            )
            if "source_triangles" in span:
                ids = span["source_triangles"]
                require(
                    len(ids) == count and sorted(ids) == list(range(count)),
                    f"{name}: invalid triangle permutation",
                )
            spans[i, slot].append((first, count, name, base, length))
            total += count
        require(total == row["triangles"], f"{name}: triangle count differs from ranges")
    require(spans.keys() == table.keys(), "delivery ranges omit a primitive")
    for key, ranges in spans.items():
        _, points, faces = table[key]
        start = offset = 0
        for first, count, name, base, length in sorted(ranges):
            require(
                first == start and base == offset, f"{name}: overlapping or incomplete delivery ranges"
            )
            require(
                all(
                    base <= index < base + length
                    for face in faces[first : first + count]
                    for index in face
                ),
                f"{name}: triangle references another object's vertices",
            )
            start += count
            offset += length
        require(start == len(faces) and offset == len(points), "incomplete delivery range coverage")
    return spans


def describe(model, spans=None):
    meshes = {}
    for i, slot, prim, positions, faces in model.parts:
        attrs = prim["attributes"]
        mat = model.get("materials", prim["material"]) if "material" in prim else {}
        pbr = mat.get("pbrMetallicRoughness", {})
        factors = [
            *pbr.get("baseColorFactor", [1] * 4),
            pbr.get("metallicFactor", 1),
            pbr.get("roughnessFactor", 1),
        ]
        maps = [
            "baseColorTexture" in pbr,
            "metallicRoughnessTexture" in pbr,
            "normalTexture" in mat,
            "occlusionTexture" in mat,
            "emissiveTexture" in mat,
        ]
        uv = model.rows(attrs["TEXCOORD_0"]) if "TEXCOORD_0" in attrs else None
        normals = model.rows(attrs["NORMAL"]) if "NORMAL" in attrs else None
        skin = model.get("nodes", i).get("skin")
        tables = []
        joints = []
        if skin is not None:
            joints[:] = [model.name(j) for j in model.get("skins", skin)["joints"]]
            for key in attrs:
                if key.startswith("JOINTS_"):
                    tables.append((model.rows(attrs[key]), model.rows(attrs["WEIGHTS_" + key[7:]])))
        world = list(model.world_points(i, prim, positions))
        portions = spans[i, slot] if spans is not None else [(0, len(faces), i, 0, len(positions))]
        for start, count, key, _, _ in portions:
            stats, materials, _ = meshes.setdefault(key, (MeshStats(), set(), joints))
            materials.add(prim.get("material"))
            stats.slot(prim.get("material"), count, mat.get("name", ""), factors, maps)
            for f in faces[start : start + count]:
                for j in f:
                    weights = defaultdict(float)
                    for ids, values in tables:
                        for b, v in zip(ids[j], values[j]):
                            weights[joints[b]] += v
                    stats.add(
                        world[j], uv[j] if uv else None, zup(normals[j]) if normals else None, weights
                    )
    clips = [
        {
            "name": name,
            "start": min(t[0] for _, _, _, t, _ in tracks),
            "end": max(t[-1] for _, _, _, t, _ in tracks),
        }
        for name, _, tracks in model.animations()
    ]
    return {
        "parts": [
            s.result(i if spans is not None else model.name(i), len(m), j)
            for i, (s, m, j) in meshes.items()
        ],
        "clips": clips,
    }


def compare(expected, actual, optimized=False, blender_target=False, max_position=1e-4):
    """Compare all target measurements, reporting tolerated optimization deltas separately."""
    failures, changes = [], []
    worst = defaultdict(float)

    def issue(detail, reduction=False):
        bucket = changes if optimized and reduction else failures
        if len(bucket) < 512:
            bucket.append(detail)

    def check(name, key, a, b, tol=1e-5, reduction=False):
        if isinstance(a, list):
            if len(a) != len(b):
                issue(f"{name}: {key} length", reduction)
                return
            error = max((abs(x - y) for x, y in zip(a, b)), default=0.0)
            scale = max((abs(x) for x in a), default=0.0)
        else:
            error, scale = abs(a - b), abs(a)
        worst[key] = max(worst[key], error)
        if error > tol + (scale * 3e-6 if tol else 0):
            issue(f"{name}: {key} delta {error:.7g}", reduction)

    for group in ("parts", "clips"):
        left = {v["name"]: v for v in expected[group]}
        right = {v["name"]: v for v in actual[group]}
        if len(left) != len(expected[group]) or len(right) != len(actual[group]):
            issue(f"ambiguous duplicate names in {group}")
        for missing in sorted(left.keys() - right.keys()):
            issue("missing " + group + " " + missing)
        for extra in sorted(right.keys() - left.keys()):
            issue("extra " + group + " " + extra)
        for name in sorted(left.keys() & right.keys()):
            a, b = left[name], right[name]
            if group == "clips":
                for key in ("start", "end"):
                    check(name, "clip." + key, a[key], b[key], 1e-4)
                continue
            if a["joints"] != b["joints"]:
                issue(f"{name}: joint list changed")
            if a["influences"].keys() != b["influences"].keys():
                issue(f"{name}: active skin influences changed")
            for j, (old, new) in enumerate(zip(a["slotData"], b["slotData"])):
                if old["name"] and old["name"] != new["name"]:
                    issue(f"{name}: material name changed in slot {j}")
                if new["factors"] is not None:
                    check(name, f"slot{j}.factors", old["factors"], new["factors"])
                if new["maps"] is not None and old["maps"] != new["maps"]:
                    issue(f"{name}: material maps changed in slot {j}")
                check(name, f"slot{j}.triangles", old["triangles"], new["triangles"], 0, True)
            for key in ("triangles", "slots", "maxInfluences"):
                check(name, key, a[key], b[key], 0, key != "slots")
            for key in ("normalError", "weightError"):
                check(name, key, a[key], b[key], 2e-4)
            for bone in sorted(a["influences"].keys() | b["influences"].keys()):
                check(
                    name,
                    "skin." + bone,
                    a["influences"].get(bone, 0.0),
                    b["influences"].get(bone, 0.0),
                    1e-5,
                    True,
                )
                check(
                    name,
                    "weightMoment." + bone,
                    a["weightMoments"].get(bone, [0.0] * 3),
                    b["weightMoments"].get(bone, [0.0] * 3),
                    1e-5,
                    True,
                )
            for attr in ("positions", "uv", "normals"):
                if a[attr] is None and blender_target and attr == "normals":
                    continue  # Blender generates face normals when omitted.
                if a[attr] is None or b[attr] is None:
                    if a[attr] != b[attr]:
                        issue(f"{name}: {attr} channel changed")
                    continue
                if (a[attr]["count"] == a["triangles"] * 3) != (b[attr]["count"] == b["triangles"] * 3):
                    issue(f"{name}: {attr} coverage changed")
                check(name, attr + ".count", a[attr]["count"], b[attr]["count"], 0, True)
                for metric in ("min", "max", "mean", "spatial", "squares"):
                    is_bounds = attr == "positions" and metric in ("min", "max")
                    tol = max_position if is_bounds else (2e-4 if attr == "normals" else 1e-5)
                    check(
                        name, attr + "." + metric, a[attr][metric], b[attr][metric], tol, not is_bounds
                    )
    return {
        "pass": not failures,
        "failures": failures,
        "optimizationDeltas": changes,
        "maxErrors": dict(worst),
    }


# Only these distribution files execute. Never resolve an entry point or lifecycle hook
# from a user-controlled package.json. The digests are from the pinned npm tarballs.
DISTRIBUTIONS = {
    "gltf-validator/index.js": (
        "gltf-validator/index.js",
        "78deff9ea85743e86461c2d14fae76e7fc3ca0432e652f62948066b55fa16f0d",
    ),
    "gltf-validator/gltf_validator.dart.js": (
        "gltf-validator/gltf_validator.dart.js",
        "b73a7b2d455ac217567725138b46d826a13d7d1bb0c88c15f7c571bfb349298c",
    ),
    "@gltf-transform/core/dist/index.cjs": (
        "transform.cjs",
        "49022fe6561307936ffa8f9f227b6542d64595d927dcf61705a97b5f3d2e42e8",
    ),
    "property-graph/dist/property-graph.cjs": (
        "property-graph/index.js",
        "cd062e0211dd7ee466f4d11bcbd26dab50d9d5ee0406b7409fd3b8f3cce8e606",
    ),
}


def pinned_modules(source, stage):
    require(
        source is not None,
        "set --node-modules or JOLTCAD_INTERCHANGE_MODULES; see docs/interchange.md",
    )
    source = Path(source)
    require(
        source.is_dir(),
        f"interchange node modules not found at {source}. Set --node-modules or "
        "JOLTCAD_INTERCHANGE_MODULES (see docs/interchange.md)",
    )
    target = stage / "node_modules"
    for name, (filename, sha) in DISTRIBUTIONS.items():
        data = read(relative(Path(source), name), MIB)
        require(
            digest(data) == sha,
            f"unrecognized {name}. Install the exact versions in docs/interchange.md",
        )
        output = target / filename
        output.parent.mkdir(parents=True, exist_ok=True)
        write(output, data)
    for name in ("property-graph", "gltf-validator"):
        write_json(target / name / "package.json", {"type": "commonjs", "main": "index.js"})
    return target


def independent(model, stage, modules, node):
    stage.mkdir()
    extension = model.source
    require(extension in ("gltf", "glb"), "external validation requires GLB or glTF")
    write(stage / ("original." + extension), model.original)
    write(stage / "snapshot.glb", glb(model.doc, model.binary) if model.instances else model.snapshot())
    files = {}
    for i, (uri, data) in enumerate(model.resources.items()):
        files[uri] = "file" + str(i)
        write(stage / files[uri], data)
    write_json(stage / "resources.json", files)
    run(
        [executable(node, "node"), HERE / "validate.cjs", pinned_modules(modules, stage), extension],
        stage,
    )
    report = decode(read(stage / "independent.json", 64 * MIB), 64 * MIB)
    report["explanations"] = {
        m["code"]: WARNING_POLICY[m["code"]]
        for m in report["messages"]
        if m["severity"] == 1 and m["code"] in WARNING_POLICY
    }
    report["pass"] = (
        not report["numErrors"]
        and not report["truncated"]
        and all(m["code"] in report["explanations"] for m in report["messages"])
    )
    return report


def validation(
    source,
    out,
    against=None,
    modules=DEFAULT_MODULES,
    node="node",
    blender_path="blender",
    optimized=False,
    min_iou=0.97,
    max_rmse=0.1,
    max_position=1e-4,
    ranges=None,
):
    require(not optimized or against, "--optimized requires --against")
    require(not ranges or against, "--ranges requires --against")
    require(
        0 <= finite(min_iou) <= 1 and 0 <= finite(max_rmse) <= 1 and 0 <= finite(max_position) <= 1e6,
        "invalid comparison thresholds",
    )
    paths = [source] + ([against] if against else [])
    reports, models, descriptions, losses = [], [], [], []
    result = {"schema": "joltcad.validation.v1", "assets": reports}
    with directory(out) as destination:
        for j, path in enumerate(paths):
            asset_dir = destination / ("Source" if j == 0 else "Delivery")
            asset_dir.mkdir()
            model = Model.load(path)
            models.append(model)
            size = len(model.original) + sum(map(len, model.resources.values()))
            report = {
                "name": Path(path).name,
                "bytes": size,
                "triangles": model.triangles,
                "pass": False,
                "expandedGpuInstances": len(model.instances),
            }
            reports.append(report)
            with tempfile.TemporaryDirectory(dir=asset_dir) as scratch:
                work = Path(scratch)
                stage = work / "source"
                info = independent(model, stage, modules, node)
                target = info.pop("independent", None)
                report["validator"] = info
                if not target:
                    continue
                desc = describe(model)
                descriptions.append(desc)
                write_json(asset_dir / "Reference.json", desc)
                write_json(asset_dir / "Independent.json", target)
                report["independent"] = {"version": target["version"], **compare(desc, target)}
                plan = Plan(model).report
                losses.append(plan["losses"])
                write_json(asset_dir / "Import.json", plan)
                report["editable"] = {"losses": len(plan["losses"]), "blockers": plan["blockers"]}
                blender(blender_path, stage, "measure", "export")
                measured = decode(read(stage / "blender.json", 64 * MIB), 64 * MIB)
                write_json(asset_dir / "Blender.json", measured)
                report["blender"] = {
                    "version": measured["version"],
                    "packedImages": measured["packedImages"],
                    **compare(desc, measured, blender_target=True),
                }
                after = Model.load(stage / "Blender.glb")
                write(asset_dir / "Blender.glb", after.original)
                report["roundtripBytes"] = len(after.original)
                returned = independent(after, work / "return", modules, node)
                independent_after = returned.pop("independent", None)
                report["roundtripValidator"] = returned
                if not independent_after:
                    continue
                write_json(asset_dir / "Returned.json", independent_after)
                report["roundtrip"] = compare(desc, independent_after, blender_target=True)
                report["roundtripVisual"] = visual.compare(model, after, asset_dir, min_iou, max_rmse)
                report["pass"] = all(
                    report[k]["pass"]
                    for k in (
                        "validator",
                        "independent",
                        "blender",
                        "roundtripValidator",
                        "roundtrip",
                        "roundtripVisual",
                    )
                )
        if against and len(descriptions) == 2:
            if ranges:
                raw = read(ranges, 16 * MIB)
                mapping = decode(raw)
                spans = delivery_ranges(*models, mapping)
                descriptions[1] = describe(models[1], spans)
                write_json(destination / "Delivery/SourceParts.json", descriptions[1])
                result["ranges"] = {
                    "sha256": digest(raw),
                    "bytes": len(raw),
                    "sourceParts": len(mapping),
                    "outputNodes": len({row["node"] for row in mapping.values()}),
                    "measuredNodes": len({k for k, _ in spans}),
                }
            result["comparison"] = compare(*descriptions, optimized=optimized, max_position=max_position)
            result["visual"] = visual.compare(*models, destination, min_iou, max_rmse)
            result["size"] = {
                "before": reports[0]["bytes"],
                "after": reports[1]["bytes"],
                "delta": reports[1]["bytes"] - reports[0]["bytes"],
            }
            a, b = (set((r["scope"], r["channel"], r["change"]) for r in group) for group in losses)
            result["lossDelta"] = {"added": sorted(b - a), "removed": sorted(a - b)}
        result["pass"] = all(r["pass"] for r in reports) and all(
            result.get(k, {}).get("pass", True) for k in ("visual", "comparison")
        )
        write_json(destination / "Validation.json", result)
    return result
