"""Local game handoff, with Studio's native partitioner preserved as the policy authority."""

from __future__ import annotations

from collections import defaultdict
import math
from pathlib import Path
import struct
import tempfile

from .common import (
    ID,
    ITEM_MAX,
    JSON_MAX,
    MIB,
    TOTAL_MAX,
    blender,
    build,
    commands,
    decode,
    digest,
    directory,
    engine,
    finite,
    integer,
    read,
    recipe,
    relative,
    require,
    run,
    vector,
    write,
    write_json,
)
from .geometry import add, basis, bounds, decompose, distance, flatten, mul, transform, trs, zup
from .gltf import Model, image_type, load_image
from .collision import build_proxies
from .native import inspect
from .rig import sample

SCHEMA = "joltcad.game.v1"
# Studio has no default total triangle cap. Other profiles are local defaults, not platform rules.
TARGETS = {
    "studio": {
        "perMesh": 20000,
        "maxVertices": 65535,
        "joints": 256,
        "influences": 4,
        "textureSide": 4096,
    },
    "mobile": {
        "perMesh": 32000,
        "maxVertices": 65535,
        "totalTriangles": 120000,
        "joints": 128,
        "influences": 4,
        "textureSide": 2048,
        "materials": 48,
        "components": 256,
    },
    "desktop": {
        "perMesh": 500000,
        "maxVertices": 1500000,
        "totalTriangles": 1000000,
        "joints": 256,
        "influences": 4,
        "textureSide": 4096,
    },
}
BUDGETS = {
    "perMesh",
    "maxVertices",
    "totalTriangles",
    "components",
    "materials",
    "joints",
    "influences",
    "textureSide",
    "bytes",
    "colliders",
}


def policy(target, spec):
    require(target in TARGETS, "unknown game target")
    require(
        set(spec) <= {"budgets", "proxies", "jointColliders", "jointRadius", "limits", "fps"},
        "unknown game specification field",
    )
    limits = TARGETS[target].copy()
    for key, value in spec.get("budgets", {}).items():
        require(key in BUDGETS, f"unknown budget {key}")
        limits[key] = integer(value, 1, TOTAL_MAX)
    if target == "studio":
        require(128 <= limits["perMesh"] <= 20000, "Studio perMesh must be 128..20000")
        require(all(limits[k] <= v for k, v in TARGETS["studio"].items()), "cannot relax Studio caps")
    require(type(spec.get("jointColliders", True)) is bool, "jointColliders must be true or false")
    return limits


def read_limits(source, spec):
    limits = {}
    for f in commands(source):
        if f[0] == "jointlimit":
            require(len(f) >= 3, "invalid jointlimit command")
            if f[2] == "off":
                limits.pop(f[1], None)
            else:
                require(len(f) >= 4, "invalid jointlimit bounds")
                limits[f[1]] = [[float(k) for k in q.split(",")] for q in f[2:4]]
    for joint, value in spec.get("limits", {}).items():
        require(ID.fullmatch(joint), "invalid joint limit name")
        a, b = value
        lo, hi = vector(a, 3, 360), vector(b, 3, 360)
        if joint in limits:
            lo = tuple(map(max, lo, limits[joint][0]))
            hi = tuple(map(min, hi, limits[joint][1]))
        require(all(x <= y for x, y in zip(lo, hi)), f"{joint}: empty joint range")
        limits[joint] = [list(lo), list(hi)]
    return limits


def pose_check(model, limits, fps):
    bones = {model.name(i): i for skin in model.doc.get("skins", []) for i in skin["joints"]}
    require(set(limits) <= bones.keys(), f"unknown joint limits: {sorted(set(limits) - bones.keys())}")
    tracks = model.animations()
    require(len(tracks) <= 1, "deliver each animation clip as a separate file")
    if not tracks:
        return {"clip": None, "samples": 0, "jointRanges": {}}
    name, _, channels = tracks[0]
    duration = max(times[-1] for _, _, _, times, _ in channels)
    steps = math.ceil(duration * fps)
    require(steps * max(1, len(limits)) <= 1_000_000 and steps <= 216000, "pose sample budget exceeded")
    ranges, count = {}, 0
    rotations = {model.name(j): (mode, t, v) for j, path, mode, t, v in channels if path == "rotation"}
    for joint, (minimum, maximum) in sorted(limits.items()):
        minimum, maximum = vector(minimum, 3, 360), vector(maximum, 3, 360)
        require(all(lo <= hi for lo, hi in zip(minimum, maximum)), "invalid joint range")
        mode, times, values = rotations.get(joint, ("LINEAR", [0.0], [(0.0, 0.0, 0.0, 1.0)]))
        require(mode == "LINEAR", "joint limits require linear quaternion tracks")
        points = set(times) | {min(k / fps, duration) for k in range(steps + 1)}
        values_at_sample = []
        for t in sorted(points):
            q = sample("rotation", times, values, t)
            rot = decompose(basis(trs(q=q)))[1]
            for axis, (angle, lo, hi) in enumerate(zip(rot, minimum, maximum)):
                require(
                    lo - 1e-3 <= angle <= hi + 1e-3,
                    f"{name} {joint} at {t:.6g}s: {'XYZ'[axis]} {angle:.4g} outside {lo}..{hi}",
                )
            values_at_sample.append(rot)
        count += len(points)
        ranges[joint] = bounds(values_at_sample)
    return {"clip": name, "seconds": duration, "samples": count, "jointRanges": ranges}


def png(path):
    data = read(path, 64 * MIB)
    require(image_type(data) == "image/png", "expected native PNG")
    return struct.unpack_from(">II", data, 16)


def effects(folder, nodes):
    path = folder / "Effects.json"
    if not path.exists():
        return []
    doc = decode(read(path, 4 * MIB))
    require(
        doc["schema"] == "joltcad.effects.v1"
        and doc["unit"] == "stud"
        and len(doc["items"]) <= 128
        and len(doc["assets"]) <= 128,
        "unsupported native effects",
    )
    require(doc["anchor"]["name"] in nodes, "missing effect reference node")
    vector(doc["anchor"]["frame"], 12)
    vector(doc["anchor"]["size"])
    lighting = doc.get("lighting") or {}
    if lighting.get("enabled"):
        require(
            0 <= finite(lighting["clock"]) <= 24 and finite(lighting["brightness"]) >= 0,
            "invalid native lighting",
        )
        vector(lighting["ambient"], 3, 255)
    images = {}
    for item in doc["assets"]:
        size = png(relative(folder, item["png"]))
        require(size == (item["width"], item["height"]), "effect texture size mismatch")
        require(item["file"] not in images, "duplicate effect image")
        images[item["file"]] = size
    result, seen = [], set()
    for item in doc["items"]:
        kind, name = item["kind"], item["name"]
        require(
            name not in seen and kind in ("beam", "particles", "wave", "light", "panel", "hologram"),
            "unknown native effect or duplicate name",
        )
        seen.add(name)
        if kind == "panel":
            require(item["host"]["name"] in nodes, "effect host missing")
            position = vector(item["surface"]["frame"], 12)[:3]
        elif kind == "beam":
            position = mul(add(vector(item["from"]), vector(item["to"])), 0.5)
        else:
            position = vector(item["position"])
        if "sheet" in item:
            sheet = item["sheet"]
            w, h = images[sheet["file"]]
            require(
                w % integer(sheet["cols"], 1, 1024) == 0
                and h % integer(sheet["rows"], 1, 1024) == 0
                and 0 <= finite(sheet["fps"]) <= 1000,
                "invalid sprite frame dimensions",
            )
        if item.get("sprite"):
            require(item["sprite"] in images, "missing effect sprite")
        detail = {"name": name, "kind": kind, "position": list(mul(zup(position), 0.28))}
        if "color" in item:
            detail["color"] = list(vector(item["color"], 3, 255))
        if kind == "light":
            detail["brightness"] = finite(item["brightness"])
            detail["range"] = finite(item["range"]) * 0.28
            require(detail["brightness"] >= 0 and detail["range"] > 0, "invalid native light")
        result.append(detail)
    return result


def dimensions(model):
    image_side = 0
    for i in range(len(model.doc.get("images", []))):
        data = model.image(i)
        size = (
            struct.unpack_from(">II", data, 16)
            if image_type(data) == "image/png"
            else load_image(data).size
        )
        image_side = max(image_side, *size)
    return image_side


def evaluate(model, parts, native, folder):
    positions, triangles, vertices, materials = (
        defaultdict(list),
        defaultdict(int),
        defaultdict(int),
        set(),
    )
    influences = 0
    for i, slot, p, points, faces in model.parts:
        node = model.name(i)
        require(node in parts, f"unknown delivery node {node}")
        src = parts[node]["source"]
        require(src in native, f"{node}: source is missing")
        limits = bounds(model.world_points(i, p, points))
        positions[src].extend(limits)
        triangles[node] += len(faces)
        vertices[node] += len(points)
        if "skin" not in model.get("nodes", i):
            pivot = zup(model.world[i][3:12:4])
            require(distance(pivot, native[src]["pivot"]) <= 1e-4, f"{src}: imported pivot drift")
        require("material" in p, f"{node}: missing material slot")
        materials.add(p["material"])
        mat = model.get("materials", p["material"])
        pbr = mat["pbrMetallicRoughness"]
        row = parts[node]
        if "materials" in row:
            require(row["materials"][slot] == material_values(mat), f"{node}: material changed")
        if "baseColorLinear" in row:
            require(
                distance(row["baseColorLinear"], pbr["baseColorFactor"][:3]) <= 1e-5,
                f"{node}: base color changed",
            )
            for key, channel in (("metallic", "metalnessMap"), ("roughness", "roughnessMap")):
                expected = 1.0 if row.get(channel) else row[key]
                require(abs(pbr[key + "Factor"] - expected) <= 1e-5, f"{node}: {key} changed")
            for key in ("texture", "normalMap", "metalnessMap", "roughnessMap"):
                if row.get(key):
                    png(relative(folder, row[key]))
            require(
                bool(row.get("texture")) == ("baseColorTexture" in pbr)
                and bool(row.get("normalMap")) == ("normalTexture" in mat)
                and bool(row.get("metalnessMap") or row.get("roughnessMap"))
                == ("metallicRoughnessTexture" in pbr),
                f"{node}: missing or unexpected material maps",
            )
        attrs = p["attributes"]
        if "skin" in model.get("nodes", i):
            joint_count = len(model.get("skins", model.get("nodes", i)["skin"])["joints"])
            ids, weights = (model.rows(attrs[k], "VEC4") for k in ("JOINTS_0", "WEIGHTS_0"))
            for ids_at_point, weights_at_point in zip(ids, weights):
                require(
                    all(0 <= j < joint_count for j in ids_at_point)
                    and min(weights_at_point) >= 0
                    and abs(sum(weights_at_point) - 1) < 1e-4,
                    f"{node}: invalid joint assignment",
                )
                influences = max(influences, sum(x > 0 for x in weights_at_point))
    require(
        set(triangles) == set(parts) and set(positions) == set(native),
        "component count differs from manifest",
    )
    for name, item in parts.items():
        require(
            item["triangles"] == triangles[name] and item["vertices"] == vertices[name],
            f"{name}: component geometry count mismatch",
        )
    for src, points in positions.items():
        require(
            distance(flatten(bounds(points)), flatten(native[src]["bounds"])) < 1e-4,
            f"{src}: rest bounds changed",
        )
    return {
        "perMesh": max(triangles.values()),
        "maxVertices": max(vertices.values()),
        "totalTriangles": sum(triangles.values()),
        "components": len(parts),
        "materials": len(materials),
        "joints": sum(len(s["joints"]) for s in model.doc.get("skins", [])),
        "influences": influences,
        "textureSide": dimensions(model),
    }


def verify(folder):
    """Reopen the files in a detached scene, independent of the delivering process."""
    folder = Path(folder)
    doc = decode(read(folder / "Game.json", JSON_MAX))
    require(doc["schema"] == SCHEMA, "unsupported game bundle format")
    target, budgets = doc["target"], policy(doc["target"], {"budgets": doc["budgets"]})
    total = 0
    delivery = relative(folder, "Runtime")
    entries = {"Colliders.glb"}
    for file in delivery.iterdir():
        require(len(entries) < ITEM_MAX, "excessive game assets")
        entries.add("Runtime/" + file.name)
    require(entries == doc["files"].keys(), "game asset inventory changed")
    require(
        1 <= len(doc["clips"]) <= 128 and len(set(doc["clips"])) == len(doc["clips"]),
        "invalid clip file list",
    )
    for name, expected in doc["files"].items():
        data = read(relative(folder, name))
        total += len(data)
        require(total <= TOTAL_MAX and digest(data) == expected, f"game asset changed: {name}")
    if target == "studio":
        native_manifest = decode(read(delivery / "manifest.json", JSON_MAX))
        require(
            native_manifest["mergeMeshes"] is False
            and native_manifest["unit"] == "meter"
            and native_manifest["maxTriangles"] == budgets["perMesh"]
            and native_manifest["parts"] == doc["parts"]
            and native_manifest["files"] == doc["clips"],
            "Studio manifest disagreement",
        )
    parts = {p["node"]: p for p in doc["parts"]}
    require(len(parts) == len(doc["parts"]), "duplicate delivery node")
    report, names, measured = [], set(), None
    for name in doc["clips"]:
        require(
            name.endswith(".glb") and "/" not in name and "Runtime/" + name in entries,
            "invalid delivery path",
        )
        scene = Model.from_glb(read(relative(delivery, name)))
        current = evaluate(scene, parts, doc["native"], delivery)
        require(measured is None or measured == current, "clip variants have different rest components")
        measured = current
        sample_info = pose_check(scene, doc["limits"], integer(doc["fps"], 1, 120))
        require(sample_info["clip"] not in names, "duplicate clip in delivery")
        names.add(sample_info["clip"])
        report.append(sample_info)
    require(measured, "empty game delivery")
    fx = effects(delivery, parts)
    require(fx == doc["effects"], "native effects differ")
    proxy_model = Model.from_glb(read(folder / "Colliders.glb"))
    markers = {proxy_model.name(i): zup(m[3:12:4]) for i, m in proxy_model.world.items()}
    require(len(markers) == len(doc["markers"]) + len(doc["proxies"]), "collider/marker count differs")
    for row in doc["markers"]:
        require(distance(markers[row["name"]], row["position"]) < 1e-4, "socket/pivot marker drift")
        owner = doc["native"][row["owner"]]
        expected = (
            owner["pivot"]
            if row["role"] == "pivot"
            else next(s["position"] for s in owner["sockets"] if s["name"] == row["socket"])
        )
        require(row["position"] == expected, "attachment disagrees with source")
    for row in doc["proxies"]:
        require(distance(markers[row["name"]], row["center"]) < 1e-4, "collision center drift")
    shapes = {p["name"]: p for p in doc["proxies"]}
    require(
        {proxy_model.name(i) for i, *_ in proxy_model.parts} == shapes.keys(),
        "collision mesh set changed",
    )
    for i, _, _, points, faces in proxy_model.parts:
        name = proxy_model.name(i)
        row = shapes[name]
        node = proxy_model.get("nodes", i)
        require(row["shape"] == node["extras"]["shape"], f"{name}: proxy shape mismatch")
        if row["shape"] == "box":
            lo, hi = bounds(zup(transform(proxy_model.world[i], p)) for p in points)
            require(
                len(faces) == 12
                and node["extras"]["owner"] == row["source"]
                and distance([y - x for x, y in zip(lo, hi)], vector(row["size"])) < 1e-4,
                f"{name}: proxy size or owner changed",
            )
        else:
            require(
                row["shape"] == "capsule"
                and len(faces) == 64
                and node["extras"]["joint"] == row["joint"]
                and node["extras"]["end"] == row["end"]
                and finite(row["radius"]) > 0,
                f"{name}: invalid joint capsule",
            )
    measured.update(colliders=len(doc["proxies"]), bytes=total)
    for key, cap in budgets.items():
        require(measured[key] <= cap, f"{target} budget exceeded: {key} {measured[key]} > {cap}")
    return {
        "measurements": measured,
        "poses": report,
        "effects": len(fx),
        "markers": len(doc["markers"]),
        "offline": True,
        "pass": True,
    }


def material_values(mat):
    pbr = mat["pbrMetallicRoughness"]
    return {
        "name": mat.get("name"),
        "color": pbr["baseColorFactor"],
        "roughness": pbr["roughnessFactor"],
        "metallic": pbr["metallicFactor"],
        "maps": [
            k
            for k in (
                "baseColorTexture",
                "metallicRoughnessTexture",
                "normalTexture",
                "emissiveTexture",
                "occlusionTexture",
            )
            if k in mat or k in pbr
        ],
    }


def generic_parts(model):
    parts = {}
    for i, _, primitive, positions, faces in model.parts:
        name = model.name(i)
        row = parts.setdefault(
            name, {"node": name, "source": name, "triangles": 0, "vertices": 0, "materials": []}
        )
        row["materials"].append(material_values(model.get("materials", primitive["material"])))
        row["vertices"] += len(positions)
        row["triangles"] += len(faces)
    return list(parts.values())


def deliver(
    source, out, target="studio", spec=None, binary=None, rehearsal=False, blender_path="blender"
):
    config = decode(read(spec, MIB)) if spec else {}
    budgets = policy(target, config)
    data, textures = recipe(source)
    limits = read_limits(data, config)
    fps = integer(config.get("fps", 30), 1, 120)
    binary = engine(binary)
    with directory(out) as stage:
        folder = stage / "Runtime"
        with tempfile.TemporaryDirectory(dir=stage) as tmp:
            work = Path(tmp)
            scene, _ = build(work, binary, data, textures)
            losses = []
            if target == "studio":
                try:
                    run([binary, "studio", scene, folder, budgets["perMesh"]], work)
                except ValueError as exc:
                    # Earlier topology builds report only a generic open-surface
                    # audit failure. Diagnose the evaluated export, since a later
                    # membrane operation can have closed a source sheet.
                    if "repair topology" in str(exc):
                        probe = work / "Surfaces.glb"
                        run([binary, "export", scene, probe, "panels=off"], work)
                        mesh = Model.load(probe)
                        sheets = sorted(
                            {
                                mesh.name(i)
                                for i, *_ in mesh.parts
                                if mesh.get("nodes", i).get("extras", {}).get("joltSheet")
                            }
                        )
                        if sheets:
                            raise ValueError(
                                f"{exc}. Check sheet thickness with membrane on " + ", ".join(sheets[:8])
                            ) from exc
                    raise
                manifest = decode(read(folder / "manifest.json", JSON_MAX))
                files, parts = manifest["files"], manifest["parts"]
                model = Model.load(relative(folder, files[0]))
            else:
                folder.mkdir()
                run([binary, "export", scene, work / "Model.glb", "panels=off"], work)
                model = Model.load(work / "Model.glb")
                parts = generic_parts(model)
                clips = model.animations()
                files = []
                if clips:
                    for i, (clip, _, _) in enumerate(clips):
                        require(ID.fullmatch(clip), "expected native clip ID")
                        filename = f"Clip{i + 1:03d}.glb"
                        run([binary, "export", scene, folder / filename, clip, "panels=off"], work)
                        files.append(filename)
                else:
                    files.append("Model.glb")
                    write(folder / files[0], model.original)
                losses = [
                    f"{' '.join(f[:2])}: native Studio effect omitted"
                    for f in commands(data)
                    if f[0]
                    in ("panel", "beam", "light", "particles", "hologram", "wave", "fx", "lighting")
                ]
            native = inspect(binary, scene, sorted({p["source"] for p in parts}), sockets=True)
            collision, proxies, markers = build_proxies(model, native, config)
            write(stage / "Colliders.glb", collision)
            fx = effects(folder, {p["node"] for p in parts})
        files_out = {}
        for path in [stage / "Colliders.glb", *sorted(folder.iterdir())]:
            files_out[path.relative_to(stage).as_posix()] = digest(read(path))
        doc = {
            "schema": SCHEMA,
            "target": target,
            "coordinates": "meters, Z-up, front -Y",
            "native": native,
            "sourceSha256": digest(data),
            "parts": parts,
            "clips": files,
            "files": files_out,
            "limits": limits,
            "fps": fps,
            "budgets": budgets,
            "effects": fx,
            "proxies": proxies,
            "markers": markers,
            "losses": losses,
        }
        write_json(stage / "Game.json", doc)
        report = verify(stage)
        if rehearsal:
            with tempfile.TemporaryDirectory(dir=stage) as scratch:
                temp = Path(scratch)
                write(temp / "snapshot.glb", read(relative(folder, files[0])))
                write(temp / "Colliders.glb", collision)
                write_json(temp / "game-input.json", doc)
                blender(blender_path, temp, "rehearse")
                report["blender"] = decode(read(temp / "Rehearsal.json"))
                (temp / "Rehearsal.blend").rename(stage / "Rehearsal.blend")
        write_json(stage / "Checks.json", report)
    return report
