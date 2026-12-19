"""Geometry-only interchange formats, normalized to the glTF scene contract."""

from __future__ import annotations

from io import BytesIO
from pathlib import Path
import struct

from .common import FILE_MAX, MIB, finite, integer, read, relative, require, vector
from .geometry import cross, dot, length, mul, sub, unit, yup
from .gltf import MAX_TRIANGLES, MAX_ROWS, Model, Writer

SCALES = {"m": 1.0, "cm": 0.01, "mm": 0.001, "in": 0.0254, "ft": 0.3048}
TEXT_MAX = 32 * MIB
FACE_MAX = 512


def polygon(points):
    """Ear clip a simple planar face on its dominant projection, preserving winding."""
    n = len(points)
    require(3 <= n <= FACE_MAX, "polygon must have 3..512 corners")
    if n == 3:
        return [(0, 1, 2)]
    normal = [0.0, 0.0, 0.0]
    for a, b in zip(points, points[1:] + points[:1]):
        for i, v in enumerate(cross(a, b)):
            normal[i] += v
    axis = max(range(3), key=lambda i: abs(normal[i]))
    require(abs(normal[axis]) > 1e-18, "collapsed or crossing polygon")
    sign = 1 if normal[axis] > 0 else -1
    u, v = (axis + 1) % 3, (axis + 2) % 3

    def side(i, j, k):
        a, b, c = points[i], points[j], points[k]
        return sign * ((b[u] - a[u]) * (c[v] - a[v]) - (b[v] - a[v]) * (c[u] - a[u]))

    ring, faces = list(range(n)), []
    while len(ring) > 3:
        for i, b in enumerate(ring):
            a, c = ring[i - 1], ring[(i + 1) % len(ring)]
            if side(a, b, c) <= 0:
                continue
            if any(
                k not in (a, b, c) and side(a, b, k) >= 0 and side(b, c, k) >= 0 and side(c, a, k) >= 0
                for k in ring
            ):
                continue
            faces.append((a, b, c))
            ring.pop(i)
            break
        else:
            raise ValueError("cannot triangulate this polygon, check winding and intersections")
    return faces + [tuple(ring)]


class Groups:
    def __init__(self, path, units, up):
        self.path = path
        self.up, self.factor = up, SCALES[units]
        self.notices = {f"source interpreted as {units}, {up}-up. Converted to meters"}
        self.groups = {}
        self.mats = {}
        self.count = self.corners = self.work = 0
        self.writer = Writer()
        self.resources = {}
        self.external_bytes = 0

    def resource(self, path, limit):
        name = path.relative_to(self.path.parent).as_posix()
        if name not in self.resources:
            data = read(path, min(FILE_MAX - self.external_bytes, limit))
            self.resources[name] = data
            self.external_bytes += len(data)
        return self.resources[name]

    def direction(self, p):
        p = vector(p)
        return p if self.up == "Y" else yup(p)

    def point(self, p):
        return mul(self.direction(p), self.factor)

    def face(self, name, material, rows):
        self.work += len(rows) ** 2
        self.count += len(rows) - 2
        self.corners += len(rows)
        require(
            self.count <= MAX_TRIANGLES and self.corners <= MAX_ROWS and self.work <= 25_000_000,
            "polygon or triangulation budget exceeded",
        )
        groups = self.groups.setdefault(name, {})
        vertices, triangles = groups.setdefault(material, ({}, []))
        ids = [vertices.setdefault(row, len(vertices)) for row in rows]
        for f in polygon([r[0] for r in rows]):
            triangles.append(tuple(ids[k] for k in f))

    def finish(self):
        writer, materials = self.writer, {}
        for name, slots in self.groups.items():
            primitives = []
            for material, (vertices, triangles) in slots.items():
                if material is not None and material not in materials:
                    mats = writer.document.setdefault("materials", [])
                    mats.append(
                        self.mats.get(
                            material,
                            {
                                "name": material,
                                "pbrMetallicRoughness": {"metallicFactor": 0.0, "roughnessFactor": 0.48},
                            },
                        )
                    )
                    materials[material] = len(mats) - 1
                p, uv, normals, colors = map(list, zip(*vertices))
                for data, label in ((uv, "UVs"), (normals, "normals"), (colors, "colors")):
                    if None in data:
                        if any(v is not None for v in data):
                            self.notices.add(f"{name}: mixed missing {label}, channel omitted")
                        data.clear()
                primitives.append(
                    writer.primitive(p, triangles, uv, normals, materials.get(material), colors)
                )
            writer.node(name, primitives)
        return writer.model(
            source=self.path.suffix[1:].lower(), notices=sorted(self.notices), resources=self.resources
        )


def lines(raw):
    require(len(raw) <= TEXT_MAX, "ASCII input exceeds 32 MiB")
    for line in raw.decode("utf-8-sig").splitlines():
        require(len(line) <= 65536, "text line too long")
        values = line.split("#", 1)[0].split()
        if values:
            yield values[0], values[1:]


def read_mtl(group, name):
    path = relative(group.path.parent, name)
    mat = None
    for op, fields in lines(group.resource(path, 4 * MIB)):
        if op == "newmtl":
            key = " ".join(fields)
            require(
                key not in group.mats and len(group.mats) < 512, "duplicate or excessive OBJ materials"
            )
            pbr = {"metallicFactor": 0.0, "roughnessFactor": 0.48}
            mat = group.mats[key] = {"name": key, "pbrMetallicRoughness": pbr}
            continue
        require(mat is not None, "material property before newmtl")
        if op == "Kd":
            rgb = vector(list(map(float, fields)))
            require(all(0 <= v <= 1 for v in rgb), "Kd expected in 0..1")
            pbr["baseColorFactor"] = [*rgb, pbr.get("baseColorFactor", [1] * 4)[3]]
        elif op in ("Pm", "Pr"):
            require(len(fields) >= 1, f"expected scalar for MTL {op}")
            value = finite(float(fields[0]))
            require(0 <= value <= 1, "Pm and Pr expected in 0..1")
            pbr["metallicFactor" if op == "Pm" else "roughnessFactor"] = value
        elif op in ("d", "Tr"):
            require(len(fields) >= 1, f"expected scalar for MTL {op}")
            value = finite(float(fields[0]))
            require(0 <= value <= 1, "opacity expected in 0..1")
            pbr.setdefault("baseColorFactor", [1] * 4)[3] = value if op == "d" else 1 - value
            if pbr["baseColorFactor"][3] < 1:
                mat["alphaMode"] = "BLEND"
        elif op == "map_Kd":
            require(len(fields) >= 1, "expected texture path after map_Kd")
            if fields[0].startswith("-"):
                group.notices.add(f"MTL {op}: omitted from snapshot and recipe")
            else:
                raw = group.resource(relative(path.parent, " ".join(fields)), 64 * MIB)
                pbr["baseColorTexture"] = group.writer.texture(raw)
        else:
            group.notices.add(f"MTL {op}: omitted from snapshot and recipe")


def obj(group, raw):
    positions, normals, uv, colors = [], [], [], []
    name, material = group.path.stem, None
    libraries = set()

    def get(table, text):
        i = int(text)
        require(i != 0 and -len(table) <= i <= len(table), "OBJ index outside array")
        return table[i - 1 if i > 0 else i]

    for op, fields in lines(raw):
        if op == "v":
            row = list(map(float, fields))
            require(len(row) in (3, 4, 6, 7), "expected xyz, xyzw or xyz rgb[a]")
            p = group.point(row[:3])
            if len(row) == 4:
                require(finite(row[3]) != 0, "zero OBJ homogeneous coordinate")
                p = mul(p, 1 / row[3])
            positions.append(p)
            color = tuple(row[3:]) if len(row) >= 6 else None
            if color:
                require(all(0 <= x <= 1 for x in color), "OBJ colors expected in 0..1")
                color = color + (1.0,) if len(color) == 3 else color
            colors.append(color)
        elif op == "vn":
            normals.append(unit(group.direction(tuple(map(float, fields)))))
        elif op == "vt":
            require(len(fields) >= 2, "expected two UV coordinates")
            uv.append((finite(float(fields[0])), 1 - finite(float(fields[1]))))
            if len(fields) > 2:
                group.notices.add("OBJ third UV coordinate omitted")
        elif op in ("o", "g"):
            name = " ".join(fields) or group.path.stem
        elif op == "mtllib":
            name_mtl = " ".join(fields)
            if name_mtl not in libraries:
                require(len(libraries) < 16, "too many MTL libraries")
                read_mtl(group, name_mtl)
                libraries.add(name_mtl)
        elif op == "usemtl":
            material = " ".join(fields)
            if material not in group.mats:
                group.notices.add(f"OBJ material {material}: missing definition, using default factors")
        elif op == "f":
            corners = []
            for item in fields:
                pieces = item.split("/")
                require(1 <= len(pieces) <= 3, "malformed OBJ corner")
                v, t, n = pieces + [""] * (3 - len(pieces))
                corners.append(
                    (
                        get(positions, v),
                        get(uv, t) if t else None,
                        get(normals, n) if n else None,
                        get(colors, v),
                    )
                )
            group.face(name, material, corners)
        else:
            group.notices.add(f"OBJ {op}: omitted from snapshot and recipe")
        require(len(positions) + len(uv) + len(normals) <= MAX_ROWS, "OBJ attribute budget exceeded")


def stl(group, raw):
    def triangle(name, points, normal):
        p = [group.point(v) for v in points]
        n = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])))
        if length(normal) > 0 and dot(unit(group.direction(normal)), n) < 0.999:
            group.notices.add("STL facet normals disagree with winding and were regenerated")
        group.face(name, None, [(v, None, n, None) for v in p])

    facet = struct.Struct("<12fH")
    if len(raw) >= 84 and 84 + facet.size * struct.unpack_from("<I", raw, 80)[0] == len(raw):
        require(len(raw) <= 84 + MAX_TRIANGLES * facet.size, "too many STL facets")
        for row in facet.iter_unpack(memoryview(raw)[84:]):
            triangle(group.path.stem, (row[3:6], row[6:9], row[9:12]), vector(row[:3]))
            if row[-1]:
                group.notices.add("STL facet attribute bytes omitted")
        return
    name, normal, vertices = group.path.stem, None, []
    for op, fields in lines(raw):
        if op == "solid":
            name = " ".join(fields) or group.path.stem
        elif op == "facet":
            require(normal is None and len(fields) == 4 and fields[0] == "normal", "invalid STL facet")
            normal = vector(tuple(map(float, fields[1:])))
        elif op == "vertex":
            require(normal is not None and len(vertices) < 3, "unexpected STL vertex")
            vertices.append(tuple(map(float, fields)))
        elif op == "endfacet":
            require(len(vertices) == 3 and normal is not None, "incomplete STL facet")
            triangle(name, vertices, normal)
            normal, vertices = None, []
        else:
            require(op in ("outer", "endloop", "endsolid"), "invalid STL input")
    require(normal is None, "unterminated STL facet")


PLY_TYPES = dict(zip("char uchar short ushort int uint float double".split(), "bBhHiIfd"))
PLY_TYPES.update(zip("int8 uint8 int16 uint16 int32 uint32 float32 float64".split(), "bBhHiIfd"))


def ply(group, raw):
    stream = BytesIO(raw)
    require(stream.readline(64).strip() == b"ply", "invalid PLY signature")
    elements, endian, current = [], None, None
    while True:
        row = stream.readline(8192).decode("ascii").split()
        require(row and stream.tell() < 65536, "missing or excessive PLY header")
        if row[0] == "end_header":
            break
        if row[0] == "format":
            require(len(row) == 3 and row[2] == "1.0", "expected PLY 1.0")
            require(
                row[1] in ("ascii", "binary_little_endian", "binary_big_endian"),
                "unsupported PLY format",
            )
            endian = {"ascii": "", "binary_little_endian": "<", "binary_big_endian": ">"}[row[1]]
        elif row[0] == "element":
            require(len(row) == 3, "invalid PLY element")
            current = []
            elements.append((row[1], integer(int(row[2]), 0, MAX_ROWS), current))
        elif row[0] == "property":
            require(current is not None and len(current) < 64 and len(row) >= 3, "unexpected PLY property")
            if row[1] == "list":
                require(
                    len(row) == 5 and row[2] in PLY_TYPES and row[3] in PLY_TYPES,
                    "invalid PLY list property",
                )
                current.append((row[4], PLY_TYPES[row[3]], PLY_TYPES[row[2]]))
            else:
                require(len(row) == 3 and row[1] in PLY_TYPES, "invalid PLY property")
                current.append((row[2], PLY_TYPES[row[1]], None))
        else:
            require(row[0] in ("comment", "obj_info"), "unknown PLY header entry")
            if "TextureFile" in row:
                group.notices.add("PLY TextureFile reference omitted")
    require(endian is not None, "missing PLY format")
    verts, total = [], 0
    for name, count, props in elements:
        require(props and count * len(props) <= 16_000_000, "excessive PLY element")
        allowed = {
            "vertex": "x y z nx ny nz u v s t texture_u texture_v red green blue alpha",
            "face": "vertex_indices vertex_index texcoord material_index object_id",
        }.get(name, "").split()
        for key, _, _ in props:
            if key not in allowed:
                group.notices.add(f"PLY {name}.{key} omitted")
        prop_types = {key: code for key, code, _ in props}
        for _ in range(count):
            values = iter(stream.readline(65536).split()) if not endian else None

            def get(code):
                if endian:
                    fmt = struct.Struct(endian + code)
                    chunk = stream.read(fmt.size)
                    require(len(chunk) == fmt.size, "truncated binary PLY row")
                    return finite(fmt.unpack(chunk)[0])
                value = next(values, None)
                require(value is not None, "truncated ASCII PLY row")
                return finite(float(value) if code in "fd" else int(value))

            row = {}
            for key, code, size in props:
                n = integer(get(size), 0, 2 * FACE_MAX) if size else 1
                total += n
                require(total <= 16_000_000, "excessive PLY properties")
                row[key] = [get(code) for _ in range(n)] if size else get(code)
            if not endian:
                require(next(values, None) is None, "extra ASCII PLY property")
            if name == "vertex":
                require("x" in row and "y" in row and "z" in row, "PLY vertex missing x, y or z")
                p = group.point([row[k] for k in "xyz"])
                uv = next(
                    (
                        (row[u], 1 - row[v])
                        for u, v in (("s", "t"), ("u", "v"), ("texture_u", "texture_v"))
                        if u in row and v in row
                    ),
                    None,
                )
                normal = (
                    unit(group.direction([row["n" + k] for k in "xyz"]))
                    if all("n" + k in row for k in "xyz")
                    else None
                )
                color = None
                if "red" in row and "green" in row and "blue" in row:
                    channels = []
                    for k in ("red", "green", "blue", "alpha"):
                        if k in row:
                            v = row[k]
                            channels.append(v if prop_types[k] in "fd" else v / 255)
                        else:
                            channels.append(1.0)
                    color = tuple(channels)
                    require(all(0 <= c <= 1 for c in color), "PLY colors expected in 0..1 or 0..255")
                verts.append((p, uv, normal, color))
            elif name == "face":
                ids = row.get("vertex_indices", row.get("vertex_index"))
                require(isinstance(ids, list), "missing face vertex_indices list")
                points = [verts[integer(i, 0, len(verts) - 1)] for i in ids]
                if "texcoord" in row:
                    uv = row["texcoord"]
                    require(len(uv) == 2 * len(ids), "invalid face texcoord length")
                    points = [
                        (p, (uv[2 * i], 1 - uv[2 * i + 1]), n, c)
                        for i, (p, _, n, c) in enumerate(points)
                    ]
                part = group.path.stem + (f".{row['object_id']}" if "object_id" in row else "")
                material = f"Slot{row['material_index']}" if "material_index" in row else None
                group.face(part, material, points)
    require(not stream.read(1), "trailing PLY data")


def load(path, units="m", up="Z"):
    path = Path(path)
    suffix = path.suffix.lower()
    if suffix in (".gltf", ".glb"):
        require(
            units == "m" and up == "Z", "glTF declares meters and Y-up. Omit unit and axis overrides"
        )
        return Model.load(path)
    readers = {".obj": obj, ".stl": stl, ".ply": ply}
    require(suffix in readers, "expected GLB, glTF, OBJ, STL or PLY")
    group = Groups(path, units, up)
    data = read(path)
    readers[suffix](group, data)
    model = group.finish()
    model.original = data
    return model
