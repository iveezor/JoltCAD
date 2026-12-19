"""Optional current-engine polygon cages preserving primitive slots and open sheets."""

from __future__ import annotations

from collections import defaultdict
from itertools import groupby

from .common import require, xyz
from .geometry import IDENTITY, basis, cross, decompose, distance, dot, sub, transform, unit, zup
from .editable import f32


def create(plan, rig):
    model, links = plan.model, {}
    remaining = 1200
    total = 0
    for i, group in groupby(model.parts, key=lambda part: part[0]):
        parts = list(group)
        node = model.get("nodes", i)
        original = model.name(i)
        name = plan.name(original, "part")
        skin = "skin" in node
        world = IDENTITY if skin else basis(model.world[i])
        placement = decompose(world)
        bake = placement is None
        if bake:
            plan.loss(name, "transform", "shear or tiny scales baked into native coordinates")
            placement = decompose(IDENTITY)
        if i in model.parent:
            plan.loss(name, "parent", "placement baked to world TRS. Parent retained in node map")
        slots = [plan.material(prim.get("material")) for _, _, prim, *_ in parts]
        info = {
            "node": i,
            "sourceName": original,
            "id": name,
            "parent": model.parent.get(i),
            "mesh": node["mesh"],
            "slots": slots,
            "attributes": [sorted(p["attributes"]) for _, _, p, *_ in parts],
            "triangles": sum(len(f) for *_, f in parts),
            "pivot": placement[0],
            "rotation": placement[1],
            "scale": placement[2],
        }
        plan.parts.append(info)
        linked = not skin and not bake and node["mesh"] in links
        if linked:
            info["linkedTo"] = links[node["mesh"]]
            plan.geometry.append(f"link {info['linkedTo']} {name}")
        else:
            if not skin and not bake:
                links[node["mesh"]] = name
            assignment = ([], [])
            vertices, edges, polygons, custom = {}, {}, [], []
            slot_faces = defaultdict(list)
            preserve_tags = info["triangles"] <= 256
            for (_, _, prim, positions, faces), material in zip(parts, slots):
                pts = (
                    rig.bind(name, node["skin"], prim, positions, assignment)
                    if skin
                    else [zup(p) for p in positions]
                )
                if bake:
                    pts = [transform(world, p) for p in pts]
                    if dot(world[:3], cross(world[4:7], world[8:11])) < 0:
                        faces = [(a, c, b) for a, b, c in faces]
                pts = list(map(f32, pts))
                attrs = prim["attributes"]
                uv = model.rows(attrs["TEXCOORD_0"]) if "TEXCOORD_0" in attrs else None
                preserve = {"POSITION", "TEXCOORD_0"}
                if skin:
                    preserve.update(("JOINTS_0", "WEIGHTS_0"))
                tags = {}
                if preserve_tags:
                    for src, native in (
                        ("NORMAL", "normal"),
                        ("COLOR_0", "color"),
                        ("_JOLT_MASK", "mask"),
                        ("_JOLT_WEIGHTS", "weights"),
                    ):
                        if src in attrs and not (src == "NORMAL" and (skin or bake)):
                            tags[native] = model.rows(attrs[src])
                            preserve.add(src)
                for key in sorted(set(attrs) - preserve):
                    plan.loss(
                        name,
                        key,
                        "kept in snapshot. Native corner overrides limited to small static cages",
                    )
                for face in faces:
                    face_id = len(polygons)
                    slot_faces[material].append("f" + str(face_id))
                    a, b, c = [pts[k] for k in face]
                    normal = unit(cross(sub(b, a), sub(c, a)))
                    indices = [vertices.setdefault(pts[k], len(vertices)) for k in face]
                    for u, v in zip(indices, indices[1:] + indices[:1]):
                        key = min(u, v), max(u, v)
                        require(
                            key not in edges or edges[key] == (v, u),
                            f"{name}: inconsistent winding or nonmanifold shared edge",
                        )
                        edges[key] = None if key in edges else (u, v)
                    mapped = False
                    if uv:
                        x, y, z = (uv[k] for k in face)
                        mapped = (y[0] - x[0]) * (z[1] - x[1]) != (y[1] - x[1]) * (z[0] - x[0])
                    if not mapped:
                        plan.loss(
                            name, "TEXCOORD_0", "missing or collapsed UVs projected by the native cage"
                        )
                    corners = []
                    for j, v in zip(face, indices):
                        corners.append(str(v) + (":" + xyz(uv[j], ":") if mapped else ""))
                        for key, rows in tags.items():
                            value = rows[j]
                            if key == "normal":
                                value = zup(value)
                                if distance(normal, value) < 1e-5:
                                    continue
                            elif key == "color":
                                if len(value) == 4:
                                    plan.loss(name, "COLOR_0.a", "corner alpha kept only in snapshot")
                                value = value[:3]
                            if len(custom) < remaining:
                                custom.append(
                                    f"corner_attr {name} f{face_id} v{v} {key} {xyz(value, ' ')}"
                                )
                            else:
                                plan.loss(name, "corner " + key, "1,200 corner edit budget exhausted")
                    polygons.append(",".join(corners))
            if skin:
                rig.assign(name, *assignment)
            remaining -= len(custom)
            surface = "sheet" if any(e is not None for e in edges.values()) else "solid"
            info["surface"] = surface
            if len(vertices) + len(polygons) >= 65536:
                plan.blockers.append(f"{name}: cage exceeds 65,535 fields")
                continue
            if total > 4 * 1024 * 1024:
                if "journal exceeds 4 MiB" not in plan.blockers:
                    plan.blockers.append("journal exceeds 4 MiB")
                continue
            cmd = " ".join(
                ["polycage", name, surface, *(xyz(v) for v in vertices), "/", *polygons, ":" + slots[0]]
            )
            if total + len(cmd) > 4 * 1024 * 1024:
                if "journal exceeds 4 MiB" not in plan.blockers:
                    plan.blockers.append("journal exceeds 4 MiB")
                continue
            total += len(cmd)
            plan.geometry.append(cmd)
            for material, ids in slot_faces.items():
                if material != slots[0]:
                    plan.geometry.append(f"slot {name} {','.join(ids)} {material}")
            plan.geometry.extend(custom)
        for op, value, default in zip(
            ("at", "rotate", "scale"), placement, ((0, 0, 0), (0, 0, 0), (1, 1, 1))
        ):
            if linked or value != default:
                plan.geometry.append(f"{op} {name} {xyz(value, ' ')}")
