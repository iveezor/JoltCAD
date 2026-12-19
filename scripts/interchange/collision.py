"""Named render-independent collision geometry, attachment and pivot markers."""

from __future__ import annotations

import math
from .common import finite, require, vector
from .geometry import add, cross, length, mul, sub, unit, yup, zup
from .gltf import Writer


def cube(writer):
    corners = [(x * 0.5, y * 0.5, z * 0.5) for z in (-1, 1) for y in (-1, 1) for x in (-1, 1)]
    quads = [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)]
    faces = [face for a, b, c, d in quads for face in ((a, b, c), (a, c, d))]
    return writer.primitive(list(map(yup, corners)), faces)


def capsule(writer, a, b, radius):
    """Ring and pole capsule, built in its owner's rest frame."""
    axis = unit(sub(b, a))
    u = unit(cross(axis, (0.0, 0.0, 1.0) if abs(axis[2]) < 0.9 else (1.0, 0.0, 0.0)))
    v = cross(axis, u)
    count = 8
    verts, tris = [sub(a, mul(axis, radius))], []
    for center, angle in ((a, -math.pi / 4), (a, 0), (b, 0), (b, math.pi / 4)):
        center = add(center, mul(axis, radius * math.sin(angle)))
        for j in range(count):
            theta = 2 * math.pi * j / count
            direction = add(mul(u, math.cos(theta)), mul(v, math.sin(theta)))
            verts.append(add(center, mul(direction, radius * math.cos(angle))))
    verts.append(add(b, mul(axis, radius)))
    for i in range(count):
        j = (i + 1) % count
        tris.extend(((0, 1 + j, 1 + i), (len(verts) - 1, 1 + count * 3 + i, 1 + count * 3 + j)))
        for ring in range(3):
            x, y = 1 + i + ring * count, 1 + j + ring * count
            tris.extend(((x, y, x + count), (y, y + count, x + count)))
    return writer.primitive(list(map(yup, verts)), tris)


def build_proxies(model, native, spec):
    writer = Writer()
    proxies, markers = [], []
    names = set()

    def label(name):
        require(
            isinstance(name, str) and 1 <= len(name) <= 192 and name not in names,
            f"invalid or duplicate proxy/marker {name}",
        )
        names.add(name)
        return name

    config = spec.get("proxies")
    if config is None:
        config = [{"source": name, "name": "Collision." + name} for name in native]
    require(isinstance(config, list) and len(config) <= 4096, "too many collision proxies")
    box_mesh = None
    for item in config:
        require(set(item) <= {"source", "name", "padding", "size", "center"}, "unknown collision option")
        source = item["source"]
        require(source in native, f"missing collision owner {source}")
        name = label(item["name"])
        lo, hi = native[source]["bounds"]
        center = vector(item.get("center", mul(add(lo, hi), 0.5)))
        padding = finite(item.get("padding", 0), 100.0)
        # A sheet can be visible in a non-Studio delivery. Give only its
        # collision proxy 1 mm of depth on collapsed axes.
        extent = tuple(0.001 if abs(x) < 1e-5 else x for x in sub(hi, lo))
        size = add(vector(item.get("size", extent)), (2 * padding,) * 3)
        require(min(size) >= 1e-5 and max(size) <= 1e6, f"{source}: invalid collision size")
        extras = {"role": "collision", "owner": source, "shape": "box"}
        opts = {"translation": yup(center), "scale": list(map(abs, yup(size))), "extras": extras}
        if box_mesh is None:
            node = writer.node(name, [cube(writer)], **opts)
            box_mesh = writer.document["nodes"][node]["mesh"]
        else:
            writer.node(name, mesh=box_mesh, **opts)
        proxies.append(
            {"name": name, "source": source, "shape": "box", "center": list(center), "size": list(size)}
        )
    if spec.get("jointColliders", True):
        joints = {j for skin in model.doc.get("skins", []) for j in skin["joints"]}
        for j in sorted(joints):
            p = model.parent.get(j)
            if p not in joints:
                continue
            a, b = (zup(model.world[k][3:12:4]) for k in (p, j))
            if length(sub(b, a)) < 1e-5:
                continue
            parent, joint = model.name(p), model.name(j)
            name = label("JointCollision." + joint)
            radius = finite(
                spec.get("jointRadius", max(0.008, min(0.25, length(sub(b, a)) * 0.12))), 100.0
            )
            require(radius > 0, "joint radius must be positive")
            center = mul(add(a, b), 0.5)
            writer.node(
                name,
                [capsule(writer, sub(a, center), sub(b, center), radius)],
                translation=yup(center),
                extras={"role": "collision", "shape": "capsule", "joint": parent, "end": joint},
            )
            proxies.append(
                {
                    "name": name,
                    "shape": "capsule",
                    "joint": parent,
                    "end": joint,
                    "a": list(a),
                    "b": list(b),
                    "center": list(center),
                    "radius": radius,
                }
            )
    require(proxies, "define at least one collision proxy or joint collider")
    for source, obj in native.items():
        for sock in [None, *obj["sockets"]]:
            name = label(f"Socket.{source}.{sock['name']}" if sock else "Pivot." + source)
            point = sock["position"] if sock else obj["pivot"]
            extras = {"role": "socket" if sock else "pivot", "owner": source}
            if sock:
                extras.update(kind=sock["kind"], socket=sock["name"])
            writer.node(name, translation=yup(point), extras=extras)
            markers.append({"name": name, "position": point, **extras})
    return writer.model().snapshot(), proxies, markers
